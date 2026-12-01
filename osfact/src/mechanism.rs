// SPDX-License-Identifier: MIT OR Apache-2.0
//! The mechanisms a distribution's `[package]` table names (decision 2026-12-01-osfact-package-behaviour-names-a-mechanism):
//! each is implemented once here, named by the tool and never by the distribution, so a new distribution that uses
//! one is a file, not code. The set is closed (the types of `distro`); a name outside it is refused when the file is
//! read. Moved here from lpoco-layer's per-format branches (item osfact-layer-packing-seam, stage 2b).

use crate::distro::{BootTriggerKind, FirstInstall, InitramfsTool};
use crate::nfpm::{Item, Source};

/// What an initramfs tool adds to a phone's boot package.
#[derive(Clone, PartialEq, Debug)]
pub struct Glue {
    /// The file that tells the tool which modules to add.
    pub item: Item,
    /// The packages the tool's file needs beside the layer's own config package.
    pub depends: Vec<String>,
    /// A script that makes the tool use the file (the tool reads it only when it is listed).
    pub post_install: Option<String>,
}

fn text(dst: String, body: String, mode: u32) -> Item {
    Item {
        source: Source::Text(body),
        dst,
        mode,
        config: false,
    }
}

/// The module list of layer `name` in the form of `tool`.
pub fn initramfs(tool: InitramfsTool, name: &str, modules: &[String]) -> Glue {
    let plain = |item| Glue {
        item,
        depends: Vec::new(),
        post_install: None,
    };
    match tool {
        InitramfsTool::InitramfsTools => plain(text(
            format!("/usr/share/initramfs-tools/hooks/{name}"),
            format!(
                "#!/bin/sh\nPREREQ=\"\"\nprereqs() {{ echo \"$PREREQ\"; }}\ncase \"$1\" in prereqs) prereqs; exit 0 ;; esac\n. /usr/share/initramfs-tools/hook-functions\n{}",
                modules
                    .iter()
                    .map(|m| format!("manual_add_modules {m}\n"))
                    .collect::<String>()
            ),
            0o755,
        )),
        InitramfsTool::Dracut => plain(text(
            format!("/usr/lib/dracut/dracut.conf.d/50-{name}.conf"),
            format!("add_drivers+=\" {} \"\n", modules.join(" ")),
            0o644,
        )),
        InitramfsTool::Mkinitcpio => plain(text(
            format!("/etc/mkinitcpio.conf.d/{name}.conf"),
            format!("MODULES+=({})\n", modules.join(" ")),
            0o644,
        )),
        // mkinitfs globs each line of features.d/*.modules against the files under /lib/modules/KERNEL (a bare name
        // matches nothing), and a feature counts only when mkinitfs.conf names it: the scriptlet adds it once and
        // keeps what the user set.
        InitramfsTool::Mkinitfs => Glue {
            item: text(
                format!("/etc/mkinitfs/features.d/{name}.modules"),
                mkinitfs_globs(modules),
                0o644,
            ),
            depends: vec!["mkinitfs".to_string()],
            post_install: Some(format!(
                "#!/bin/sh\n# mkinitfs builds a feature in only when mkinitfs.conf lists it; add {name} once\nconf=/etc/mkinitfs/mkinitfs.conf\nif [ ! -f \"$conf\" ]; then\n    echo \"{name}: no $conf; add {name} to its features by hand\" >&2\nelif grep -q '^features=\"\\([^\"]* \\)\\{{0,1\\}}{re}\\( [^\"]*\\)\\{{0,1\\}}\"$' \"$conf\"; then\n    :\nelif grep -q '^features=\"[^\"]*\"$' \"$conf\"; then\n    sed -i 's/^features=\"\\(.*\\)\"$/features=\"\\1 {name}\"/' \"$conf\"\nelse\n    echo \"{name}: no one-line features=\\\"...\\\" in $conf; add {name} to it by hand\" >&2\nfi\n",
                re = name.replace('.', "\\.")
            )),
        },
    }
}

/// The lines of an mkinitfs `features.d/*.modules` file for these module names: mkinitfs globs each line under
/// /lib/modules/KERNEL, and a module's folder is not declared, so each name (in both spellings, `-` and `_`)
/// is tried at depths 1 to 8 under kernel/ (the deepest driver in a stock kernel sits at 7; one deeper is not found);
/// a glob that matches nothing is skipped by mkinitfs.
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

