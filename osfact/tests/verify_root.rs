// SPDX-License-Identifier: MIT OR Apache-2.0
//! The proof of item osfact-verify-root (docs decision 2026-12-02-system-relations-are-osfact-s-typed-model, point 2):
//! `osfact verify --root DIR|TARBALL` checks a built root against its composition - each package in the format's own
//! database, each service switched on in the init's own shape, each file, the os-release - and prints one
//! `pass|fail TEST COMPONENT detail` line each (the health contract's line: health/src/main.rs), failing when any fails
//! and naming the item.
//!
//! Where each expected value comes from (a check names its source):
//! tests/fixtures/roots/alpine-walleye-proven-2.tar.gz: the members verify reads of walleye's kept proven/2 root
//!   (root.tar.gz sha256 a5b245256d299f5b..., packed 2026-12-02 by osfact 0.31.0, google-walleye-lab #1782): its
//!   os-release, lib/apk/db/installed, etc/runlevels, the init scripts its runlevel links point to and the files osfact
//!   placed - taken out with `tar -x -T` and tarred again, nothing typed;
//! tests/fixtures/roots/alpine-walleye-proven-2.composition.json: `osfact compose --format json` of that root's inputs
//!   (google-walleye-lab 0bebf717 device.toml and parts/, lab-tools at tag osfact-v0.31.0 for the distribution and
//!   the commons), captured 2026-12-03;
//! tests/fixtures/roots/debian-trixie-modem.tar.gz: a `debian:trixie` container (image 9c6e381421d0, Debian 13.7)
//!   after `apt-get install --no-install-recommends` of the seven packages of tests/fixtures/composition/walleye-debian.json,
//!   captured 2026-12-03: its os-release, var/lib/dpkg/status, etc/systemd/system (the links the packages' own scripts
//!   made), the three units and the link lib -> usr/lib. It is not a root osfact built (this host has no mmdebstrap):
//!   the files osfact places and the machine id it leaves are added here as the composition and the distribution say
//!   (`debian_root`);
//! the apk database's `P:NAME` line: the captured database itself and tests/fixtures/apk/installed (2026-11-28);
//! dpkg's `Status: install ok installed` and the states that are not installed (`deinstall ok config-files`): dpkg(1),
//!   "Package states" and "Package selection states", and the captured status file;
//! a runlevel link RUNLEVEL/NAME -> /etc/init.d/NAME: rc-update(8), the captured root, tests/services.rs;
//! a preset line `enable UNIT`: systemd.preset(5); where units are: systemd.unit(5), table 1;
//! `systemctl --root is-enabled` and its words (enabled, disabled, static): systemctl(1), table "is-enabled output";
//! a preset is applied at a first boot, and an empty /etc/machine-id is not one: machine-id(5), "First boot semantics";
//!   the empty machine id of a root osfact builds for a systemd distribution: distributions/debian/distribution.toml
//!   (`per_machine`) and src/distro.rs (`per_machine_form`, empty by default);
//! os-release's `ID=`: os-release(5).

mod common;

use osfact::composition::{self, Composed};
use osfact::pkgformat;
use osfact::root_tree::RootTree;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const ALPINE_ROOT: &str = "roots/alpine-walleye-proven-2.tar.gz";
const ALPINE_COMPOSITION: &str = "roots/alpine-walleye-proven-2.composition.json";
const DEBIAN_ROOT: &str = "roots/debian-trixie-modem.tar.gz";
const DEBIAN_COMPOSITION: &str = "composition/walleye-debian.json";
/// The parts tests/fixtures/composition/walleye-debian.json was composed with (tests/composition_as_data.rs).
const DEBIAN_PARTS: &str = "core,display,modem";

fn fixture(name: &str) -> PathBuf {
    common::manifest().join("tests/fixtures").join(name)
}

fn composition_of(name: &str) -> Composed {
    composition::read(&fs::read_to_string(fixture(name)).expect("the composition")).expect("reads")
}

