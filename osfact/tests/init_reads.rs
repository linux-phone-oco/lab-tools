// SPDX-License-Identifier: MIT OR Apache-2.0
//! The first relation between systems osfact is to hold as typed data instead of a host script's regex: which paths an
//! init reads. OpenRC reads `/etc/conf.d/NAME` beside `/etc/init.d/NAME` (openrc-run(8), "conf.d"); systemd reads
//! none of them (systemd.unit(5) lists its unit search path, and a service's settings are its unit and drop-ins). A part
//! is neutral (src/part.rs: "A part holds no distribution value"), so a `[[file]]` only another init reads is a part
//! that silently does nothing on this distribution - the gap google-walleye-lab tests/host/osfact-debian-profile.sh
//! (docs #1774) finds with a grep while `osfact check` says ok.
//!
//! Where each expected value comes from: the part is tests/fixtures/google-walleye/parts/lab/usb-access.toml (walleye's
//! own, captured); the distributions are the shipped distributions/debian (init = "systemd") and distributions/alpine
//! (init = "openrc"); the refusal's shape is relations.rs's `FILE: field: why`. Docs: item typed-system-relations,
//! decision 2026-12-02-system-relations-are-osfact-s-typed-model; lab-tools item osfact-check-sees-a-distribution-gap.

mod common;

use osfact::{compose, distro, tree};
use std::fs;
use std::path::{Path, PathBuf};

/// A device folder holding only walleye's lab/usb-access part, so the part is composed alone.
fn usb_access_only(distribution: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "osfact-init-reads-{distribution}-{}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("parts/lab")).expect("parts/lab");
    fs::copy(
        common::manifest().join("tests/fixtures/google-walleye/parts/lab/usb-access.toml"),
        dir.join("parts/lab/usb-access.toml"),
    )
    .expect("usb-access.toml");
    dir
}

fn compose_with(distribution: &str) -> Result<(), Vec<String>> {
    let device = usb_access_only(distribution);
    let file = common::distribution_file(distribution);
    let profile = distro::read(&fs::read_to_string(&file).unwrap()).unwrap();
    let roots = tree::Roots {
        device: Some(device),
        distro: file.parent().map(Path::to_path_buf),
        commons: None,
    };
    let loaded = tree::load(&roots).expect("the part reads");
    compose::each(Some(profile), &loaded)
}

#[test]
fn a_part_whose_files_its_init_reads_composes() {
    compose_with("alpine").expect("lab/usb-access on alpine (openrc reads etc/conf.d)");
}

#[test]
fn the_debian_gap_is_refused_naming_the_file_only_openrc_reads() {
    let refused = compose_with("debian").expect_err(
        "lab/usb-access writes etc/conf.d/dnsmasq, which systemd never reads: check must refuse it on debian",
    );
    let e = refused.join("\n");
    assert!(
        e.contains("lab/usb-access")
            && e.contains("etc/conf.d/dnsmasq")
            && e.contains("openrc")
            && e.contains("systemd"),
        "the refusal names the part, the file, the init that reads it and the distribution's init: {e}"
    );
}

/// The other direction, from systemd.unit(5) (table 1: /usr/lib/systemd/system is on the unit load path) and
/// openrc-run(8) (a service is a script in /etc/init.d): a unit a part writes is read by no one under OpenRC.
#[test]
fn a_unit_file_is_refused_where_the_init_is_openrc() {
    let device = usb_access_only("alpine-unit");
    fs::write(
        device.join("parts/lab/unit.toml"),
        "for = \"a part that writes a unit\"\n\n[[file]]\npath = \"usr/lib/systemd/system/x.service\"\ncontent = \"\"\n",
    )
    .expect("the part");
    let file = common::distribution_file("alpine");
    let profile = distro::read(&fs::read_to_string(&file).unwrap()).unwrap();
    let roots = tree::Roots {
        device: Some(device),
        distro: file.parent().map(Path::to_path_buf),
        commons: None,
    };
    let refused = compose::each(Some(profile), &tree::load(&roots).expect("the parts read"))
        .expect_err("openrc never reads a unit");
    let e = refused.join("\n");
    assert!(
        e.contains("lab/unit")
            && e.contains("usr/lib/systemd/system/x.service")
            && e.contains("only systemd reads it")
            && e.contains("openrc"),
        "{e}"
    );
    assert!(!e.contains("usb-access"), "the neutral part composes: {e}");
}
