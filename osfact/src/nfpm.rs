//! The package model a device layer is packed with: the packages (`PackageSpec`), their files (`Item`, `Entry`) and
//! the nfpm config written for each. Format-neutral: what differs per package format - nfpm's packager key, how a
//! dependency with a bound is written, the boot-image tools - is the distribution's `[package]` table
//! (`distro::Package`), passed in (decision 2026-12-01-osfact-package-format-differences-are-data). Moved here from
//! lpoco-layer (item osfact-layer-packing-seam, stage 2); the code that chooses a package's files by format is not
//! moved yet.

use crate::boot::Boot;
use crate::distro::{self, FirstInstall};
use crate::initsys::InitSystem;
use crate::layer::Layer;
use crate::mechanism;
use crate::mounts::FILESYSTEMS;
use std::fs;
use std::path::{Path, PathBuf};

/// Where a package's file comes from: the layer's tree (relative to the manifest) or text this crate writes.
#[derive(Clone, PartialEq, Debug)]
pub enum Source {
    Tree(String),
    Text(String),
    /// A symbolic link to this target (nothing is written on disk).
    Link(String),
    /// A whole directory, packed as a tree.
    Dir(String),
}

#[derive(Clone, PartialEq, Debug)]
pub struct Item {
    pub source: Source,
    pub dst: String,
    pub mode: u32,
    pub config: bool,
}

#[derive(Clone, PartialEq, Debug)]
pub struct PackageSpec {
    pub name: String,
    /// The architecture it is built for (`arm64`); none when it holds the same files for every phone.
    pub arch: Option<&'static str>,
    pub description: String,
    pub depends: Vec<String>,
    pub items: Vec<Item>,
    /// A shell script the package manager runs after installing it.
    pub post_install: Option<String>,
}

/// An item with its source made a file on disk.
#[derive(Clone, PartialEq, Debug)]
pub struct Entry {
    pub src: PathBuf,
    pub dst: String,
    pub mode: u32,
    pub config: bool,
    pub tree: bool,
    /// a symbolic link: `src` is its target
    pub link: bool,
}

/// Makes every item a file: tree files are checked to exist, text is written under `stage`.
pub fn materialize(
    pkg: &PackageSpec,
    manifest_dir: &Path,
    stage: &Path,
) -> Result<Vec<Entry>, String> {
    // a path is one file: the layer and the generated files must not both write it (nfpm would take one, silently)
    let mut seen = std::collections::HashSet::new();
    if let Some(it) = pkg.items.iter().find(|it| !seen.insert(it.dst.as_str())) {
        return Err(format!(
            "{}: {} is written twice (a declared file and a generated one, or two declared)",
            pkg.name, it.dst
        ));
    }
    let mut out = Vec::new();
    for it in &pkg.items {
        let src = match &it.source {
            Source::Tree(rel) => {
                let p = manifest_dir.join(rel);
                if !p.is_file() {
                    return Err(format!(
                        "{}: {rel} is not a file under {}",
                        pkg.name,
                        manifest_dir.display()
                    ));
                }
                p
            }
            Source::Link(target) => PathBuf::from(target),
            Source::Dir(rel) => {
                let p = manifest_dir.join(rel);
                if !p.is_dir() {
                    return Err(format!(
                        "{}: {rel} is not a folder under {}",
                        pkg.name,
                        manifest_dir.display()
                    ));
                }
                p
            }
            Source::Text(body) => {
                let p = stage.join(&pkg.name).join(it.dst.trim_start_matches('/'));
                fs::create_dir_all(p.parent().unwrap())
                    .map_err(|e| format!("{}: {e}", p.display()))?;
                fs::write(&p, body).map_err(|e| format!("{}: {e}", p.display()))?;
                p
            }
        };
        out.push(Entry {
            src,
            dst: it.dst.clone(),
            mode: it.mode,
            config: it.config,
            tree: matches!(it.source, Source::Dir(_)),
            link: matches!(it.source, Source::Link(_)),
        });
    }
    Ok(out)
}

fn quote(s: &str) -> String {
    format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))
}