/// A fixture root unpacked into a folder of this test's own.
fn unpacked(tar: &str, test: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("verify-root-{test}"));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("the test's folder");
    let done = Command::new("tar")
        .arg("-xzf")
        .arg(fixture(tar))
        .arg("-C")
        .arg(&dir)
        .status()
        .expect("tar runs");
    assert!(done.success(), "{tar} unpacks");
    dir
}

/// The Debian container's capture as the root osfact would leave it: the files the composition places, and the
/// machine id empty.
fn debian_root(test: &str) -> PathBuf {
    let root = unpacked(DEBIAN_ROOT, test);
    for file in composition_of(DEBIAN_COMPOSITION).files {
        let at = root.join(&file.path);
        fs::create_dir_all(at.parent().expect("a file is in a folder")).expect("its folder");
        fs::write(at, file.content).expect("the file");
    }
    fs::write(root.join("etc/machine-id"), "").expect("the machine id");
    root
}

fn osfact(args: &[&str], paths: &[(&str, &Path)]) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_osfact"));
    command.args(args);
    for (flag, path) in paths {
        command.arg(flag).arg(path);
    }
    command.output().expect("osfact runs")
}

fn verify(root: &Path, composition: &str) -> Output {
    osfact(
        &["verify"],
        &[("--root", root), ("--composition", &fixture(composition))],
    )
}

fn lines(out: &Output) -> Vec<String> {
    String::from_utf8(out.stdout.clone())
        .expect("lines are UTF-8")
        .lines()
        .map(str::to_string)
        .collect()
}

fn fails(out: &Output) -> Vec<String> {
    lines(out)
        .into_iter()
        .filter(|l| l.starts_with("fail "))
        .collect()
}

/// The run failed, on exactly the lines given.
fn assert_fails_only(out: &Output, expected: &[&str]) {
    assert_eq!(
        out.status.code(),
        Some(2),
        "a fail fails the command: {out:?}"
    );
    assert_eq!(fails(out), expected);
    let said = String::from_utf8_lossy(&out.stderr);
    assert!(
        said.contains(&format!(
            "{} of {} answers",
            expected.len(),
            lines(out).len()
        )),
        "the count is said: {said}"
    );
}

fn host_has_systemctl() -> bool {
    Command::new("systemctl").arg("--version").output().is_ok()
}

/// TEXT without the blank-line-separated stanza that holds LINE.
fn without_stanza(text: &str, line: &str) -> String {
    let kept: Vec<&str> = text
        .split("\n\n")
        .filter(|stanza| !stanza.lines().any(|l| l == line))
        .collect();
    assert_ne!(
        kept.len(),
        text.split("\n\n").count(),
        "{line} is in the database"
    );
    kept.join("\n\n")
}

fn rewrite(file: &Path, change: impl Fn(&str) -> String) {
    let text = fs::read_to_string(file).unwrap_or_else(|e| panic!("{}: {e}", file.display()));
    fs::write(file, change(&text)).expect("written back");
}

#[test]
fn the_proven_alpine_root_passes_from_its_tarball() {
    let out = verify(&fixture(ALPINE_ROOT), ALPINE_COMPOSITION);
    assert!(out.status.success(), "{out:?}");
    let said = lines(&out);
    let composed = composition_of(ALPINE_COMPOSITION);
    // one answer for the distribution and one for each package, service and file of the composition
    assert_eq!(
        said.len(),
        1 + composed.packages.len() + composed.services.len() + composed.files.len()
    );
    assert!(said.iter().all(|l| l.starts_with("pass ")), "{said:#?}");
    for expected in [
        "pass root-os-release alpine ID=alpine in etc/os-release",
        "pass root-package dnsmasq installed, by lib/apk/db/installed",
        "pass root-service dnsmasq etc/runlevels/default/dnsmasq -> /etc/init.d/dnsmasq",
        "pass root-file etc/dnsmasq.conf in the root, its text the composition's",
    ] {
        assert!(
            said.iter().any(|l| l == expected),
            "{expected} is in {said:#?}"
        );
    }
}

#[test]
fn a_package_taken_out_of_the_apk_database_fails_naming_it() {
    let root = unpacked(ALPINE_ROOT, "apk-package");
    rewrite(&root.join("lib/apk/db/installed"), |t| {
        without_stanza(t, "P:dnsmasq")
    });
    assert_fails_only(
        &verify(&root, ALPINE_COMPOSITION),
        &["fail root-package dnsmasq not installed, by lib/apk/db/installed"],
    );
}

