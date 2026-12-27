//! Walleye's declaration as a plan of its declared steps is made of it.

pub const FIXTURE: &str = include_str!("../fixtures/google-walleye/device.toml");

/// What walleye's declaration gains for its declared steps to be carried out: google-walleye-lab device.toml
/// [install.from_android] (as it is there) and [procedures.install-rootfs-on-the-pixel-2] stage_dir and by_name.
const TABLES: &str = r#"
[install.from_android]
probe = ["adb", "-s", "{serial}", "get-state"]
reboot = ["adb", "-s", "{serial}", "reboot", "bootloader"]
fastboot = ["fastboot", "-s", "{serial}", "getvar", "product"]
wait = 60

[install.android]
stage = "/data/local/tmp"
by_name = "/dev/block/by-name"
wait = 120
write_wait = 1800
"#;

/// The slot rule of walleye's lab, both keys: slot a is written, slot b is kept (`[procedures.promote] kept_slot`
/// as google-walleye-lab's device.toml says it). A run of a slot plan needs the target; the kept slot is a lab's own.
pub const TARGET: &str = "target_slot = \"a\"\n";
pub const KEPT: &str = "\n[procedures.promote]\nkept_slot = \"b\"\n";

/// The fixture with what the steps need, and - as walleye's own device.toml says it - `after = "way-back"`: a run
/// that went through takes the phone back to Android.
pub fn keyless() -> String {
    let (head, steps) = FIXTURE
        .split_once("[[install.step]]")
        .expect("the fixture declares steps");
    format!("{head}[install]\nafter = \"way-back\"\n\n[[install.step]]{steps}{TABLES}")
}

/// [`keyless`] with the slot rule a run needs.
pub fn declaration() -> String {
    let text = keyless().replace("[install]\n", &format!("[install]\n{TARGET}"));
    format!("{text}{KEPT}")
}
