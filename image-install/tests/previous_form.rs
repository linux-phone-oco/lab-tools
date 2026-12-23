//! Item osfact-retired-lease-form-removed: `[install.lease]` as one lease of the whole device stays refused, whatever
//! the release is, naming the form that replaced it. And what a previous form says of itself (decision
//! 2026-12-04-a-breaking-device-toml-change-is-read-one-release-more-with-a-warning).
//!
//! Where each value comes from (a check names its source):
//! - the retired form: fixtures/previous-forms/install-lease-of-the-device.toml is google-walleye-lab's own
//!   `[install.lease]` table, captured from its device.toml at d1f5fc95 (the parent of its #1892, which renamed the
//!   table by hand): the form osfact 0.38 read, refused for good from 0.40;
//! - the rest of the declaration: tests/fixtures/google-walleye/device.toml.

use image_install::previous_form::PreviousForm;

const FIXTURE: &str = include_str!("fixtures/google-walleye/device.toml");
const RETIRED_LEASE: &str =
    include_str!("fixtures/previous-forms/install-lease-of-the-device.toml");

/// A form of no real table: no form is between two releases now, and what one says of itself is held for the next.
const A_FORM: PreviousForm = PreviousForm {
    was: "[install.old]",
    now: "[install.new]",
    refused_from: (0, 40),
};

#[test]
fn a_previous_form_is_read_until_the_release_that_refuses_it() {
    assert!(A_FORM.is_read_by((0, 39)));
    assert!(!A_FORM.is_read_by((0, 40)));
    assert!(!A_FORM.is_read_by((1, 0)));
}

#[test]
fn its_warning_names_the_form_what_replaced_it_and_the_release_that_refuses_it() {
    let said = A_FORM.warning();
    for word in ["[install.old]", "[install.new]", "image-install 0.40"] {
        assert!(said.contains(word), "no `{word}` in: {said}");
    }
}

#[test]
fn the_lease_of_the_whole_device_is_refused_naming_the_form_of_today() {
    let refusal = image_install::install_tables::check(&format!("{FIXTURE}\n{RETIRED_LEASE}"))
        .expect_err("the retired form");
    assert!(refusal.contains("[install.lease.IMAGE]"), "{refusal}");
}

#[test]
fn a_declaration_in_the_form_of_today_has_no_previous_form() {
    let today = RETIRED_LEASE.replace("[install.lease]", "[install.lease.proven-4-lease]");
    assert_ne!(today, RETIRED_LEASE, "the fixture's table line moved");
    let declared =
        image_install::install_tables::check(&format!("{FIXTURE}\n{today}")).expect("read");
    assert!(declared.previous_forms().is_empty());
}

/// A lease's own keys beside an image's table are refused naming the form of today, not as a value of the wrong kind.
#[test]
fn a_table_of_both_forms_is_refused_naming_the_form_of_today() {
    let both = format!("{RETIRED_LEASE}\n[install.lease.proven-4-lease]\npath = \"/run/walleye/lease\"\nreach = 90\nperiod = 30\nhard_limit = 900\n");
    let refusal = image_install::install_tables::check(&format!("{FIXTURE}\n{both}"))
        .expect_err("neither form");
    assert!(refusal.contains("[install.lease.IMAGE]"), "{refusal}");
}
