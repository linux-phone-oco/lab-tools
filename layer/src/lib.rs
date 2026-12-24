//! lpoco-layer: a phone's device layer ([layer] in device.toml, typed in lpoco-manifest) as packages. The
//! declared files, and kernel-install's devicetree file, go into `NAME-config`, the same in every format; the glue a format's base needs - the
//! systemd preset, the initramfs module list in the initramfs tool's own form - goes into
//! `NAME-boot` (for apk only the mkinitfs module list and the scriptlet that enables it). Each package is an nfpm
//! config; nfpm packs it. The dependency token map is `[layer.names.FORMAT]`. A finished kernel build adds `linux-NAME`
//! (osfact's `kernel_package`), and a ramdisk with it `NAME-bootimg`, the boot image made here (`boot_image`).

mod boot_image;

pub use boot_image::{boot_image, boot_image_package, script_can_make};

use lpoco_manifest::{Boot, BootMethod, FileKind, Layer};
use osfact::distro::{FirmwareKind, InitramfsTool};
use osfact::mechanism;
use std::fs;
use std::path::{Path, PathBuf};

/// The package model and its nfpm config are osfact's (osfact::nfpm); what differs per format is the distribution's
/// `[package]` table (`Format::table`).
pub use osfact::nfpm::{
    bootimg_script, firmware_entry, firmware_read_only, firmware_service, kernel_package,
    materialize, refuse_overlaps, source_date_epoch, Entry, Item, PackageSpec as Package, Source,
};

/// The nfpm config of one package in this format: osfact's, with the format's `[package]` table and, for apk, its release.
pub fn nfpm_yaml(
    pkg: &Package,
    format: Format,
    version: &str,
    entries: &[Entry],
    script: Option<&Path>,
) -> Result<String, String> {
    let table = format.table();
    osfact::nfpm::nfpm_yaml(
        pkg,
        table,
        table.release.as_deref(),
        version,
        entries,
        script,
    )
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Format {
    Apk,
    Deb,
    Rpm,
    Archlinux,
}

impl Format {
    pub const TOKENS: &'static [&'static str] = lpoco_manifest::PACKAGE_FORMATS;

    pub fn parse(s: &str) -> Option<Format> {
        Some(match s.trim() {
            "apk" => Format::Apk,
            "deb" => Format::Deb,
            "rpm" => Format::Rpm,
            "archlinux" => Format::Archlinux,
            _ => return None,
        })
    }

    pub fn token(self) -> &'static str {
        Self::TOKENS[self as usize]
    }

    /// What the format's distribution says: its profile, asked of osfact, which carries the distribution files
    /// (`osfact::distro::carried`, osfact/distributions/NAME/distribution.toml).
    fn profile(self) -> &'static osfact::distro::Profile {
        // the row is the one whose [distro] format is this format's token, not one by position
        let mut of_format = osfact::distro::carried()
            .iter()
            .filter(|p| p.distro.format == self.token());
        let profile = of_format
            .next()
            .expect("osfact carries a distribution file for every package format");
        assert!(
            of_format.next().is_none(),
            "osfact carries two distributions of the format {}: lpoco-layer packs with one, and which is not said",
            self.token()
        );
        assert!(
            profile.package.is_some(),
            "a distribution file of lpoco-layer has its [package] table"
        );
        profile
    }

    /// What the format's distribution says a program writing its packages needs: its `[package]` table.
    pub fn table(self) -> &'static osfact::distro::Package {
        self.profile()
            .package
            .as_ref()
            .expect("a distribution file of lpoco-layer has its [package] table")
    }

    /// The init the distribution runs (`openrc`, `systemd`): it decides whether a unit is enabled by a preset.
    pub fn init(self) -> &'static str {
        &self.profile().distro.init
    }

    /// The file a package of this format is written to, in the form each format's tools expect.
    pub fn file_name(self, name: &str, version: &str) -> String {
        self.file_name_for(name, version, None)
    }

    /// The same for a package built for one architecture (`arm64`, as nfpm says it); none is architecture-independent.
    pub fn file_name_for(self, name: &str, version: &str, arch: Option<&str>) -> String {
        self.table()
            .file_name(name, version, arch)
            .expect("every distribution file of lpoco-layer has its [package] file_name form")
    }
}

