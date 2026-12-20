//! The pack: one device's declaration and one distro profile become the images and the plan that installs them -
//! the root file system (`rootfs`), the boot image (`boot`, in the format the declaration names) and install.toml
//! (`install`), each stage the module that already proves it. The images' sha256 are printed and written into
//! install.toml, and the last line is the one command that installs: `install: osfact install now --plan FILE`.
//! `--dry-run` says each step and writes nothing.

use crate::boot::{self, Boot};
use crate::declaration::{self, Arch, Identity, InstallTables, Root, Sha256Word};
use crate::install::{
    self, Compression, Connection, Enter, Image, Install, Plan, RootConnection, Step, StepAction,
    Transport, WayBack, WayBackAction,
};
use crate::lease::Lease;
use crate::slot::{SlotStep, SlotStepText};
use crate::slot_start::{PartitionRoot, ToBootloader};
use crate::{compose, distro, relations, rootfs, tree};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

pub struct Request {
    pub device_file: PathBuf,
    pub distro_file: PathBuf,
    /// The folder of the built files (kernel, ramdisk, the declaration's dtb path): `--built`.
    pub built: PathBuf,
    /// The folder whose `parts/` is the commons' (shared by many phones), if any.
    pub commons: Option<PathBuf>,
    /// Parts named in addition to the device's proven ones (unproven, the lab's, the distribution's own).
    pub with: Vec<String>,
    /// The packages file of an earlier pack (its OUT/packages): the root installs exactly these versions. `--pins`.
    pub pins: Option<PathBuf>,
    /// The name of the boot image packed, as the device names its images: its plan carries that image's lease
    /// (`[install.lease.IMAGE]`). `--image`.
    pub image: Option<String>,
    pub out: PathBuf,
    pub size_mib: u64,
    pub dry_run: bool,
}

struct Declared {
    file: PathBuf,
    text: String,
    arch: Arch,
    boot: Boot,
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

/// What the pack does, in order; each step is one named call below.
pub fn make(req: &Request) -> Result<(), String> {
    let declared = read_declaration(&req.device_file, req.image.as_deref())?;
    let distro_file = compose_distribution(req, declared.kernel_tag.as_deref())?;
    rootfs::make(&rootfs::Request {
        distro_file,
        arch: declared.arch.as_str().to_string(),
        out: req.out.clone(),
        size_mib: req.size_mib,
        dry_run: req.dry_run,
    })?;
    let rootfs_sum = rootfs_sum(req)?;
    hold_root(req, &declared.root_sum, &rootfs_sum)?;
    let (boot_image, boot_sum) = pack_boot(req, &declared)?;
    let (root_image, root_sum) = pack_root(req)?;
    let file = |p: &Path| p.to_string_lossy().into_owned();
    let packed = Packed {
        rootfs: (file(&req.out.join("rootfs.img")), rootfs_sum),
        boot: (file(&boot_image), boot_sum),
        root: (file(&root_image), root_sum),
    };
    write_plan(req, &declared, &packed)
}

fn read_declaration(file: &Path, image: Option<&str>) -> Result<Declared, String> {
    let text = fs::read_to_string(file).map_err(|e| format!("{}: {e}", file.display()))?;
    let (arch, boot) = relations::packable(&file.display().to_string(), &text)?;
    // the plan is made once before any build, only to refuse a declaration it cannot plan from
    plan_text_for_image(&text, &Packed::unmeasured(), image)
        .map_err(|e| format!("{}: {e}", file.display()))?;
    let decl = declaration::check(&text)?;
    for form in decl.previous_forms() {
        say(&format!("warning: {}: {}", file.display(), form.warning()));
    }
    say(&lease_said(&decl, image)?);
    let root_sum = RootSum::of(&decl, image);
    say(&root_sum.said());
    let kernel_tag = decl.layer.and_then(|l| l.kernel).map(|k| k.tag);
    Ok(Declared {
        file: file.to_path_buf(),
        text,
        arch,
        boot,
        kernel_tag,
        root_sum,
    })
}

/// The root image, once built, held to the sum the declaration names for the image (a dry run builds nothing and
/// holds nothing: it has said the sum). A root that differs is removed, so that no OUT with a root of another sum
/// stands for the image's pack; no plan is written, as every stage after this one is not run.
fn hold_root(req: &Request, root_sum: &RootSum, packed: &str) -> Result<(), String> {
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

/// Which lease the plan carries, said before anything is built: an image named with a slip packs a plan without one.
fn lease_said(decl: &declaration::Declaration, image: Option<&str>) -> Result<String, String> {
    let Some(tables) = &decl.install else {
        return Ok("lease: none (the declaration has no [install])".into());
    };
    let of = image.map_or(String::new(), |i| format!(" for image {i}"));
    if let Some(l) = tables.lease.of(image)? {
        return Ok(format!(
            "lease{of}: {} every {} s, {} s ahead, never past {} s of uptime",
            l.path, l.period, l.reach, l.hard_limit
        ));
    }
    let others: Vec<&str> = tables.lease.by_image().keys().map(String::as_str).collect();
    Ok(if others.is_empty() {
        format!("lease{of}: none (no image of the device declares one)")
    } else {
        format!(
            "lease{of}: none (declared for {}): the boot ends at the image's own window",
            others.join(", ")
        )
    })
}

/// The boot image: the parts packed in the declared format, counted back against the declaration.
fn pack_boot(req: &Request, d: &Declared) -> Result<(PathBuf, String), String> {
    let image = req.out.join("boot.img");
    let format = boot::format(&d.boot.format)?;
    say(&format!(
        "boot image: {} from {} (kernel, ramdisk{}) to {}",
        d.boot.format,
        req.built.display(),
        d.boot
            .dtb
            .as_ref()
            .map(|p| format!(", {p}"))
            .unwrap_or_default(),
        image.display()
    ));
    if req.dry_run {
        say("check: the boot image is counted back against the declaration's [boot]");
        return Ok((image, String::new()));
    }
    let read = |name: &str| {
        let p = req.built.join(name);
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
            d.file.display(),
            bad.join("; ")
        ));
    }
    fs::write(&image, &bytes).map_err(|e| format!("{}: {e}", image.display()))?;
    let sum = rootfs::sha256(&image)?;
    say(&format!("boot.img sha256 {sum}"));
    Ok((image, sum))
}

