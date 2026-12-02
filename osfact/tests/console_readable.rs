// SPDX-License-Identifier: MIT OR Apache-2.0
//! The proof of item osfact-part-console-readable: the commons part console/readable carries the console-scale step for any
//! distribution - the packages the step and its check need, and the step's own boot service - and walleye's device parts
//! compose with it. (The step's rule is tested in ffs-acm/tests/console_scale.rs; the check on a booted root is
//! health/tests/console_readable.rs and the phone's run.)
//!
//! Where each expected value comes from (a check names its source):
//! the part's contents: docs decision 2026-12-01-console-scale-from-the-panels-own-size-at-boot ("carried by a commons osfact
//!   part console/readable (kbd, font-terminus, the step and its service)") and the item's note (libdrm-tests for the check's
//!   modetest);
//! the check's id: health/suite/checks/base/81-console-readable.sh (`say console-readable ...`);
//! kbd holds usr/sbin/setfont and font-terminus the ter-v*n fonts, libdrm-tests /usr/bin/modetest: the Alpine package index
//!   of 2026-12-01 (docs source alpine-kmscon-testing; read by hand, not asserted here) and google-walleye-lab's
//!   parts/lab/console-font.toml (at its origin/main), which this part replaces;
//! the service link and the `-openrc` subpackage: OpenRC's rc-update and Alpine's own packaging, as tests/parts.rs
//!   (the nfc part) has them;
//! the package recipe's shape: packaging/neard (its sibling) and tests/packaged_neard.rs.

mod common;

use osfact::compose;
use osfact::distro::{self, Profile};
use osfact::tree::{self, Roots};
use std::collections::BTreeSet;

/// walleye's device parts (a fixture) and the real commons: the tree lab-tools ships.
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

fn named(names: &[&str]) -> Vec<String> {
    names.iter().map(|n| n.to_string()).collect()
}

#[test]
fn walleye_composes_with_console_readable_and_gets_its_packages_service_and_check() {
    let loaded = tree::load(&roots()).expect("the commons tree loads");
    let image = compose::image(alpine(), &loaded, &named(&["display", "console/readable"]))
        .expect("composes");
    let packages: BTreeSet<_> = image.profile.distro.packages.iter().cloned().collect();
    for name in [
        "kbd",
        "font-terminus",
        "libdrm-tests",
        "lpoco-console-scale",
        "lpoco-console-scale-openrc",
    ] {
        assert!(packages.contains(name), "{name}: {packages:?}");
    }
    assert!(
        image
            .profile
            .enable
            .iter()
            .any(|e| e.path == "etc/runlevels/default/lpoco-console-scale"
                && e.target == "/etc/init.d/lpoco-console-scale"),
        "the step's service is enabled"
    );
    assert!(image.health.contains(&"console-readable".to_string()));
}

#[test]
fn console_readable_names_nothing_of_one_device_or_distribution() {
    // a commons part is for any device: it holds no device value and no file, and the shared distribution maps its names
    let text =
        std::fs::read_to_string(common::manifest().join("../parts/console/readable.toml")).unwrap();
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
            "{word} in console/readable.toml"
        );
    }
}

#[test]
fn the_step_is_packaged_beside_neard_in_the_one_repository() {
    // the recipe: packaging/console-scale, a package of the same repository as lpoco-health and neard (tests/packaged_neard.rs)
    let dir = common::manifest().join("../packaging/console-scale");
    let apkbuild = std::fs::read_to_string(dir.join("APKBUILD")).unwrap();
    assert!(apkbuild.contains("pkgname=lpoco-console-scale"));
    assert!(apkbuild.contains("subpackages=\"$pkgname-openrc\""));
    assert!(apkbuild.contains("--bin console-scale"));
    assert!(apkbuild.contains("\"$pkgdir\"/etc/init.d/lpoco-console-scale"));
    let script = std::fs::read_to_string(dir.join("lpoco-console-scale.initd")).unwrap();
    assert!(script.starts_with("#!/sbin/openrc-run\n"));
    assert!(script.contains("/usr/bin/console-scale"));
    let ours: toml::Value =
        toml::from_str(&std::fs::read_to_string(dir.join("conveyor.toml")).unwrap()).unwrap();
    let health: toml::Value = toml::from_str(
        &std::fs::read_to_string(common::manifest().join("../packaging/conveyor.toml")).unwrap(),
    )
    .unwrap();
    assert_eq!(
        ours["package"]["name"].as_str(),
        Some("lpoco-console-scale")
    );
    for key in ["key", "release", "repo", "archs"] {
        assert_eq!(ours["alpine"][key], health["alpine"][key], "alpine.{key}");
    }
}