/// The shell condition a package script runs its first-install work under.
pub fn first_install_guard(how: Option<FirstInstall>) -> &'static str {
    match how.unwrap_or(FirstInstall::Always) {
        FirstInstall::Always => "true",
        FirstInstall::OldVersionEmpty => "[ -z \"$2\" ]",
        FirstInstall::InstallCountOne => "[ \"$1\" = 1 ]",
    }
}

/// The items that make the boot image after a kernel install: the script (`script` is its path, `body` its text) and
/// what calls it, in the mechanism's form.
pub fn boot_trigger(kind: BootTriggerKind, name: &str, script: &str, body: &str) -> Vec<Item> {
    let mut items = vec![text(script.to_string(), body.to_string(), 0o755)];
    items.push(match kind {
        BootTriggerKind::LibalpmHook => text(
            format!("/usr/share/libalpm/hooks/95-{name}-bootimg.hook"),
            format!(
                "[Trigger]\nType = Path\nOperation = Install\nOperation = Upgrade\nTarget = usr/lib/modules/*/vmlinuz\n\n[Action]\nDescription = {name}: writing the boot image\nWhen = PostTransaction\nNeedsTargets\nExec = {script} --alpm\n"
            ),
            0o644,
        ),
        // kernel-hooks' README: scripts of /etc/kernel-hooks.d run after a kernel package is installed, upgraded or
        // removed, with <flavor> <new-version> [<old-version>]; the new version is empty when the kernel is removed
        BootTriggerKind::KernelHooks => text(
            format!("/etc/kernel-hooks.d/95-{name}-bootimg"),
            format!(
                "#!/bin/sh\n# {name}: the phone's boot image beside the kernel (generated by lpoco layer pack)\nset -eu\n[ -n \"${{2:-}}\" ] || exit 0\nflavor=$1 kver=$2-$1\n# kernel-hooks runs before kmod's and mkinitfs's triggers: the modules are not indexed and /boot/initramfs-$flavor is not made yet.\n# Index them and make the initramfs for this image here; mkinitfs's own trigger then makes /boot/initramfs-$flavor from the same inputs.\ntmp=$(mktemp -d)\ntrap 'rm -rf \"$tmp\"' EXIT\ndepmod \"$kver\"\nmkinitfs -o \"$tmp/initramfs\" \"$kver\"\n{script} \"$kver\" --kernel /boot/vmlinuz-$flavor --initrd \"$tmp/initramfs\" --dtbs boot/dtbs-$flavor --out /boot/{name}-$flavor.img\n"
            ),
            0o755,
        ),
        // kernel-install(8): $1 add|remove, $2 kernel version, $3 entry directory, $4 kernel image, $5 the initrds
        BootTriggerKind::KernelInstall => text(
            format!("/usr/lib/kernel/install.d/95-{name}-bootimg.install"),
            format!(
                "#!/bin/sh\n# {name}: the phone's boot image beside the entry's kernel (generated by lpoco layer pack)\nset -eu\n[ \"$1\" = add ] || exit 0\n# this runs after 90-loaderentry, which has copied the initrd into the entry directory and keeps only the files it knows: the image is written there\nentry=${{3:-}}\n[ -n \"$entry\" ] || {{ echo \"{name}: no entry directory (a layout other than bls)\" >&2; exit 1; }}\ninitrd=\nstaging=${{KERNEL_INSTALL_STAGING_AREA:-.}}\n# the entry's copy, then the staging area's: the name is initrd, or initrd.img-VERSION where a 55-initrd plugin links it\nfor f in \"$entry\"/initrd \"$entry\"/initrd.img-\"$2\" \"$staging\"/initrd \"$staging\"/initrd.img-\"$2\"\"${{5:-}}\"; do\n  [ -f \"$f\" ] && initrd=$f && break\ndone\n[ -f \"$initrd\" ] || {{ echo \"{name}: no initrd for $2\" >&2; exit 1; }}\nexec {script} \"$2\" --kernel \"$4\" --initrd \"$initrd\" --out \"$entry/boot.img\"\n"
            ),
            0o755,
        ),
    });
    items
}