/// A dependency token with its name in this format's repositories, its version bound kept.
fn named(layer: &Layer, format: Format, token: &str) -> String {
    let at = token.find(['<', '>', '=']).unwrap_or(token.len());
    let (name, bound) = token.split_at(at);
    match layer
        .names
        .of(format.token())
        .and_then(|m| m.get(name.trim()))
    {
        Some(n) => format!("{n}{bound}"),
        None => token.to_string(),
    }
}

pub fn packages(layer: &Layer, format: Format) -> Vec<Package> {
    let name = &layer.name;
    let table = format.table();
    let mut out = Vec::new();
    let mut config = Vec::new();
    for f in &layer.file {
        config.push(Item {
            source: Source::Tree(f.from.clone()),
            dst: f.to.clone(),
            mode: if f.kind == FileKind::Script {
                0o755
            } else {
                0o644
            },
            config: f.kind == FileKind::Config,
        });
    }
    let text = |dst: String, body: String, mode: u32| Item {
        source: Source::Text(body),
        dst,
        mode,
        config: false,
    };
    if let (Some(b), Some(k)) = (&layer.boot, &layer.kernel) {
        // kernel-install(8) installs the one dtb this file names; a phone with several variants gets its first.
        // It is in the config package of every format, so the formats hold the same files (a distribution whose
        // boot trigger is another mechanism never reads it).
        if b.method == BootMethod::EfiKernelInstall {
            if let Some(dtb) = k.dtbs.first() {
                config.push(text(
                    "/usr/lib/kernel/devicetree".into(),
                    format!("{dtb}\n"),
                    0o644,
                ));
            }
        }
    }
    // the firmware: the OEM's is read from the phone's own partitions by an extractor, which the entry tells what to
    // copy; or an init service links the declared files from the partitions (firmware_service, below)
    let firmware = table.firmware.as_ref().map(|f| f.kind);
    let mut needs: Vec<String> = layer.needs.clone();
    if firmware == Some(FirmwareKind::Extract) {
        if let Some(entry) = firmware_entry(layer) {
            config.push(entry);
            // the extractor mounts by its own line, so the devices it would mount are made read-only for it
            config.extend(firmware_read_only(layer));
            if !needs.iter().any(|n| n == "droid-juicer") {
                needs.push("droid-juicer".into());
            }
        }
    }
    // the config package also carries the layer's dependencies, so a layer of dependencies only still has one
    if !config.is_empty() || !needs.is_empty() {
        out.push(Package {
            arch: None,
            name: format!("{name}-config"),
            description: format!("{name}: device configuration"),
            depends: needs.iter().map(|n| named(layer, format, n)).collect(),
            items: config,
            post_install: None,
        });
    }
    let mut boot = Vec::new();
    let mut depends = Vec::new();
    let mut post_install = None;
    // the init's own way to switch the units on: a systemd preset, run on a first install only (an upgrade keeps what
    // the user chose); another init has no preset
    let units: Vec<&str> = layer
        .file
        .iter()
        .filter(|f| f.kind == FileKind::Unit)
        .filter_map(|f| f.to.rsplit('/').next())
        .filter(|u| {
            [".service", ".socket", ".timer", ".path", ".mount"]
                .iter()
                .any(|s| u.ends_with(s))
        })
        .collect();
    let preset = presets_units(format) && !units.is_empty();
    if preset {
        let first = mechanism::first_install_guard(table.first_install);
        post_install = Some(format!(
            "#!/bin/sh\n# the units are in {name}-config; enable them as the preset says, on first install only\n# (an upgrade keeps what the user chose); a chroot has no running systemd and presets as well\nif command -v systemctl >/dev/null 2>&1 && {first}; then\n    systemctl preset {} || echo \"{name}: systemctl preset failed; enable the units by hand\" >&2\nfi\n",
            units.join(" ")
        ));
        let body: String = units.iter().map(|u| format!("enable {u}\n")).collect();
        boot.push(text(
            format!("/usr/lib/systemd/system-preset/50-{name}.preset"),
            body,
            0o644,
        ));
    }
    let mut tool = None;
    if let Some(i) = layer.initramfs.as_ref().filter(|i| !i.modules.is_empty()) {
        if let Some(t) = table.initramfs.as_ref().map(|t| t.tool) {
            let glue = mechanism::initramfs(t, name, &i.modules);
            boot.push(glue.item);
            depends.extend(glue.depends);
            post_install = join_scripts(post_install, glue.post_install);
            tool = Some(t);
        }
    }
    if !boot.is_empty() {
        if post_install.is_some() {
            depends.insert(0, format!("{name}-config"));
        }
        let what = match (presets_units(format), tool) {
            (true, _) => "systemd preset, initramfs modules".to_string(),
            (false, Some(t)) => format!("{} modules", initramfs_word(t)),
            (false, None) => "boot glue".to_string(),
        };
        out.push(Package {
            arch: None,
            name: format!("{name}-boot"),
            description: format!("{name}: boot glue ({what})"),
            depends,
            items: boot,
            post_install,
        });
    }
    if firmware == Some(FirmwareKind::Service) {
        // an init osfact does not know is refused where the profile is composed (compose.rs), so there is none to serve here
        {
            let init = osfact::initsys::for_init(format.init())
                .expect("compose.rs refuses an init osfact does not know");
            out.extend(firmware_service(layer, init.as_ref(), table.first_install));
        }
    }
    out
}

