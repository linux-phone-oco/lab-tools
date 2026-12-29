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
//!   after `apt-get install --no-install-recommends` of the seven packages tests/fixtures/composition/walleye-debian.json
//!   named then, captured 2026-12-03: its os-release, var/lib/dpkg/status, etc/systemd/system (the links the packages'
//!   own scripts made), the three units and the link lib -> usr/lib. It is not a root osfact built (this host has no
//!   mmdebstrap): the files osfact places and the machine id it leaves are added here as the composition and the
//!   distribution say (`debian_root`);
//! tests/fixtures/roots/debian-trixie-udev-kmod.status: the stanzas of udev and kmod, which the distribution names since,
//!   in var/lib/dpkg/status of a root osfact packed 2026-12-23 (archive of 20261218T000000Z, rootfs.img e60465930c52278d),
//!   added to the capture's own;
//! the apk database's `P:NAME` line: the captured database itself and tests/fixtures/apk/installed (2026-11-28);
//! dpkg's `Status: install ok installed` and the states that are not installed (`deinstall ok config-files`): dpkg(1),
//!   "Package states" and "Package selection states", and the captured status file;
//! a runlevel link RUNLEVEL/NAME -> /etc/init.d/NAME: rc-update(8), the captured root, tests/services.rs;
//! a preset line `enable UNIT`: systemd.preset(5); where units are: systemd.unit(5), table 1;
//! which links start a unit: systemd.unit(5) (`.wants/`, `.requires/`, `.upholds/`, `Alias=`); `systemctl --root
//!   is-enabled`: systemctl(1), table "is-enabled output";
//! a preset is applied at a first boot, and an empty /etc/machine-id is not one: machine-id(5), "First boot semantics";
//!   the empty machine id of a root osfact builds for a systemd distribution: distributions/debian/distribution.toml
//!   (`per_machine`) and src/distro.rs (`per_machine_form`, empty by default);
//! os-release's `ID=`: os-release(5).

mod common;

use osfact::composition::{self, Composed};
use osfact::declaration::Sha256Word;
use osfact::package_file::PackageName;
use osfact::pinned::{FromFile, PACKAGES_PATH};
use osfact::pkgformat;
use osfact::root_tree::RootTree;
use osfact::verify;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const ALPINE_ROOT: &str = "roots/alpine-walleye-proven-2.tar.gz";
const ALPINE_COMPOSITION: &str = "roots/alpine-walleye-proven-2.composition.json";
const DEBIAN_ROOT: &str = "roots/debian-trixie-modem.tar.gz";
const DEBIAN_UDEV_KMOD: &str = "roots/debian-trixie-udev-kmod.status";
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

