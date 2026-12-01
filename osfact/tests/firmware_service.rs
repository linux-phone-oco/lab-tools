// SPDX-License-Identifier: MIT OR Apache-2.0
//! The firmware service and the init's preset answer, in osfact (item osfact-layer-packing-seam, stage 2c).
//!
//! Where each expected value comes from (a check names its source): the package's name, files, modes and dependency are
//! the lines of lpoco-layer's `firmware_service` before it moved (layer/src/lib.rs at origin/main 44d2e79), which
//! layer/tests/firmware_service.rs still pins byte for byte through lpoco-layer; the layer is that test's SURYA
//! fixture; the inits' answers are `initsys.rs`' own doc (OpenRC links, systemd presets).

use osfact::distro::FirstInstall;
use osfact::initsys::for_init;
use osfact::layer::Layer;
use osfact::nfpm::{firmware_service, Source};

const SURYA: &str = r#"
name = "xiaomi-surya"

[firmware]
method = "extract-from-partitions"
compatible = "xiaomi,surya"

[[firmware.source]]
partition = "vendor"
origin = "firmware"
destination = "qcom/sm7150/xiaomi/surya"
files = [{ name = "a615_zap.mdt" }, { name = "wlanmdsp.mbn", rename = "wlanmdsp.otaupdate" }]
"#;

#[test]
fn the_firmware_package_has_the_service_the_table_the_script_and_a_link_per_file() {
    let layer: Layer = toml::from_str(SURYA).unwrap();
    let pkg = firmware_service(&layer, for_init("openrc").unwrap().as_ref(), None)
        .expect("a source gives a package");
    assert_eq!(pkg.name, "xiaomi-surya-firmware");
    assert_eq!(pkg.depends, vec!["openrc".to_string()]);
    let dsts: Vec<&str> = pkg.items.iter().map(|i| i.dst.as_str()).collect();
    assert_eq!(
        dsts,
        [
            "/usr/libexec/xiaomi-surya-firmware",
            "/etc/xiaomi-surya-firmware/sources",
            "/etc/init.d/xiaomi-surya-firmware",
            "/lib/firmware/qcom/sm7150/xiaomi/surya/a615_zap.mdt",
            "/lib/firmware/qcom/sm7150/xiaomi/surya/wlanmdsp.otaupdate",
        ]
    );
    let Source::Text(sources) = &pkg.items[1].source else {
        panic!("the table is text")
    };
    assert_eq!(
        sources,
        "vendor firmware qcom/sm7150/xiaomi/surya a615_zap.mdt a615_zap.mdt\nvendor firmware qcom/sm7150/xiaomi/surya wlanmdsp.mbn wlanmdsp.otaupdate\n"
    );
    assert!(pkg
        .post_install
        .unwrap()
        .contains("rc-update add xiaomi-surya-firmware sysinit || echo \"xiaomi-surya: rc-update failed; add the service to sysinit by hand\" >&2"));
}

#[test]
fn a_layer_with_no_source_has_no_firmware_package() {
    let layer: Layer = toml::from_str("name = \"x\"\n").unwrap();
    assert!(firmware_service(&layer, for_init("openrc").unwrap().as_ref(), None).is_none());
}

#[test]
fn only_systemd_presets_units() {
    assert!(for_init("systemd").unwrap().presets_units());
    assert!(!for_init("openrc").unwrap().presets_units());
}

// Source of the systemd shape: systemd.service(5) (Type=oneshot, RemainAfterExit=, ExecStart=) and systemd.special(7)
// (sysinit.target, the early-boot target a unit joins by WantedBy= in [Install]), systemd.unit(5) (DefaultDependencies=,
// After=, Before=; unit files are 0644); `systemctl enable` reads [Install]. The ordering mirrors the OpenRC script it
// replaces (need dev; before hwdrivers): after udevd, before the coldplug trigger. NOT yet proven on a booted root.
#[test]
fn under_systemd_the_service_is_a_oneshot_unit_enabled_at_install() {
    let layer: Layer = toml::from_str(SURYA).unwrap();
    let init = for_init("systemd").unwrap();
    let pkg = firmware_service(&layer, init.as_ref(), Some(FirstInstall::OldVersionEmpty))
        .expect("a source gives a package");
    assert_eq!(pkg.depends, Vec::<String>::new());
    let dsts: Vec<&str> = pkg.items.iter().map(|i| i.dst.as_str()).collect();
    assert_eq!(
        dsts,
        [
            "/usr/libexec/xiaomi-surya-firmware",
            "/etc/xiaomi-surya-firmware/sources",
            "/usr/lib/systemd/system/xiaomi-surya-firmware.service",
            "/lib/firmware/qcom/sm7150/xiaomi/surya/a615_zap.mdt",
            "/lib/firmware/qcom/sm7150/xiaomi/surya/wlanmdsp.otaupdate",
        ]
    );
    let Source::Text(unit) = &pkg.items[2].source else {
        panic!("the unit is text")
    };
    for line in [
        "Type=oneshot",
        "RemainAfterExit=yes",
        "ExecStart=/usr/libexec/xiaomi-surya-firmware",
        "WantedBy=sysinit.target",
        "DefaultDependencies=no",
        "After=systemd-udevd.service",
        "Before=systemd-udev-trigger.service sysinit.target",
    ] {
        assert!(unit.lines().any(|l| l == line), "unit lacks {line}: {unit}");
    }
    let post = pkg.post_install.unwrap();
    assert_eq!(pkg.items[2].mode, 0o644);
    // Debian policy 6.5 (the same guard the preset uses): the old version is $2, empty on a first install; an upgrade
    // keeps a service the user disabled, so no "is it enabled" test stands in for it
    assert!(post.contains("&& [ -z \"$2\" ]; then"), "{post}");
    assert!(!post.contains("is-enabled"), "{post}");
    assert!(post.contains("systemctl enable xiaomi-surya-firmware.service"));
    assert!(!post.contains("rc-update"));
}

#[test]
fn under_openrc_the_guard_the_distribution_names_is_in_the_post_install() {
    let layer: Layer = toml::from_str(SURYA).unwrap();
    let pkg = firmware_service(
        &layer,
        for_init("openrc").unwrap().as_ref(),
        Some(FirstInstall::InstallCountOne),
    )
    .unwrap();
    assert!(
        pkg.post_install.unwrap().contains("&& [ \"$1\" = 1 ] &&"),
        "the guard of install-count-one stands in the condition"
    );
}
