//! The public package `lpoco-lab-host` (packaging/arch/lpoco-lab-host): the fixed part of the host's system files,
//! built by the conveyor from its PKGBUILD alone and served from the signed repository, so it holds nothing of any
//! lab. These read the files the package is built from; `lab_host_in_arch.rs` builds and installs it.

use lpoco_host::share::{SHARE_HELPER_DST, SHARE_UNIT_DST};
use sha2::{Digest, Sha256};
use std::fs;
use std::path::PathBuf;

const DIR: &str = "packaging/arch/lpoco-lab-host";
const HELPER: &str = include_str!("../../packaging/arch/lpoco-lab-host/lpoco-share");
const UNIT: &str = include_str!("../../packaging/arch/lpoco-lab-host/lpoco-share@.service");

fn repo(rel: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .join(rel)
}

fn read(rel: &str) -> String {
    let p = repo(rel);
    fs::read_to_string(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display()))
}

fn sum(rel: &str) -> String {
    Sha256::digest(read(rel).as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// The share moved house twice and grew nowhere: each of its texts is what `prepare now` wrote before the packages
/// (captured from lab-tools 0.67.7, `tests/fixtures/today/`), the helper's folder and its line saying where it comes
/// from apart. A grant must not widen by moving.
#[test]
fn the_share_keeps_its_reach_in_the_public_package() {
    assert_eq!(
        HELPER,
        include_str!("fixtures/today/lpoco-share").replace(
            "# lpoco-share - written by `lpoco host prepare now`; edit lpoco-host, not this file.",
            "# lpoco-share - of the lpoco-lab-host package (linux-phone-oco/lab-tools, packaging/arch); edit it there."
        )
    );
    assert_eq!(
        UNIT,
        include_str!("fixtures/today/lpoco-share@.service")
            .replace("/usr/local/libexec/lpoco-share", SHARE_HELPER_DST)
    );
}

/// The host program names these two places when it says what an earlier version left beside them.
#[test]
fn the_pkgbuild_puts_the_files_where_the_host_looks_for_them() {
    let pkgbuild = read(&format!("{DIR}/PKGBUILD"));
    for line in [
        format!("install -Dm755 lpoco-share \"${{pkgdir}}{SHARE_HELPER_DST}\""),
        format!("install -Dm644 'lpoco-share@.service' \"${{pkgdir}}{SHARE_UNIT_DST}\""),
    ] {
        assert!(pkgbuild.contains(&line), "{line}: {pkgbuild}");
    }
    for line in ["pkgname=lpoco-lab-host", "arch=('any')", "license=('0BSD')"] {
        assert!(pkgbuild.lines().any(|x| x == line), "{line}: {pkgbuild}");
    }
}

/// A file is fetched from this repository at the tag the release workflow makes, which is permanent once made.
#[test]
fn the_pkgbuild_fetches_each_file_at_the_tag_the_release_makes() {
    let pkgbuild = read(&format!("{DIR}/PKGBUILD"));
    for line in [
        "_tag=\"${pkgname}-v${pkgver}-${pkgrel}\"",
        "_raw=\"https://raw.githubusercontent.com/linux-phone-oco/lab-tools/${_tag}\"",
        "source=(\"lpoco-share::${_raw}/packaging/arch/${pkgname}/lpoco-share\"",
        "        \"lpoco-share@.service::${_raw}/packaging/arch/${pkgname}/lpoco-share@.service\"",
        "        \"LICENSE::${_raw}/LICENSE\")",
    ] {
        assert!(pkgbuild.lines().any(|x| x == line), "{line}: {pkgbuild}");
    }
    let workflow = read(".github/workflows/arch-release.yml");
    assert!(
        workflow.contains("tag=\"$pkg-v$ver-$rel\""),
        "the release's tag: {workflow}"
    );
}

/// The conveyor builds from the PKGBUILD alone, fetching each file at the release's tag: the sums are the files'
/// as this tree has them, so a changed file changes the PKGBUILD and asks for a new release.
#[test]
fn the_pkgbuilds_sums_are_its_files() {
    let pkgbuild = read(&format!("{DIR}/PKGBUILD"));
    let listed: Vec<&str> = pkgbuild
        .split("sha256sums=(")
        .nth(1)
        .and_then(|t| t.split(')').next())
        .expect("sha256sums")
        .split_whitespace()
        .map(|s| s.trim_matches('\''))
        .collect();
    let files = [
        sum(&format!("{DIR}/lpoco-share")),
        sum(&format!("{DIR}/lpoco-share@.service")),
        sum("LICENSE"),
    ];
    assert_eq!(listed, files);
}

/// Nothing of a lab can be in a file that is the same for every lab: no address is written in any of them.
#[test]
fn no_file_of_the_public_package_writes_an_address() {
    for (name, text) in [("lpoco-share", HELPER), ("lpoco-share@.service", UNIT)] {
        let address = text
            .split(|c: char| !(c.is_ascii_digit() || c == '.'))
            .find(|w| w.parse::<std::net::Ipv4Addr>().is_ok());
        assert_eq!(address, None, "{name}");
    }
}