/// The nfpm config of one package. `table` is the distribution's `[package]` (a dependency is written as it says);
/// `release`, when the distribution's files carry one, is said to nfpm too.
pub fn nfpm_yaml(
    pkg: &PackageSpec,
    table: &distro::Package,
    release: Option<&str>,
    version: &str,
    entries: &[Entry],
    script: Option<&Path>,
) -> Result<String, String> {
    let mut y = format!(
        "name: {}\narch: {}\nplatform: linux\nversion: {}\nsection: misc\nmaintainer: linux-phone-oco\ndescription: {}\nlicense: 0BSD\n",
        pkg.name,
        pkg.arch.unwrap_or("all"),
        quote(version),
        quote(&pkg.description)
    );
    if let Some(r) = release {
        // the file is named with it; without this nfpm leaves the release out of the package's own version field
        y.push_str(&format!("release: \"{r}\"\n"));
    }
    if !pkg.depends.is_empty() {
        y.push_str("depends:\n");
        for d in &pkg.depends {
            y.push_str(&format!("- {}\n", table.dependency_token(d)?));
        }
    }
    if let Some(s) = script {
        y.push_str(&format!(
            "scripts:\n  postinstall: {}\n",
            quote(&s.to_string_lossy())
        ));
    }
    y.push_str("contents:\n");
    for e in entries {
        y.push_str(&format!(
            "- src: {}\n  dst: {}\n",
            quote(&e.src.to_string_lossy()),
            quote(&e.dst)
        ));
        if e.link {
            y.push_str("  type: symlink\n");
        } else if e.tree {
            // a tree keeps each file's own mode: nfpm would otherwise stamp one mode on every file in it
            y.push_str("  type: tree\n");
        } else {
            y.push_str(&format!("  file_info:\n    mode: {:04o}\n", e.mode));
        }
        if e.config {
            y.push_str("  type: config|noreplace\n");
        }
    }
    Ok(y)
}

/// The kernel package `linux-NAME` from a finished build, laid out where kernel-install(8) looks: the image
/// as `/usr/lib/modules/RELEASE/vmlinuz`, each declared dtb under `.../RELEASE/dtb/` by the path
/// `/usr/lib/kernel/devicetree` names, and the build's module tree (`modules/`, when there is one) as
/// `/usr/lib/modules/RELEASE`. The build folder holds `Image`, `kernel.release`, `dtbs/` and optionally `modules/`.
pub fn kernel_package(layer: &Layer, build: &Path) -> Result<PackageSpec, String> {
    let k = layer
        .kernel
        .as_ref()
        .ok_or("a kernel build is given but the layer declares no [layer.kernel]")?;
    let file = |rel: &str| -> Result<String, String> {
        let p = build.join(rel);
        if p.is_file() {
            Ok(p.to_string_lossy().into_owned())
        } else {
            Err(format!("{}: {rel} is not in the kernel build", p.display()))
        }
    };
    let image = file("Image")?;
    let rel_file = build.join("kernel.release");
    file("kernel.release")?;
    let release = fs::read_to_string(&rel_file)
        .map_err(|e| format!("{}: {e}", rel_file.display()))?
        .trim()
        .to_string();
    if release.is_empty()
        || release.starts_with('.')
        || !release
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "._+-".contains(c))
    {
        return Err(format!(
            "kernel release {release:?} is not one word of letters, digits and . _ + - (it names a folder under /usr/lib/modules)"
        ));
    }
    let base = format!("/usr/lib/modules/{release}");
    let mut items = vec![Item {
        source: Source::Tree(image),
        dst: format!("{base}/vmlinuz"),
        mode: 0o644,
        config: false,
    }];
    for d in &k.dtbs {
        items.push(Item {
            source: Source::Tree(file(&format!("dtbs/{d}"))?),
            dst: format!("{base}/dtb/{d}"),
            mode: 0o644,
            config: false,
        });
    }
    let modules = build.join("modules");
    for clash in ["vmlinuz", "dtb"] {
        if modules.join(clash).exists() {
            return Err(format!(
                "{}: modules/{clash} would overwrite the kernel package's own file; modules/ must be a clean module tree",
                build.display()
            ));
        }
    }
    if modules.is_dir() {
        if fs::symlink_metadata(&modules)
            .map(|m| m.file_type().is_symlink())
            .unwrap_or(false)
        {
            return Err(format!(
                "{}: modules is a link; it must be the module tree itself",
                build.display()
            ));
        }
        outside_links(build, &modules, &modules)?;
        items.push(Item {
            source: Source::Dir(modules.to_string_lossy().into_owned()),
            dst: base,
            mode: 0o755,
            config: false,
        });
    }
    Ok(PackageSpec {
        name: format!("linux-{}", layer.name),
        arch: Some("arm64"),
        description: format!(
            "{}: Linux {release}, its device trees and modules",
            layer.name
        ),
        depends: Vec::new(),
        items,
        post_install: None,
    })
}

