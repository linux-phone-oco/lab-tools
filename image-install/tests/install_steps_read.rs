//! The [[install.step]] tables of a declaration are typed (item osfact-device-declaration, decision
//! 2026-11-27-osfact-own-rust-in-lab-tools step 1). The text is google-walleye's tables as google-walleye-lab's
//! device.toml carries them (the fixture's header names its source).

use image_install::install_tables::{check, InstallStep};

const FIXTURE: &str = include_str!("fixtures/google-walleye/device.toml");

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
