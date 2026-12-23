//! The pack: one device's declaration and one distro profile become the images - the root file system (`rootfs`),
//! the boot image (`boot`, in the format the declaration names) and the root as a device takes it into RAM - each
//! stage the module that already proves it. The root image and the boot image can each be made alone (`make_root`,
//! `make_boot`). The images' sha256 are printed, given back (`Packed`) and written, last, into the image set
//! (`image_set`); how they reach the device, install.toml and the one command that installs, is the plan's to make of
//! them (`plan`), which this module does not know. `--dry-run` says each step and writes nothing.

use crate::boot::{self, Boot};
use crate::declaration::{self, Arch, Sha256Word};
use crate::image_set::{self, ImageFile, ImageSet, PlainName};
use crate::{compose, digest, distro, kept, pkgformat, relations, rootfs, tree};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

/// The images of one distribution for one device.
pub struct Request {
    pub root: RootRequest,
    /// The folder of the built files (kernel, ramdisk, the declaration's dtb path): `--built`.
    pub built: PathBuf,
}

/// The boot image alone: no distribution, nothing composed.
pub struct BootRequest {
    pub device_file: PathBuf,
    /// The folder of the built files, as a pack's.
    pub built: PathBuf,
    /// The image's name among the device's images, for its set. `--image`.
    pub image: Option<String>,
    pub out: PathBuf,
    pub dry_run: bool,
}

/// The root image of one distribution for one device, composed as every pack composes it.
pub struct RootRequest {
    pub device_file: PathBuf,
    pub distro_file: PathBuf,
    /// The folder whose `parts/` is the commons' (shared by many phones), if any.
    pub commons: Option<PathBuf>,
    /// Parts named in addition to the device's proven ones (unproven, the lab's, the distribution's own).
    pub with: Vec<String>,
    /// The packages file of an earlier pack (its OUT/packages): the root installs exactly these versions. `--pins`.
    pub pins: Option<PathBuf>,
    /// The kept folder of an earlier pack (its OUT/kept): the pins are installed from its files and from nowhere else.
    /// `--kept`.
    pub kept: Option<PathBuf>,
    /// With `kept`: the tool folder the kept folder lists, where it is not the distribution's. `--kept-tools`.
    pub kept_tools: bool,
    /// The image's name, as the device names its images: the root is held to that image's declared sum, and a pack's
    /// plan carries its lease (`[install.lease.IMAGE]`). `--image`.
    pub image: Option<String>,
    pub out: PathBuf,
    pub size_mib: u64,
    pub dry_run: bool,
}

/// Where one run leaves its files, and which of the device's images they are.
#[derive(Clone, Copy)]
struct Run<'a> {
    out: &'a Path,
    image: Option<&'a str>,
    dry_run: bool,
}

impl RootRequest {
    fn run(&self) -> Run<'_> {
        Run {
            out: &self.out,
            image: self.image.as_deref(),
            dry_run: self.dry_run,
        }
    }
}

impl BootRequest {
    fn run(&self) -> Run<'_> {
        Run {
            out: &self.out,
            image: self.image.as_deref(),
            dry_run: self.dry_run,
        }
    }
}

/// A declaration `pack` has read and accepts: what the images are made from.
pub struct Declared {
    pub(crate) device: DeclaredDevice,
    boot: Boot,
}

/// What every image takes from a declaration, the root alone included: nothing of `[boot]`.
pub struct DeclaredDevice {
    pub(crate) file: PathBuf,
    pub(crate) text: String,
    codename: String,
    arch: Arch,
    /// `[layer.kernel] tag`: the kernel the image was built from, written into the root's composition.
    kernel_tag: Option<String>,
    /// What the declaration says of the sum of the root packed for the image `--image` names.
    root_sum: RootSum,
}

