// SPDX-License-Identifier: MIT OR Apache-2.0
//! The proof of item osfact-pack-pins-package-versions: a root says the version of every package it holds
//! (`usr/share/osfact/packages`, kept by the pack as OUT/packages), and a later pack given that file (`--pins`)
//! installs those versions and no other, so the same inputs give the same root whatever the index gained since.
//!
//! Where each expected value comes from (a check names its source):
//! the need: docs backlog osfact-pack-pins-package-versions (google-walleye-lab #1818: a repack of proven/2 differed
//!   only by lpoco-health 0.59.28 -> 0.59.31);
//! the steps of a pinned apk install (apk makes the empty database; the world is written, the base set by name; `add
//!   --virtual zz-osfact-pins NAME=VERSION...`; `del zz-osfact-pins`), that they leave the tree of the unpinned
//!   install - contents, owners, modes, links - while the index holds newer releases, that a holder read first does
//!   not (a file meets its owner's group before the script that makes it), apk's refusal of a version no index holds,
//!   and `lib/apk/db/lock`, the one file a second apk command leaves: measured 2026-12-03 with apk-tools-static
//!   3.0.9-r0, scripts run, docs research apk-installs-pinned-versions-as-the-unpinned-install-does (its captured
//!   output: research/osfact-boot-and-pack/2026-12-03/);
//! the world's form, one name a line: the world apk itself wrote in the same measure (measure-5.out, "world:");
//! the database's `P:` and `V:` lines and the versions asked of it: tests/fixtures/apk/installed (a root's
//!   lib/apk/db/installed as apk wrote it, captured for tests/verify_root.rs);
//! dpkg's `Version:` field: deb-control(5), and dpkg(1) "Package states" for `installed`;
//! the device and its kernel tag: tests/fixtures/google-walleye/device.toml.
//! The first tests run anywhere. The last builds for real (network, user namespaces, mke2fs, gzip):
//!     cargo test -p osfact --test pack_pins_versions -- --ignored

mod common;

use osfact::apk::{Apk, PINS_HOLDER};
use osfact::deb::Deb;
use osfact::pack;
use osfact::pinned::{self, PackageVersion};
use osfact::pkgformat::{InstallStep, PackageFormat, Tools};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const INSTALLED: &str = include_str!("fixtures/apk/installed");

fn fixtures() -> PathBuf {
    common::manifest().join("tests/fixtures")
}