/// Refuses a symlink under the module tree whose target is absolute, has a `..` after a name, or climbs out of the tree: a kernel build's
/// `build` and `source` links name the build machine's folders and would dangle on the phone.
fn outside_links(build: &Path, root: &Path, dir: &Path) -> Result<(), String> {
    let rd = fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    for entry in rd {
        let path = entry.map_err(|e| format!("{}: {e}", dir.display()))?.path();
        let meta = fs::symlink_metadata(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        if meta.is_dir() {
            outside_links(build, root, &path)?;
        } else if meta.file_type().is_symlink() {
            let target = fs::read_link(&path).map_err(|e| format!("{}: {e}", path.display()))?;
            let rel = path.strip_prefix(root).unwrap_or(&path);
            let mut depth = rel.components().count() as i64 - 1;
            let mut out = target.is_absolute();
            let mut named = false;
            for c in target.components() {
                match c {
                    std::path::Component::ParentDir => {
                        // a `..` after a name could climb through another link: refused, not resolved
                        out |= named;
                        depth -= 1;
                    }
                    std::path::Component::Normal(_) => named = true,
                    _ => {}
                }
            }
            if out || depth < 0 {
                return Err(format!(
                    "{}: modules/{} links to {}, outside the module tree (it would dangle on the phone); remove it, as a package's modules/ holds no build or source link",
                    build.display(),
                    rel.display(),
                    target.display()
                ));
            }
        }
    }
    Ok(())
}

/// The one script that writes the phone's boot image when a kernel is installed (`/usr/libexec/NAME-bootimg`),
/// made from `[boot]` and the layer's first device tree. The base's trigger only calls it:
///
///   NAME-bootimg KVER --kernel IMAGE --initrd RAMDISK --out BOOT.IMG [--dtbs DIR]   one image (DIR, under the root, is looked in first: a base's own dtbs folder)
///   NAME-bootimg --alpm                                                 each kernel a libalpm hook names on stdin
///
/// The device tree is appended to the kernel (as `Image.gz-dtb` is) and mkbootimg packs the header the manifest
/// declares; the image is written beside its target and moved in, so a failure leaves the old one. Its values are
/// in single quotes, so a cmdline holding a quote, `$`, a backtick, a backslash or a newline is refused. mkbootimg
/// packs the parts as given, so a `[boot]` that asks for kernel_compression or avb_footer is refused: the script
/// would write an image the device does not take ([`crate::android_bootimg`] makes those).
pub fn bootimg_script(layer: &Layer, b: &Boot) -> Result<String, String> {
    if b.avb_footer || b.kernel_compression.is_some() {
        return Err(
            "[boot] asks for avb_footer or kernel_compression, which the boot image script (mkbootimg) does not make: it would write an image the device does not take"
                .into(),
        );
    }
    if let Some(c) = b.cmdline.chars().find(|c| "'$`\\\n".contains(*c)) {
        return Err(format!(
            "[boot] cmdline holds {c:?}: the boot image script is read by shell, which would run or mangle it"
        ));
    }
    let dtb = layer.kernel.as_ref().and_then(|k| k.dtbs.first()).ok_or(
        "the boot image script appends the first of [layer.kernel] dtbs, and none is declared",
    )?;
    let word = |what: &str, s: &str| {
        if !s.is_empty()
            && !s.starts_with('-')
            && !s.contains("..")
            && s.chars()
                .all(|c| c.is_ascii_alphanumeric() || "._-/".contains(c))
        {
            Ok(s.to_string())
        } else {
            Err(format!(
                "{what} {s:?} is not one word of letters, digits and . _ - /"
            ))
        }
    };
    let dtb = word("[layer.kernel] dtb", dtb)?;
    let mut opts = format!(
        "--base 0x{:08x} --kernel_offset 0x{:08x} --ramdisk_offset 0x{:08x} --second_offset 0x{:08x} --tags_offset 0x{:08x} --pagesize {} --header_version {}",
        b.base, b.kernel_offset, b.ramdisk_offset, b.second_offset, b.tags_offset, b.pagesize, b.header_version
    );
    for (flag, what, v) in [
        ("--os_version", "[boot] os_version", &b.os_version),
        (
            "--os_patch_level",
            "[boot] os_patch_level",
            &b.os_patch_level,
        ),
    ] {
        if let Some(v) = v {
            opts += &format!(" {flag} {}", word(what, v)?);
        }
    }
    let name = &layer.name;
    Ok(format!(
        r#"#!/bin/sh
# {name}: writes the phone's boot image when a kernel is installed (generated by osfact)
set -eu
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
root=${{OSFACT_DTB_ROOT:-}}
dtb={dtb}
dtbs=

build() {{
    kver=$1 kernel=$2 initrd=$3 out=$4
    found= tried=
    for d in ${{dtbs:+$dtbs}} usr/lib/modules/$kver/dtb usr/lib/linux-image-$kver boot/dtbs/$kver; do
        if [ -f "$root/$d/$dtb" ]; then found=$root/$d/$dtb; break; fi
        tried="$tried $d/$dtb"
    done
    if [ -z "$found" ]; then
        echo "{name}: no device tree for $kver; looked for:$tried" >&2
        return 1
    fi
    cat "$kernel" "$found" > "$tmp/kernel-dtb"
    if ! mkbootimg --kernel "$tmp/kernel-dtb" --ramdisk "$initrd" {opts} --cmdline '{cmdline}' --output "$out.new"; then
        rm -f "$out.new"
        return 1
    fi
    mv "$out.new" "$out"
}}

if [ "${{1:-}}" = --alpm ]; then
    # libalpm hands each installed kernel's vmlinuz as a path on stdin
    while read -r path; do
        kver=$(basename "$(dirname "$path")")
        base=$(cat "/usr/lib/modules/$kver/pkgbase" 2>/dev/null) || {{ echo "{name}: $kver has no pkgbase" >&2; continue; }}
        build "$kver" "/$path" "/boot/initramfs-$base.img" "/boot/{name}-$base.img" || echo "{name}: no boot image for $kver" >&2
    done
    exit 0
fi

kver=$1 kernel= initrd= out=
shift
while [ $# -gt 1 ]; do
    case $1 in
        --kernel) kernel=$2 ;;
        --initrd) initrd=$2 ;;
        --out) out=$2 ;;
        --dtbs) dtbs=$2 ;;
        *) echo "{name}: unknown argument $1" >&2; exit 2 ;;
    esac
    shift 2
