// SPDX-License-Identifier: MIT OR Apache-2.0
//! The proof of item osfact-file-paths-checked: a `[[file]]` path that is absolute, escapes with `..`, is empty or
//! repeats is refused when the profile (or a part) is read, naming the path.
//!
//! Where each expected value comes from (a check names its source):
//! the rule (plain names relative to the root, one owner per path): root_links.rs `inside`, which refuses the same
//!   paths when the file is placed, and the item's proof text (docs backlog, osfact-file-paths-checked);
//! the accepted profile: tests/fixtures/distros/alpine.toml and tests/fixtures/google-walleye/parts/lab/usb-access.toml,
//!   as the labs declare them today (etc/network/interfaces).

use osfact::{distro, part};

fn one(path: &str) -> String {
    format!("[[file]]\npath = {path:?}\ncontent = \"x\\n\"\n")
}

#[test]
fn a_distribution_file_path_that_leaves_the_root_is_refused_naming_it() {
    let alpine = include_str!("fixtures/distros/alpine.toml");
    for bad in ["/etc/passwd", "../outside", "etc/../../outside", ""] {
        let err = distro::read(&format!("{alpine}\n{}", one(bad))).expect_err(bad);
        assert!(err.contains(&format!("{bad:?}")), "{bad}: {err}");
    }
}

#[test]
fn a_path_repeated_in_one_profile_is_refused_naming_it() {
    let alpine = include_str!("fixtures/distros/alpine.toml");
    // alpine.toml already places etc/network/interfaces once
    let err =
        distro::read(&format!("{alpine}\n{}", one("etc/network/interfaces"))).expect_err("repeat");
    assert!(
        err.contains("etc/network/interfaces") && err.contains("twice"),
        "{err}"
    );
}

#[test]
fn a_part_file_path_is_checked_the_same_way() {
    for bad in ["/etc/passwd", "../outside"] {
        let err = part::read(&format!("for = \"x\"\n{}", one(bad))).expect_err(bad);
        assert!(err.contains(&format!("{bad:?}")), "{bad}: {err}");
    }
    let twice = format!("for = \"x\"\n{}\n{}", one("etc/a"), one("etc/a"));
    assert!(part::read(&twice).expect_err("repeat").contains("etc/a"));
}

#[test]
fn the_labs_declared_files_still_read() {
    distro::read(include_str!("fixtures/distros/alpine.toml")).expect("alpine");
    part::read(include_str!(
        "fixtures/google-walleye/parts/lab/usb-access.toml"
    ))
    .expect("usb-access");
}

#[test]
fn one_file_spelled_two_ways_is_one_path() {
    // components of etc/a, etc/./a and etc//a are the same (std::path::Path::components); review of 711a9b7
    let twice = format!("for = \"x\"\n{}\n{}", one("etc/a"), one("etc/./a"));
    assert!(part::read(&twice).expect_err("repeat").contains("twice"));
}