fn scratch(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("osfact-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).expect("scratch");
    d
}

fn device() -> PathBuf {
    fixtures().join("google-walleye/device.toml")
}

fn request(distro: PathBuf, pins: Option<PathBuf>, out: &Path) -> pack::Request {
    pack::Request {
        device_file: device(),
        distro_file: distro,
        built: out.join("built"),
        commons: None,
        with: Vec::new(),
        pins,
        image: None,
        out: out.join("out"),
        size_mib: 256,
        dry_run: true,
    }
}

fn tools() -> Tools {
    Tools {
        installer: "/w/apk.static".into(),
        keys: "/w/keys".into(),
    }
}

/// The versions the captured database gives.
fn captured() -> BTreeMap<String, String> {
    Apk.installed_versions(INSTALLED)
        .expect("the captured database")
}

/// `grep -c '^P:' tests/fixtures/apk/installed`: the packages of the captured database.
const CAPTURED_PACKAGES: usize = 44;

/// The packages file a root with the captured database would carry.
fn packages_file(dir: &Path) -> PathBuf {
    let file = dir.join("packages");
    fs::write(&file, pinned::text(&captured())).expect("packages");
    file
}

#[test]
fn a_root_says_the_version_of_every_package_its_database_holds() {
    let versions = captured();
    assert_eq!(versions.len(), CAPTURED_PACKAGES);
    assert_eq!(
        versions.get("alpine-base").map(String::as_str),
        Some("3.24.4-r0")
    );
    let text = pinned::text(&versions);
    assert_eq!(text.lines().count(), CAPTURED_PACKAGES);
    assert!(
        text.lines().any(|l| l == "package alpine-base 3.24.4-r0"),
        "{text}"
    );
    let read = pinned::read(&text).expect("what the root says is read back");
    assert_eq!(read.len(), CAPTURED_PACKAGES);
    assert!(read.contains(&PackageVersion {
        name: "alpine-base".into(),
        version: "3.24.4-r0".into()
    }));
}

#[test]
fn dpkg_s_status_gives_the_version_of_each_installed_package_only() {
    let status = "Package: base-files\nStatus: install ok installed\nVersion: 13.8+deb13u1\n\n\
                  Package: gone\nStatus: deinstall ok config-files\nVersion: 1.0-1\n";
    let versions = Deb.installed_versions(status).expect("a status");
    assert_eq!(
        versions.into_iter().collect::<Vec<_>>(),
        vec![("base-files".to_string(), "13.8+deb13u1".to_string())]
    );
}

#[test]
fn a_database_that_names_a_package_without_its_version_or_twice_is_refused() {
    let err = Apk.installed_versions("P:musl\nA:aarch64\n").unwrap_err();
    assert!(err.contains("musl"), "{err}");
    let err = Apk
        .installed_versions("P:musl\nV:1\n\nP:musl\nV:2\n")
        .unwrap_err();
    assert!(err.contains("musl") && err.contains("twice"), "{err}");
    // one name installed for two machine kinds (dpkg's multiarch): two stanzas, not said as one
    let both = "Package: libc6\nStatus: install ok installed\nArchitecture: arm64\nVersion: 2.41-12\n\n\
                Package: libc6\nStatus: install ok installed\nArchitecture: armhf\nVersion: 2.41-12\n";
    let err = Deb.installed_versions(both).unwrap_err();
    assert!(err.contains("libc6"), "{err}");
    let err = Deb
        .installed_versions("Package: a\nStatus: install ok installed\n")
        .unwrap_err();
    assert!(err.contains("Version"), "{err}");
}

#[test]
fn a_packages_file_that_pins_nothing_is_refused_by_the_pack() {
    let dir = scratch("pins-empty");
    let pins = dir.join("packages");
    fs::write(&pins, "").expect("an empty file");
    let err = pack::distribution_of(&request(common::alpine_file(), Some(pins), &dir))
        .expect_err("an empty pins file would install unpinned");
    assert!(err.contains("pins no package"), "{err}");
}

#[test]
fn a_packages_file_with_a_line_that_is_not_a_package_and_its_version_is_refused() {
    for bad in [
        "package musl\n",
        "package musl 1.2.6-r3 extra\n",
        "part core 3\n",
        "package musl 1\npackage musl 2\n",
    ] {
        let err = pinned::read(bad).expect_err(bad);
        assert!(err.contains("musl") || err.contains("part core 3"), "{err}");
    }
}

#[test]
fn a_pinned_pack_installs_every_package_at_its_version_in_the_unpinned_install_s_order() {
    let dir = scratch("pins-argv");
    let pins = packages_file(&dir);
    let image = pack::distribution_of(&request(common::alpine_file(), Some(pins), &dir))
        .expect("the device composes with its pins");
    let profile = image.profile;
    assert_eq!(profile.pinned.len(), CAPTURED_PACKAGES);

    let steps = Apk
        .root_tree(&profile, &tools(), Path::new("/t"), "aarch64")
        .expect("apk installs pinned versions");
    let [InstallStep::Run(empty), InstallStep::Write { path, text }, InstallStep::Run(pin), InstallStep::Run(unpin)] =
        steps.as_slice()
    else {
        panic!("the database, the world, the pins, the holder removed: {steps:?}")
    };
    let after = |cmd: &[String], word: &str| -> Vec<String> {
        let at = cmd.iter().position(|a| a == word).expect(word);
        cmd[at + 1..].to_vec()
    };
    // apk makes the tree's database, and nothing else yet
    assert!(empty.contains(&"--initdb".to_string()), "{empty:?}");
    assert_eq!(after(empty, "add"), Vec::<String>::new());
    // the world: the base set by name, as the unpinned install asks for it - it orders the install
    assert_eq!(path, Path::new("/t/etc/apk/world"));
    assert_eq!(
        text.lines().collect::<Vec<_>>(),
        profile
            .distro
            .packages
            .iter()
            .map(String::as_str)
            .collect::<Vec<_>>()
    );
    // every pin as NAME=VERSION, hung on the holder: no pin reaches the world, and the holder is read after every name
    assert!(!pin.contains(&"--initdb".to_string()), "{pin:?}");
    let hung = after(pin, "add");
    assert_eq!(hung[..2], ["--virtual", PINS_HOLDER]);
    let mut wanted: Vec<String> = profile
        .pinned
        .iter()
        .map(|p| format!("{}={}", p.name, p.version))
        .collect();
    wanted.sort();
    assert_eq!(hung[2..], wanted[..]);
    assert!(wanted.contains(&"alpine-base=3.24.4-r0".to_string()));
    assert!(profile
        .distro
        .packages
        .iter()
        .all(|name| name.as_str() < PINS_HOLDER));
    assert_eq!(after(unpin, "del"), [PINS_HOLDER]);
    // each command is given the same tree, keys and repositories
    let upto = |c: &[String], w: &str| c[..c.iter().position(|a| a == w).expect(w)].to_vec();
    let given: Vec<String> = upto(empty, "add")
        .into_iter()
        .filter(|a| a != "--initdb")
        .collect();
    assert_eq!(upto(pin, "add"), given);
    assert_eq!(upto(unpin, "del"), given);
}

#[test]
fn a_base_package_that_sorts_after_the_holder_refuses_the_pinned_install() {
    let dir = scratch("pins-order");
    let pins = packages_file(&dir);
    let mut profile = pack::distribution_of(&request(common::alpine_file(), Some(pins), &dir))
        .expect("composes")
        .profile;
    profile.distro.packages.push("zzz-last".into());
    let err = Apk
        .root_tree(&profile, &tools(), Path::new("/t"), "aarch64")
        .expect_err("the holder would not be read last");
    assert!(
        err.contains("zzz-last") && err.contains(PINS_HOLDER),
        "{err}"
    );
}

#[test]
fn without_pins_the_install_is_the_one_command_it_was() {
    let dir = scratch("pins-none");
    let image =
        pack::distribution_of(&request(common::alpine_file(), None, &dir)).expect("composes");
    assert!(image.profile.pinned.is_empty());
    let one = common::install_command(&Apk, &image.profile, &tools(), "/t", "aarch64");
    assert!(one.contains(&"--initdb".to_string()));
    assert!(!one.iter().any(|a| a.contains('=') || a == "--virtual"));
}

#[test]
fn a_deb_distribution_refuses_pins_until_its_adapter_installs_them() {
    let dir = scratch("pins-deb");
    let pins = dir.join("packages");
    fs::write(&pins, "package base-files 13.8+deb13u1\n").expect("pins");
    let image = pack::distribution_of(&request(
        common::distribution_file("debian"),
        Some(pins),
        &dir,
    ))
    .expect("composing does not depend on the format");
    let err = Deb
        .root_tree(&image.profile, &tools(), Path::new("/t"), "aarch64")
        .expect_err("pins are not installed by guessing");
    assert!(
        err.contains("osfact-deb-pack-installs-pinned-versions"),
        "{err}"
    );
}

#[test]
fn a_root_that_does_not_hold_exactly_its_pins_is_refused_naming_each_difference() {
    let pins = pinned::read("package musl 1.2.6-r3\npackage zlib 1.4-r0\npackage gone 1-r0\n")
        .expect("pins");
    let installed = apk_says("P:musl\nV:1.2.6-r7\n\nP:zlib\nV:1.4-r0\n\nP:new\nV:2-r0\n");
    let err = pinned::held(&pins, &installed).expect_err("three differences");
    for said in ["musl 1.2.6-r7 (pinned 1.2.6-r3)", "gone 1-r0", "new 2-r0"] {
        assert!(err.contains(said), "{said} is not named: {err}");
    }
    assert!(!err.contains("zlib"), "{err}");
    let same = apk_says("P:musl\nV:1.2.6-r3\n\nP:zlib\nV:1.4-r0\n\nP:gone\nV:1-r0\n");
    pinned::held(&pins, &same).expect("the root holds its pins");
}

#[test]
fn the_pack_says_the_pins_it_was_given_and_refuses_a_file_that_is_not_one() {
    let dir = scratch("pins-said");
    let pins = packages_file(&dir);
    let run = pack_now(
        &dir.join("out"),
        &dir,
        &["--dry-run", "--pins", pins.to_str().expect("utf-8")],
    );
    let said = String::from_utf8_lossy(&run.stdout);
    assert!(
        run.status.success(),
        "{}",
        String::from_utf8_lossy(&run.stderr)
    );
    let count = CAPTURED_PACKAGES;
    assert!(
        said.contains(&format!("pins: {count} packages from {}", pins.display())),
        "{said}"
    );
    // the dry run lists the root from the distribution file as it is, and says so: its apk command is not the pinned one
    assert!(
        said.contains("the install it lists below is the unpinned one"),
        "{said}"
    );
    let missing = dir.join("none");
    let run = pack_now(
        &dir.join("out"),
        &dir,
        &["--dry-run", "--pins", missing.to_str().expect("utf-8")],
    );
    assert!(!run.status.success());
    assert!(String::from_utf8_lossy(&run.stderr).contains("none"));
}

fn sha256(file: &Path) -> String {
    let out = Command::new("sha256sum")
        .arg(file)
        .output()
        .expect("sha256sum runs");
    assert!(out.status.success(), "sha256sum {}", file.display());
    String::from_utf8_lossy(&out.stdout)
        .split_whitespace()
        .next()
        .expect("a sum")
        .to_string()
}

/// A built folder as `pack now --built` reads it (the files tests/pack_walleye.rs uses).
fn built(dir: &Path) -> PathBuf {
    let p = dir.join("built");
    fs::create_dir_all(p.join("qcom")).expect("built");
    for (from, to) in [
        ("boot/kernel", "kernel"),
        ("boot/ramdisk", "ramdisk"),
        ("boot/appended.dtb", "qcom/msm8998-google-walleye.dtb"),
    ] {
        fs::copy(fixtures().join(from), p.join(to)).expect(to);
    }
    p
}

fn pack_now(out: &Path, dir: &Path, extra: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_osfact"))
        .args(["pack", "now", "--device"])
        .arg(device())
        .arg("--distro")
        .arg(common::alpine_file())
        .arg("--built")
        .arg(built(dir))
        .arg("--out")
        .arg(out)
        .args(extra)
        .output()
        .expect("osfact runs")
}

#[test]
#[ignore = "builds for real: needs the network, user namespaces, mke2fs, gzip, sha256sum"]
fn a_pack_from_the_packages_of_an_earlier_pack_is_the_same_bytes_and_a_moved_pin_is_refused() {
    let dir = scratch("pins-real");
    let ok = |run: &Output| {
        assert!(
            run.status.success(),
            "osfact pack now failed: {}\n{}",
            String::from_utf8_lossy(&run.stderr),
            String::from_utf8_lossy(&run.stdout)
        )
    };
    let (first, second, third) = (dir.join("one"), dir.join("two"), dir.join("three"));
    ok(&pack_now(&first, &dir, &[]));
    let packages = first.join("packages");
    let text = fs::read_to_string(&packages).expect("OUT/packages of the first pack");
    assert!(text.lines().count() > 20, "{text}");

    let pins = packages.to_str().expect("utf-8");
    ok(&pack_now(&second, &dir, &["--pins", pins]));
    for image in ["rootfs.img", "root.tar.gz", "packages"] {
        assert_eq!(
            sha256(&first.join(image)),
            sha256(&second.join(image)),
            "{image} of the pinned pack is not the first pack's"
        );
    }

    // the pins are what is installed, not a note beside it: a version the index does not hold stops the pack
    let line = text
        .lines()
        .find(|l| l.starts_with("package musl "))
        .expect("musl is in every Alpine root");
    let moved = dir.join("moved");
    fs::write(&moved, text.replace(line, "package musl 0.0.1-r0")).expect("moved pins");
    let run = pack_now(&third, &dir, &["--pins", moved.to_str().expect("utf-8")]);
    assert!(!run.status.success(), "a pin no index holds was packed");
    assert!(
        String::from_utf8_lossy(&run.stderr).contains("musl"),
        "{}",
        String::from_utf8_lossy(&run.stderr)
    );
}

/// What apk's adapter reads from a database text written here.
fn apk_says(database: &str) -> BTreeMap<String, String> {
    Apk.installed_versions(database).expect("a database")
}