done
[ -n "$kernel" ] && [ -n "$initrd" ] && [ -n "$out" ] || {{ echo "usage: {name}-bootimg KVER --kernel IMAGE --initrd RAMDISK --out BOOT.IMG [--dtbs DIR]" >&2; exit 2; }}
build "$kver" "$kernel" "$initrd" "$out"
"#,
        cmdline = b.cmdline
    ))
}

/// Refuses a path that two packages of the layer both write: the package manager would fail on the second at install time.
pub fn refuse_overlaps(pkgs: &[PackageSpec]) -> Result<(), String> {
    let mut owner: std::collections::HashMap<&str, &str> = std::collections::HashMap::new();
    for p in pkgs {
        for it in &p.items {
            if let Some(first) = owner.insert(it.dst.as_str(), p.name.as_str()) {
                if first != p.name {
                    return Err(format!(
                        "{} is written by both {first} and {}",
                        it.dst, p.name
                    ));
                }
            }
        }
    }
    Ok(())
}

/// The time nfpm stamps into a package, in seconds: the one given (SOURCE_DATE_EPOCH), else the commit time of the git
/// repository the layer's folder is in, of the last commit that touched that folder (a later commit elsewhere in the repository does not move the bytes), else none. A given value that is not whole seconds is refused.
pub fn source_date_epoch(
    given: Option<String>,
    layer_dir: &Path,
) -> Result<Option<String>, String> {
    if let Some(g) = given
        .map(|g| g.trim().to_string())
        .filter(|g| !g.is_empty())
    {
        // nfpm reads it as a signed 64-bit number and stamps the time now for a larger one
        return match g.parse::<i64>() {
            Ok(n) if n >= 0 && g.bytes().all(|b| b.is_ascii_digit()) => Ok(Some(g)),
            _ => Err(format!(
                "SOURCE_DATE_EPOCH is {g:?}: whole seconds since the epoch, as a number nfpm can hold, are needed"
            )),
        };
    }
    let committed = std::process::Command::new("git")
        .arg("-C")
        .arg(layer_dir)
        .args(["log", "-1", "--format=%ct", "--", "."])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .filter(|t| !t.is_empty() && t.bytes().all(|b| b.is_ascii_digit()));
    Ok(committed)
}