#[test]
fn a_runlevel_link_taken_away_fails_naming_the_service() {
    let root = unpacked(ALPINE_ROOT, "openrc-link");
    fs::remove_file(root.join("etc/runlevels/default/dnsmasq")).expect("the link");
    assert_fails_only(
        &verify(&root, ALPINE_COMPOSITION),
        &["fail root-service dnsmasq etc/runlevels/default/dnsmasq is not a link in the root"],
    );
}

#[test]
fn a_runlevel_link_to_a_script_the_root_lacks_fails_naming_the_script() {
    let root = unpacked(ALPINE_ROOT, "openrc-script");
    fs::remove_file(root.join("etc/init.d/dnsmasq")).expect("the script");
    assert_fails_only(
        &verify(&root, ALPINE_COMPOSITION),
        &["fail root-service dnsmasq etc/runlevels/default/dnsmasq points to /etc/init.d/dnsmasq, which is not in the root"],
    );
}

#[test]
fn a_file_taken_away_or_changed_fails_naming_it() {
    let root = unpacked(ALPINE_ROOT, "file");
    fs::remove_file(root.join("etc/dnsmasq.conf")).expect("the file");
    rewrite(&root.join("etc/network/interfaces"), |t| {
        format!("{t}# changed\n")
    });
    assert_fails_only(
        &verify(&root, ALPINE_COMPOSITION),
        &[
            "fail root-file etc/network/interfaces in the root, its text not the composition's",
            "fail root-file etc/dnsmasq.conf not in the root",
        ],
    );
}

#[test]
fn a_root_of_another_distribution_fails_its_os_release() {
    let root = unpacked(ALPINE_ROOT, "os-release");
    rewrite(&root.join("usr/lib/os-release"), |t| {
        t.replace("ID=alpine", "ID=other")
    });
    assert_fails_only(
        &verify(&root, ALPINE_COMPOSITION),
        &["fail root-os-release alpine etc/os-release says ID=other"],
    );
}

#[test]
fn the_debian_root_passes_composed_from_the_device_and_the_distribution() {
    let root = debian_root("deb-pass");
    let out = osfact(
        &["verify", "--with", DEBIAN_PARTS],
        &[
            ("--root", &root),
            ("--device", &fixture("google-walleye/device.toml")),
            ("--distro", &common::distribution_file("debian")),
            ("--commons", &fixture("commons")),
        ],
    );
    assert!(out.status.success(), "{out:?}");
    let said = lines(&out);
    assert!(said.iter().all(|l| l.starts_with("pass ")), "{said:#?}");
    assert!(said.contains(&"pass root-os-release debian ID=debian in etc/os-release".to_string()));
    assert!(said
        .contains(&"pass root-package modemmanager installed, by var/lib/dpkg/status".to_string()));
    // the package's own script enabled the unit (the captured link in multi-user.target.wants): systemctl, asked, says so
    let state = if host_has_systemctl() {
        "systemctl says enabled"
    } else {
        "systemctl is not on the host: its state not asked"
    };
    let expected = format!("pass root-service ModemManager 'enable ModemManager.service' in etc/systemd/system-preset/50-osfact.preset, unit usr/lib/systemd/system/ModemManager.service, {state}");
    assert!(said.contains(&expected), "{expected} is in {said:#?}");
}

#[test]
fn a_package_dpkg_holds_only_the_configuration_of_fails_naming_it() {
    let root = debian_root("deb-package");
    let status = root.join("var/lib/dpkg/status");
    let installed = "Package: rmtfs\nStatus: install ok installed\n";
    assert!(fs::read_to_string(&status).unwrap().contains(installed));
    rewrite(&status, |t| {
        t.replace(
            installed,
            "Package: rmtfs\nStatus: deinstall ok config-files\n",
        )
    });
    rewrite(&status, |t| without_stanza(t, "Package: tqftpserv"));
    assert_fails_only(
        &verify(&root, DEBIAN_COMPOSITION),
        &[
            "fail root-package rmtfs not installed, by var/lib/dpkg/status",
            "fail root-package tqftpserv not installed, by var/lib/dpkg/status",
        ],
    );
}

