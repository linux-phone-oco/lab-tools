// SPDX-License-Identifier: MIT OR Apache-2.0
//! Item manifest-breaking-change-keeps-followers-landing: a form of device.toml that a breaking release replaced is
//! read one breaking release more, with a warning that names it, the form that replaced it and the release that
//! refuses it - and from that release on it is refused by itself.
//!
//! Where each value comes from (a check names its source):
//! - the previous form: fixtures/previous-forms/install-lease-of-the-device.toml is google-walleye-lab's own
//!   `[install.lease]` table, captured from its device.toml at d1f5fc95 (the parent of its #1892, which renamed the
//!   table by hand): the form osfact 0.38 read and 0.39.0 refused (lab-tools #771);
//! - what the previous form meant: every plan of the device carried the lease, whatever image was packed, and a
//!   pack named no image (osfact 0.38, lab-tools #767; #771's own message, "the plans packed for images whose init
//!   reads no lease carried it too");
//! - the release that refuses it, 0.40: the breaking release after 0.39, which replaced the form (the decision's
//!   "one breaking release more");
//! - the rest of the declaration: tests/fixtures/google-walleye/device.toml.

use osfact::pack::{plan_text, plan_text_for_image, Packed};
use osfact::previous_form::LEASE_OF_THE_DEVICE;

const FIXTURE: &str = include_str!("fixtures/google-walleye/device.toml");
const PREVIOUS_LEASE: &str =
    include_str!("fixtures/previous-forms/install-lease-of-the-device.toml");

/// The images of a pack that built nothing: a plan's text needs their names and sums, not their bytes.
fn packed() -> Packed {
    let image = |name: &str| (format!("/out/{name}"), "0".repeat(64));
    Packed {
        rootfs: image("rootfs.img"),
        boot: image("boot.img"),
        root: image("root.tar.gz"),
    }
}

fn declaration() -> String {
    format!("{FIXTURE}\n{PREVIOUS_LEASE}")
}

#[test]
fn a_previous_form_is_read_until_the_release_that_refuses_it() {
    assert!(LEASE_OF_THE_DEVICE.is_read_by((0, 39)));
    assert!(!LEASE_OF_THE_DEVICE.is_read_by((0, 40)));
    assert!(!LEASE_OF_THE_DEVICE.is_read_by((1, 0)));
}

#[test]
fn its_warning_names_the_form_what_replaced_it_and_the_release_that_refuses_it() {
    let said = LEASE_OF_THE_DEVICE.warning();
    for word in [
        "[install.lease]",
        "[install.lease.IMAGE]",
        "--image",
        "osfact 0.40",
    ] {
        assert!(said.contains(word), "no `{word}` in: {said}");
    }
}

/// The form is read as it was while its release has not come, and refused naming the new form from then on: the
/// test follows the crate's own version, so the release that ends the form needs no hand here.
#[test]
fn the_lease_of_the_whole_device_is_read_as_it_was_or_refused_naming_the_new_form() {
    let checked = osfact::declaration::check(&declaration());
    if !LEASE_OF_THE_DEVICE.is_read() {
        let refusal = checked.expect_err("the form's release has come");
        assert!(refusal.contains("[install.lease.IMAGE]"), "{refusal}");
        return;
    }
    let declared = checked.expect("the previous form is read");
    assert_eq!(declared.previous_forms(), [&LEASE_OF_THE_DEVICE]);
    let leases = &declared.install.as_ref().expect("[install]").lease;
    assert!(
        leases.by_image().is_empty(),
        "a lease of the whole device is no image's"
    );
    // every plan carried it, whatever image was packed, and a pack named no image
    for plan in [
        plan_text(&declaration(), &packed()),
        plan_text_for_image(&declaration(), &packed(), Some("proven-4")),
    ] {
        let plan = plan.expect("the plan is made");
        assert!(
            plan.contains("[install.lease]") && plan.contains("hard_limit = 900"),
            "{plan}"
        );
    }
}

#[test]
fn a_declaration_in_the_form_of_today_has_no_previous_form() {
    let today = PREVIOUS_LEASE.replace("[install.lease]", "[install.lease.proven-4-lease]");
    assert_ne!(today, PREVIOUS_LEASE, "the fixture's table line moved");
    let declared = osfact::declaration::check(&format!("{FIXTURE}\n{today}")).expect("read");
    assert!(declared.previous_forms().is_empty());
}

/// A previous form is checked as any lease is: a value that cannot be kept is refused, not waved through.
#[test]
fn a_previous_form_with_a_value_that_cannot_be_kept_is_still_refused() {
    if !LEASE_OF_THE_DEVICE.is_read() {
        return;
    }
    let wrong = PREVIOUS_LEASE.replace("/run/walleye/lease", "run/lease");
    assert_ne!(wrong, PREVIOUS_LEASE, "the fixture's path line moved");
    osfact::declaration::check(&format!("{FIXTURE}\n{wrong}"))
        .expect_err("a path that is not absolute");
}

/// A table of both kinds - a lease's own keys beside an image's table - is neither form: it is refused naming the
/// form of today, not as the previous form with a key it does not know.
#[test]
fn a_table_of_both_forms_is_refused_naming_the_form_of_today() {
    let both = format!("{PREVIOUS_LEASE}\n[install.lease.proven-4-lease]\npath = \"/run/walleye/lease\"\nreach = 90\nperiod = 30\nhard_limit = 900\n");
    let refusal =
        osfact::declaration::check(&format!("{FIXTURE}\n{both}")).expect_err("neither form");
    assert!(refusal.contains("[install.lease.IMAGE]"), "{refusal}");
}
