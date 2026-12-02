// SPDX-License-Identifier: MIT OR Apache-2.0
//! The proof of item lpoco-health-apk-in-our-repository (the part half): the commons part health/suite carries the health
//! suite for any distribution - the lpoco-health package, its OpenRC script's subpackage, and the service that runs the
//! checks once after boot - and walleye's device parts compose with it. (The package's own shape is
//! tests/packaged_health_openrc.rs; the signed index listing it is the release's, read by hand from
//! https://linux-phone-oco.github.io/lab-tools/alpine/v3.24/lab-tools/aarch64/APKINDEX.tar.gz.)
//!
//! Where each expected value comes from (a check names its source):
//! the part's contents: the item's note (a commons part health/suite naming lpoco-health and lpoco-health-openrc, like
//!   console/readable) and parts/console/readable.toml, its sibling;
//! the package and the script at /etc/init.d/lpoco-health: packaging/alpine/APKBUILD (`subpackages=` and the install line);
//! the link etc/runlevels/default/lpoco-health: osfact/src/initsys.rs `Openrc` and rc-update(8), as tests/services_by_init.rs.

mod common;

use osfact::compose;
use osfact::distro::{self, Profile};
use osfact::tree::{self, Roots};

fn roots() -> Roots {
    Roots {
        device: Some(common::manifest().join("tests/fixtures/google-walleye")),
        distro: None,
        commons: Some(common::manifest().join("..")),
    }
}

fn alpine() -> Profile {
    distro::read(&std::fs::read_to_string(common::alpine_file()).unwrap()).unwrap()
}

#[test]
fn walleye_composes_with_health_suite_and_gets_the_package_its_script_and_the_service() {
    let loaded = tree::load(&roots()).expect("the commons tree loads");
    let image = compose::image(alpine(), &loaded, &["health/suite".to_string()]).expect("composes");
    let packages = &image.profile.distro.packages;
    for name in ["lpoco-health", "lpoco-health-openrc"] {
        assert!(packages.contains(&name.to_string()), "{name}: {packages:?}");
    }
    assert!(
        image
            .profile
            .enable
            .iter()
            .any(|e| e.path == "etc/runlevels/default/lpoco-health"
                && e.target == "/etc/init.d/lpoco-health"),
        "the suite's service is enabled"
    );
}

#[test]
fn health_suite_names_nothing_of_one_device_or_distribution() {
    let text =
        std::fs::read_to_string(common::manifest().join("../parts/health/suite.toml")).unwrap();
    for word in [
        "walleye",
        "alpine",
        "debian",
        "fedora",
        "archlinux",
        "postmarketos",
    ] {
        assert!(
            !text.to_lowercase().contains(word),
            "{word} in health/suite.toml"
        );
    }
}

#[test]
fn the_part_names_the_package_the_recipe_builds() {
    let apkbuild =
        std::fs::read_to_string(common::manifest().join("../packaging/alpine/APKBUILD")).unwrap();
    assert!(apkbuild.lines().any(|l| l == "pkgname=lpoco-health"));
    let part: toml::Value = toml::from_str(
        &std::fs::read_to_string(common::manifest().join("../parts/health/suite.toml")).unwrap(),
    )
    .unwrap();
    assert!(part["packages"]
        .as_array()
        .unwrap()
        .iter()
        .any(|p| p.as_str() == Some("lpoco-health")));
    assert!(part["services"]
        .as_array()
        .unwrap()
        .iter()
        .any(|p| p.as_str() == Some("lpoco-health")));
    assert!(apkbuild.contains("subpackages=\"$pkgname-openrc\""));
    assert!(
        apkbuild.contains("health/suite/lpoco-health.initd \"$pkgdir\"/etc/init.d/lpoco-health")
    );
}