/// The root image as the device receives it: the root tree's tar (the one the ext4 image was made from), gzipped
/// without a name or a time in it, so the same tree gives the same bytes. Returns the file and its sha256.
fn pack_root(req: &Request) -> Result<(PathBuf, String), String> {
    let tar = rootfs::root_tar(&req.out);
    let image = req.out.join("root.tar.gz");
    say(&format!(
        "root image: gzip of {} to {}",
        tar.display(),
        image.display()
    ));
    if req.dry_run {
        return Ok((image, String::new()));
    }
    // gzipped twice and compared, as the ext4 image is built twice: this host's gzip must give the same bytes
    let (first, second) = (req.out.join("root.tar.gz.1"), req.out.join("root.tar.gz.2"));
    gzip(&tar, &first)?;
    gzip(&tar, &second)?;
    let (a, b) = (rootfs::sha256(&first)?, rootfs::sha256(&second)?);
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
    Ok((image, a))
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

/// The images the pack made, each with the sha256 install.toml carries.
pub struct Packed {
    pub rootfs: Measured,
    pub boot: Measured,
    pub root: Measured,
}

/// install.toml: the images with the sha256 the pack measured, and the steps the declaration's [install] allows -
/// the boot from RAM alone, or with [install.connection] the push of the root image and its entry too.
fn write_plan(req: &Request, d: &Declared, packed: &Packed) -> Result<(), String> {
    let plan_file = req.out.join("install.toml");
    let command = format!("osfact install now --plan {}", plan_file.display());
    say(&format!("install plan: {}", plan_file.display()));
    if req.dry_run {
        say(&format!("install: {command}"));
        return Ok(());
    }
    let text = plan_text_for_image(&d.text, packed, req.image.as_deref())?;
    fs::write(&plan_file, text).map_err(|e| format!("{}: {e}", plan_file.display()))?;
    say(&format!("install: {command}"));
    write_steps_plans(&req.out, &d.text, packed, req.image.as_deref())
}

/// The plans of the declaration's `[[install.step]]`, written into `out` beside install.toml (which boots the
/// images from RAM and writes nothing): install-steps.toml, and install-steps-left-to-itself.toml where the
/// declaration's start says the device's second install.
pub fn write_steps_plans(
    out: &Path,
    declaration: &str,
    packed: &Packed,
    image_name: Option<&str>,
) -> Result<(), String> {
    let steps = steps_plan_text_for_image(declaration, packed, image_name)?;
    let left_to_itself = left_to_itself_plan_text(declaration, packed)?;
    write_steps_plan(out, steps)?;
    write_left_to_itself_plan(out, left_to_itself)
}

/// install-steps.toml: the plan that writes the images to the device. Where none is made, why is said.
fn write_steps_plan(out: &Path, plan: StepsPlan) -> Result<(), String> {
    match plan {
        StepsPlan::NotMade(why) => say(&format!("declared steps plan: none ({why})")),
        StepsPlan::Plan(text) => {
            let file = out.join(STEPS_PLAN);
            fs::write(&file, text).map_err(|e| format!("{}: {e}", file.display()))?;
            say(&format!("declared steps plan: {}", file.display()));
            say(&format!(
                "install the declared steps: osfact install now --plan {}",
                file.display()
            ));
        }
    }
    Ok(())
}

/// install-steps-left-to-itself.toml, where the declaration's start says the device's second install
/// (`also_left_to_itself = true`); a declaration that says none is not spoken of.
fn write_left_to_itself_plan(out: &Path, plan: StepsPlan) -> Result<(), String> {
    if let StepsPlan::Plan(text) = plan {
        let file = out.join(LEFT_TO_ITSELF_PLAN);
        fs::write(&file, text).map_err(|e| format!("{}: {e}", file.display()))?;
        say(&format!(
            "declared steps plan, the start left to itself: {}",
            file.display()
        ));
        say(&format!(
            "start the slot written and leave it: osfact install now --plan {}",
            file.display()
        ));
    }
    Ok(())
}

/// The file of the declared steps' plan, in a pack's OUT.
pub const STEPS_PLAN: &str = "install-steps.toml";
/// The file of the plan of the declared steps with their start left to itself, in a pack's OUT.
pub const LEFT_TO_ITSELF_PLAN: &str = "install-steps-left-to-itself.toml";

/// The text of install.toml for one declaration and the images made, of a pack that names no image: refused where
/// an image of the device declares a lease.
pub fn plan_text(declaration: &str, packed: &Packed) -> Result<String, String> {
    plan_text_for_image(declaration, packed, None)
}

/// The text of install.toml for one declaration and the images made: what is returned is what `install::read` accepts.
/// `image_name` is the name of the boot image packed (`--image`): the plan carries that image's lease
/// (`[install.lease.IMAGE]`), or none where it declares none.
pub fn plan_text_for_image(
    declaration: &str,
    packed: &Packed,
    image_name: Option<&str>,
) -> Result<String, String> {
    let decl = declaration::check(declaration)?;
    let boot = Boot::from_declaration(declaration)?;
    let back_wait = boot
        .back_wait
        .ok_or("[boot] says no back_wait (seconds the way back waits)")?;
    let image = |name: &str, (file, sha256): &Measured, compression| Image {
        name: name.into(),
        file: file.clone(),
        sha256: sha256.clone(),
        compression,
    };
    let serial_env = decl
        .device
        .serial_env
        .clone()
        .unwrap_or_else(|| serial_env(&decl.device.codename));
    if let Some(i) = decl.install.as_ref().filter(|i| i.connection.is_none()) {
        if i.root.is_some() {
            return Err("[install.root] is declared and [install.connection] is not (the push and the entry need the connection)".into());
        }
    }
    let boot_only_back_on = match decl.install.as_ref().filter(|i| i.connection.is_none()).and_then(|i| i.way_back.as_ref()) {
        None => None,
        Some(w) if w.command.is_some() || w.root_command.is_some() => {
            return Err("[install.way_back] names a command or root_command and [install.connection] is not declared (a boot-only way back is the fastboot reboot: it declares back_on only)".into());
        }
        Some(w) => Some(w.back_on.clone().ok_or("[install.way_back] declares no back_on (the host command, as argv, that ends with status 0 once the device is on its known good)")?),
    };
    let after = decl
        .install
        .as_ref()
        .and_then(|i| i.after)
        .unwrap_or_default();
    let from_android = decl.install.as_ref().and_then(|i| i.from_android.clone());
    let lease = match &decl.install {
        Some(i) => i.lease.of(image_name)?.cloned(),
        None => None,
    };
    let install = match decl.install.as_ref().and_then(|i| i.connection.clone()) {
        None => Install {
            device: decl.device.codename.clone(),
            serial_env,
            connection: None,
            root_connection: None,
            from_android,
            lease,
            android: None,
            image: vec![
                image("rootfs", &packed.rootfs, None),
                image("boot", &packed.boot, None),
            ],
            slot_step: Vec::new(),
            partition_root: None,
            step: vec![Step::boot_from_ram("boot")],
            after,
            way_back: WayBack {
                via: Transport::Fastboot,
                action: WayBackAction::Reboot,
                wait: back_wait,
                command: None,
                root_command: None,
                back_on: boot_only_back_on,
                to_bootloader: None,
            },
        },
        Some(connection) => {
            let i = decl.install.as_ref().expect("a connection came from it");
            let root = i
                .root
                .as_ref()
                .ok_or("[install.connection] is declared and [install.root] is not (the push and the entry of the root image)")?;
            let way_back = i
                .way_back
                .as_ref()
                .ok_or("[install.connection] is declared and [install.way_back] is not (its command: after the boot the device is no longer in fastboot)")?;
            let how = root.how.unwrap_or(Enter::Chroot);
            let root_connection = root_connection_for(root, how, i)?;
            Install {
                device: decl.device.codename.clone(),
                serial_env,
                // a boot from RAM starts no slot: the line that asks a started image its slot is not its own
                connection: Some(connection.without_started_slot()),
                root_connection,
                from_android,
                lease,
                android: None,
                image: vec![
                    image("boot", &packed.boot, None),
                    image("root", &packed.root, Some(Compression::Gzip)),
                ],
                slot_step: Vec::new(),
                partition_root: None,
                step: vec![
                    Step::boot_from_ram("boot"),
                    push_step(root),
                    enter_step(root, how),
                ],
                after,
                way_back: WayBack {
                    via: Transport::Shell,
                    action: WayBackAction::Reboot,
                    wait: back_wait,
                    command: Some(way_back.command.clone().ok_or("[install.way_back] declares no command (the restart the booted image is told)")?),
                    root_command: way_back.root_command.clone(),
                    back_on: Some(way_back.back_on.clone().ok_or("[install.way_back] declares no back_on (the host command, as argv, that ends with status 0 once the device is on its known good: the way back is confirmed by it)")?),
                    to_bootloader: None,
                },
            }
        }
    };
    let text = toml::to_string(&Plan { install }).map_err(|e| format!("install.toml: {e}"))?;
    install::read(&text)?; // what is written is what install now reads
    Ok(text)
}

/// What a pack makes of a declaration's `[[install.step]]`.
#[derive(Debug, PartialEq, Eq)]
pub enum StepsPlan {
    /// The text of install-steps.toml: what `install::read` accepts.
    Plan(String),
    /// No plan, and why: the declaration declares no step, or not yet what carrying them out needs.
    NotMade(String),
}

/// The plan of a declaration's declared steps, of a pack that names no image: refused where the steps start the
/// device and an image of it declares a lease.
pub fn steps_plan_text(declaration: &str, packed: &Packed) -> Result<StepsPlan, String> {
    steps_plan_text_for_image(declaration, packed, None)
}

/// The plan of a declaration's declared steps (`[[install.step]]`: an output written to a place of the slot the
/// device is not on, that slot activated, the device started from it), for the images made. The steps are carried
/// out from Android and the bootloader, so the declaration also says `[install.android]`, `[install.from_android]`
/// and the way back's `back_on`. Where a step starts the device, the plan carries what the started image needs:
/// its connection, the lease of the image packed (`image_name`, `--image`), the root on the partition written with
/// its ssh, and the way to the bootloader.
pub fn steps_plan_text_for_image(
    declaration: &str,
    packed: &Packed,
    image_name: Option<&str>,
) -> Result<StepsPlan, String> {
    let decl = declaration::check(declaration)?;
    let Some(i) = decl.install.as_ref().filter(|i| !i.step.is_empty()) else {
        return Ok(StepsPlan::NotMade(
            "the declaration declares no [[install.step]]".into(),
        ));
    };
    steps_plan_of(declaration, &decl.device, i, packed, image_name)
}

/// The plan of a device's second install (install-steps-left-to-itself.toml), where the declaration's start step
/// says one (`also_left_to_itself = true`): the declared steps with that start handing nothing over - no lease,
/// no root, no way to the bootloader, nothing taken back - so one declaration packs both the hand-over and the
/// start left to itself (a slot's fall-back by its retry count is shown with the latter). It names no image: a
/// start that hands nothing over keeps no lease, so an image whose init reads one ends its boot by itself, at
/// its own limit - which is the boot this plan is for.
pub fn left_to_itself_plan_text(declaration: &str, packed: &Packed) -> Result<StepsPlan, String> {
    let decl = declaration::check(declaration)?;
    match decl
        .install
        .as_ref()
        .and_then(InstallTables::left_to_itself)
    {
        Some(i) => steps_plan_of(declaration, &decl.device, &i, packed, None),
        None => Ok(StepsPlan::NotMade(
            "no [[install.step]] that starts the device says also_left_to_itself = true".into(),
        )),
    }
}

/// The plan of one install's steps: `i` is the declaration's `[install]`, or its second install's.
fn steps_plan_of(
    declaration: &str,
    device: &Identity,
    i: &InstallTables,
    packed: &Packed,
    image_name: Option<&str>,
) -> Result<StepsPlan, String> {
    let Some(android) = i.android.clone() else {
        return Ok(StepsPlan::NotMade(
            "the declaration declares [[install.step]] and no [install.android] (where an image is staged, the partitions by name, the waits): the steps are read and not carried out".into(),
        ));
    };
    let slot_step = i
        .step
        .iter()
        .enumerate()
        .map(|(n, s)| {
            {
                let via = toml::Value::String(s.via.clone()).try_into().map_err(|_| {
                    format!(
                        "via = {:?} is not a way osfact carries out (android-dd, fastboot)",
                        s.via
                    )
                })?;
                SlotStep::try_from(SlotStepText {
                    write: s.write.clone(),
                    to: s.to.clone(),
                    activate: s.activate.clone(),
                    start: s.start.clone(),
                    hand_over: s.hand_over,
                    via,
                })
            }
            .map_err(|why: String| format!("[[install.step]] {}: {why}", n + 1))
        })
        .collect::<Result<Vec<_>, String>>()?;
    let back_wait = Boot::from_declaration(declaration)?
        .back_wait
        .ok_or("[boot] says no back_wait (seconds the way back waits)")?;
    let back_on = i
        .way_back
        .as_ref()
        .and_then(|w| w.back_on.clone())
        .ok_or("[[install.step]] is declared and [install.way_back] declares no back_on (the host command, as argv, that ends with status 0 once the device is on its known good)")?;
    let image = |name: &str, (file, sha256): &Measured| Image {
        name: name.into(),
        file: file.clone(),
        sha256: sha256.clone(),
        compression: None,
    };
    let started = started_tables(i, &slot_step, image_name)?;
    let install = Install {
        device: device.codename.clone(),
        serial_env: device
            .serial_env
            .clone()
            .unwrap_or_else(|| serial_env(&device.codename)),
        connection: started.connection,
        root_connection: started.root_connection,
        from_android: i.from_android.clone(),
        lease: started.lease,
        android: Some(android),
        image: vec![image("rootfs", &packed.rootfs), image("boot", &packed.boot)],
        slot_step,
        partition_root: started.partition_root,
        step: Vec::new(),
        after: i.after.unwrap_or_default(),
        way_back: WayBack {
            via: Transport::Fastboot,
            action: WayBackAction::Reboot,
            wait: back_wait,
            command: None,
            root_command: None,
            back_on: Some(back_on),
            to_bootloader: started.to_bootloader,
        },
    };
    let text =
        toml::to_string(&Plan { install }).map_err(|e| format!("install-steps.toml: {e}"))?;
    install::read(&text)?; // what is written is what install now reads
    Ok(StepsPlan::Plan(text))
}

/// What a steps plan carries only where a step starts the device from the slot written: the declaration says
/// these for its boots from RAM too, and a plan of writes and an activation boots no image.
#[derive(Default)]
struct StartedTables {
    connection: Option<Connection>,
    root_connection: Option<RootConnection>,
    lease: Option<Lease>,
    partition_root: Option<PartitionRoot>,
    to_bootloader: Option<ToBootloader>,
}

fn started_tables(
    i: &InstallTables,
    slot_step: &[SlotStep],
    image_name: Option<&str>,
) -> Result<StartedTables, String> {
    let to_bootloader = i.way_back.as_ref().and_then(|w| w.to_bootloader.clone());
    let start = slot_step.iter().find(|s| s.starts());
    if start != Some(&SlotStep::Start) {
        // these are said only for a start that hands over: a declaration that says one and hands nothing
        // over is not packed
        let declared = [
            ("[install.partition_root]", i.partition_root.is_some()),
            ("[install.way_back.to_bootloader]", to_bootloader.is_some()),
            (
                "[install.connection] started_slot",
                i.connection
                    .as_ref()
                    .is_some_and(|c| c.started_slot.is_some()),
            ),
        ];
        return match (declared.iter().find(|(_, is)| *is), start) {
            (Some((key, _)), None) => Err(format!(
                "{key} is declared and no [[install.step]] starts the device from the slot written (start = \"{{other}}\", after the activation)"
            )),
            (Some((key, _)), Some(_)) => Err(format!(
                "{key} is declared and the [[install.step]] that starts the device says hand_over = false (no root is entered and nothing is sent to an image left to itself)"
            )),
            (None, None) => Ok(StartedTables::default()),
            // left to itself, the started image is only heard: its connection, and nothing kept or sent
            (None, Some(_)) => Ok(StartedTables {
                connection: i.connection.clone(),
                ..StartedTables::default()
            }),
        };
    }
    if let Some(root) = &i.partition_root {
        if names_path(&root.check, &root.path) {
            return Err(format!(
                "[install.partition_root] check = {:?} looks at {}: after the switch-root the root is / (e.g. /sbin/init)",
                root.check, root.path
            ));
        }
    }
    Ok(StartedTables {
        connection: i.connection.clone(),
        // the root's ssh is the partition root's here: a start that enters no root has none
        root_connection: i
            .partition_root
            .as_ref()
            .and_then(|_| i.root_connection.clone()),
        lease: i.lease.of(image_name)?.cloned(),
        partition_root: i.partition_root.clone(),
        to_bootloader,
    })
}

/// The push of the root image: the receiver on the device, where it writes, the seconds it may take.
fn push_step(r: &Root) -> Step {
    Step {
        action: StepAction::Push,
        via: Transport::Network,
        port: Some(r.port),
        receive: Some(r.receive.clone()),
        to: Some(r.to.clone()),
        wait: Some(r.wait),
        ..Step::boot_from_ram("root")
    }
}

/// The entry of the pushed root: a chroot in a tmpfs, the command started, the check that it runs.
fn enter_step(r: &Root, how: Enter) -> Step {
    Step {
        action: StepAction::Enter,
        via: Transport::Shell,
        how: Some(how),
        root: Some(r.path.clone()),
        size_mib: Some(r.size_mib),
        command: Some(r.command.clone()),
        check: r.check.clone(),
        check_wait: r.check_wait,
        binds: r.binds.clone(),
        ..Step::boot_from_ram("root")
    }
}

/// The codename's words, upper case, then SERIAL: a codename "acme-one" gives ACME_ONE_SERIAL.
fn serial_env(codename: &str) -> String {
    let words: String = codename
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_uppercase()
            } else {
                '_'
            }
        })
        .collect();
    format!("{words}_SERIAL")
}

