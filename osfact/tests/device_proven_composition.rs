// SPDX-License-Identifier: MIT OR Apache-2.0
//! The proof of item osfact-device-proven-composition: a device's declaration lists the parts an image of one
//! distribution takes, each with the run that proved it on that device, commons parts included; composing the image
//! gives each part its run. The test starts from a device.toml, not from a hand-written plan.
//!
//! Where each expected value comes from (a check names its source):
//! the runs 26 and 29, the parts health/suite and console/readable, "unproven" for a part with no run, and the refusal
//!   of a part no tree holds: the item's proof text (docs backlog osfact-device-proven-composition, from google-walleye-lab
//!   #1792, research walleye-osfact-cannot-name-a-commons-parts-run);
//! the two commons parts: lab-tools' own parts/health/suite.toml and parts/console/readable.toml (the commons the
//!   tree ships), and parts/qcom/modem-userland.toml for the part with no run;
//! the distribution a table is for: osfact's design, section 1 ("image ... named DISTRIBUTION@DEVICE"): a table of
//!   another distribution is not this image's;
//! a value set twice is refused naming both: osfact/src/compose.rs's own rule (its module comment).

mod common;

use osfact::declaration;
use osfact::pack::{self, ImageRequest};
use std::fs;
use std::path::{Path, PathBuf};

const WALLEYE: &str = include_str!("fixtures/google-walleye/device.toml");

/// The proof's declaration: walleye's fixture with the table of the alpine image.
const ALPINE_IMAGE: &str = "
[[composition]]
distribution = \"alpine\"

[[composition.part]]
name = \"health/suite\"
run = \"26\"

[[composition.part]]
name = \"console/readable\"
run = \"29\"

[[composition.part]]
name = \"qcom/modem-userland\"
";

fn scratch(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("osfact-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).expect("scratch");
    d
}

/// A device folder whose device.toml is walleye's fixture and `extra`.
fn device_with(name: &str, extra: &str) -> PathBuf {
    let dir = scratch(name);
    fs::write(dir.join("device.toml"), format!("{WALLEYE}{extra}")).expect("device.toml");
    dir.join("device.toml")
}

/// lab-tools' own commons: its `parts/`, the one the tree ships.
fn commons() -> PathBuf {
    common::manifest().join("..")
}

fn compose(device: &Path, distro: PathBuf) -> Result<osfact::compose::Image, String> {
    pack::compose_image(&ImageRequest {
        device_file: device.to_path_buf(),
        distro_file: distro,
        commons: Some(commons()),
        with: Vec::new(),
    })
}

fn run_of(image: &osfact::compose::Image, part: &str) -> Option<Option<String>> {
    image
        .proving
        .iter()
        .find(|(n, _)| n == part)
        .map(|(_, r)| r.clone())
}

#[test]
fn each_part_of_the_declared_image_has_the_run_the_declaration_gives() {
    let device = device_with("proven-runs", ALPINE_IMAGE);
    let image = compose(&device, common::alpine_file()).expect("composes");
    assert_eq!(run_of(&image, "health/suite"), Some(Some("26".into())));
    assert_eq!(run_of(&image, "console/readable"), Some(Some("29".into())));
}

#[test]
fn a_declared_part_with_no_run_is_unproven() {
    let device = device_with("proven-unproven", ALPINE_IMAGE);
    let image = compose(&device, common::alpine_file()).expect("composes");
    assert_eq!(run_of(&image, "qcom/modem-userland"), Some(None));
    let text = pack::composition_text("tag", &image.proving).expect("text");
    assert!(
        text.contains("part qcom/modem-userland unproven\n"),
        "{text}"
    );
    assert!(text.contains("part health/suite 26\n"), "{text}");
}

#[test]
fn a_part_the_declaration_names_that_no_tree_holds_is_refused_naming_it() {
    let device = device_with(
        "proven-no-tree",
        "\n[[composition]]\ndistribution = \"alpine\"\n\n[[composition.part]]\nname = \"no/such-part\"\nrun = \"1\"\n",
    );
    let e = compose(&device, common::alpine_file()).unwrap_err();
    assert!(e.contains("no/such-part"), "{e}");
}

#[test]
fn another_distributions_table_is_not_this_images() {
    let device = device_with("proven-other-distro", ALPINE_IMAGE);
    let image = compose(&device, common::distribution_file("debian")).expect("composes");
    assert_eq!(run_of(&image, "health/suite"), None);
}

#[test]
fn a_run_set_by_the_declaration_and_by_the_part_another_way_is_refused_naming_both() {
    let device = device_with("proven-two-ways", ALPINE_IMAGE);
    let part = scratch("proven-two-ways-part");
    let parts = part.join("parts/health");
    fs::create_dir_all(&parts).expect("dirs");
    fs::write(
        parts.join("suite.toml"),
        "for = \"a copy\"\nproven = \"7\"\n",
    )
    .expect("part");
    let e = pack::compose_image(&ImageRequest {
        device_file: device,
        distro_file: common::alpine_file(),
        commons: Some(part),
        with: Vec::new(),
    })
    .unwrap_err();
    assert!(
        e.contains("health/suite") && e.contains("26") && e.contains("7"),
        "{e}"
    );
}

#[test]
fn the_declaration_reads_the_table_and_refuses_a_misspelled_key_or_a_part_listed_twice() {
    let d = declaration::check(&format!("{WALLEYE}{ALPINE_IMAGE}")).expect("reads");
    assert_eq!(d.composition.len(), 1);
    assert_eq!(d.composition[0].distribution, "alpine");
    assert_eq!(d.composition[0].part.len(), 3);
    let e = declaration::check(&format!(
        "{WALLEYE}{}",
        ALPINE_IMAGE.replace("run = \"26\"", "runn = \"26\"")
    ))
    .unwrap_err();
    assert!(e.contains("runn"), "{e}");
    let twice =
        format!("{ALPINE_IMAGE}\n[[composition.part]]\nname = \"health/suite\"\nrun = \"26\"\n");
    let e = declaration::check(&format!("{WALLEYE}{twice}")).unwrap_err();
    assert!(e.contains("health/suite") && e.contains("twice"), "{e}");
}

#[test]
fn a_run_named_unproven_is_refused_when_the_declaration_is_read() {
    let e = declaration::check(&format!(
        "{WALLEYE}{}",
        ALPINE_IMAGE.replace("run = \"26\"", "run = \"unproven\"")
    ))
    .unwrap_err();
    assert!(e.contains("health/suite") && e.contains("unproven"), "{e}");
}
