// SPDX-License-Identifier: MIT OR Apache-2.0
//! Item install-lease-and-hard-limit-per-image: a boot lease is one image's (`[install.lease.IMAGE]`, osfact's
//! table, read by osfact alone), and the image it names is one this manifest declares. The two tables meet here:
//! osfact gives its leases by image (`osfact::declaration::check`), and the manifest says whether each names one of
//! its `[images.NAME]` and whether its hard limit lies past that image's own window.
//!
//! Where the values come from: google-walleye-lab's device.toml at 1e2871e1 - [images.proven-4-lease]
//! self_reboot_window = 180 (its init's petter line: --window 180 --hard-limit 900) and the lease's path
//! /run/walleye/lease, reach 90, period 30, hard_limit 900; [images.proven-4] is the same kernel with an init that
//! reads no lease.

use lpoco_manifest::Manifest;

const DEVICE: &str = r#"
[device]
codename = "google-walleye"

[images.proven-4]
path = "images-proven-4/boot-proven-4.img"
self_reboot_window = 180

[images.proven-4-lease]
path = "images-proven-4-lease/boot-proven-4-lease.img"
self_reboot_window = 180

[install.lease.proven-4-lease]
path = "/run/walleye/lease"
reach = 90
period = 30
hard_limit = 900
"#;

fn checked(text: &str) -> Result<(), String> {
    let declared = osfact::declaration::check(text).expect("osfact reads its tables");
    let leases = declared.install.expect("[install]").lease;
    Manifest::parse(text)
        .expect("the manifest reads")
        .check_leases(leases.by_image())
}

#[test]
fn a_lease_of_a_declared_image_passes() {
    checked(DEVICE).unwrap();
}

#[test]
fn a_lease_of_an_image_the_manifest_does_not_declare_is_refused_naming_it_and_the_images() {
    let e = checked(&DEVICE.replace("lease.proven-4-lease", "lease.proven-4-lesae")).unwrap_err();
    assert!(
        e.contains("proven-4-lesae") && e.contains("proven-4, proven-4-lease"),
        "{e}"
    );
}

#[test]
fn a_hard_limit_not_past_the_images_own_window_is_refused_naming_both() {
    // reach 90 is short of 180, so osfact's own check passes: only the image's window refuses it
    let e = checked(&DEVICE.replace("hard_limit = 900", "hard_limit = 180")).unwrap_err();
    assert!(
        e.contains("hard_limit 180") && e.contains("self_reboot_window 180"),
        "{e}"
    );
    checked(&DEVICE.replace("hard_limit = 900", "hard_limit = 181")).unwrap();
}

#[test]
fn an_image_that_declares_no_window_takes_any_hard_limit() {
    // 180 is refused beside the window (the test above): without the window nothing says where the boot ends
    let no_window = DEVICE.replacen("self_reboot_window = 180\n\n[install", "\n[install", 1);
    assert_ne!(no_window, DEVICE, "the fixture's window line moved");
    checked(&no_window.replace("hard_limit = 900", "hard_limit = 180")).unwrap();
}