/// The tool's own word, as the description of a package says it.
fn initramfs_word(t: InitramfsTool) -> &'static str {
    match t {
        InitramfsTool::Mkinitfs => "mkinitfs",
        InitramfsTool::Dracut => "dracut",
        InitramfsTool::Mkinitcpio => "mkinitcpio",
        InitramfsTool::InitramfsTools => "initramfs-tools",
    }
}

/// Two scripts of one package as one: the second's lines follow the first's, its `#!` line dropped.
pub fn join_scripts(first: Option<String>, second: Option<String>) -> Option<String> {
    match (first, second) {
        (Some(a), Some(b)) => {
            let rest = b.split_once('\n').map_or("", |(_, rest)| rest);
            Some(format!("{a}{rest}"))
        }
        (a, b) => a.or(b),
    }
}

/// What would make a package wrong, said before anything is written: a mechanism the layer needs that the distribution
/// does not name (first_install, firmware, boot_trigger, initramfs), kernel-install without a dtb to name, and
/// initramfs module names that are not one word of kernel-module characters (they go into a shell hook and a config line).
pub fn check(layer: &Layer, format: Format) -> Result<(), String> {
    check_table(layer, format, format.table())
}

/// `check` against a given `[package]` table of the format: a distribution that leaves a mechanism out is refused the
/// layers that need it (the real tables name every one, so this is how the refusals are tested).
pub fn check_table(
    layer: &Layer,
    format: Format,
    table: &osfact::distro::Package,
) -> Result<(), String> {
    // a mechanism the layer needs must be named by the distribution, said before anything is written
    let has_units = layer.file.iter().any(|f| f.kind == FileKind::Unit);
    // the firmware service is a unit the package switches on at install too
    let has_firmware_source = layer
        .firmware
        .as_ref()
        .is_some_and(|f| !f.source.is_empty());
    let has_firmware_service = has_firmware_source
        && table.firmware.as_ref().map(|f| f.kind) == Some(FirmwareKind::Service);
    if presets_units(format) && (has_units || has_firmware_service) && table.first_install.is_none()
    {
        return Err(format!(
            "the distribution of format {} names no [package] first_install: an upgrade would enable the units again",
            format.token()
        ));
    }
    if has_firmware_source && table.firmware.is_none() {
        return Err(format!(
            "the distribution of format {} names no [package.firmware] kind: the layer's firmware has no way to reach the kernel",
            format.token()
        ));
    }
    if layer.boot.as_ref().map(|b| b.method) == Some(BootMethod::AndroidBootimg)
        && table.boot_trigger.is_none()
    {
        return Err(format!(
            "the distribution of format {} names no [package.boot_trigger] kind: nothing would make the boot image",
            format.token()
        ));
    }
    if let Some(b) = &layer.boot {
        if b.method == BootMethod::EfiKernelInstall
            && layer.kernel.as_ref().is_none_or(|k| k.dtbs.is_empty())
        {
            return Err(
                "boot method efi-kernel-install needs [layer.kernel] dtbs: it names the devicetree"
                    .into(),
            );
        }
    }
    // a preset is written only where the init is systemd: the unit names go into a root scriptlet and a preset line, one word each
    if presets_units(format) {
        for f in layer.file.iter().filter(|f| f.kind == FileKind::Unit) {
            let u = f.to.rsplit('/').next().unwrap_or("");
            if !u
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "_-.".contains(c))
            {
                return Err(format!(
                    "unit name {u:?} is not a systemd unit name (letters, digits, _ - . @ : only)"
                ));
            }
        }
    }
    // every initramfs tool writes the modules into a script or a config line
    if let Some(i) = &layer.initramfs {
        if !i.modules.is_empty() && table.initramfs.is_none() {
            return Err(format!(
                "the distribution of format {} names no [package.initramfs] tool: the layer's modules have no form to be written in",
                format.token()
            ));
        }
        for m in &i.modules {
            if m.is_empty()
                || !m
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
            {
                return Err(format!(
                    "initramfs module {m:?} is not a kernel module name (letters, digits, _ and - only)"
                ));
            }
        }
    }
    Ok(())
}

