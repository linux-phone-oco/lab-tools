//! The proof of item shared-parts-before-hardware (piece 9 of docs decision
//! 2026-12-23-one-lab-layout-and-the-flow-to-the-default), its in-tree half: the commons part `stays-as-built` keeps
//! off what a lab's own copy kept off, and each commons part composes alone into each distribution a lab builds. That a
//! lab's root stays the same with the part in place of its copy is measured on the labs, which this repository does not
//! hold.
//!
//! Where each expected value comes from (a check names its source):
//! the five timers: surya-lab's parts/stays-as-built.toml at 66f2aa9;
//! the two distributions composed: the ones the labs build (surya-lab and google-walleye-lab, their device.toml
//!   `[[composition]] distribution`);
//! a lab gives osfact the whole lab-tools tree as its commons: google-walleye-lab's tests/host/osfact-pack-env.sh at
//!   03d1c208, whose `osfact check` then composes every part alone into the lab's distribution (`compose::each`).

mod common;

use osfact::compose;
use osfact::distro::{self, Profile};
use osfact::tree::{self, Loaded, Roots};

fn commons() -> Vec<Loaded> {
    tree::load(&Roots {
        device: None,
        distro: None,
        commons: Some(common::manifest().join("..")),
    })
    .expect("the commons tree loads")
}

fn reference(name: &str) -> Profile {
    let text = std::fs::read_to_string(common::distribution_file(name)).expect("a distribution");
    distro::read(&text).expect("reads")
}

#[test]
fn stays_as_built_keeps_debians_own_timers_off() {
    let named = ["stays-as-built".to_string()];
    let image = compose::image(reference("debian"), &commons(), &named).expect("composes");
    assert_eq!(
        image.profile.service_off,
        [
            "apt-daily-upgrade.timer",
            "apt-daily.timer",
            "dpkg-db-backup.timer",
            "e2scrub_all.timer",
            "fstrim.timer",
        ]
    );
}

#[test]
fn every_commons_part_composes_alone_into_each_distribution_a_lab_builds() {
    let loaded = commons();
    for distribution in ["alpine", "debian"] {
        compose::each(Some(reference(distribution)), &loaded)
            .unwrap_or_else(|refused| panic!("{distribution}: {refused:?}"));
    }
}