/// The extractor's entry for the phone: droid-juicer reads `/usr/share/droid-juicer/configs/COMPATIBLE.toml`, one
/// `[juicer]` section whose `firmware` array names, per vendor partition, the folder, the destination under the
/// firmware directory and the files (README of gitlab.com/mobian1/droid-juicer). Only names go into it: no
/// vendor file is ever in a package. None when the layer declares no source.
pub fn firmware_entry(layer: &Layer) -> Option<Item> {
    let fw = layer.firmware.as_ref()?;
    let compatible = fw.compatible.as_ref().filter(|_| !fw.source.is_empty())?;
    let mut t = String::from("[juicer]\nfirmware = [\n");
    for s in &fw.source {
        t.push_str(&format!(
            "    {{ partition = {}, origin = {}, destination = {}, files = [\n",
            quote(&s.partition),
            quote(&s.origin),
            quote(&s.destination)
        ));
        for f in &s.files {
            match &f.rename {
                Some(r) => t.push_str(&format!(
                    "            {{ name = {}, rename = {} }},\n",
                    quote(&f.name),
                    quote(r)
                )),
                None => t.push_str(&format!("            {{ name = {} }},\n", quote(&f.name))),
            }
        }
        t.push_str("        ] },\n");
    }
    t.push_str("]\n");
    Some(Item {
        source: Source::Text(t),
        dst: format!("/usr/share/droid-juicer/configs/{compatible}.toml"),
        mode: 0o644,
        config: false,
    })
}

/// What keeps the extractor's mounts off the phone's partitions: its mount is `MS_RDONLY` alone and takes no options
/// (droid-juicer 0.4.3, src/firmware.rs `mount_part`), under which ext4 replays a dirty journal. So every device it
/// would mount is set read-only first - as the device appears (udev(7)), and again before its service starts - and then
/// no mount of it can write; one of a dirty journal fails instead. None where `firmware_entry` gives no entry.
pub fn firmware_read_only(layer: &Layer) -> Vec<Item> {
    let Some(fw) = layer
        .firmware
        .as_ref()
        .filter(|fw| fw.compatible.is_some() && !fw.source.is_empty())
    else {
        return Vec::new();
    };
    let name = &layer.name;
    let mut partitions: Vec<&str> = Vec::new();
    for s in &fw.source {
        if !partitions.contains(&s.partition.as_str()) {
            partitions.push(&s.partition);
        }
    }
    let slots: Vec<String> = partitions
        .iter()
        .flat_map(|p| [p.to_string(), format!("{p}_a"), format!("{p}_b")])
        .collect();
    let slots = slots.join("|");
    let partitions = partitions.join(" ");
    let script = format!("/usr/libexec/{name}-firmware-readonly");
    let text = |dst: String, body: String, mode: u32| Item {
        source: Source::Text(body),
        dst,
        mode,
        config: false,
    };
    vec![
        text(
            script.clone(),
            format!(
                r#"#!/bin/sh
# {name}: every device droid-juicer would mount for the firmware is read-only before it does (generated by osfact)
set -eu
root=${{OSFACT_FW_ROOT:-}}
for p in {partitions}; do
    for dev in "$root"/dev/mapper/"$p" "$root"/dev/mapper/"$p"_a "$root"/dev/mapper/"$p"_b \
        "$root"/dev/disk/by-partlabel/"$p" "$root"/dev/disk/by-partlabel/"$p"_a "$root"/dev/disk/by-partlabel/"$p"_b; do
        [ -e "$dev" ] || continue
        blockdev --setro "$dev" || {{ echo "{name}: cannot set $dev read-only" >&2; exit 1; }}
    done
done
"#
            ),
            0o755,
        ),
        text(
            format!(
                "/usr/lib/systemd/system/droid-juicer.service.d/10-{name}-firmware-readonly.conf"
            ),
            format!(
                "# generated by osfact: the extractor starts only once its partitions are read-only devices\n[Service]\nExecStartPre=udevadm settle --timeout=30\nExecStartPre={script}\n"
            ),
            0o644,
        ),
        text(
            format!("/usr/lib/udev/rules.d/60-{name}-firmware-readonly.rules"),
            format!(
                "# generated by osfact: the phone's firmware partitions are read-only devices from when they appear\nACTION!=\"remove\", SUBSYSTEM==\"block\", ENV{{PARTNAME}}==\"{slots}\", RUN+=\"/bin/sh -c 'exec blockdev --setro /dev/%k'\"\n"
            ),
            0o644,
        ),
    ]
}