/// What a declaration says of the sum of an image's root (`[images.NAME] root_sha256`): the sum OUT/rootfs.img, the
/// root a `[[install.step]] write = "rootfs"` writes, is held to - or why none is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RootSum {
    /// The image's `[images.IMAGE]` declares the sum.
    Declared { image: String, sum: Sha256Word },
    /// No sum is held, and why (not declared for the image, or the pack names no image): never a wrong root.
    NotHeld(String),
}

impl RootSum {
    /// The sum the declaration holds the root packed for `image` to, where it declares one.
    pub fn of(decl: &declaration::Declaration, image: Option<&str>) -> RootSum {
        let others = decl.images_with_a_root_sum();
        match image {
            Some(image) => match decl.root_sha256(image) {
                Some(sum) => RootSum::Declared {
                    image: image.to_string(),
                    sum: sum.clone(),
                },
                None => RootSum::NotHeld(format!(
                    "the root's sum is not declared for image {image} (no [images.{image}] root_sha256)"
                )),
            },
            None if others.is_empty() => RootSum::NotHeld(
                "the root's sum is not declared (no [images.NAME] has a root_sha256)".into(),
            ),
            None => RootSum::NotHeld(format!(
                "the pack names no image, so the root is held to no sum ([images.NAME] root_sha256 is declared for {}): say --image NAME",
                others.join(", ")
            )),
        }
    }

    /// Said before anything is built, in a dry run too: what the root will be held to.
    pub fn said(&self) -> String {
        match self {
            RootSum::Declared { image, sum } => format!(
                "root sum for image {image}: {} declared ([images.{image}] root_sha256): rootfs.img is refused if its sha256 differs",
                sum.as_str()
            ),
            RootSum::NotHeld(why) => format!("root sum: {why}"),
        }
    }

    /// Holds the sha256 of the root packed to the declared one: the line that says so, or the refusal naming the
    /// image, the declared sum and the packed one. Where no sum is declared nothing is held, and that is said.
    pub fn hold(&self, packed: &str) -> Result<String, String> {
        match self {
            RootSum::Declared { image, sum } if sum.as_str() == packed => Ok(format!(
                "root sum for image {image}: rootfs.img sha256 {packed} is the declared root_sha256"
            )),
            RootSum::Declared { image, sum } => Err(format!(
                "image {image}: the packed root (rootfs.img) has sha256 {packed}, not the {} that [images.{image}] root_sha256 declares",
                sum.as_str()
            )),
            RootSum::NotHeld(why) => Ok(format!(
                "root sum: rootfs.img sha256 {packed} is not held to a declared one ({why})"
            )),
        }
    }
}

/// The images, in order; each step is one named call below. `declared` is what `read_declaration` read. The
/// declaration's `[install]` is not read here: a caller that will install checks it first, before anything is built.
pub fn make(req: &Request, declared: &Declared) -> Result<Packed, String> {
    let root = &req.root;
    let (built, rootfs) = build_root(root, &declared.device)?;
    let boot = pack_boot(&req.built, root.run(), declared)?;
    let ram_root = pack_root(root)?;
    // a pack that was refused keeps nothing, and leaves no set
    rootfs::keep(&built)?;
    let files = [
        ("rootfs", ROOTFS_FORMAT, &rootfs),
        ("boot", declared.boot.format.as_str(), &boot),
        ("root", RAM_ROOT_FORMAT, &ram_root),
    ];
    write_set(root.run(), &declared.device, &files)?;
    Ok(Packed {
        rootfs,
        boot,
        root: ram_root,
    })
}

/// The root image alone, byte for byte a pack's: no `[boot]` is asked for and no built file read.
pub fn make_root(req: &RootRequest, device: &DeclaredDevice) -> Result<(), String> {
    let (built, rootfs) = build_root(req, device)?;
    rootfs::keep(&built)?;
    write_set(req.run(), device, &[("rootfs", ROOTFS_FORMAT, &rootfs)])
}

