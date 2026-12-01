// SPDX-License-Identifier: MIT OR Apache-2.0
//! Item lab-tools-apks-follow-releases: after a Release run whose commit carries a family tag, the Packages
//! workflow takes that commit's lpoco-ffs-acm-v tag too, so lpoco-console-scale's apk follows the release with no
//! hand run. The conveyor fills pkgver and the checksums from the tag (its alpine.yml sets pkgver from the tag and
//! its prefix), so the only step by hand was the choice of tag. Source of the shape: .github/workflows/packages.yml's
//! `which release?` step, where lpoco-health's tag is taken from HEAD_SHA the same way.

use std::fs;
use std::path::PathBuf;

fn read(rel: &str) -> String {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .to_path_buf();
    fs::read_to_string(root.join(rel)).unwrap_or_else(|e| panic!("{rel}: {e}"))
}

/// The lines of the `which release?` step that run on a Release run (the case's default arm).
fn release_run_arm() -> String {
    let wf = read(".github/workflows/packages.yml");
    wf.lines()
        .find(|l| l.trim_start().starts_with("*) given=\"\";"))
        .expect("packages.yml has no default arm for a Release run")
        .to_string()
}

#[test]
fn a_release_run_takes_the_console_scale_tag_on_its_commit() {
    let arm = release_run_arm();
    assert!(
        arm.contains("git tag --points-at \"$HEAD_SHA\"") && arm.contains("console="),
        "a Release run leaves console empty, so the apk lags:\n{arm}"
    );
    assert!(
        arm.contains("^lpoco-ffs-acm-v[0-9]"),
        "the console tag is not matched by its prefix:\n{arm}"
    );
}

#[test]
fn the_packaging_readme_no_longer_says_the_apk_lags() {
    let readme = read("packaging/README.md");
    assert!(
        !readme.contains("The package lags main"),
        "packaging/README.md still says the apk follows only a manual run"
    );
}
