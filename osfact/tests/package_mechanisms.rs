// SPDX-License-Identifier: MIT OR Apache-2.0
//! The proof of item osfact-layer-packing-seam, stage 2b (decision 2026-12-01-osfact-package-behaviour-names-a-mechanism):
//! what a package format does differently is a typed `[package]` key whose value names a mechanism from a closed set;
//! an unknown one is refused at read, and each mechanism is implemented once in osfact.
//!
//! Where each expected value comes from (a check names its source):
//! the mechanism of each distribution: the branches of lpoco-layer's `packages()` and `add_boot_trigger()` before this
//!   change (layer/src/lib.rs at origin/main 98f2d88: `match format { Deb => initramfs hook, Rpm => dracut conf, _ =>
//!   mkinitcpio conf }`, the `first` guard `[ -z "$2" ]` / `[ "$1" = 1 ]` / `true`, the libalpm hook, the kernel-hooks.d
//!   script, the kernel-install plugin, the apk firmware service);
//! the file bodies: the same lines of that code, which layer/tests/pack.rs and bootimg.rs pin byte for byte.

use osfact::distro::{
    self, BootTriggerKind, FirmwareKind, FirstInstall, InitramfsTool, Package as Table,
};
use osfact::mechanism::{self, Glue};
use std::path::Path;

fn table_of(name: &str) -> Table {
    let text = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("distributions")
            .join(name)
            .join("distribution.toml"),
    )
    .unwrap();
    distro::read(&text)
        .expect("the distribution file reads")
        .package
        .expect("it has a [package]")
}

fn with_package(body: &str) -> Result<Table, String> {
    let text = format!(
        "[distro]\nname = \"x\"\nformat = \"apk\"\nrelease = \"1\"\nmirror = \"https://m\"\nrepositories = []\ninit = \"openrc\"\npackages = []\n[package]\npackager = \"apk\"\n{body}"
    );
    distro::read(&text).map(|p| p.package.expect("has a [package]"))
}

#[test]
fn each_distribution_names_the_mechanisms_its_branches_were() {
    let want = [
        (
            "alpine",
            InitramfsTool::Mkinitfs,
            BootTriggerKind::KernelHooks,
            FirmwareKind::Service,
            None,
        ),
        (
            "debian",
            InitramfsTool::InitramfsTools,
            BootTriggerKind::KernelInstall,
            FirmwareKind::Extract,
            Some(FirstInstall::OldVersionEmpty),
        ),
        (
            "fedora",
            InitramfsTool::Dracut,
            BootTriggerKind::KernelInstall,
            FirmwareKind::Extract,
            Some(FirstInstall::InstallCountOne),
        ),
        (
            "archlinux",
            InitramfsTool::Mkinitcpio,
            BootTriggerKind::LibalpmHook,
            FirmwareKind::Extract,
            Some(FirstInstall::Always),
        ),
    ];
    for (name, tool, trigger, firmware, first) in want {
        let t = table_of(name);
        assert_eq!(t.initramfs.map(|i| i.tool), Some(tool), "{name} initramfs");
        assert_eq!(
            t.boot_trigger.map(|b| b.kind),
            Some(trigger),
            "{name} boot_trigger"
        );
        assert_eq!(
            t.firmware.map(|f| f.kind),
            Some(firmware),
            "{name} firmware"
        );
        assert_eq!(t.first_install, first, "{name} first_install");
    }
}

#[test]
fn an_unknown_mechanism_is_refused_at_read_naming_the_ones_known() {
    for body in [
        "[package.initramfs]\ntool = \"dracutt\"\n",
        "[package.boot_trigger]\nkind = \"dpkg-magic\"\n",
        "[package.firmware]\nkind = \"copy\"\n",
        "first_install = \"sometimes\"\n",
    ] {
        let err = with_package(body).expect_err(body);
        assert!(
            err.contains("unknown variant") && err.contains("expected"),
            "{body}: {err}"
        );
    }
}

#[test]
fn a_key_that_is_not_a_mechanism_is_refused_at_read() {
    // no free-form glue table: no shell or file bodies as data
    let err = with_package("[package.initramfs]\ntool = \"dracut\"\nbody = \"echo\"\n")
        .expect_err("a body is not a key");
    assert!(err.contains("unknown field"), "{err}");
}

