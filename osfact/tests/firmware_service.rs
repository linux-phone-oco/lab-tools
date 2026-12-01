// SPDX-License-Identifier: MIT OR Apache-2.0
//! The firmware service and the init's preset answer, in osfact (item osfact-layer-packing-seam, stage 2c).
//!
//! Where each expected value comes from (a check names its source): the package's name, files, modes and dependency are
//! the lines of lpoco-layer's `firmware_service` before it moved (layer/src/lib.rs at origin/main 44d2e79), which
//! layer/tests/firmware_service.rs still pins byte for byte through lpoco-layer; the layer is that test's SURYA
//! fixture; the inits' answers are `initsys.rs`' own doc (OpenRC links, systemd presets).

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
    let pkg = firmware_service(&layer).expect("a source gives a package");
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
        .contains("rc-update add xiaomi-surya-firmware sysinit"));
}

#[test]
fn a_layer_with_no_source_has_no_firmware_package() {
    let layer: Layer = toml::from_str("name = \"x\"\n").unwrap();
    assert!(firmware_service(&layer).is_none());
}

#[test]
fn only_systemd_presets_units() {
    assert!(for_init("systemd").unwrap().presets_units());
    assert!(!for_init("openrc").unwrap().presets_units());
}
