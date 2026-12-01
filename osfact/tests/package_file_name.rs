// SPDX-License-Identifier: MIT OR Apache-2.0
//! Stage 2b of item osfact-layer-packing-seam (decision 2026-12-01-osfact-package-behaviour-names-a-mechanism, (a)):
//! the file a package is written to is a template of the distribution's `[package]` table, not a branch on the format.
//!
//! Where each expected value comes from (a check names its source): the four names are those layer/tests/pack.rs
//! asserts at lines 427-440 (`linux-x` version `1`, arm64: `linux-x_1_arm64.deb`, `linux-x-1-1.aarch64.rpm`,
//! `linux-x-1-1-aarch64.pkg.tar.zst`, `linux-x-1-r0.apk`) and, for a package of no architecture, the forms lpoco-layer
//! wrote before this change (layer/src/lib.rs `file_name_for` at lab-tools 031ab27: `_all.deb`, `.noarch.rpm`,
//! `-any.pkg.tar.zst`); the release `0` of an apk is that file's `APK_RELEASE`.

use osfact::distro;
use std::path::Path;

fn distribution(name: &str) -> distro::Package {
    let text = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join(format!("distributions/{name}/distribution.toml")),
    )
    .unwrap();
    distro::read(&text)
        .expect("the distribution file reads")
        .package
        .expect("it has a [package] table")
}

#[test]
fn each_distribution_names_the_file_of_a_package_for_one_architecture() {
    for (dist, want) in [
        ("debian", "linux-x_1_arm64.deb"),
        ("fedora", "linux-x-1-1.aarch64.rpm"),
        ("archlinux", "linux-x-1-1-aarch64.pkg.tar.zst"),
        ("alpine", "linux-x-1-r0.apk"),
    ] {
        assert_eq!(
            distribution(dist)
                .file_name("linux-x", "1", Some("arm64"))
                .unwrap(),
            want,
            "{dist}"
        );
    }
}

#[test]
fn each_distribution_names_the_file_of_a_package_of_no_architecture() {
    for (dist, want) in [
        ("debian", "p_2_all.deb"),
        ("fedora", "p-2-1.noarch.rpm"),
        ("archlinux", "p-2-1-any.pkg.tar.zst"),
        ("alpine", "p-2-r0.apk"),
    ] {
        assert_eq!(
            distribution(dist).file_name("p", "2", None).unwrap(),
            want,
            "{dist}"
        );
    }
}

#[test]
fn the_release_an_apk_says_to_nfpm_is_the_one_in_its_file_name() {
    assert_eq!(distribution("alpine").release.as_deref(), Some("0"));
    assert_eq!(distribution("debian").release, None);
}

fn read_table(body: &str) -> Result<distro::Profile, String> {
    distro::read(&format!(
        "[distro]\nname = \"x\"\nformat = \"apk\"\nrelease = \"1\"\nmirror = \"https://m\"\nrepositories = []\ninit = \"openrc\"\npackages = []\n{body}"
    ))
}

#[test]
fn a_file_name_form_that_names_an_unknown_placeholder_or_lacks_the_name_is_refused_at_read() {
    for (form, word) in [
        ("{name}-{version}-{bogus}.x", "{bogus}"),
        ("{version}.x", "{name}"),
        ("{name}.x", "{version}"),
    ] {
        let e = read_table(&format!(
            "[package]\npackager = \"x\"\nfile_name = \"{form}\"\n"
        ))
        .unwrap_err();
        assert!(e.contains(word), "{form}: {e}");
    }
}

#[test]
fn a_form_that_names_a_release_the_table_does_not_carry_is_refused_at_read() {
    let e =
        read_table("[package]\npackager = \"x\"\nfile_name = \"{name}-{version}-{release}.x\"\n")
            .unwrap_err();
    assert!(e.contains("release"), "{e}");
}

#[test]
fn a_table_with_no_file_name_form_says_so_when_asked_for_a_file() {
    let p = read_table("[package]\npackager = \"x\"\n")
        .unwrap()
        .package
        .unwrap();
    assert!(p
        .file_name("n", "1", None)
        .unwrap_err()
        .contains("file_name"));
}

// Source of the rules below: the decision 2026-12-01-osfact-package-behaviour-names-a-mechanism ((a): a template with
// {placeholders}, checked at read) and the review of this change (a value is not read as a word again; a name is one file).

#[test]
fn a_stray_or_unclosed_brace_is_refused_at_read() {
    for form in [
        "{name}-{version}}.x",
        "{name}-{version}{",
        "{name}-{version}{arch",
    ] {
        let e = read_table(&format!(
            "[package]\npackager = \"x\"\nfile_name = \"{form}\"\n"
        ))
        .unwrap_err();
        assert!(e.contains("brace"), "{form}: {e}");
    }
}

#[test]
fn a_value_that_looks_like_a_word_is_written_as_it_is() {
    let p = distribution("debian");
    assert_eq!(
        p.file_name("a{arch}", "1{name}", None).unwrap(),
        "a{arch}_1{name}_all.deb"
    );
}

#[test]
fn a_file_name_or_architecture_word_that_leaves_its_folder_is_refused_at_read() {
    for body in [
        "[package]\npackager = \"x\"\nfile_name = \"../{name}-{version}\"\n",
        "[package]\npackager = \"x\"\nfile_name = \"{name}-{version}-{arch}\"\n[package.arch]\nindependent = \"a/b\"\n",
    ] {
        assert!(read_table(body).is_err(), "{body}");
    }
}
