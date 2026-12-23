//! The device-neutral tables of a declaration - [layer] and [boot] - are typed in osfact (item
//! osfact-device-declaration, decision 2026-11-27-osfact-own-rust-in-lab-tools step 1); [[install.step]] is typed in
//! image-install (its tests/install_steps_read.rs). The text is osfact's own fixture: google-walleye's tables as
//! google-walleye-lab's device.toml carries them (its source is named in the fixture's header).

use osfact::boot::Boot;
use osfact::declaration;
use osfact::layer::{BootMethod, FirmwareMethod, Layer};
use serde::Deserialize;

const FIXTURE: &str = include_str!("fixtures/google-walleye/device.toml");

#[derive(Deserialize)]
struct Tables {
    layer: Layer,
    boot: Boot,
}

#[test]
fn the_layer_and_boot_tables_are_osfacts_types() {
    let t: Tables = toml::from_str(FIXTURE).unwrap();
    assert_eq!(t.layer.name, "google-walleye");
    assert_eq!(t.layer.boot.unwrap().method, BootMethod::AndroidBootimg);
    assert_eq!(
        t.layer.firmware.unwrap().method,
        FirmwareMethod::ExtractFromPartitions
    );
    assert_eq!(t.boot.pagesize, 4096);
    assert_eq!(t.boot.device_wait, Some(170));
    assert_eq!(t.boot.format, "android-bootimg");
}

#[test]
fn a_boot_key_that_is_not_declared_is_refused_naming_it() {
    let e = declaration::check(&FIXTURE.replace("pagesize = 4096", "pagesize = 4096\nbogus = 1"))
        .unwrap_err();
    assert!(e.contains("bogus"), "{e}");
}