/// Packages of this layer's name that an earlier run left in `out` and this run does not make (its `-boot`
/// when the layer has no boot glue now); the caller removes them so nobody installs a stale one.
pub fn stale(
    layer: &Layer,
    format: Format,
    version: &str,
    out: &Path,
    with_kernel: bool,
) -> Vec<PathBuf> {
    let mut made: Vec<String> = packages(layer, format)
        .into_iter()
        .map(|p| p.name)
        .collect();
    if with_kernel {
        made.push(format!("linux-{}", layer.name));
    }
    let arm = |n: &str| {
        let built_for_one = n.starts_with("linux-") || n.ends_with("-bootimg");
        (built_for_one.then_some("arm64"), n.to_string())
    };
    ["config", "boot", "bootimg", "firmware"]
        .iter()
        .map(|s| format!("{}-{s}", layer.name))
        .chain([format!("linux-{}", layer.name)])
        .filter(|n| !made.contains(n))
        .map(|n| arm(&n))
        .map(|(a, n)| out.join(format.file_name_for(&n, version, a)))
        .filter(|p| p.exists())
        .collect()
}

/// What this run does not pack that a phone's root may miss, each with the reason and what would change it.
/// `packages` are the run's.
pub fn left_out(layer: &Layer, boot: Option<&Boot>, packages: &[Package]) -> Vec<String> {
    let name = &layer.name;
    let found = |n: String| packages.iter().find(|p| p.name == n);
    let mut notes = Vec::new();
    if found(format!("{name}-config")).is_none() {
        notes.push(format!(
            "no {name}-config: [layer] declares nothing it would hold (no [[layer.file]], no needs)"
        ));
    }
    if let Some(kernel) = found(format!("linux-{name}")) {
        if !kernel
            .items
            .iter()
            .any(|i| matches!(i.source, Source::Dir(_)))
        {
            notes.push(format!(
                "linux-{name} holds no modules: the kernel build has no modules/ folder (the tree for /usr/lib/modules/RELEASE)"
            ));
        }
    }
    let on_android = layer.boot.as_ref().map(|b| b.method) == Some(BootMethod::AndroidBootimg);
    if on_android && boot.is_some_and(|b| !script_can_make(b)) {
        let why = "[boot] declares avb_footer or kernel_compression, which the on-phone script (mkbootimg) does not make";
        notes.push(match found(format!("{name}-bootimg")) {
            Some(_) => format!(
                "no on-phone boot image script: {why}; {name}-bootimg holds the image made here"
            ),
            None => format!(
                "no boot image: {why}; give --kernel-build and --ramdisk for {name}-bootimg"
            ),
        });
    }
    notes
}