#[test]
fn a_preset_line_or_a_unit_taken_away_fails_naming_the_service() {
    let root = debian_root("deb-wiring");
    let preset = "etc/systemd/system-preset/50-osfact.preset";
    rewrite(&root.join(preset), |t| {
        t.replace("enable rmtfs.service\n", "")
    });
    fs::remove_file(root.join("usr/lib/systemd/system/tqftpserv.service")).expect("the unit");
    let out = verify(&root, DEBIAN_COMPOSITION);
    // the changed preset file is no longer the composition's text either: three fails
    assert_fails_only(
        &out,
        &[
            &format!("fail root-service rmtfs {preset} has no line 'enable rmtfs.service'"),
            &format!("fail root-service tqftpserv 'enable tqftpserv.service' in {preset}, but the root has no unit tqftpserv.service in etc/systemd/system, usr/local/lib/systemd/system, usr/lib/systemd/system, lib/systemd/system"),
            &format!("fail root-file {preset} in the root, its text not the composition's"),
        ],
    );
}

#[test]
fn a_unit_not_enabled_in_a_root_past_its_first_boot_fails_and_passes_before_it() {
    if !host_has_systemctl() {
        // the cross-check is asked only where the host has systemctl; without it the passing test above says so
        return;
    }
    let root = debian_root("deb-first-boot");
    fs::remove_file(root.join("etc/systemd/system/multi-user.target.wants/rmtfs.service"))
        .expect("the link the package's script made");
    assert_fails_only(
        &verify(&root, DEBIAN_COMPOSITION),
        &["fail root-service rmtfs systemctl --root is-enabled rmtfs.service says disabled and etc/machine-id is in the root, so its next boot is not a first boot and applies no preset"],
    );
    fs::remove_file(root.join("etc/machine-id")).expect("the machine id");
    let out = verify(&root, DEBIAN_COMPOSITION);
    assert!(out.status.success(), "{out:?}");
    assert!(lines(&out).contains(&"pass root-service rmtfs 'enable rmtfs.service' in etc/systemd/system-preset/50-osfact.preset, unit usr/lib/systemd/system/rmtfs.service, systemctl says disabled, the preset is applied at the first boot (etc/machine-id is absent)".to_string()), "{:#?}", lines(&out));
}

#[test]
fn a_unit_no_preset_can_switch_on_fails() {
    if !host_has_systemctl() {
        return;
    }
    let root = debian_root("deb-static");
    fs::remove_file(root.join("etc/systemd/system/multi-user.target.wants/rmtfs.service"))
        .expect("the link the package's script made");
    // the unit without its [Install] section: systemctl calls it static
    rewrite(&root.join("usr/lib/systemd/system/rmtfs.service"), |t| {
        t.replace("[Install]\nWantedBy=multi-user.target\n", "")
    });
    let failed = fails(&verify(&root, DEBIAN_COMPOSITION));
    assert_eq!(failed.len(), 1, "{failed:#?}");
    assert!(
        failed[0].starts_with(
            "fail root-service rmtfs systemctl --root is-enabled rmtfs.service says 'static'"
        ),
        "{failed:#?}"
    );
}

#[test]
fn each_format_reads_the_names_its_own_database_holds() {
    let names = |format: &str, root: &Path| {
        let format = pkgformat::for_format(format).expect("the format");
        format
            .installed(&fs::read_to_string(root.join(format.database())).expect("the database"))
            .expect("a database the format reads")
    };
    let apk = names("apk", &unpacked(ALPINE_ROOT, "apk-names"));
    // `grep -c '^P:'` of the captured database: 72
    assert_eq!(apk.len(), 72);
    assert!(apk.contains("openrc") && apk.contains("lpoco-health"));
    // a `Status:` that is not a field's start (a description's continuation line begins with a space) names no state
    // (an installed package has its `Version:`, a mandatory field of deb-control(5): the adapter reads both)
    let format = pkgformat::for_format("deb").expect("the format");
    let described = "Package: a\nStatus: deinstall ok config-files\nDescription: x\n Status: install ok installed\n\nPackage: b\nStatus: install ok installed\nVersion: 1\n";
    assert_eq!(
        format
            .installed(described)
            .expect("a status")
            .into_iter()
            .collect::<Vec<_>>(),
        ["b"]
    );
    let deb = names("deb", &unpacked(DEBIAN_ROOT, "deb-names"));
    // `grep -c '^Package:'` of the captured status: 138, every one `install ok installed`
    assert_eq!(deb.len(), 138);
    assert!(deb.contains("systemd-sysv") && deb.contains("modemmanager"));
}