#[test]
fn the_recipe_the_script_the_bin_and_the_workflow_agree() {
    // sources: packaging/neard and tests/packaged_neard.rs (the shape of a package of the one repository); ffs-acm/Cargo.toml
    // [[bin]] (the program's name); .github/workflows/packages.yml (the job)
    let dir = common::manifest().join("../packaging/console-scale");
    let apkbuild = std::fs::read_to_string(dir.join("APKBUILD")).unwrap();
    let ours: toml::Value =
        toml::from_str(&std::fs::read_to_string(dir.join("conveyor.toml")).unwrap()).unwrap();
    let pkgname = apkbuild
        .lines()
        .find_map(|l| l.strip_prefix("pkgname="))
        .unwrap();
    assert_eq!(ours["package"]["name"].as_str(), Some(pkgname));
    assert_eq!(
        ours["package"]["tag-prefix"].as_str(),
        Some("lpoco-ffs-acm-v")
    );
    assert_eq!(
        ours["alpine"]["apkbuild"].as_str(),
        Some("packaging/console-scale/APKBUILD")
    );
    assert!(apkbuild.lines().any(|l| l.starts_with("# Origin: ")));
    assert!(apkbuild.contains("\"$pkgdir\"/usr/bin/console-scale"));
    let cargo = std::fs::read_to_string(common::manifest().join("../ffs-acm/Cargo.toml")).unwrap();
    assert!(
        cargo.contains("name = \"console-scale\""),
        "the bin the recipe builds"
    );
    let workflow =
        std::fs::read_to_string(common::manifest().join("../.github/workflows/packages.yml"))
            .unwrap();
    assert!(workflow.contains("declaration: packaging/console-scale/conveyor.toml"));
    assert!(workflow.contains("lpoco-ffs-acm-v*) console=\"$given\""));
    assert!(workflow.contains("needs: [tag, alpine, alpine-neard]"));
}

#[test]
fn the_recipe_is_deliverable_a_real_version_and_a_sum_for_its_tarball() {
    // sources: the item lpoco-console-scale-delivered (docs); abuild's sha512sums format (packaging/neard/APKBUILD: "<128 hex>  <file>");
    // the file name is what source= expands to ($pkgname-$pkgver.tar.gz). Nothing here moves with a release.
    let apkbuild =
        std::fs::read_to_string(common::manifest().join("../packaging/console-scale/APKBUILD"))
            .unwrap();
    let var = |name: &str| {
        apkbuild
            .lines()
            .find_map(|l| l.strip_prefix(&format!("{name}=")))
            .unwrap()
            .to_string()
    };
    let (pkgname, pkgver) = (var("pkgname"), var("pkgver"));
    let parts: Vec<&str> = pkgver.split('.').collect();
    assert!(
        pkgver != "0.1.0" && parts.len() == 3 && parts.iter().all(|p| p.parse::<u32>().is_ok()),
        "a release tag's version, not the placeholder: {pkgver}"
    );
    let file = format!("{pkgname}-{pkgver}.tar.gz");
    assert!(
        var("source").starts_with("\"$pkgname-$pkgver.tar.gz::"),
        "source= names the file the sum is for"
    );
    let sum = apkbuild
        .lines()
        .find_map(|l| l.strip_suffix(&format!("  {file}")))
        .expect("sha512sums has a line for the tarball");
    assert!(
        sum.len() == 128 && sum.chars().all(|c| c.is_ascii_hexdigit()),
        "{sum}"
    );
}

fn debian() -> Profile {
    distro::read(&std::fs::read_to_string(common::distribution_file("debian")).unwrap()).unwrap()
}

#[test]
fn on_debian_the_terminus_console_fonts_come_from_the_package_trixie_holds_them_in() {
    // Source: the Debian package contents search, suite trixie, arm64, read 2026-12-02 (packages.debian.org, search
    // "Uni3-Terminus24x12"): /usr/share/consolefonts/Uni3-Terminus24x12.psf.gz is in console-setup-linux; no package of trixie
    // has font-terminus (Alpine's name) or a ter-v*n file. The font file names are the step's own test (ffs-acm/tests/console_scale.rs).
    let loaded = tree::load(&roots()).expect("the commons tree loads");
    let image = compose::image(debian(), &loaded, &named(&["display", "console/readable"]))
        .expect("composes on debian");
    let packages: BTreeSet<_> = image.profile.distro.packages.iter().cloned().collect();
    assert!(packages.contains("console-setup-linux"), "{packages:?}");
    assert!(!packages.contains("font-terminus"), "{packages:?}");
    for name in ["kbd", "libdrm-tests"] {
        assert!(packages.contains(name), "{name}: {packages:?}");
    }
}