/// Writes the package's post-install script under `stage` and says where; none when the package has none.
pub fn post_install(pkg: &Package, stage: &Path) -> Result<Option<PathBuf>, String> {
    let Some(body) = &pkg.post_install else {
        return Ok(None);
    };
    let p = stage.join(&pkg.name).join("scripts/postinstall");
    fs::create_dir_all(p.parent().unwrap()).map_err(|e| format!("{}: {e}", p.display()))?;
    fs::write(&p, body).map_err(|e| format!("{}: {e}", p.display()))?;
    Ok(Some(p))
}

/// The distribution targets of an export, in the Makefile's order: its name and the folder of its extra files (the
/// distribution's `[package.export]`), and the package format whose file list it reproduces.
pub fn export_targets() -> Vec<(String, String, Format)> {
    [Format::Deb, Format::Rpm, Format::Archlinux, Format::Apk]
        .into_iter()
        .map(|f| {
            let e = f
                .table()
                .export
                .as_ref()
                .expect("every distribution file of lpoco-layer declares its [package.export]");
            (e.target.clone(), e.folder.clone(), f)
        })
        .collect()
}

/// Writes the layer's source tree into `root`: `files/common/PATH` for what every format installs, `files/TARGET/PATH`
/// for what that distribution's package holds besides, and a `Makefile` whose `install` and `install-TARGET` targets
/// put them under `$(DESTDIR)` with the modes the packages carry (Asahi's contract: asahi-alarm's `make install-arch`,
/// Fedora's `%make_install install-fedora`). The files are
/// those of `packages`. A destination a Makefile would misread is refused.
pub fn export_tree(layer: &Layer, manifest_dir: &Path, root: &Path) -> Result<(), String> {
    let stage = root.join(".stage");
    // the files every format shares: the declared and generated files of the config package (the same in each format)
    let entries_of = |format: Format| -> Result<Vec<(String, Entry)>, String> {
        let mut v = Vec::new();
        for p in packages(layer, format) {
            for e in materialize(&p, manifest_dir, &stage.join(format.token()))? {
                if e.tree {
                    return Err(format!(
                        "{}: {} is a whole folder; an export holds files",
                        p.name, e.dst
                    ));
                }
                v.push((p.name.clone(), e));
            }
        }
        Ok(v)
    };
    // the config package is the same in every format but its firmware entry: the first target's files stand for it
    let common: Vec<Entry> = entries_of(export_targets()[0].2)?
        .into_iter()
        .filter(|(n, _)| *n == format!("{}-config", layer.name))
        .map(|(_, e)| e)
        .collect();
    let mut make = String::from(
        "# Written by `lpoco layer export`: the device layer's files, installed under $(DESTDIR).\n\
         # `install` puts the files every distribution gets; `install-debian|fedora|arch|alpine` add that\n\
         # distribution's own (the boot glue). A package's post-install (systemctl preset, initramfs rebuild) is\n\
         # the distribution's packager's to run.\n\
         DESTDIR ?=\n\n.PHONY: install install-debian install-fedora install-arch install-alpine\n\n",
    );
    let place = |dir: &str, e: &Entry| -> Result<String, String> {
        let at = root
            .join("files")
            .join(dir)
            .join(e.dst.trim_start_matches('/'));
        std::fs::create_dir_all(at.parent().unwrap())
            .map_err(|er| format!("{}: {er}", at.display()))?;
        std::fs::copy(&e.src, &at).map_err(|er| format!("{}: {er}", e.src.display()))?;
        if !e
            .dst
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "/_.,+@:-".contains(c))
        {
            return Err(format!(
                "{} is not a destination a Makefile can carry (letters, digits and / _ . , + @ : -)",
                e.dst
            ));
        }
        Ok(format!(
            "\tinstall -Dm{:04o} files/{dir}/{p} $(DESTDIR){}\n",
            e.mode,
            e.dst,
            p = e.dst.trim_start_matches('/')
        ))
    };
    make.push_str("install:\n");
    for e in &common {
        make.push_str(&place("common", e)?);
    }
    make.push_str("\t@true\n\n");
    for (target, dir, format) in export_targets() {
        let (target, dir) = (target.as_str(), dir.as_str());
        let have: std::collections::HashSet<&str> = common.iter().map(|e| e.dst.as_str()).collect();
        make.push_str(&format!("install-{target}: install\n"));
        for (_, e) in entries_of(format)? {
            if have.contains(e.dst.as_str()) {
                continue;
            }
            make.push_str(&place(dir, &e)?);
        }
        make.push_str("\t@true\n\n");
    }
    let _ = std::fs::remove_dir_all(&stage);
    std::fs::write(root.join("Makefile"), make).map_err(|e| format!("Makefile: {e}"))
}