fn say(line: &str) {
    println!("{line}");
}

/// The sha256 of rootfs.img, once it is built (a dry run builds nothing).
fn rootfs_sum(req: &Request) -> Result<String, String> {
    if req.dry_run {
        return Ok(String::new());
    }
    rootfs::sha256(&req.out.join("rootfs.img"))
}

impl Packed {
    /// Names and no sums: enough for `plan_text` to refuse a declaration before anything is built.
    fn unmeasured() -> Packed {
        let named = |f: &str| (f.to_string(), "0".repeat(64));
        Packed {
            rootfs: named("rootfs.img"),
            boot: named("boot.img"),
            root: named("root.tar.gz"),
        }
    }
}

/// What a declaration must say beyond a chroot's for a switch-root enter, each refusal naming the declaration's key:
/// the root's ssh, the command sent over it, and a check that does not look under the old root (after the handover
/// the root is `/`). A chroot declaration that sets the switch-root keys is refused too. Returns the root's ssh.
fn root_connection_for(
    root: &Root,
    how: Enter,
    i: &InstallTables,
) -> Result<Option<RootConnection>, String> {
    let root_command = i.way_back.as_ref().and_then(|w| w.root_command.as_ref());
    if how == Enter::Chroot {
        for (key, set) in [
            ("[install.root_connection]", i.root_connection.is_some()),
            ("[install.way_back] root_command", root_command.is_some()),
        ] {
            if set {
                return Err(format!("{key} is declared and [install.root] how is not \"switch-root\" (it belongs to a switch-root enter)"));
            }
        }
        return Ok(None);
    }
    if i.root_connection.is_none() {
        return Err("[install.root] says how = \"switch-root\" and [install.root_connection] is not declared (the root's ssh: once its init runs the shell is gone)".into());
    }
    if root_command.is_none() {
        return Err("[install.root] says how = \"switch-root\" and [install.way_back] declares no root_command (sent over ssh once the root has taken over)".into());
    }
    let Some(check) = root.check.as_ref() else {
        return Err("[install.root] says how = \"switch-root\" and declares no check (it answers over ssh: the only proof the root took over)".into());
    };
    if names_path(check, &root.path) {
        return Err(format!(
            "[install.root] check = {check:?} looks at {}: after a switch-root the root is / (e.g. /sbin/init)",
            root.path
        ));
    }
    Ok(i.root_connection.clone())
}