/// The firmware rule of a distribution that links the firmware by a service (decision 2026-11-24): `NAME-firmware` holds a service of
/// the distribution's `init` (its own shape: an OpenRC script, a systemd unit)
/// that mounts each declared vendor partition read-only under /run, and the links `/lib/firmware/DESTINATION/LINK` to
/// the declared files on it (links, because the root is still read-only when the service runs), so the kernel's
/// loader finds them. FIRST_INSTALL is the distribution's `[package] first_install`: the service is switched on then only. No vendor file is ever in a package. None when the layer declares no source.
pub fn firmware_service(
    layer: &Layer,
    init: &dyn InitSystem,
    first_install: Option<FirstInstall>,
) -> Option<PackageSpec> {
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
    let service = init.early_service(
        name,
        &format!("{name}-firmware"),
        &script,
        &format!("{name}: link the phone's vendor firmware for the kernel's loader"),
        mechanism::first_install_guard(first_install),
    );
    Some(PackageSpec {
        arch: None,
        name: format!("{name}-firmware"),
        description: format!("{name}: the phone's vendor firmware, linked from its partitions"),
        depends: service.depends,
        items: [
            text(script.clone(), firmware_script(name), 0o755),
            text(format!("/etc/{name}-firmware/sources"), table, 0o644),
            text(service.path, service.body, service.mode),
        ]
        .into_iter()
        .chain(links)
        .collect(),
        post_install: Some(service.post_install),
    })
}

/// The script behind the service: each line of `/etc/NAME-firmware/sources` is `PARTITION ORIGIN DESTINATION FILE LINK`;
/// the partition (by its partlabel) is mounted once under /run/NAME-firmware so that not one sector of it changes
/// (`mounts::FILESYSTEMS`: the device read-only first, then the options of its filesystem; one not known there is not
/// mounted), and each declared file is checked to be on it. The links themselves are in the package
/// (`/lib/firmware/DESTINATION/LINK` to the file under /run), because the root is still read-only when the service runs.
/// A partition that does not mount, or a file it lacks, is named and ends the run (exit 1) after every other partition
/// is mounted. `OSFACT_FW_ROOT` is a prefix for the tests.
fn firmware_script(name: &str) -> String {
    let filesystems: String = FILESYSTEMS
        .iter()
        .map(|fs| format!("            {}) opts={} ;;\n", fs.name, fs.options()))
        .collect();
    format!(
        r#"#!/bin/sh
# {name}: mounts the phone's vendor partitions read-only for the firmware links of its package (generated by osfact)
# Nothing is copied: the links in /lib/firmware point into these mounts.
set -eu
root=${{OSFACT_FW_ROOT:-}}
mnt=$root/run/{name}-firmware
failed=0
while read -r part origin dest file link; do
    if ! mountpoint -q "$mnt/$part"; then
        dev=$root/dev/disk/by-partlabel/$part
        # The device read-only first: with `ro,noload` alone ext4 still cleans up orphans, and f2fs recovers them.
        if ! blockdev --setro "$dev"; then
            echo "{name}: cannot mount partition $part: it cannot be set read-only" >&2
            failed=1
            continue
        fi
        type=$(blkid "$dev" | sed -n 's/.*[: ]TYPE="\([^"]*\)".*/\1/p')
        case $type in
{filesystems}            *)
                echo "{name}: cannot mount partition $part: no mount of a '$type' filesystem is known to write nothing" >&2
                failed=1
                continue
                ;;
        esac
        mkdir -p "$mnt/$part"
        if ! mount -t "$type" -o "$opts" "$dev" "$mnt/$part"; then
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