/// The boot image alone, byte for byte a pack's.
pub fn make_boot(req: &BootRequest, declared: &Declared) -> Result<(), String> {
    if !req.dry_run {
        fs::create_dir_all(&req.out).map_err(|e| format!("{}: {e}", req.out.display()))?;
    }
    let boot = pack_boot(&req.built, req.run(), declared)?;
    let files = [("boot", declared.boot.format.as_str(), &boot)];
    write_set(req.run(), &declared.device, &files)
}

/// The root composed, built and held to the sum declared for its image: what built it, for `rootfs::keep`, and
/// OUT/rootfs.img.
fn build_root(
    req: &RootRequest,
    device: &DeclaredDevice,
) -> Result<(rootfs::Request, Measured), String> {
    say(&device.root_sum.said());
    let arch = device.arch.as_str();
    let (distro_file, profile) = compose_distribution(req, device.kernel_tag.as_deref(), arch)?;
    let root = rootfs::Request {
        distro_file,
        arch: arch.to_string(),
        out: req.out.clone(),
        size_mib: req.size_mib,
        dry_run: req.dry_run,
        kept: req.kept.clone(),
        kept_tools: req.kept_tools,
    };
    if !req.dry_run {
        withdraw_set(&req.out)?;
    }
    // a dry run writes no distribution file: with a kept folder it lists the composed root, its pins included
    if req.dry_run && req.kept.is_some() {
        rootfs::make_of(&root, &profile)?;
    } else {
        rootfs::make(&root)?;
    }
    let sum = rootfs_sum(req)?;
    hold_root(req, &device.root_sum, &sum)?;
    Ok((root, measured(&req.out.join("rootfs.img"), sum)))
}

/// Reads the declaration before anything is built, refusing what no image can be made from.
pub fn read_declaration(file: &Path, image: Option<&str>) -> Result<Declared, String> {
    let device = read_device(file, image)?;
    let (_, boot) = relations::packable(&file.display().to_string(), &device.text)?;
    Ok(Declared { device, boot })
}

/// Reads of the declaration what the root alone needs: `[boot]` is not asked for.
pub fn read_device(file: &Path, image: Option<&str>) -> Result<DeclaredDevice, String> {
    let text = fs::read_to_string(file).map_err(|e| format!("{}: {e}", file.display()))?;
    let (decl, arch) = relations::with_arch(&file.display().to_string(), &text)?;
    let root_sum = RootSum::of(&decl, image);
    let kernel_tag = decl.layer.and_then(|l| l.kernel).map(|k| k.tag);
    Ok(DeclaredDevice {
        file: file.to_path_buf(),
        text,
        codename: decl.device.codename,
        arch,
        kernel_tag,
        root_sum,
    })
}

/// The formats of the two files the root becomes, as the image set names them.
const ROOTFS_FORMAT: &str = "ext4";
const RAM_ROOT_FORMAT: &str = "tar+gzip";

/// Takes the image set of an earlier run out of OUT, before any file it lists is written again: a set that is there is
/// whole.
pub fn withdraw_set(out: &Path) -> Result<(), String> {
    let set = out.join(image_set::FILE);
    match fs::remove_file(&set) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
            Err(format!("{}: not removed: {e}", set.display()))
        }
        _ => Ok(()),
    }
}

/// OUT/image-set.json, the last file of a run: what it made (each file's name in the set, its format, the file and its
/// sum), for which device, and which of its images where the run named one. Written beside itself and renamed, so it is
/// there whole or not at all.
fn write_set(
    run: Run,
    device: &DeclaredDevice,
    files: &[(&str, &str, &Measured)],
) -> Result<(), String> {
    let at = run.out.join(image_set::FILE);
    say(&format!("image set: {}", at.display()));
    if run.dry_run {
        return Ok(());
    }
    let set = ImageSet {
        schema: Some(image_set::SCHEMA.to_string()),
        version: image_set::VERSION,
        compatible: device.codename.clone(),
        arch: device.arch.as_str().to_string(),
        image: run.image.map(String::from),
        made_by: concat!("osfact ", env!("CARGO_PKG_VERSION")).to_string(),
        files: files
            .iter()
            .map(|(name, format, made)| set_file(name, format, made))
            .collect::<Result<_, _>>()?,
    };
    let partial = run.out.join(format!("{}.partial", image_set::FILE));
    // a set this osfact would not read is never written: a codename of two words, say
    let text = set.text();
    ImageSet::read(&text)?;
    fs::write(&partial, text).map_err(|e| format!("{}: {e}", partial.display()))?;
    fs::rename(&partial, &at).map_err(|e| format!("{}: {e}", at.display()))
}

