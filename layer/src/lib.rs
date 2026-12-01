// SPDX-License-Identifier: MIT OR Apache-2.0
//! lpoco-layer: a phone's device layer ([layer] in device.toml, typed in lpoco-manifest) as packages. The
//! declared files, and kernel-install's devicetree file, go into `NAME-config`, the same in every format; the glue a format's base needs - the
//! systemd preset, the initramfs module list in the initramfs tool's own form - goes into
//! `NAME-boot` (for apk only the mkinitfs module list and the scriptlet that enables it). Each package is an nfpm
//! config; nfpm packs it. The dependency token map is `[layer.names.FORMAT]`; the kernel package (`linux-NAME`) is not here yet.

use lpoco_manifest::{Boot, BootMethod, FileKind, Layer};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// The package model and its nfpm config are osfact's (osfact::nfpm); what differs per format is the distribution's
/// `[package]` table (`Format::table`).
pub use osfact::nfpm::{
    bootimg_script, firmware_entry, kernel_package, materialize, refuse_overlaps,
    source_date_epoch, Entry, Item, PackageSpec as Package, Source,
};

/// The nfpm config of one package in this format: osfact's, with the format's `[package]` table and, for apk, its release.
pub fn nfpm_yaml(
    pkg: &Package,
    format: Format,
    version: &str,
    entries: &[Entry],
    script: Option<&Path>,
) -> Result<String, String> {
    let release = (format == Format::Apk).then_some(APK_RELEASE);
    osfact::nfpm::nfpm_yaml(pkg, format.table(), release, version, entries, script)
}