/// Adds the boot image trigger of a base to `NAME-boot` (made when absent): the script, and what calls it after a
/// kernel install, in the form of the mechanism the distribution's `[package.boot_trigger]` names (osfact's
/// `mechanism`; plain Alpine's is a kernel-hooks.d script, since nfpm writes no apk trigger: decision
/// 2026-11-24-plain-alpine-not-nura, no deviceinfo, no boot-deploy). A layer that does not boot by `android-bootimg`
/// gets none anywhere, and neither does one whose `[boot]` the script cannot make (`script_can_make`).
pub fn add_boot_trigger(
    pkgs: &mut Vec<Package>,
    layer: &Layer,
    b: &Boot,
    format: Format,
) -> Result<(), String> {
    if layer.boot.as_ref().map(|l| l.method) != Some(BootMethod::AndroidBootimg)
        || !script_can_make(b)
    {
        return Ok(());
    }
    let name = &layer.name;
    let table = format.table();
    let kind = table.boot_trigger.as_ref().map(|t| t.kind).ok_or_else(|| {
        format!(
            "the distribution of format {} names no [package.boot_trigger]: nothing would make the boot image",
            format.token()
        )
    })?;
    let script = format!("/usr/libexec/{name}-bootimg");
    let items = mechanism::boot_trigger(kind, name, &script, &bootimg_script(layer, b)?);
    // the tools that write the image are the distribution's `[package] bootimg_tools`
    let deps: &[String] = &table.bootimg_tools;
    let want = format!("{name}-boot");
    match pkgs.iter_mut().find(|p| p.name == want) {
        Some(p) => {
            p.items.extend(items);
            p.depends.extend(deps.iter().map(|d| d.to_string()));
        }
        None => pkgs.push(Package {
            arch: None,
            name: want,
            description: format!("{name}: boot image trigger"),
            depends: deps.iter().map(|d| d.to_string()).collect(),
            items,
            post_install: None,
        }),
    }
    Ok(())
}

/// Whether the format's distribution switches units on by a preset: its init's own answer (osfact's init adapter).
/// An init osfact does not know answers false here; the profile is refused for it where it is composed (compose.rs).
fn presets_units(format: Format) -> bool {
    osfact::initsys::for_init(format.init()).is_ok_and(|i| i.presets_units())
}
