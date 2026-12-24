//! The proof of item shared-parts-before-hardware for the two shared parts that place files only systemd reads, which
//! live with the debian distribution (distributions/debian/parts/) and not in lab-tools' commons: they compose what
//! surya's own copies composed, but for three file names, and a lab that builds another distribution does not see them.
//!
//! Where each expected value comes from (a check names its source):
//! surya's own copies: tests/fixtures/surya-own-parts, surya-lab's parts/no-storage.toml and
//!   parts/lab/words-to-the-kernel-log.toml as they are at 66f2aa9, byte for byte;
//! the three names that differ: those two files' paths, with `surya-` taken out, as a shared part names no phone;
//! walleye's check: google-walleye-lab's tests/host/osfact-pack-env.sh at 03d1c208 gives the whole lab-tools tree as
//!   commons and its distribution is alpine, and `osfact check` composes every part alone (`compose::each`).

mod common;

use osfact::compose::{self, Image};
use osfact::distro::{self, Profile};
use osfact::tree::{self, Loaded, Roots};

const SHARED: [&str; 2] = ["no-storage", "lab/words-to-the-kernel-log"];

/// (surya's own path, the shared part's).
const RENAMED: [(&str, &str); 3] = [
    // parts/no-storage.toml
    (
        "etc/udev/rules.d/60-surya-storage-read-only.rules",
        "etc/udev/rules.d/60-storage-read-only.rules",
    ),
    // parts/lab/words-to-the-kernel-log.toml
    (
        "etc/systemd/journald.conf.d/surya-words-to-the-kernel-log.conf",
        "etc/systemd/journald.conf.d/words-to-the-kernel-log.conf",
    ),
    (
        "etc/sysctl.d/surya-words-to-the-kernel-log.conf",
        "etc/sysctl.d/words-to-the-kernel-log.conf",
    ),
];

fn reference(name: &str) -> Profile {
    let text = std::fs::read_to_string(common::distribution_file(name)).expect("a distribution");
    distro::read(&text).expect("reads")
}

/// The parts seen by a build of the distribution NAME: its own tree's, the commons', and DEVICE's.
fn seen(name: &str, device: Option<&str>) -> Vec<Loaded> {
    let distribution = common::distribution_file(name);
    tree::load(&Roots {
        device: device.map(|d| common::manifest().join("tests/fixtures").join(d)),
        distro: distribution.parent().map(Into::into),
        commons: Some(common::manifest().join("..")),
    })
    .expect("the parts read")
}

/// The two parts composed into debian, as the composed distribution is written.
fn composed(loaded: &[Loaded]) -> (Image, String) {
    let named: Vec<String> = SHARED.iter().map(|n| n.to_string()).collect();
    let image = compose::image(reference("debian"), loaded, &named).expect("composes");
    let written = distro::write(&image.profile).expect("written");
    (image, written)
}

#[test]
fn they_compose_what_surya_s_own_copies_composed_but_for_three_file_names() {
    let (own, mut own_written) = composed(&{
        // surya's copies in place of the distribution's parts: the two cannot be in one tree (a name in two is refused)
        tree::load(&Roots {
            device: Some(common::manifest().join("tests/fixtures/surya-own-parts")),
            distro: None,
            commons: None,
        })
        .expect("surya's copies read")
    });
    let (shared, shared_written) = composed(&seen("debian", None));
    assert_ne!(own_written, shared_written);
    for (old, new) in RENAMED {
        assert!(own_written.contains(old), "surya's own has no {old}");
        own_written = own_written.replace(old, new);
    }
    assert_eq!(own_written, shared_written);
    assert_eq!(own.parts, shared.parts);
    assert_eq!(own.health, shared.health);
    assert_eq!(own.kernel, shared.kernel);
    assert_eq!(own.ramdisk, shared.ramdisk);
    assert_eq!(
        own.firmware_from_partitions,
        shared.firmware_from_partitions
    );
}

#[test]
fn walleye_s_check_over_the_commons_does_not_see_them_and_passes() {
    let loaded = seen("alpine", Some("google-walleye"));
    for name in SHARED {
        assert!(!loaded.iter().any(|l| l.name.as_str() == name), "{name}");
    }
    compose::each(Some(reference("alpine")), &loaded)
        .unwrap_or_else(|refused| panic!("{refused:?}"));
}

#[test]
fn every_part_a_debian_build_sees_composes_alone() {
    let loaded = seen("debian", None);
    for name in SHARED {
        let part = loaded.iter().find(|l| l.name.as_str() == name);
        assert_eq!(part.map(|l| l.origin), Some("distribution"), "{name}");
    }
    compose::each(Some(reference("debian")), &loaded)
        .unwrap_or_else(|refused| panic!("{refused:?}"));
}
