// SPDX-License-Identifier: MIT OR Apache-2.0
//! The proof of item osfact-composition-unknown-distribution-refused: `osfact check --device` refuses a
//! `[[composition]]` whose distribution is none osfact knows, naming it and the known ones. Before, a misspelled
//! distribution dropped its table without a word (pack keeps only the table of the image's distribution), and the
//! device's proven runs with it. The test starts from a device.toml and runs the command.
//!
//! Where each expected value comes from (a check names its source):
//! the misspelling `debain` and the refusal naming it and the known distributions: the item's proof text (docs backlog
//!   osfact-composition-unknown-distribution-refused, left by lab-tools #727);
//! the known distributions alpine, archlinux, debian and fedora: the folders of osfact/distributions/, each by the
//!   `[distro] name` of its distribution.toml (read here from the folder, not typed);
//! a distribution of one's own, given with --distro, is known too: osfact's design, section 4 ("each tree given to
//!   osfact, --device, --distro, --commons") - a distribution is a tree given, not only one osfact carries;
//! the declaration: osfact's walleye fixture, tests/fixtures/google-walleye/device.toml.

mod common;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Output;

const WALLEYE: &str = include_str!("fixtures/google-walleye/device.toml");

/// A device folder whose device.toml is walleye's fixture with one table of DISTRIBUTION.
fn device_composing(scratch: &str, distribution: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("osfact-{scratch}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("scratch");
    let table = format!(
        "\n[[composition]]\ndistribution = \"{distribution}\"\n\n[[composition.part]]\nname = \"health/suite\"\nrun = \"26\"\n"
    );
    fs::write(dir.join("device.toml"), format!("{WALLEYE}{table}")).expect("device.toml");
    dir.join("device.toml")
}

fn check(device: &Path, distro: Option<&Path>) -> Output {
    let mut command = std::process::Command::new(env!("CARGO_BIN_EXE_osfact"));
    command.args(["check", "--device"]).arg(device);
    if let Some(distro) = distro {
        command.arg("--distro").arg(distro);
    }
    command.output().expect("osfact runs")
}

/// The names of the folders of osfact/distributions/.
fn folders() -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(common::manifest().join("distributions"))
        .expect("distributions/")
        .map(|e| e.expect("entry").file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

#[test]
fn a_composition_of_a_distribution_osfact_does_not_know_is_refused_naming_it_and_the_known_ones() {
    let device = device_composing("unknown-distribution", "debain");
    let o = check(&device, None);
    let said = String::from_utf8_lossy(&o.stderr).into_owned();
    assert!(
        !o.status.success(),
        "check passed: {}",
        String::from_utf8_lossy(&o.stdout)
    );
    assert!(said.contains("debain"), "{said}");
    assert!(said.contains("device.toml"), "{said}");
    for known in folders() {
        assert!(said.contains(&known), "{known} is not named: {said}");
    }
}

#[test]
fn a_composition_of_a_distribution_osfact_carries_passes() {
    for known in folders() {
        let device = device_composing(&format!("known-{known}"), &known);
        let o = check(&device, None);
        assert!(
            o.status.success(),
            "{known}: {}",
            String::from_utf8_lossy(&o.stderr)
        );
    }
}

#[test]
fn osfact_carries_every_folder_of_distributions_under_the_name_its_file_gives() {
    let mut carried: Vec<&str> = osfact::distro::carried()
        .iter()
        .map(|p| p.distro.name.as_str())
        .collect();
    carried.sort_unstable();
    assert_eq!(carried, folders());
    for name in folders() {
        let text = fs::read_to_string(common::distribution_file(&name)).expect("reads");
        let profile = osfact::distro::read(&text).expect("a distribution file");
        assert_eq!(profile.distro.name, name);
    }
}

#[test]
fn a_composition_of_the_distribution_given_with_distro_is_known() {
    let device = device_composing("own-distribution", "ours");
    let own = device.with_file_name("distribution.toml");
    let alpine = fs::read_to_string(common::alpine_file()).expect("alpine");
    let ours = alpine.replacen("name = \"alpine\"", "name = \"ours\"", 1);
    assert_ne!(ours, alpine);
    fs::write(&own, ours).expect("distribution.toml");
    let o = check(&device, Some(&own));
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let o = check(&device, None);
    let said = String::from_utf8_lossy(&o.stderr).into_owned();
    assert!(!o.status.success() && said.contains("ours"), "{said}");
}