/// One file of the set, with its length as it lies in OUT.
fn set_file(name: &str, format: &str, (file, sum): &Measured) -> Result<ImageFile, String> {
    let refused = |e: String| format!("{file}: {e}");
    let filename = Path::new(file).file_name().unwrap_or_default();
    let length = fs::metadata(file).map_err(|e| refused(e.to_string()))?;
    Ok(ImageFile {
        name: name.to_string(),
        filename: PlainName::new(&filename.to_string_lossy()).map_err(refused)?,
        format: format.to_string(),
        size: length.len(),
        sha256: Sha256Word::new(sum).map_err(refused)?,
    })
}

/// The root image, once built, held to the sum the declaration names for the image (a dry run builds nothing and
/// holds nothing: it has said the sum). A root that differs is removed, so that no OUT with a root of another sum
/// stands for the image's pack; no plan is written, as every stage after this one is not run.
fn hold_root(req: &RootRequest, root_sum: &RootSum, packed: &str) -> Result<(), String> {
    if req.dry_run {
        return Ok(());
    }
    match root_sum.hold(packed) {
        Ok(said) => {
            say(&said);
            Ok(())
        }
        Err(refusal) => {
            let image = req.out.join("rootfs.img");
            let removed = match fs::remove_file(&image) {
                Ok(()) => format!("{} removed", image.display()),
                Err(e) => format!("{} not removed: {e}", image.display()),
            };
            Err(format!("{refusal}: {removed}"))
        }
    }
}

/// The boot image, OUT/boot.img: the parts of `built` packed in the declared format, counted back against the
/// declaration.
fn pack_boot(built: &Path, run: Run, d: &Declared) -> Result<Measured, String> {
    let image = run.out.join("boot.img");
    let format = boot::format(&d.boot.format)?;
    say(&format!(
        "boot image: {} from {} (kernel, ramdisk{}) to {}",
        d.boot.format,
        built.display(),
        d.boot
            .dtb
            .as_ref()
            .map(|p| format!(", {p}"))
            .unwrap_or_default(),
        image.display()
    ));
    if run.dry_run {
        say("check: the boot image is counted back against the declaration's [boot]");
        return Ok(measured(&image, String::new()));
    }
    let read = |name: &str| {
        let p = built.join(name);
        fs::read(&p).map_err(|e| format!("the built folder: {}: {e}", p.display()))
    };
    let mut kernel = read("kernel")?;
    if let Some(dtb) = &d.boot.dtb {
        kernel.extend(read(dtb)?);
    }
    let bytes = format.pack(&d.boot, &kernel, &read("ramdisk")?)?;
    let bad: Vec<String> = format
        .check(&bytes, &d.boot)
        .iter()
        .filter(|f| matches!(f.verdict, boot::Verdict::Fail(_)))
        .map(|f| f.line())
        .collect();
    if !bad.is_empty() {
        return Err(format!(
            "{}: the boot image fails the declaration's [boot]: {}",
            d.device.file.display(),
            bad.join("; ")
        ));
    }
    withdraw_set(run.out)?;
    fs::write(&image, &bytes).map_err(|e| format!("{}: {e}", image.display()))?;
    let sum = digest::sha256(&image)?;
    say(&format!("boot.img sha256 {sum}"));
    Ok(measured(&image, sum))
}