/// The Debian container's capture as the root osfact would leave it: udev and kmod in dpkg's status, the files the
/// composition places, and the machine id empty.
fn debian_root(test: &str) -> PathBuf {
    let root = unpacked(DEBIAN_ROOT, test);
    let more = fs::read_to_string(fixture(DEBIAN_UDEV_KMOD)).expect("the stanzas");
    rewrite(&root.join("var/lib/dpkg/status"), |t| t.to_string() + &more);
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

/// First case: a part's file in the place of a package's hook, which run-parts runs when it can be run.
#[test]
fn a_file_that_can_be_run_where_the_composition_s_cannot_fails_and_the_other_way_round() {
    use std::os::unix::fs::PermissionsExt;
    let root = unpacked(ALPINE_ROOT, "runs");
    let hook = root.join("etc/dnsmasq.conf");
    let set = |mode| fs::set_permissions(&hook, fs::Permissions::from_mode(mode)).expect("set");
    set(0o755);
    assert_fails_only(
        &verify(&root, ALPINE_COMPOSITION),
        &["fail root-file etc/dnsmasq.conf in the root and can be run (mode 755), the composition's cannot (644)"],
    );
    // what a umask of the host takes away is no failure
    set(0o600);
    let run = verify(&root, ALPINE_COMPOSITION);
    assert!(run.status.success(), "{run:?}");

    let mut wanted = composition_of(ALPINE_COMPOSITION);
    let file = wanted
        .files
        .iter_mut()
        .find(|f| f.path == "etc/dnsmasq.conf");
    file.expect("captured").mode = "755".into();
    let lines = osfact::verify::root(&wanted, &RootTree::open(&root).expect("a root"));
    let failed: Vec<String> = lines
        .expect("answers")
        .iter()
        .map(|l| l.to_string())
        .filter(|l| l.starts_with("fail"))
        .collect();
    assert_eq!(
        failed,
        ["fail root-file etc/dnsmasq.conf in the root and cannot be run (mode 600), the composition's can (755)"]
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
    // the package's own script enabled the unit: the captured link in multi-user.target.wants
    let expected = "pass root-service ModemManager 'enable ModemManager.service' in etc/systemd/system-preset/50-osfact.preset, unit usr/lib/systemd/system/ModemManager.service, started by etc/systemd/system/multi-user.target.wants/ModemManager.service";
    assert!(
        said.iter().any(|line| line == expected),
        "{expected} is in {said:#?}"
    );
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
    let root = debian_root("deb-first-boot");
    fs::remove_file(root.join("etc/systemd/system/multi-user.target.wants/rmtfs.service"))
        .expect("the link the package's script made");
    assert_fails_only(
        &verify(&root, DEBIAN_COMPOSITION),
        &["fail root-service rmtfs no link starts rmtfs.service, and etc/machine-id is in the root, so its next boot is not a first boot and applies no preset"],
    );
    fs::remove_file(root.join("etc/machine-id")).expect("the machine id");
    let out = verify(&root, DEBIAN_COMPOSITION);
    assert!(out.status.success(), "{out:?}");
    assert!(lines(&out).contains(&"pass root-service rmtfs 'enable rmtfs.service' in etc/systemd/system-preset/50-osfact.preset, unit usr/lib/systemd/system/rmtfs.service, no link starts it yet, the preset is applied at the first boot (etc/machine-id is absent)".to_string()), "{:#?}", lines(&out));
}

#[test]
fn a_unit_no_preset_can_switch_on_fails() {
    let root = debian_root("deb-static");
    fs::remove_file(root.join("etc/systemd/system/multi-user.target.wants/rmtfs.service"))
        .expect("the link the package's script made");
    // the unit without its [Install] section: no preset has a link to make for it (systemd.unit(5), "[Install]")
    // ... or with one that names nothing: empty, or its companions alone
    let unit = root.join("usr/lib/systemd/system/rmtfs.service");
    let shipped = fs::read_to_string(&unit).expect("the unit");
    let install = "[Install]\nWantedBy=multi-user.target\n";
    assert!(shipped.contains(install), "{shipped}");
    // ... at a first boot either
    fs::remove_file(root.join("etc/machine-id")).expect("the machine id");
    for left in ["", "[Install]\n", "[Install]\nAlso=qrtr-ns.service\n"] {
        fs::write(&unit, shipped.replace(install, left)).expect("the unit");
        let failed = fails(&verify(&root, DEBIAN_COMPOSITION));
        assert_eq!(failed.len(), 1, "{failed:#?}");
        assert!(
            failed[0].starts_with(
                "fail root-service rmtfs no link starts rmtfs.service, and the preset cannot switch it on: it has no [Install] section"
            ),
            "{failed:#?}"
        );
    }
}

/// What starts a unit is a link the root holds: one its package ships under usr/lib as well as one in etc, or another
/// name of it where its `[Install]` makes no other link. A link to /dev/null in the host's own folder takes a package's
/// back, and an empty file or such a link under the unit's own name masks it, whatever wants it. Sources:
/// systemd.unit(5) (`.wants/`, `Alias=`, "unit files ... in /etc take precedence", the empty file and the symlink to
/// /dev/null); walleye's root of 2026-12-29, whose rmtfs is wanted from usr/lib alone; and, for each case, the word of
/// systemd 263's `systemctl --root is-enabled` on this root (indirect, disabled, masked), asked 2026-12-29.
#[test]
fn a_unit_is_started_by_a_link_of_its_package_or_by_another_name_until_the_root_takes_it_back() {
    let root = debian_root("deb-links");
    let etc = root.join("etc/systemd/system");
    let vendor = root.join("usr/lib/systemd/system");
    let link = |target: &str, at: &Path| {
        fs::create_dir_all(at.parent().expect("a folder")).expect("its folder");
        std::os::unix::fs::symlink(target, at).expect("a link");
    };
    let said = || {
        lines(&verify(&root, DEBIAN_COMPOSITION))
            .into_iter()
            .find(|line| line.contains("root-service rmtfs "))
            .expect("a line of rmtfs")
    };
    let nothing_starts_it = || {
        assert!(
            said().starts_with("fail root-service rmtfs no link starts rmtfs.service"),
            "{}",
            said()
        )
    };
    let wanted = "multi-user.target.wants/rmtfs.service";
    fs::remove_file(etc.join(wanted)).expect("the link the package's script made");

    // a package's unit that wants it and that nothing starts itself
    link(
        "../rmtfs.service",
        &vendor.join("never.service.wants/rmtfs.service"),
    );
    nothing_starts_it();
    link("../rmtfs.service", &vendor.join(wanted));
    assert!(
        said()
            .ends_with(", started by usr/lib/systemd/system/multi-user.target.wants/rmtfs.service"),
        "{}",
        said()
    );
    link("/dev/null", &etc.join(wanted));
    nothing_starts_it();
    // another name starts nothing by itself: the unit says a target is to want it
    link(
        "/usr/lib/systemd/system/rmtfs.service",
        &etc.join("storage.service"),
    );
    nothing_starts_it();
    rewrite(&vendor.join("rmtfs.service"), |t| {
        t.replace("WantedBy=multi-user.target", "Alias=storage.service")
    });
    assert!(
        said().ends_with(", started by etc/systemd/system/storage.service"),
        "{}",
        said()
    );
    let own = etc.join("rmtfs.service");
    let masks: [&dyn Fn(); 3] = [
        &|| link("/dev/null", &own),
        &|| link("../../../dev/null", &own),
        &|| fs::write(&own, "").expect("an empty unit"),
    ];
    for mask in masks {
        mask();
        assert_eq!(said(), "fail root-service rmtfs unit rmtfs.service is masked by etc/systemd/system/rmtfs.service: the preset cannot switch it on");
        fs::remove_file(&own).expect("the mask");
    }
}

#[test]
fn each_format_reads_the_names_its_own_database_holds() {
    let names = |format: &str, root: &Path| {
        let format = pkgformat::for_format(format).expect("the format");
        format
            .installed(&fs::read_to_string(root.join(format.database())).expect("the database"))
            .expect("a database the format reads")
    };
    let apk_root = unpacked(ALPINE_ROOT, "apk-names");
    let database = fs::read_to_string(apk_root.join("lib/apk/db/installed")).expect("the database");
    // `grep -c '^P:'` of the captured database: 72
    let packages = pkgformat::for_format("apk")
        .expect("apk")
        .installed_versions(&database)
        .expect("a database apk reads");
    assert_eq!(packages.len(), 72);
    // and the names they provide, as apk counts them: `lpoco-health` of that root provides `devlab-health`
    // (packaging/alpine/APKBUILD, provides=)
    let apk = names("apk", &apk_root);
    assert!(apk.contains("openrc") && apk.contains("lpoco-health"));
    assert!(apk.contains("devlab-health") && !packages.contains_key("devlab-health"));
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

/// Every path under DIR, sorted, a link with where it points.
fn listing(dir: &Path) -> Vec<String> {
    let mut found = Vec::new();
    let mut left = vec![dir.to_path_buf()];
    while let Some(at) = left.pop() {
        for entry in fs::read_dir(&at).expect("a folder") {
            let path = entry.expect("an entry").path();
            let meta = fs::symlink_metadata(&path).expect("its kind");
            if meta.is_dir() {
                left.push(path);
            } else if meta.is_symlink() {
                let to = fs::read_link(&path).expect("a link");
                found.push(format!("{} -> {}", path.display(), to.display()));
            } else {
                found.push(path.display().to_string());
            }
        }
    }
    found.sort();
    found
}

// Item osfact-systemd-root-first-boot-applies-presets (docs decision
// 2026-12-03-osfact-switches-its-composed-units-on-at-build): a root osfact builds for systemd keeps its machine id
// empty, as Debian's own roots do, so its boot is not a first boot and applies no preset (machine-id(5), "First boot
// semantics", rule 4); the build therefore applies the image's preset itself, to the units the composition names and
// no other, with the init's own tool, and asks each to be on. Sources: systemctl(1), `preset UNIT...`,
// `--preset-mode=enable-only`, `is-enabled` and `--root`; systemd.preset(5): files are read in name order and the first
// line matching a unit decides; systemd.unit(5), `[Install]`. The units a first-boot preset of everything would also
// switch on in Debian 13 (systemd-networkd, ssh.socket and 16 more): docs research
// debian-first-boot-preset-switches-on-more-than-ours, measured in a debian:trixie container. The unit left-off.service
// and the file 10-distribution.preset are this test's own, standing for a unit and a preset the composition does not name.
#[test]
fn the_build_switches_on_the_composed_units_and_no_other_in_a_root_past_its_first_boot() {
    let root = debian_root("deb-switched-on-at-build");
    fs::write(
        root.join("usr/lib/systemd/system/left-off.service"),
        "[Service]\nExecStart=/bin/true\n\n[Install]\nWantedBy=multi-user.target\n",
    )
    .expect("a unit no composition names");
    let units = root.join("etc/systemd/system");
    let rmtfs = units.join("multi-user.target.wants/rmtfs.service");
    let as_packaged = listing(&units);
    fs::remove_file(&rmtfs).expect("the link the package's script made");
    let files: Vec<osfact::root_links::File> = composition_of(DEBIAN_COMPOSITION)
        .files
        .into_iter()
        .map(|f| osfact::root_links::File {
            path: f.path,
            content: f.content,
            mode: 0o644,
        })
        .collect();
    let init = osfact::initsys::for_init("systemd").expect("the init");
    let commands = init.switch_on_at_build(&root, &files);
    // the root's own systemctl, run inside it (chroot(8)) with none of the host's environment (env(1), `-i`)
    let own = format!(
        "chroot {} /usr/bin/env -i PATH=/usr/sbin:/usr/bin HOME=/root LC_ALL=C TZ=UTC SOURCE_DATE_EPOCH={} systemctl --root=/",
        root.display(),
        pkgformat::FILE_EPOCH
    );
    assert_eq!(
        commands
            .iter()
            .map(|c| c.join(" "))
            .collect::<Vec<_>>(),
        [
            format!("{own} preset --preset-mode=enable-only ModemManager.service rmtfs.service tqftpserv.service"),
            format!("{own} is-enabled ModemManager.service"),
            format!("{own} is-enabled rmtfs.service"),
            format!("{own} is-enabled tqftpserv.service"),
        ]
    );
    let run = |command: &Vec<String>| common::by_this_machines_systemctl(&root, command);
    for command in &commands {
        let ran = run(command);
        assert!(ran.status.success(), "{command:?}: {ran:?}");
    }
    let out = verify(&root, DEBIAN_COMPOSITION);
    assert!(out.status.success(), "{out:?}");
    assert!(lines(&out).contains(&"pass root-service rmtfs 'enable rmtfs.service' in etc/systemd/system-preset/50-osfact.preset, unit usr/lib/systemd/system/rmtfs.service, started by etc/systemd/system/multi-user.target.wants/rmtfs.service".to_string()), "{:#?}", lines(&out));
    // only the link taken away came back: left-off.service, which no preset line switches off, is still off
    assert_eq!(listing(&units), as_packaged);

    // a preset read before the image's says otherwise of two units: the one already on stays on (enable-only) ...
    fs::write(
        root.join("etc/systemd/system-preset/10-distribution.preset"),
        "disable tqftpserv.service\ndisable rmtfs.service\n",
    )
    .expect("an earlier preset");
    for command in &commands {
        let ran = run(command);
        assert!(ran.status.success(), "{command:?}: {ran:?}");
    }
    assert_eq!(listing(&units), as_packaged);
    // ... and the one that is off stays off, which the build's own question of it catches
    fs::remove_file(&rmtfs).expect("the link");
    let stopped: Vec<String> = commands
        .iter()
        .filter(|command| !run(command).status.success())
        .map(|command| command[command.len() - 2..].join(" "))
        .collect();
    assert_eq!(stopped, ["is-enabled rmtfs.service"]);

    // an init that links its services in the root has nothing left to switch on
    let openrc = osfact::initsys::for_init("openrc").expect("the init");
    assert!(openrc.switch_on_at_build(&root, &files).is_empty());
}

/// A package of a file of the lab: the root's packages file says the file the composition gives it, and the same word
/// on passing it on (docs decision 2026-12-23-a-package-file-of-the-lab-is-said-in-device-toml).
#[test]
fn a_package_of_a_file_is_held_to_what_the_root_s_packages_file_says() {
    let root = debian_root("package-file");
    let sum = |c: &str| Sha256Word::new(&c.repeat(64)).expect("a sum");
    let mut composed = composition_of(DEBIAN_COMPOSITION);
    composed.package_files = vec![FromFile {
        name: PackageName::try_from(composed.packages[0].clone()).expect("a name"),
        sha256: sum("a"),
        may_be_passed_on: false,
    }];
    let of_file = |said: Option<&str>| -> String {
        let at = root.join(PACKAGES_PATH);
        fs::create_dir_all(at.parent().expect("in a folder")).expect("its folder");
        match said {
            Some(said) => fs::write(&at, said).expect("the packages file"),
            None => {
                let _ = fs::remove_file(&at);
            }
        }
        let tree = RootTree::open(&root).expect("a root");
        let lines = verify::root(&composed, &tree).expect("asks");
        let line = lines
            .iter()
            .find(|l| l.test == verify::TEST_PACKAGE_FILE)
            .expect("asked");
        line.to_string()
    };
    let name = &composed.packages[0];
    let says =
        |c: &str, word: &str| format!("file {name} {} {word}\npackage {name} 1\n", sum(c).as_str());
    assert!(
        of_file(Some(&says("a", "may-not-be-passed-on"))).starts_with("pass root-package-file ")
    );
    let other = of_file(Some(&says("b", "may-not-be-passed-on")));
    assert!(
        other.starts_with("fail ") && other.contains(&"b".repeat(64)),
        "{other}"
    );
    let word = of_file(Some(&says("a", "may-be-passed-on")));
    assert!(
        word.starts_with("fail ") && word.contains("may be passed on"),
        "{word}"
    );
    let unsaid = of_file(Some(&format!("package {name} 1\n")));
    assert!(
        unsaid.starts_with("fail ") && unsaid.contains("no file"),
        "{unsaid}"
    );
    assert!(of_file(None).starts_with("fail "));
}
