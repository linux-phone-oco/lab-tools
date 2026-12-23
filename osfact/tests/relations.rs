//! `osfact check`: what each file refers to exists - a profile's package format, a declaration's boot format and
//! device tree, a plan's images and their sha256 - failing with the file and field named. The inputs are osfact's
//! own fixtures (alpine's profile and walleye's declaration are the ones the packs read); fedora's distribution names
//! the format `rpm`, which osfact has no adapter for yet (distributions/fedora/distribution.toml): a reference that
//! dangles, so it is the refused case.

mod common;

use osfact::plan::{plan, way_back_waits};
use osfact::relations::{declaration, profile};
use std::path::Path;

const DEVICE: &str = include_str!("fixtures/google-walleye/device.toml");
const PLAN: &str = include_str!("fixtures/plans/walleye-ram.toml");
const PARTS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/boot");

fn alpine_text() -> String {
    std::fs::read_to_string(common::alpine_file()).unwrap()
}

#[test]
fn the_fixtures_pass() {
    profile("alpine.toml", &alpine_text()).unwrap();
    declaration("device.toml", DEVICE, None).unwrap();
}

#[test]
fn a_profile_whose_package_format_osfact_has_not_is_refused_naming_file_and_field() {
    let text = std::fs::read_to_string(common::distribution_file("fedora")).unwrap();
    let e = profile("fedora.toml", &text).unwrap_err();
    assert!(
        e.contains("fedora.toml") && e.contains("distro.format") && e.contains("rpm"),
        "{e}"
    );
}

#[test]
fn a_pin_whose_sha256_is_not_a_digest_is_refused_naming_it() {
    let bad = alpine_text().replacen(
        "0a1a0682375f66a83b7b903f6e4638ccfe312547d50d336b5f2be9fc391281be",
        "0a1a",
        1,
    );
    let e = profile("alpine.toml", &bad).unwrap_err();
    assert!(
        e.contains("pin") && e.contains("sha256") && e.contains("0a1a"),
        "{e}"
    );
}

#[test]
fn a_boot_format_that_does_not_exist_is_refused() {
    let bad = DEVICE.replace("[boot]\n", "[boot]\nformat = \"nope-bootimg\"\n");
    assert_ne!(bad, DEVICE, "the fixture has a [boot] table");
    let e = declaration("device.toml", &bad, None).unwrap_err();
    assert!(
        e.contains("boot.format") && e.contains("nope-bootimg"),
        "{e}"
    );
}

#[test]
fn a_device_tree_the_parts_do_not_have_is_refused_and_one_they_have_passes() {
    let ok = DEVICE.replace(
        "qcom/msm8998-google-walleye.dtb\"   # appended",
        "appended.dtb\"   # appended",
    );
    assert_ne!(ok, DEVICE);
    declaration("device.toml", &ok, Some(Path::new(PARTS))).unwrap();
    let e = declaration("device.toml", DEVICE, Some(Path::new(PARTS))).unwrap_err();
    assert!(
        e.contains("boot.dtb") && e.contains("msm8998-google-walleye.dtb"),
        "{e}"
    );
}

#[test]
fn an_image_whose_sha256_is_not_its_files_is_refused() {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("relations-plan");
    std::fs::create_dir_all(&dir).unwrap();
    let img = dir.join("boot.img");
    let text = PLAN.replace(
        "file = \"boot.img\"",
        &format!("file = {:?}", img.to_str().unwrap()),
    );
    std::fs::write(&img, b"not the zero digest").unwrap();
    let e = plan("install.toml", &text).unwrap_err();
    assert!(
        e.contains("install.image") && e.contains("boot") && e.contains("sha256"),
        "{e}"
    );
    std::fs::remove_file(&img).unwrap();
    let e = plan("install.toml", &text).unwrap_err();
    assert!(e.contains("boot.img"), "a missing file is named: {e}");
}

// check --device refuses what pack refuses (the three refusals of src/pack.rs read_declaration, before this item
// copied there): the field is named, the file too.

#[test]
fn a_declaration_without_arch_is_refused_by_check_naming_the_field() {
    let bad = DEVICE.replace("arch = \"aarch64\"", "");
    assert_ne!(bad, DEVICE);
    let e = declaration("device.toml", &bad, None).unwrap_err();
    assert!(
        e.contains("device.toml") && e.contains("device.arch"),
        "{e}"
    );
}

/// What a plan needs is asked where [install] is said, and by the plan's side: the images need no way back.
#[test]
fn an_install_without_back_wait_is_refused_by_check_naming_the_field() {
    let bad = DEVICE.replace("back_wait = 240", "");
    assert_ne!(bad, DEVICE);
    declaration("device.toml", &bad, None).expect("its images can be made");
    let e = way_back_waits("device.toml", &bad).unwrap_err();
    assert!(
        e.contains("device.toml") && e.contains("boot.back_wait"),
        "{e}"
    );
}

#[test]
fn an_avb_footer_without_partition_size_is_refused_by_check_naming_the_field() {
    let bad = DEVICE.replace("partition_size = 33554432", "");
    assert_ne!(bad, DEVICE);
    let e = declaration("device.toml", &bad, None).unwrap_err();
    assert!(e.contains("boot.partition_size"), "{e}");
}

#[test]
fn a_declaration_without_boot_is_refused_by_check_as_pack_refuses_it() {
    let bad = DEVICE.replacen("\n[boot]\n", "\n[bootless]\n", 1);
    assert_ne!(bad, DEVICE);
    let e = declaration("device.toml", &bad, None).unwrap_err();
    assert!(e.contains("device.toml"), "{e}");
}

#[test]
fn a_boot_with_a_mistyped_value_is_refused_by_check() {
    let bad = DEVICE.replace("back_wait = 240", "back_wait = \"long\"");
    assert_ne!(bad, DEVICE);
    let e = declaration("device.toml", &bad, None).unwrap_err();
    assert!(e.contains("device.toml"), "{e}");
}
