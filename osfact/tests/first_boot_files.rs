//! A root is packed without the files each device makes for itself (ssh host keys), so something must make them: seen
//! missing 2026-12-23, when a Debian root first started in a virtual machine and ssh failed for want of a key.
//!
//! Where each expected value comes from (a check names its source):
//! the unit asks for a first boot: openssh-server 1:10.0p1 of trixie, usr/lib/systemd/system/sshd-keygen.service,
//!   `ConditionFirstBoot=yes`; an empty machine id is no first boot: machine-id(5), "First boot semantics";
//! an empty assignment takes every condition of the unit back, and all that follow must hold: systemd.unit(5),
//!   "Conditions and Asserts".

mod common;

use osfact::compose;
use osfact::distro::{self, Profile};
use std::fs;

const DROP_IN: &str = "etc/systemd/system/sshd-keygen.service.d/50-osfact.conf";
fn shipped(name: &str) -> Profile {
    let text = fs::read_to_string(common::distribution_file(name)).expect("shipped");
    distro::read(&text).expect("reads")
}

#[test]
fn the_service_that_makes_the_host_keys_runs_where_none_is_there() {
    let profile = shipped("debian");
    let taken_out = profile.distro.made_at_first_boot.clone();
    assert!(taken_out.contains(&"etc/ssh/ssh_host_ed25519_key".to_string()));
    let image = compose::image(profile, &[], &[]).expect("composes");
    let file = image.profile.file.iter().find(|f| f.path == DROP_IN);
    let content = &file.expect("the drop-in").content;
    let mut lines = content.lines();
    assert_eq!(lines.next(), Some("[Unit]"));
    // first, or it would take back what stands before it
    assert_eq!(lines.next(), Some("ConditionFirstBoot="));
    let asked: Vec<&str> = lines.collect();
    let every: Vec<String> = taken_out
        .iter()
        .map(|file| format!("ConditionPathExists=!/{file}"))
        .collect();
    assert_eq!(asked, every, "each file taken out is asked for");
}

/// OpenRC's sshd script makes its keys itself; a distribution that names no service gets no file.
#[test]
fn a_root_whose_services_make_their_own_files_is_given_nothing() {
    let image = compose::image(shipped("alpine"), &[], &[]).expect("composes");
    assert!(image.profile.file.is_empty(), "{:?}", image.profile.file);
}

/// Whatever a distribution of that init says: no file of another init is written into its root.
#[test]
fn an_init_whose_scripts_ask_by_themselves_needs_no_file() {
    let mut profile = shipped("alpine");
    profile.distro.made_at_first_boot = vec!["etc/ssh/ssh_host_rsa_key".into()];
    profile.distro.made_at_first_boot_by = Some("sshd".into());
    let image = compose::image(profile, &[], &[]).expect("composes");
    assert!(image.profile.file.is_empty(), "{:?}", image.profile.file);
}

#[test]
fn a_part_with_a_file_of_its_own_at_that_place_is_refused_naming_both() {
    let dir = common::packing::scratch("first-boot");
    fs::create_dir_all(dir.join("parts")).expect("parts");
    let part = format!("for = \"x\"\n[[file]]\npath = \"{DROP_IN}\"\ncontent = \"\"\n");
    fs::write(dir.join("parts/own.toml"), part).expect("a part");
    let loaded = osfact::tree::load(&osfact::tree::Roots {
        device: Some(dir.clone()),
        distro: None,
        commons: None,
    })
    .expect("reads");
    let refused = compose::image(shipped("debian"), &loaded, &["own".into()])
        .expect_err("two ways")
        .join("\n");
    assert!(
        refused.contains("part own") && refused.contains("the distribution"),
        "{refused}"
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_service_named_for_no_file_is_refused() {
    let text = fs::read_to_string(common::distribution_file("debian")).expect("shipped");
    let from = text.find("made_at_first_boot = [").expect("the files");
    let to = text.find("made_at_first_boot_by").expect("the service");
    let refused = distro::read(&format!("{}{}", &text[..from], &text[to..])).expect_err("no file");
    assert!(refused.contains("sshd-keygen"), "{refused}");
}
