//! The device-neutral tables of a declaration - [layer], [boot] and [[install.step]] - are typed in osfact
//! (item osfact-device-declaration, decision 2026-11-27-osfact-own-rust-in-lab-tools step 1). The text is osfact's
//! own fixture: google-walleye's tables as google-walleye-lab's device.toml carries them (its source is named in
//! the fixture's header).

use osfact::boot::Boot;
use osfact::declaration;
use osfact::install_tables::{check, InstallStep};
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
fn the_install_steps_are_typed_and_read_in_order() {
    let d = check(FIXTURE).unwrap();
    let step =
        |write: Option<&str>, to: Option<&str>, activate: Option<&str>, via: &str| InstallStep {
            write: write.map(str::to_string),
            to: to.map(str::to_string),
            activate: activate.map(str::to_string),
            start: None,
            hand_over: None,
            also_left_to_itself: None,
            via: via.to_string(),
        };
    assert_eq!(
        d.install.unwrap().step,
        vec![
            step(Some("rootfs"), Some("system_{other}"), None, "android-dd"),
            step(Some("boot"), Some("boot_{other}"), None, "fastboot"),
            step(None, None, Some("{other}"), "fastboot"),
        ]
    );
}

#[test]
fn a_misspelled_step_key_or_a_step_that_is_neither_a_write_nor_an_activation_is_refused() {
    let e = check(&FIXTURE.replace("via = \"android-dd\"", "vai = \"android-dd\"")).unwrap_err();
    assert!(e.contains("vai"), "{e}");
    let e =
        check(&FIXTURE.replace("write = \"rootfs\"\nto = \"system_{other}\"\n", "")).unwrap_err();
    assert!(e.contains("step 1"), "{e}");
    let e = check(&FIXTURE.replace("write = \"boot\"\n", "write = \"boot\"\nactivate = \"a\"\n"))
        .unwrap_err();
    assert!(e.contains("step 2"), "{e}");
}

#[test]
fn a_boot_key_that_is_not_declared_is_refused_naming_it() {
    let e = declaration::check(&FIXTURE.replace("pagesize = 4096", "pagesize = 4096\nbogus = 1"))
        .unwrap_err();
    assert!(e.contains("bogus"), "{e}");
}
