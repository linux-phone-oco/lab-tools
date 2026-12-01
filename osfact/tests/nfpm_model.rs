// SPDX-License-Identifier: MIT OR Apache-2.0
//! The proof of item osfact-layer-packing-seam, second stage (decision
//! 2026-12-01-osfact-package-format-differences-are-data): the package model and its nfpm config are osfact's, and
//! what differs per format is each distribution file's `[package]` table.
//!
//! Where each expected value comes from (a check names its source):
//! the dependency forms, per format: layer/tests/pack.rs lines 174-175 (`tqftpserv (>= 1.2)` in a deb,
//!   `tqftpserv >= 1.2` in an rpm) and 201 (`a (>> 1)`, `c (<< 2)`, `d (<= 3)`, `e (= 4)` in a deb);
//! the boot-image tools and export targets: what layer/src/lib.rs held before the move (`add_boot_trigger`'s `deps`
//!   and `EXPORT_TARGETS`, in git history at lab-tools 64d1fcd);
//! the release line: layer/src/lib.rs `nfpm_yaml` before the move (apk only, `release: "0"`).

use osfact::distro;
use osfact::nfpm::{self, Entry, Item, PackageSpec, Source};
use std::path::{Path, PathBuf};

fn table(name: &str) -> distro::Package {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("distributions")
        .join(name)
        .join("distribution.toml");
    distro::read(&std::fs::read_to_string(&path).unwrap())
        .unwrap_or_else(|e| panic!("{}: {e}", path.display()))
        .package
        .unwrap_or_else(|| panic!("{} has no [package]", path.display()))
}

fn spec(depends: &[&str]) -> PackageSpec {
    PackageSpec {
        name: "x-config".into(),
        arch: None,
        description: "x".into(),
        depends: depends.iter().map(|d| d.to_string()).collect(),
        items: vec![Item {
            source: Source::Text("a\n".into()),
            dst: "/etc/x".into(),
            mode: 0o644,
            config: false,
        }],
        post_install: None,
    }
}

fn entries() -> Vec<Entry> {
    vec![Entry {
        src: PathBuf::from("/stage/x"),
        dst: "/etc/x".into(),
        mode: 0o644,
        config: false,
        tree: false,
        link: false,
    }]
}

fn yaml(dist: &str, depends: &[&str], release: Option<&str>) -> String {
    nfpm::nfpm_yaml(
        &spec(depends),
        &table(dist),
        release,
        "0.1.0",
        &entries(),
        None,
    )
    .unwrap()
}

#[test]
fn each_distribution_writes_a_bound_as_its_format_does() {
    for (dist, want) in [
        ("debian", "- tqftpserv (>= 1.2)\n"),
        ("fedora", "- tqftpserv >= 1.2\n"),
        ("archlinux", "- tqftpserv>=1.2\n"),
        ("alpine", "- tqftpserv>=1.2\n"),
    ] {
        let y = yaml(dist, &["tqftpserv>=1.2"], None);
        assert!(y.contains(want), "{dist}: {y}");
    }
}

#[test]
fn a_debian_strict_bound_is_doubled() {
    let y = yaml("debian", &["a>1", "c<2", "d<=3", "e=4"], None);
    for want in [
        "- a (>> 1)\n",
        "- c (<< 2)\n",
        "- d (<= 3)\n",
        "- e (= 4)\n",
    ] {
        assert!(y.contains(want), "{want}: {y}");
    }
}

#[test]
fn a_dependency_that_is_not_a_bound_is_refused() {
    let e = nfpm::nfpm_yaml(
        &spec(&["a>="]),
        &table("debian"),
        None,
        "0.1.0",
        &entries(),
        None,
    )
    .unwrap_err();
    assert!(e.contains("a>="), "{e}");
}

#[test]
fn the_release_is_said_only_when_given() {
    assert!(yaml("alpine", &[], Some("0")).contains("release: \"0\"\n"));
    assert!(!yaml("debian", &[], None).contains("release:"));
}

#[test]
fn each_distribution_names_its_packager_boot_tools_and_export() {
    for (dist, packager, tools, target, folder) in [
        (
            "alpine",
            "apk",
            &[
                "android-tools-mkbootimg",
                "kernel-hooks",
                "kmod",
                "mkinitfs",
            ][..],
            "alpine",
            "alpine",
        ),
        ("debian", "deb", &["mkbootimg"][..], "debian", "debian"),
        ("fedora", "rpm", &["android-tools"][..], "fedora", "fedora"),
        (
            "archlinux",
            "archlinux",
            &["android-tools", "python"][..],
            "arch",
            "arch",
        ),
    ] {
        let t = table(dist);
        assert_eq!(t.packager, packager, "{dist}");
        assert_eq!(t.bootimg_tools, tools, "{dist}");
        let e = t.export.unwrap_or_else(|| panic!("{dist}: no export"));
        assert_eq!(
            (e.target.as_str(), e.folder.as_str()),
            (target, folder),
            "{dist}"
        );
    }
}

#[test]
fn two_packages_writing_one_path_are_refused() {
    let mut other = spec(&[]);
    other.name = "x-boot".into();
    let e = nfpm::refuse_overlaps(&[spec(&[]), other]).unwrap_err();
    assert!(
        e.contains("/etc/x") && e.contains("x-config") && e.contains("x-boot"),
        "{e}"
    );
}

#[test]
fn a_table_only_distribution_is_refused_by_check_until_its_format_has_an_adapter() {
    // source: osfact/src/relations.rs: distro.format must be a format osfact has an adapter for (apk only so far)
    for dist in ["debian", "fedora", "archlinux"] {
        let text = std::fs::read_to_string(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("distributions")
                .join(dist)
                .join("distribution.toml"),
        )
        .unwrap();
        assert!(text.contains("Table-only"), "{dist} says it is table-only");
        let p = distro::read(&text).unwrap();
        assert!(
            osfact::pkgformat::for_format(&p.distro.format).is_err(),
            "{dist}"
        );
    }
}
