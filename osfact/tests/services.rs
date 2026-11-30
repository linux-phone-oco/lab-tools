// SPDX-License-Identifier: MIT OR Apache-2.0
//! The proof of item alpine-test-root-runs-its-services (its part for the packages Alpine has): a root made without
//! running the packages' install scripts gets each service the profile enables in its runlevel, as the link
//! `rc-update add` would make, and the profile enables only services whose init script a package ships.
//!
//! Where each expected value comes from (a check names its source):
//! tests/fixtures/apk/init-scripts: the init scripts of the Alpine v3.24 aarch64 packages, `tar tz` of each, 2026-11-29;
//! the runlevel folders (etc/runlevels/{boot,default,sysinit,...}, empty in a root built without scripts): the captured
//!   apk database tests/fixtures/apk/installed (alpine-base/openrc, 2026-11-28); the link's shape (RUNLEVEL/NAME ->
//!   /etc/init.d/NAME): what OpenRC's `rc-update add NAME RUNLEVEL` makes (its man page rc-update(8));
//! the profile: tests/fixtures/distros/alpine.toml (its `[[enable]]` tables).

use osfact::distro;
use osfact::root_links::{enable, Enable};
use std::path::{Path, PathBuf};

const PROFILE: &str = include_str!("fixtures/distros/alpine.toml");
const SCRIPTS: &str = include_str!("fixtures/apk/init-scripts");

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("osfact-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("dir");
    dir
}

#[test]
fn every_service_the_profile_enables_is_a_link_in_its_runlevel_to_its_init_script() {
    let tree = scratch("enable");
    let profile = distro::read(PROFILE).expect("profile");
    assert!(!profile.enable.is_empty(), "the profile enables no service");
    for e in &profile.enable {
        enable(&tree, e).expect("enabled");
        let link = std::fs::read_link(tree.join(&e.path)).expect("a link");
        assert_eq!(link, Path::new(&e.target), "{}", e.path);
    }
    for name in [
        "sshd",
        "udev",
        "udev-trigger",
        "dbus",
        "modemmanager",
        "rmtfs",
        "tqftpserv",
        "neard",
    ] {
        assert!(
            profile
                .enable
                .iter()
                .any(|e| e.path.ends_with(&format!("/{name}"))),
            "{name} is not enabled"
        );
    }
    let _ = std::fs::remove_dir_all(&tree);
}

#[test]
fn the_profile_enables_only_what_a_package_ships() {
    let profile = distro::read(PROFILE).expect("profile");
    for e in &profile.enable {
        let script = e.target.trim_start_matches('/');
        assert!(
            SCRIPTS.lines().any(|l| l == script),
            "{} is not an init script of any captured package",
            e.target
        );
    }
}

#[test]
fn an_enable_that_leaves_the_root_is_refused_naming_it() {
    let tree = scratch("enable-escape");
    let bad = Enable {
        path: "../escape".into(),
        target: "/etc/init.d/x".into(),
    };
    let refused = enable(&tree, &bad).expect_err("leaves the root");
    assert!(refused.contains("../escape"), "{refused}");
    let _ = std::fs::remove_dir_all(&tree);
}

#[test]
fn a_second_enable_changes_nothing_and_a_different_path_there_is_refused() {
    let tree = scratch("enable-twice");
    let spec = Enable {
        path: "etc/runlevels/default/sshd".into(),
        target: "/etc/init.d/sshd".into(),
    };
    assert!(enable(&tree, &spec).expect("first"));
    assert!(!enable(&tree, &spec).expect("second"));
    let other = Enable {
        target: "/etc/init.d/other".into(),
        ..spec.clone()
    };
    let refused = enable(&tree, &other).expect_err("wired elsewhere");
    assert!(refused.contains("etc/runlevels/default/sshd"), "{refused}");
    let _ = std::fs::remove_dir_all(&tree);
}

#[test]
fn an_enable_through_a_link_that_leaves_the_root_is_refused() {
    let tree = scratch("enable-parent");
    std::fs::create_dir_all(tree.join("etc")).expect("etc");
    std::os::unix::fs::symlink("/usr", tree.join("etc/runlevels")).expect("link");
    let spec = Enable {
        path: "etc/runlevels/default/sshd".into(),
        target: "/etc/init.d/sshd".into(),
    };
    let refused = enable(&tree, &spec).expect_err("leaves the root");
    assert!(refused.contains("leaves the root"), "{refused}");
    let _ = std::fs::remove_dir_all(&tree);
}
