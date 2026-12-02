// SPDX-License-Identifier: MIT OR Apache-2.0
//! An image declares the window its init reboots the phone itself after (`[images.NAME] self_reboot_window`), and
//! a run whose step bounds pass it is refused, naming the steps, before the phone is touched (decision
//! 2026-11-28-test-image-boots-its-root-by-a-real-init; item osfact-image-self-reboot-window).
//! The 170 s is walleye's `[boot] device_wait` (osfact/tests/fixtures/google-walleye/device.toml); the 180 s window
//! is the item's figure (decision 2026-11-28-test-image-boots-its-root-by-a-real-init: the init's 180 s deadman);
//! the NFC step names and bounds are made up for the test, not read from walleye's procedure.

use lpoco_manifest::Manifest;

fn manifest_with(window: &str) -> Manifest {
    Manifest::parse(&format!(
        "[device]\ncodename = \"p\"\n[images.test]\npath = \"t.img\"\n{window}"
    ))
    .unwrap()
}

fn steps(list: &[(&str, u32)]) -> Vec<(String, u32)> {
    list.iter().map(|(n, s)| (n.to_string(), *s)).collect()
}

#[test]
fn bounds_past_the_window_are_refused_naming_the_steps() {
    let m = manifest_with("self_reboot_window = 180\n");
    let image = &m.images.as_ref().unwrap().named["test"];
    let e = image
        .check_bounds(
            "test",
            &steps(&[("device_wait", 170), ("nfc_field", 30), ("nfc_read", 20)]),
        )
        .unwrap_err();
    assert!(e.contains("180 s") && e.contains("test"), "{e}");
    // the step that passes the window and the ones after it are named, the one inside it is not
    assert!(e.contains("nfc_field") && e.contains("nfc_read"), "{e}");
    assert!(!e.contains("device_wait"), "{e}");
}

#[test]
fn bounds_inside_the_window_pass() {
    let m = manifest_with("self_reboot_window = 180\n");
    let image = &m.images.as_ref().unwrap().named["test"];
    image
        .check_bounds("test", &steps(&[("device_wait", 120), ("nfc_read", 60)]))
        .unwrap();
}

#[test]
fn an_image_that_declares_no_window_is_not_known_yet_and_refuses_nothing() {
    let m = manifest_with("");
    let image = &m.images.as_ref().unwrap().named["test"];
    image
        .check_bounds("test", &steps(&[("device_wait", 9999)]))
        .unwrap();
}

#[test]
fn a_window_of_zero_is_refused_at_read() {
    let e = Manifest::parse(
        "[device]\ncodename = \"p\"\n[images.test]\npath = \"t.img\"\nself_reboot_window = 0\n",
    )
    .unwrap_err();
    assert!(e.contains("self_reboot_window"), "{e}");
}

#[test]
fn a_run_ending_exactly_at_the_window_passes_and_one_second_more_is_refused() {
    let m = manifest_with("self_reboot_window = 180\n");
    let image = &m.images.as_ref().unwrap().named["test"];
    image
        .check_bounds("test", &steps(&[("device_wait", 170), ("nfc_read", 10)]))
        .unwrap();
    let e = image
        .check_bounds("test", &steps(&[("device_wait", 170), ("nfc_read", 11)]))
        .unwrap_err();
    assert!(e.contains("nfc_read"), "{e}");
}

// Item attended-window-bounds-fit-the-image: an image names its own boot wait, below its window.

#[test]
fn an_image_declares_its_own_boot_wait_below_its_window() {
    let m = manifest_with("boot_wait = 60\nself_reboot_window = 180\n");
    let image = &m.images.as_ref().unwrap().named["test"];
    assert_eq!(image.boot_wait, Some(60));
    // not known yet: none declared
    let m = manifest_with("");
    assert_eq!(m.images.as_ref().unwrap().named["test"].boot_wait, None);
}

#[test]
fn a_boot_wait_past_the_window_or_of_zero_is_refused_at_read() {
    let e = Manifest::parse(
        "[device]\ncodename = \"p\"\n[images.test]\npath = \"t.img\"\nboot_wait = 181\nself_reboot_window = 180\n",
    )
    .unwrap_err();
    assert!(
        e.contains("boot_wait") && e.contains("self_reboot_window"),
        "{e}"
    );
    let e = Manifest::parse(
        "[device]\ncodename = \"p\"\n[images.test]\npath = \"t.img\"\nboot_wait = 0\n",
    )
    .unwrap_err();
    assert!(e.contains("boot_wait"), "{e}");
}

#[test]
fn a_boot_wait_equal_to_the_window_is_read() {
    // the edge: 180 is the item's window; 181 (the window plus one) is refused above. The 60 s of the first test is made up.
    let m = manifest_with("boot_wait = 180\nself_reboot_window = 180\n");
    assert_eq!(
        m.images.as_ref().unwrap().named["test"].boot_wait,
        Some(180)
    );
}

/// What holds the deadman is the image's own fact (item attended-ask-outlasts-boot-fallback): walleye's inits keep
/// petting while /tmp/hold exists (google-walleye-lab build/initramfs-mainline/init-late, its petter:
/// `while [ $n -lt 90 ] || [ -e /tmp/hold ]`), and its PMIC procedure sends `touch /tmp/hold` before a prompt
/// (procedures/steps/src/pmic.rs, s2_type_is_seven).
#[test]
fn an_image_declares_what_holds_its_self_reboot() {
    let m = manifest_with("self_reboot_window = 180\nself_reboot_hold = \"touch /tmp/hold\"\n");
    assert_eq!(
        m.images.as_ref().unwrap().named["test"]
            .self_reboot_hold
            .as_deref(),
        Some("touch /tmp/hold")
    );
    let m = manifest_with("self_reboot_window = 180\n");
    assert_eq!(
        m.images.as_ref().unwrap().named["test"].self_reboot_hold,
        None
    );
}

#[test]
fn a_hold_of_no_window_or_of_no_words_is_refused_at_read() {
    let e = Manifest::parse(
        "[device]\ncodename = \"p\"\n[images.test]\npath = \"t.img\"\nself_reboot_hold = \"touch /tmp/hold\"\n",
    )
    .unwrap_err();
    assert!(
        e.contains("self_reboot_hold") && e.contains("self_reboot_window"),
        "{e}"
    );
    let e = Manifest::parse(
        "[device]\ncodename = \"p\"\n[images.test]\npath = \"t.img\"\nself_reboot_window = 180\nself_reboot_hold = \" \"\n",
    )
    .unwrap_err();
    assert!(e.contains("self_reboot_hold"), "{e}");
}