/// The root image as the device receives it: the root tree's tar (the one the ext4 image was made from), gzipped
/// without a name or a time in it, so the same tree gives the same bytes. Returns the file and its sha256.
fn pack_root(req: &RootRequest) -> Result<Measured, String> {
    let tar = rootfs::root_tar(&req.out);
    let image = req.out.join("root.tar.gz");
    say(&format!(
        "root image: gzip of {} to {}",
        tar.display(),
        image.display()
    ));
    if req.dry_run {
        return Ok(measured(&image, String::new()));
    }
    // gzipped twice and compared, as the ext4 image is built twice: this host's gzip must give the same bytes
    let (first, second) = (req.out.join("root.tar.gz.1"), req.out.join("root.tar.gz.2"));
    gzip(&tar, &first)?;
    gzip(&tar, &second)?;
    let (a, b) = (digest::sha256(&first)?, digest::sha256(&second)?);
    let _ = fs::remove_file(&second);
    if a != b {
        let _ = fs::remove_file(&first);
        return Err(format!(
            "the two gzips of {} differ: {a} and {b}",
            tar.display()
        ));
    }
    fs::rename(&first, &image).map_err(|e| format!("{}: {e}", image.display()))?;
    say(&format!("root.tar.gz sha256 {a}"));
    Ok(measured(&image, a))
}

/// gzip without a name or a time in it, to a file that is removed if gzip fails.
fn gzip(tar: &Path, to: &Path) -> Result<(), String> {
    let out = fs::File::create(to).map_err(|e| format!("{}: {e}", to.display()))?;
    let status = Command::new("gzip")
        .args(["-n", "-9", "-c"])
        .arg(tar)
        .stdout(out)
        .status()
        .map_err(|e| format!("gzip: {e}"))?;
    if status.success() {
        return Ok(());
    }
    let _ = fs::remove_file(to);
    Err(format!("gzip {} ended with {status}", tar.display()))
}

/// One image the plan names: its file and the sha256 the pack measured.
pub type Measured = (String, String);

/// FILE with its sum, which is empty in a dry run.
fn measured(file: &Path, sum: String) -> Measured {
    (file.to_string_lossy().into_owned(), sum)
}

/// The images the pack made, each with the sha256 install.toml carries.
pub struct Packed {
    pub rootfs: Measured,
    pub boot: Measured,
    pub root: Measured,
}

pub(crate) fn say(line: &str) {
    println!("{line}");
}

/// The sha256 of rootfs.img, once it is built (a dry run builds nothing).
fn rootfs_sum(req: &RootRequest) -> Result<String, String> {
    if req.dry_run {
        return Ok(String::new());
    }
    digest::sha256(&req.out.join("rootfs.img"))
}

/// What composes an image: the declaration and distribution files, the commons and the extra parts named.
pub struct ImageRequest {
    pub device_file: PathBuf,
    pub distro_file: PathBuf,
    pub commons: Option<PathBuf>,
    pub with: Vec<String>,
}

/// The device's proven parts, the commons' and the named ones composed with the distribution, or every refusal.
pub fn compose_image(req: &ImageRequest) -> Result<compose::Image, String> {
    let beside = |file: &Path| {
        file.parent()
            .map(Path::to_path_buf)
            .filter(|p| !p.as_os_str().is_empty())
            .or_else(|| Some(PathBuf::from(".")))
    };
    let roots = tree::Roots {
        device: beside(&req.device_file),
        distro: beside(&req.distro_file),
        commons: req.commons.clone(),
    };
    let text = fs::read_to_string(&req.distro_file)
        .map_err(|e| format!("{}: {e}", req.distro_file.display()))?;
    let profile = distro::read(&text).map_err(|e| format!("{}: {e}", req.distro_file.display()))?;
    let loaded = tree::load(&roots).map_err(|e| e.join("\n"))?;
    let declared = declared_parts(&req.device_file, &profile.distro.name)?;
    compose::image_declared(profile, &loaded, &req.with, &declared).map_err(|e| e.join("\n"))
}