#[test]
fn a_link_is_followed_inside_the_root_never_into_the_host() {
    let dir = unpacked(ALPINE_ROOT, "links");
    // the host has /etc/passwd; this slim root does not
    assert!(Path::new("/etc/passwd").exists() && !dir.join("etc/passwd").exists());
    std::os::unix::fs::symlink("/etc/passwd", dir.join("etc/host-file")).expect("a link");
    let root = RootTree::open(&dir).expect("a folder is a root");
    assert_eq!(root.find("etc/host-file"), None);
    assert_eq!(
        root.link("etc/runlevels/default/sshd").as_deref(),
        Some("/etc/init.d/sshd")
    );
    assert_eq!(
        root.find("etc/runlevels/default/sshd"),
        Some(dir.join("etc/init.d/sshd"))
    );
    // etc/os-release -> ../usr/lib/os-release
    assert_eq!(
        root.find("/etc/os-release"),
        Some(dir.join("usr/lib/os-release"))
    );
    // `..` stops at the root: the root's own /etc, never the folder above the root
    assert_eq!(
        root.find("../../etc/os-release"),
        Some(dir.join("usr/lib/os-release"))
    );
    std::os::unix::fs::symlink("../../../etc/passwd", dir.join("etc/above")).expect("a link");
    assert_eq!(root.find("etc/above"), None);
    // a link to itself ends, found nowhere
    std::os::unix::fs::symlink("loop", dir.join("etc/loop")).expect("a link");
    assert_eq!(root.find("etc/loop"), None);
}

#[test]
fn two_tarballs_open_at_once_each_get_a_folder_removed_when_dropped() {
    let first = RootTree::open(&fixture(ALPINE_ROOT)).expect("the first");
    let second = RootTree::open(&fixture(DEBIAN_ROOT)).expect("the second");
    let (a, b) = (first.dir().to_path_buf(), second.dir().to_path_buf());
    assert_ne!(a, b);
    assert!(first.find("lib/apk/db/installed").is_some());
    assert!(second.find("var/lib/dpkg/status").is_some());
    drop(first);
    drop(second);
    assert!(!a.exists() && !b.exists(), "an unpacked root is removed");
}

#[test]
fn verify_refuses_what_it_cannot_check() {
    let said = |out: Output| {
        assert_eq!(out.status.code(), Some(2), "{out:?}");
        assert!(out.stdout.is_empty(), "a refusal prints no answer");
        String::from_utf8_lossy(&out.stderr).into_owned()
    };
    let composition = fixture(ALPINE_COMPOSITION);
    assert!(
        said(osfact(&["verify"], &[("--composition", &composition)]))
            .contains("verify needs --root DIR|TARBALL")
    );
    assert!(said(osfact(
        &["verify"],
        &[
            ("--root", &fixture(ALPINE_ROOT)),
            ("--composition", &composition),
            ("--device", &fixture("google-walleye/device.toml")),
        ],
    ))
    .contains("--composition FILE or what composes one"));
    assert!(said(osfact(
        &["verify", "--with", "core"],
        &[
            ("--root", &fixture(ALPINE_ROOT)),
            ("--composition", &composition),
        ],
    ))
    .contains("--composition FILE or what composes one"));
    // a file that is no tar
    assert!(said(verify(&composition, ALPINE_COMPOSITION)).contains("tar could not unpack it"));
    assert!(said(verify(&fixture("roots/none"), ALPINE_COMPOSITION)).contains("roots/none"));
}
