// SPDX-License-Identifier: MIT OR Apache-2.0
//! The proof of item osfact-layer-packing-seam, first stage (decision
//! 2026-12-01-osfact-package-format-differences-are-data): what differs per package format is a `[package]` table
//! of the distribution file, which osfact reads and passes on; osfact's code names no format's distro.
//!
//! Where each expected value comes from (a check names its source):
//! the dependency forms: lpoco-layer's tests, layer/tests/pack.rs lines 174-175 (`tqftpserv (>= 1.2)` in a deb,
//!   `tqftpserv >= 1.2` in an rpm) and 201 (`a (>> 1)`, `c (<< 2)`, `d (<= 3)`, `e (= 4)` in a deb), and the form
//!   `NAME<op>VERSION` its code writes for apk and archlinux (layer/src/lib.rs `dependency`);
//! the bootimg tools and export targets: layer/src/lib.rs `bootimg_package` deps and `EXPORT_TARGETS`;
//! the distribution: distributions/alpine/distribution.toml.

use osfact::distro;
use std::path::Path;

fn alpine() -> distro::Profile {
    let text = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("distributions/alpine/distribution.toml"),
    )
    .unwrap();
    distro::read(&text).expect("the shared distribution reads")
}

fn with_package(body: &str) -> distro::Package {
    let text = format!(
        "[distro]\nname = \"x\"\nformat = \"apk\"\nrelease = \"1\"\nmirror = \"https://m\"\nrepositories = []\ninit = \"openrc\"\npackages = []\n{body}"
    );
    distro::read(&text)
        .expect("reads")
        .package
        .expect("has a [package]")
}

const DEB: &str = "[package]\npackager = \"deb\"\nbootimg_tools = [\"mkbootimg\"]\n[package.dependency]\nform = \"{name} ({op} {version})\"\n[package.dependency.operators]\n\"<\" = \"<<\"\n\">\" = \">>\"\n[package.export]\ntarget = \"debian\"\nfolder = \"debian\"\n";
const RPM: &str =
    "[package]\npackager = \"rpm\"\n[package.dependency]\nform = \"{name} {op} {version}\"\n";

#[test]
fn the_shared_alpine_declares_its_package_table() {
    let p = alpine().package.expect("[package] in distribution.toml");
    assert_eq!(p.packager, "apk");
    assert_eq!(
        p.bootimg_tools,
        [
            "android-tools-mkbootimg",
            "kernel-hooks",
            "kmod",
            "mkinitfs"
        ]
    );
    assert_eq!(
        p.dependency_token("tqftpserv>=1.2").unwrap(),
        "tqftpserv>=1.2"
    );
    let e = p.export.expect("alpine's export target");
    assert_eq!((e.target.as_str(), e.folder.as_str()), ("alpine", "alpine"));
}

#[test]
fn a_debian_form_writes_the_bound_in_parentheses_and_strict_operators_doubled() {
    let p = with_package(DEB);
    for (token, want) in [
        ("tqftpserv>=1.2", "tqftpserv (>= 1.2)"),
        ("a>1", "a (>> 1)"),
        ("c<2", "c (<< 2)"),
        ("d<=3", "d (<= 3)"),
        ("e=4", "e (= 4)"),
        ("plain", "plain"),
    ] {
        assert_eq!(p.dependency_token(token).unwrap(), want, "{token}");
    }
}

#[test]
fn an_rpm_form_spaces_the_bound() {
    assert_eq!(
        with_package(RPM)
            .dependency_token("tqftpserv>=1.2")
            .unwrap(),
        "tqftpserv >= 1.2"
    );
}

#[test]
fn a_dependency_that_is_not_a_name_with_a_bound_is_refused() {
    let p = with_package(DEB);
    for bad in ["a>=", ">=1", "a=>1", "a>>1"] {
        let e = p.dependency_token(bad).unwrap_err();
        assert!(e.contains(bad), "{bad}: {e}");
    }
}

#[test]
fn a_form_that_lacks_a_placeholder_is_refused_at_read() {
    let text = "[distro]\nname = \"x\"\nformat = \"apk\"\nrelease = \"1\"\nmirror = \"https://m\"\nrepositories = []\ninit = \"openrc\"\npackages = []\n[package]\npackager = \"rpm\"\n[package.dependency]\nform = \"{name}\"\n";
    let e = distro::read(text).unwrap_err();
    assert!(e.contains("{op}") && e.contains("{version}"), "{e}");
}

#[test]
fn an_unknown_key_of_the_table_is_refused() {
    let text = "[distro]\nname = \"x\"\nformat = \"apk\"\nrelease = \"1\"\nmirror = \"https://m\"\nrepositories = []\ninit = \"openrc\"\npackages = []\n[package]\npackager = \"apk\"\nbogus = 1\n";
    assert!(distro::read(text).is_err());
}

fn read_table(body: &str) -> Result<distro::Profile, String> {
    distro::read(&format!(
        "[distro]\nname = \"x\"\nformat = \"apk\"\nrelease = \"1\"\nmirror = \"https://m\"\nrepositories = []\ninit = \"openrc\"\npackages = []\n{body}"
    ))
}

#[test]
fn an_operator_a_bound_cannot_have_is_refused_at_read() {
    let e = read_table(
        "[package]\npackager = \"deb\"\n[package.dependency.operators]\n\"<<\" = \"<\"\n",
    )
    .unwrap_err();
    assert!(e.contains("\"<<\"") && e.contains("operator"), "{e}");
}

#[test]
fn a_name_that_is_a_path_is_refused_at_read() {
    for body in [
        "[package]\npackager = \"\"\n",
        "[package]\npackager = \"deb\"\n[package.export]\ntarget = \"d\"\nfolder = \"../x\"\n",
        "[package]\npackager = \"deb\"\n[package.export]\ntarget = \"d e\"\nfolder = \"d\"\n",
    ] {
        let e = read_table(body).unwrap_err();
        assert!(e.contains("one plain name"), "{body}: {e}");
    }
}