/// The parts the device's declaration lists for an image of DISTRIBUTION, each with its run.
fn declared_parts(
    device_file: &Path,
    distribution: &str,
) -> Result<Vec<crate::declaration::DeclaredPart>, String> {
    let text =
        fs::read_to_string(device_file).map_err(|e| format!("{}: {e}", device_file.display()))?;
    let declaration =
        crate::declaration::check(&text).map_err(|e| format!("{}: {e}", device_file.display()))?;
    Ok(declaration
        .composition
        .into_iter()
        .filter(|c| c.distribution == distribution)
        .flat_map(|c| c.part)
        .collect())
}

/// What the request composes, with the pins it names: the image whose profile the root is built from.
pub fn distribution_of(req: &RootRequest) -> Result<compose::Image, String> {
    let mut image = compose_image(&ImageRequest {
        device_file: req.device_file.clone(),
        distro_file: req.distro_file.clone(),
        commons: req.commons.clone(),
        with: req.with.clone(),
    })?;
    if let Some(file) = &req.pins {
        let text = fs::read_to_string(file).map_err(|e| format!("{}: {e}", file.display()))?;
        let refused = |e| format!("{}: {e}", file.display());
        image.profile.pinned = crate::pinned::read(&text).map_err(refused)?;
        // the archive the versions were taken from, where the root said its date: the pack is of that date
        if let (Some(date), Some(snapshot)) = (
            crate::pinned::date(&text).map_err(refused)?,
            image.profile.snapshot.as_mut(),
        ) {
            snapshot.date = date;
        }
        // no pin means an unpinned install to the root build: a file given as pins that holds none is refused here
        if image.profile.pinned.is_empty() {
            return Err(format!(
                "{}: pins no package (an empty packages file would install each package's newest)",
                file.display()
            ));
        }
    }
    Ok(image)
}

/// The kept folders, held before anything is built. The one the request names is installed at its pins and no other
/// way, holds exactly their files, and each is the one its SHA256SUMS lists; the one OUT already has stays as it is, so
/// a pack that would keep other files is refused. Returns what to say of the named one.
fn kept_holds_the_pins(
    req: &RootRequest,
    image: &compose::Image,
    arch: &str,
) -> Result<Option<String>, String> {
    let format = pkgformat::for_format(&image.profile.distro.format)?;
    let mut said = None;
    if let Some(folder) = &req.kept {
        if req.pins.is_none() {
            return Err("--kept installs the versions --pins names: it needs --pins FILE".into());
        }
        let keeps = format.kept()?;
        // a folder that does not read holds no file: the check says why it does not
        let present = kept::files(folder).unwrap_or_default();
        let wanted = keeps.files(&image.profile, arch, &image.profile.pinned, &present);
        kept::check(folder, &wanted)?;
        said = Some(format!(
            "kept: {} package files from {}, each held to its {}: the root installs from them and from no repository",
            image.profile.pinned.len(),
            folder.display(),
            kept::SUMS
        ));
    }
    rootfs::kept_stands(
        &*format,
        &image.profile,
        arch,
        &req.out,
        req.kept.as_deref(),
    )?;
    Ok(said)
}