/// The release every apk of the layer carries: in its file name and, said to nfpm, in its `.PKGINFO` pkgver.
const APK_RELEASE: &str = "0";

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

    /// What the format's distribution says a program writing its packages needs: its `[package]` table, read from the
    /// distribution files osfact carries (osfact/distributions/NAME/distribution.toml), once.
    pub fn table(self) -> &'static osfact::distro::Package {
        static TABLES: OnceLock<Vec<(String, osfact::distro::Package)>> = OnceLock::new();
        let tables = TABLES.get_or_init(|| {
            [
                include_str!("../../osfact/distributions/alpine/distribution.toml"),
                include_str!("../../osfact/distributions/debian/distribution.toml"),
                include_str!("../../osfact/distributions/fedora/distribution.toml"),
                include_str!("../../osfact/distributions/archlinux/distribution.toml"),
            ]
            .map(|text| {
                let profile =
                    osfact::distro::read(text).expect("a distribution file of osfact reads");
                let table = profile
                    .package
                    .expect("a distribution file of lpoco-layer has its [package] table");
                (profile.distro.format, table)
            })
            .into()
        });
        // the row is the one whose [distro] format is this format's token, not one by position
        tables
            .iter()
            .find(|(f, _)| f == self.token())
            .map(|(_, t)| t)
            .expect("osfact carries a distribution file for every package format")
    }

    /// The file a package of this format is written to, in the form each format's tools expect.
    pub fn file_name(self, name: &str, version: &str) -> String {
        self.file_name_for(name, version, None)
    }

    /// The same for a package built for one architecture (`arm64`, as nfpm says it); none is architecture-independent.
    pub fn file_name_for(self, name: &str, version: &str, arch: Option<&str>) -> String {
        let arm = arch.is_some();
        match self {
            Format::Apk => format!("{name}-{version}-r{APK_RELEASE}.apk"),
            Format::Deb => format!("{name}_{version}_{}.deb", arch.unwrap_or("all")),
            Format::Rpm => format!(
                "{name}-{version}-1.{}.rpm",
                if arm { "aarch64" } else { "noarch" }
            ),
            Format::Archlinux => format!(
                "{name}-{version}-1-{}.pkg.tar.zst",
                if arm { "aarch64" } else { "any" }
            ),
        }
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
        // It is in the config package of every format, so the formats hold the same files (Alpine never reads it).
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
    // the OEM's firmware is read from the phone's own partitions by the extractor, which this entry tells what to copy;
    // apk has no extractor entry: plain Alpine links the declared files with its own service (firmware_service)
    let mut needs: Vec<String> = layer.needs.clone();
    if format != Format::Apk {
        if let Some(entry) = firmware_entry(layer) {
            config.push(entry);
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
    if format == Format::Apk {
        // Alpine runs OpenRC, so no systemd preset. mkinitfs globs each line of features.d/*.modules against the
        // files under /lib/modules/KERNEL (a bare name matches nothing), and a feature counts only when
        // mkinitfs.conf names it: the scriptlet adds it once and keeps what the user set.
        if let Some(i) = layer.initramfs.as_ref().filter(|i| !i.modules.is_empty()) {
            out.push(Package {
                arch: None,
                name: format!("{name}-boot"),
                description: format!("{name}: boot glue (mkinitfs modules)"),
                depends: vec![format!("{name}-config"), "mkinitfs".to_string()],
                items: vec![text(
                    format!("/etc/mkinitfs/features.d/{name}.modules"),
                    mkinitfs_globs(&i.modules),
                    0o644,
                )],
                post_install: Some(format!(
                    "#!/bin/sh\n# mkinitfs builds a feature in only when mkinitfs.conf lists it; add {name} once\nconf=/etc/mkinitfs/mkinitfs.conf\nif [ ! -f \"$conf\" ]; then\n    echo \"{name}: no $conf; add {name} to its features by hand\" >&2\nelif grep -q '^features=\"\\([^\"]* \\)\\{{0,1\\}}{re}\\( [^\"]*\\)\\{{0,1\\}}\"$' \"$conf\"; then\n    :\nelif grep -q '^features=\"[^\"]*\"$' \"$conf\"; then\n    sed -i 's/^features=\"\\(.*\\)\"$/features=\"\\1 {name}\"/' \"$conf\"\nelse\n    echo \"{name}: no one-line features=\\\"...\\\" in $conf; add {name} to it by hand\" >&2\nfi\n",
                    re = name.replace('.', "\\.")
                )),
            });
        }
        out.extend(firmware_service(layer));
        return out;
    }
    let mut boot = Vec::new();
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
    let mut post_install = None;
    if !units.is_empty() {
        let first = match format {
            Format::Deb => "[ -z \"$2\" ]",
            Format::Rpm => "[ \"$1\" = 1 ]",
            _ => "true",
        };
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
    if let Some(i) = layer.initramfs.as_ref().filter(|i| !i.modules.is_empty()) {
        let mods = &i.modules;
        boot.push(match format {
            Format::Deb => text(
                format!("/usr/share/initramfs-tools/hooks/{name}"),
                format!(
                    "#!/bin/sh\nPREREQ=\"\"\nprereqs() {{ echo \"$PREREQ\"; }}\ncase \"$1\" in prereqs) prereqs; exit 0 ;; esac\n. /usr/share/initramfs-tools/hook-functions\n{}",
                    mods.iter().map(|m| format!("manual_add_modules {m}\n")).collect::<String>()
                ),
                0o755,
            ),
            Format::Rpm => text(
                format!("/usr/lib/dracut/dracut.conf.d/50-{name}.conf"),
                format!("add_drivers+=\" {} \"\n", mods.join(" ")),
                0o644,
            ),
            _ => text(
                format!("/etc/mkinitcpio.conf.d/{name}.conf"),
                format!("MODULES+=({})\n", mods.join(" ")),
                0o644,
            ),
        });
    }
    if !boot.is_empty() {
        out.push(Package {
            arch: None,
            name: format!("{name}-boot"),
            description: format!("{name}: boot glue (systemd preset, initramfs modules)"),
            depends: if post_install.is_some() {
                vec![format!("{name}-config")]
            } else {
                Vec::new()
            },
            items: boot,
            post_install,
        });
    }
    out
}

/// What would make a package wrong, said before anything is written: kernel-install without a dtb to name, and
/// initramfs module names that are not one word of kernel-module characters (they go into a shell hook and a config line).
pub fn check(layer: &Layer, format: Format) -> Result<(), String> {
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
    // apk writes no preset: the unit names go into a root scriptlet and a preset line, one word each
    if format != Format::Apk {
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
    // every format writes the modules into a script or a config line
    if let Some(i) = &layer.initramfs {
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
    let arm = |n: &str| (n.starts_with("linux-").then_some("arm64"), n.to_string());
    ["config", "boot", "firmware"]
        .iter()
        .map(|s| format!("{}-{s}", layer.name))
        .chain([format!("linux-{}", layer.name)])
        .filter(|n| !made.contains(n))
        .map(|n| arm(&n))
        .map(|(a, n)| out.join(format.file_name_for(&n, version, a)))
        .filter(|p| p.exists())
        .collect()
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

/// The lines of an mkinitfs `features.d/*.modules` file for these module names: mkinitfs globs each line under
/// /lib/modules/KERNEL, and a module's folder is not declared, so each name (in both spellings, `-` and `_`)
/// is tried at depths 1 to 8 under kernel/ (the deepest driver in a stock kernel sits at 7; one deeper is not found); a glob that matches nothing is skipped by mkinitfs.
fn mkinitfs_globs(modules: &[String]) -> String {
    let mut out = String::new();
    for m in modules {
        let mut spellings = vec![m.clone()];
        for s in [m.replace('_', "-"), m.replace('-', "_")] {
            if !spellings.contains(&s) {
                spellings.push(s);
            }
        }
        for dirs in 1..=8 {
            for s in &spellings {
                out.push_str(&format!("kernel/{}{s}.ko*\n", "*/".repeat(dirs)));
            }
        }
    }
    out
}

/// Adds the boot image trigger of a base to `NAME-boot` (made when absent): the script, and
/// a kernel-install plugin (deb, rpm), a libalpm hook (archlinux) or a kernel-hooks.d script (apk) that calls it.
/// Plain Alpine (decision 2026-11-24-plain-alpine-not-nura): its kernel-hooks package runs the script after every kernel
/// install, since nfpm writes no apk trigger; no deviceinfo, no boot-deploy. A layer that does not boot by
/// `android-bootimg` gets none anywhere.
pub fn add_boot_trigger(
    pkgs: &mut Vec<Package>,
    layer: &Layer,
    b: &Boot,
    format: Format,
) -> Result<(), String> {
    if layer.boot.as_ref().map(|l| l.method) != Some(BootMethod::AndroidBootimg) {
        return Ok(());
    }
    let name = &layer.name;
    let script = format!("/usr/libexec/{name}-bootimg");
    let text = |dst: String, body: String, mode: u32| Item {
        source: Source::Text(body),
        dst,
        mode,
        config: false,
    };
    let mut items = vec![text(script.clone(), bootimg_script(layer, b)?, 0o755)];
    // Arch's mkbootimg is a python script that android-tools does not pull in (found in the archlinux container)
    // (the tools are the distribution's `[package] bootimg_tools`)
    let deps: &[String] = &format.table().bootimg_tools;
    if format == Format::Archlinux {
        items.push(text(
            format!("/usr/share/libalpm/hooks/95-{name}-bootimg.hook"),
            format!(
                "[Trigger]\nType = Path\nOperation = Install\nOperation = Upgrade\nTarget = usr/lib/modules/*/vmlinuz\n\n[Action]\nDescription = {name}: writing the boot image\nWhen = PostTransaction\nNeedsTargets\nExec = {script} --alpm\n"
            ),
            0o644,
        ));
    } else if format == Format::Apk {
        // kernel-hooks' README: scripts of /etc/kernel-hooks.d run after a kernel package is installed, upgraded or
        // removed, with <flavor> <new-version> [<old-version>]; the new version is empty when the kernel is removed
        items.push(text(
            format!("/etc/kernel-hooks.d/95-{name}-bootimg"),
            format!(
                "#!/bin/sh\n# {name}: the phone's boot image beside the kernel (generated by lpoco layer pack)\nset -eu\n[ -n \"${{2:-}}\" ] || exit 0\nflavor=$1 kver=$2-$1\n# kernel-hooks runs before kmod's and mkinitfs's triggers: the modules are not indexed and /boot/initramfs-$flavor is not made yet.\n# Index them and make the initramfs for this image here; mkinitfs's own trigger then makes /boot/initramfs-$flavor from the same inputs.\ntmp=$(mktemp -d)\ntrap 'rm -rf \"$tmp\"' EXIT\ndepmod \"$kver\"\nmkinitfs -o \"$tmp/initramfs\" \"$kver\"\n{script} \"$kver\" --kernel /boot/vmlinuz-$flavor --initrd \"$tmp/initramfs\" --dtbs boot/dtbs-$flavor --out /boot/{name}-$flavor.img\n"
            ),
            0o755,
        ));
    } else {
        // kernel-install(8): $1 add|remove, $2 kernel version, $3 entry directory, $4 kernel image, $5 the initrds
        items.push(text(
            format!("/usr/lib/kernel/install.d/95-{name}-bootimg.install"),
            format!(
                "#!/bin/sh\n# {name}: the phone's boot image beside the entry's kernel (generated by lpoco layer pack)\nset -eu\n[ \"$1\" = add ] || exit 0\n# this runs after 90-loaderentry, which has copied the initrd into the entry directory and keeps only the files it knows: the image is written there\nentry=${{3:-}}\n[ -n \"$entry\" ] || {{ echo \"{name}: no entry directory (a layout other than bls)\" >&2; exit 1; }}\ninitrd=\nstaging=${{KERNEL_INSTALL_STAGING_AREA:-.}}\n# the entry's copy, then the staging area's: Fedora and Arch name it initrd, Debian's 55-initrd links initrd.img-VERSION\nfor f in \"$entry\"/initrd \"$entry\"/initrd.img-\"$2\" \"$staging\"/initrd \"$staging\"/initrd.img-\"$2\"\"${{5:-}}\"; do\n  [ -f \"$f\" ] && initrd=$f && break\ndone\n[ -f \"$initrd\" ] || {{ echo \"{name}: no initrd for $2\" >&2; exit 1; }}\nexec {script} \"$2\" --kernel \"$4\" --initrd \"$initrd\" --out \"$entry/boot.img\"\n"
            ),
            0o755,
        ));
    }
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
    let common: Vec<Entry> = entries_of(Format::Deb)?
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

/// The apk's own firmware rule (decision 2026-11-24-plain-alpine-not-nura): `NAME-firmware` holds an OpenRC service
/// that mounts each declared vendor partition read-only under /run, and the links `/lib/firmware/DESTINATION/LINK` to
/// the declared files on it (links, because the root is still read-only when the service runs), so the kernel's
/// loader finds them. No vendor file is ever in a package. None when the layer declares no source.
pub fn firmware_service(layer: &Layer) -> Option<Package> {
    let fw = layer.firmware.as_ref().filter(|f| !f.source.is_empty())?;
    let name = &layer.name;
    let mut table = String::new();
    let mut links = Vec::new();
    for s in &fw.source {
        for f in &s.files {
            table.push_str(&format!(
                "{} {} {} {} {}\n",
                s.partition,
                s.origin,
                s.destination,
                f.name,
                f.rename.as_deref().unwrap_or(&f.name)
            ));
            links.push(Item {
                source: Source::Link(format!(
                    "/run/{name}-firmware/{}/{}/{}",
                    s.partition, s.origin, f.name
                )),
                dst: format!(
                    "/lib/firmware/{}/{}",
                    s.destination,
                    f.rename.as_deref().unwrap_or(&f.name)
                ),
                mode: 0o777,
                config: false,
            });
        }
    }
    let text = |dst: String, body: String, mode: u32| Item {
        source: Source::Text(body),
        dst,
        mode,
        config: false,
    };
    let script = format!("/usr/libexec/{name}-firmware");
    Some(Package {
        arch: None,
        name: format!("{name}-firmware"),
        description: format!("{name}: the phone's vendor firmware, linked from its partitions"),
        depends: vec!["openrc".to_string()],
        items: [
            text(script.clone(), firmware_script(name), 0o755),
            text(format!("/etc/{name}-firmware/sources"), table, 0o644),
            text(
                format!("/etc/init.d/{name}-firmware"),
                format!(
                    "#!/sbin/openrc-run\n# generated by lpoco layer pack\ndescription=\"{name}: link the phone's vendor firmware for the kernel's loader\"\n\ndepend() {{\n    need dev\n    before modules hwdrivers\n}}\n\nstart() {{\n    ebegin \"Linking the vendor firmware\"\n    {script}\n    eend $?\n}}\n"
                ),
                0o755,
            ),
        ]
        .into_iter()
        .chain(links)
        .collect(),
        post_install: Some(format!(
            "#!/bin/sh\n# the firmware is wanted when the drivers load: sysinit, on first install (an upgrade keeps the runlevel the user chose)\nif command -v rc-update >/dev/null 2>&1 && ! rc-update show sysinit 2>/dev/null | grep -q '^ *{name}-firmware '; then\n    rc-update add {name}-firmware sysinit || echo \"{name}: rc-update failed; add the service to sysinit by hand\" >&2\nfi\n"
        )),
    })
}

/// The script behind the service: each line of `/etc/NAME-firmware/sources` is `PARTITION ORIGIN DESTINATION FILE LINK`;
/// the partition (by its partlabel) is mounted read-only once under /run/NAME-firmware, and each declared file is
/// checked to be on it. The links themselves are in the package (`/lib/firmware/DESTINATION/LINK` to the file under
/// /run), because the root is still read-only when the service runs. A partition that does not mount, or a file it
/// lacks, is named and ends the run (exit 1) after every other partition is mounted. `LPOCO_FW_ROOT` is a prefix for the tests.
fn firmware_script(name: &str) -> String {
    format!(
        r#"#!/bin/sh
# {name}: mounts the phone's vendor partitions read-only for the firmware links of its package (generated by lpoco layer pack)
# Nothing is copied: the links in /lib/firmware point into these mounts.
set -eu
root=${{LPOCO_FW_ROOT:-}}
mnt=$root/run/{name}-firmware
failed=0
while read -r part origin dest file link; do
    if ! mountpoint -q "$mnt/$part"; then
        mkdir -p "$mnt/$part"
        if ! mount -o ro "$root/dev/disk/by-partlabel/$part" "$mnt/$part"; then
            echo "{name}: cannot mount partition $part" >&2
            failed=1
            continue
        fi
    fi
    if [ ! -f "$mnt/$part/$origin/$file" ]; then
        echo "{name}: $part/$origin/$file is not on the partition" >&2
        failed=1
    fi
done < "$root/etc/{name}-firmware/sources"
[ "$failed" = 0 ]
"#
    )
}