fn text(glue: &Glue) -> &str {
    match &glue.item.source {
        osfact::nfpm::Source::Text(t) => t,
        other => panic!("a text item, not {other:?}"),
    }
}

#[test]
fn dracut_adds_the_drivers_in_its_own_conf() {
    let g = mechanism::initramfs(
        InitramfsTool::Dracut,
        "xiaomi-surya",
        &["ufs_qcom".into(), "phy_qcom_qmp_ufs".into()],
    );
    assert_eq!(
        g.item.dst,
        "/usr/lib/dracut/dracut.conf.d/50-xiaomi-surya.conf"
    );
    assert_eq!(text(&g), "add_drivers+=\" ufs_qcom phy_qcom_qmp_ufs \"\n");
    assert_eq!(g.item.mode, 0o644);
    assert!(g.depends.is_empty() && g.post_install.is_none());
}

#[test]
fn mkinitcpio_appends_its_modules_array() {
    let g = mechanism::initramfs(InitramfsTool::Mkinitcpio, "p", &["a".into(), "b".into()]);
    assert_eq!(g.item.dst, "/etc/mkinitcpio.conf.d/p.conf");
    assert_eq!(text(&g), "MODULES+=(a b)\n");
}

#[test]
fn initramfs_tools_writes_an_executable_hook() {
    let g = mechanism::initramfs(InitramfsTool::InitramfsTools, "p", &["a".into()]);
    assert_eq!(g.item.dst, "/usr/share/initramfs-tools/hooks/p");
    assert_eq!(g.item.mode, 0o755);
    assert!(
        text(&g).ends_with(". /usr/share/initramfs-tools/hook-functions\nmanual_add_modules a\n")
    );
}

#[test]
fn mkinitfs_globs_each_module_and_its_scriptlet_adds_the_feature_once() {
    let g = mechanism::initramfs(InitramfsTool::Mkinitfs, "p", &["ufs_qcom".into()]);
    assert_eq!(g.item.dst, "/etc/mkinitfs/features.d/p.modules");
    assert!(text(&g).starts_with("kernel/*/ufs_qcom.ko*\nkernel/*/ufs-qcom.ko*\n"));
    assert_eq!(g.depends, ["mkinitfs"]);
    assert!(g
        .post_install
        .as_deref()
        .unwrap()
        .contains("sed -i 's/^features=\"\\(.*\\)\"$/features=\"\\1 p\"/' \"$conf\""));
}

#[test]
fn the_first_install_guards_are_the_ones_the_formats_run_scripts_with() {
    assert_eq!(mechanism::first_install_guard(None), "true");
    assert_eq!(
        mechanism::first_install_guard(Some(FirstInstall::Always)),
        "true"
    );
    assert_eq!(
        mechanism::first_install_guard(Some(FirstInstall::OldVersionEmpty)),
        "[ -z \"$2\" ]"
    );
    assert_eq!(
        mechanism::first_install_guard(Some(FirstInstall::InstallCountOne)),
        "[ \"$1\" = 1 ]"
    );
}

#[test]
fn a_boot_trigger_is_the_script_and_the_hook_that_calls_it() {
    let script = "/usr/libexec/p-bootimg";
    let hook = mechanism::boot_trigger(BootTriggerKind::LibalpmHook, "p", script, "BODY");
    assert_eq!(hook.len(), 2);
    assert_eq!(hook[0].dst, script);
    assert_eq!(hook[1].dst, "/usr/share/libalpm/hooks/95-p-bootimg.hook");
    let kernel_hooks = mechanism::boot_trigger(BootTriggerKind::KernelHooks, "p", script, "BODY");
    assert_eq!(kernel_hooks[1].dst, "/etc/kernel-hooks.d/95-p-bootimg");
    let install = mechanism::boot_trigger(BootTriggerKind::KernelInstall, "p", script, "BODY");
    assert_eq!(
        install[1].dst,
        "/usr/lib/kernel/install.d/95-p-bootimg.install"
    );
    for items in [hook, kernel_hooks, install] {
        assert_eq!(items[0].mode, 0o755);
    }
}