/// Whether a command line names `path` as a path of its own: at a word's start and followed by `/`, a quote, a
/// blank or the line's end - `/mm/sbin/init` and `/mm` name it, `/var/mm/x` and `/mmc` do not.
fn names_path(line: &str, path: &str) -> bool {
    line.match_indices(path).any(|(at, _)| {
        let before = line[..at].chars().next_back();
        let after = line[at + path.len()..].chars().next();
        before.is_none_or(|c| c.is_whitespace() || "\"'=&|;()<>".contains(c))
            && after.is_none_or(|c| c == '/' || c.is_whitespace() || "\"';&|()<>".contains(c))
    })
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
pub fn distribution_of(req: &Request) -> Result<compose::Image, String> {
    let mut image = compose_image(&ImageRequest {
        device_file: req.device_file.clone(),
        distro_file: req.distro_file.clone(),
        commons: req.commons.clone(),
        with: req.with.clone(),
    })?;
    if let Some(file) = &req.pins {
        let text = fs::read_to_string(file).map_err(|e| format!("{}: {e}", file.display()))?;
        image.profile.pinned =
            crate::pinned::read(&text).map_err(|e| format!("{}: {e}", file.display()))?;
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

/// The distribution the root is built from: the distribution file with the device's proven parts, the commons' and the
/// named ones composed into it, written to OUT/distribution.toml (a dry run writes nothing and lists the root from the
/// distribution file as it is, saying which parts it would add).
fn compose_distribution(req: &Request, kernel_tag: Option<&str>) -> Result<PathBuf, String> {
    let mut image = distribution_of(req)?;
    say(&add_composition(&mut image, kernel_tag)?);
    if let Some(file) = &req.pins {
        say(&format!(
            "pins: {} packages from {} (the root installs each at its version, and no other)",
            image.profile.pinned.len(),
            file.display()
        ));
        if req.dry_run {
            say("(a dry run lists the root from the distribution file as it is, so the install it lists below is the unpinned one: the real run makes the database, writes the world, installs the pins and checks the root holds exactly them)");
        }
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
        return Ok(req.distro_file.clone());
    }
    fs::create_dir_all(&req.out).map_err(|e| format!("{}: {e}", req.out.display()))?;
    let composed = req.out.join("distribution.toml");
    fs::write(&composed, distro::write(&image.profile)?)
        .map_err(|e| format!("{}: {e}", composed.display()))?;
    Ok(composed)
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