/// The distribution the root is built from: the distribution file with the device's proven parts, the commons' and the
/// named ones composed into it, written to OUT/distribution.toml (a dry run writes nothing and lists the root from the
/// distribution file as it is, saying which parts it would add). Returns that file and the composed profile.
fn compose_distribution(
    req: &RootRequest,
    kernel_tag: Option<&str>,
    arch: &str,
) -> Result<(PathBuf, distro::Profile), String> {
    let mut image = distribution_of(req)?;
    say(&add_composition(&mut image, kernel_tag)?);
    if let Some(file) = &req.pins {
        say(&format!(
            "pins: {} packages from {} (the root installs each at its version, and no other)",
            image.profile.pinned.len(),
            file.display()
        ));
        if req.dry_run && req.kept.is_none() {
            say("(a dry run lists the root from the distribution file as it is, so the install it lists below is the unpinned one: the real run installs the pins and checks the root holds exactly them)");
        }
    }
    if let Some(snapshot) = &image.profile.snapshot {
        say(&format!(
            "date: the root's packages are the archive's as of {}",
            snapshot.date
        ));
    }
    if let Some(said) = kept_holds_the_pins(req, &image, arch)? {
        say(&said);
    }
    say(&format!(
        "image: {} parts: {}",
        image.profile.distro.name,
        if image.parts.is_empty() {
            "none".to_string()
        } else {
            image.parts.join(", ")
        }
    ));
    say(&format!(
        "kernel asks: topics [{}], config [{}], overlays [{}]",
        image.kernel.topics.join(", "),
        image.kernel.config.join(", "),
        image.kernel.overlays.join(", ")
    ));
    say(&format!(
        "health after the install: [{}]; firmware read from the phone: [{}]",
        image.health.join(", "),
        image.firmware_from_partitions.join(", ")
    ));
    if req.dry_run {
        return Ok((req.distro_file.clone(), image.profile));
    }
    fs::create_dir_all(&req.out).map_err(|e| format!("{}: {e}", req.out.display()))?;
    let composed = req.out.join("distribution.toml");
    fs::write(&composed, distro::write(&image.profile)?)
        .map_err(|e| format!("{}: {e}", composed.display()))?;
    Ok((composed, image.profile))
}

/// Where the root says what it composes (the file a lab's composed-base check reads).
pub const COMPOSITION_PATH: &str = "usr/share/osfact/composition";

/// The root's composition: the line `kernel TAG`, then one `part NAME RUN` per composed part in composed order, RUN the
/// run that proved it or `unproven`. A run that is not one word, or is the word `unproven`, is refused: the line is read
/// by words (docs decision 2026-12-01-bringup-on-the-composed-base, point 2).
pub fn composition_text(
    kernel_tag: &str,
    proving: &[(String, Option<String>)],
) -> Result<String, String> {
    let one_word = |w: &str| !w.is_empty() && !w.contains(char::is_whitespace);
    if !one_word(kernel_tag) {
        return Err(format!("the kernel tag {kernel_tag:?} is not one word"));
    }
    let mut text = format!("kernel {kernel_tag}\n");
    for (name, proven) in proving {
        let run = proven.as_deref().unwrap_or("unproven");
        if !one_word(run) {
            return Err(format!(
                "part {name}: its proving run {run:?} is not one word"
            ));
        }
        if run == "unproven" && proven.is_some() {
            return Err(format!(
                "part {name}: a run named \"unproven\" says the opposite"
            ));
        }
        text.push_str(&format!("part {name} {run}\n"));
    }
    Ok(text)
}

/// The composition file into the image's profile, once the kernel is named; without a `[layer.kernel] tag` the root says
/// nothing of its kernel. Returns what was done in one line, for the pack to say (nothing is printed here: the
/// composition asked as data adds the same file).
pub fn add_composition(
    image: &mut compose::Image,
    kernel_tag: Option<&str>,
) -> Result<String, String> {
    let Some(tag) = kernel_tag else {
        return Ok("composition: not written (the declaration has no [layer.kernel] tag)".into());
    };
    if image
        .profile
        .file
        .iter()
        .any(|f| f.path == COMPOSITION_PATH)
    {
        return Err(format!(
            "{COMPOSITION_PATH} is set by a part or the distribution: the pack writes it"
        ));
    }
    let content = composition_text(tag, &image.proving)?;
    image.profile.file.push(crate::root_links::File {
        path: COMPOSITION_PATH.to_string(),
        content,
        mode: 0o644,
    });
    Ok(format!(
        "composition: {COMPOSITION_PATH}, kernel {tag}, {} parts",
        image.proving.len()
    ))
}
