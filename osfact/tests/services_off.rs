//! Item osfact-a-part-says-what-stays-off: a part names a service that a package of the image brings and switches on and
//! that must not start (`services_off`); composing maps the name, the init's adapter keeps the service off in the root,
//! and `osfact verify` says whether it is.
//!
//! Where each expected value comes from (a check names its source):
//! the roots: tests/fixtures/roots, captured (tests/verify_root.rs says how). In the Debian one the packages' own scripts
//!   switched rmtfs on: etc/systemd/system/multi-user.target.wants/rmtfs.service; in walleye's Alpine one a runlevel
//!   link does dnsmasq: etc/runlevels/default/dnsmasq;
//! a masked unit is a link to /dev/null under its name in etc/systemd/system: systemctl(1), `mask`; `masked` is what
//!   `is-enabled` prints for it (the table there);
//! OpenRC starts at boot what its runlevels link: rc-update(8).

mod common;

use osfact::compose::{self, Image};
use osfact::composition;
use osfact::distro::{self, Profile};
use osfact::initsys::for_init;
use osfact::root_tree::RootTree;
use osfact::tree::{self, Roots};
use osfact::verify::{self, Outcome, TEST_SERVICE_OFF};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const DEBIAN_ROOT: &str = "roots/debian-trixie-modem.tar.gz";
const ALPINE_ROOT: &str = "roots/alpine-walleye-proven-2.tar.gz";

fn fixture(name: &str) -> PathBuf {
    common::manifest().join("tests/fixtures").join(name)
}

fn debian() -> Profile {
    let text = fs::read_to_string(fixture("distros/debian.toml")).expect("debian");
    distro::read(&text).expect("reads")
}

/// PARTS (each a name and its text) composed into DISTRIBUTION, all of them named.
fn composed(test: &str, profile: Profile, parts: &[(&str, &str)]) -> Result<Image, String> {
    let dir = common::packing::scratch(&format!("services-off-{test}"));
    fs::create_dir_all(dir.join("parts")).expect("parts");
    for (name, text) in parts {
        fs::write(dir.join(format!("parts/{name}.toml")), text).expect("a part");
    }
    let loaded = tree::load(&Roots {
        device: Some(dir.clone()),
        distro: None,
        commons: None,
    })
    .expect("the parts read");
    let named: Vec<String> = parts.iter().map(|(name, _)| name.to_string()).collect();
    let image = compose::image(profile, &loaded, &named).map_err(|e| e.join("\n"));
    let _ = fs::remove_dir_all(&dir);
    image
}

fn unpacked(tar: &str, test: &str) -> PathBuf {
    let dir = common::packing::scratch(&format!("services-off-{test}"));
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

const OFF: &str = "for = \"it has no such radio\"\nservices_off = [\"modemmanager\"]\n";

#[test]
fn what_a_part_keeps_off_is_composed_by_the_init_s_name_and_switched_on_nowhere() {
    let image = composed("composed", debian(), &[("quiet", OFF)]).expect("composes");
    assert_eq!(image.profile.service_off, ["ModemManager"]);
    assert!(image.wired.is_empty(), "{:?}", image.wired);
    let again = distro::read(&distro::write(&image.profile).expect("written")).expect("read back");
    assert_eq!(
        again.service_off,
        ["ModemManager"],
        "the root build reads it"
    );
}

#[test]
fn a_service_on_and_off_is_refused_naming_both_parts_whichever_comes_first() {
    let on = "for = \"calls\"\nservices = [\"modemmanager\"]\n";
    for (first, second) in [(OFF, on), (on, OFF)] {
        let refused =
            composed("both", debian(), &[("a", first), ("b", second)]).expect_err("on and off");
        for word in ["ModemManager", "part a", "part b", "keeps it off"] {
            assert!(refused.contains(word), "no `{word}` in: {refused}");
        }
    }
}

#[test]
fn a_distribution_s_own_file_keeps_nothing_off() {
    let mut profile = debian();
    profile.service_off = vec!["rmtfs".into()];
    let refused = composed("distribution", profile, &[]).expect_err("refused");
    assert!(
        refused.contains("rmtfs") && refused.contains("a part's to say"),
        "{refused}"
    );
}

#[test]
fn a_name_that_is_a_path_is_refused_before_anything_is_built() {
    let part = "for = \"x\"\nservices_off = [\"../rmtfs\"]\n";
    let refused = composed("path", debian(), &[("a", part)]).expect_err("refused");
    assert!(refused.contains("not a plain name"), "{refused}");
}

/// Each init's captured root, in which a service is switched on: kept off, and found to be.
#[test]
fn a_service_that_is_switched_on_is_kept_off_in_each_init_s_own_shape() {
    for (init, tar, service, started_by) in [
        (
            "systemd",
            DEBIAN_ROOT,
            "rmtfs",
            "etc/systemd/system/multi-user.target.wants/rmtfs.service",
        ),
        (
            "openrc",
            ALPINE_ROOT,
            "dnsmasq",
            "etc/runlevels/default/dnsmasq",
        ),
    ] {
        let dir = unpacked(tar, init);
        let root = RootTree::open(&dir).expect("a root");
        assert!(root.link(started_by).is_some(), "{started_by} is captured");
        let adapter = for_init(init).expect("known");
        adapter.kept_off(&root, service).expect_err("it starts");

        adapter.keep_off(&root, service).expect("kept off");
        adapter.kept_off(&root, service).expect("it is off");
        adapter.keep_off(&root, service).expect("again is the same");

        for asked in [
            adapter.keep_off(&root, "rmtsf"),
            adapter.kept_off(&root, "rmtsf"),
        ] {
            let refused = asked.expect_err("no such service");
            assert!(refused.contains("rmtsf"), "{init}: {refused}");
        }
        if init == "openrc" {
            assert!(root.link(started_by).is_none(), "{started_by} is left");
        } else {
            assert_eq!(systemctl_says(&dir, "rmtfs.service"), "masked");
        }
        let _ = fs::remove_dir_all(&dir);
    }
}

/// With an alias masked the unit it names still starts: the alias is refused, naming the unit.
#[test]
fn another_name_of_a_unit_is_refused_naming_the_unit() {
    let dir = unpacked(DEBIAN_ROOT, "alias");
    let units = dir.join("usr/lib/systemd/system");
    std::os::unix::fs::symlink("rmtfs.service", units.join("nick.service")).expect("an alias");
    let root = RootTree::open(&dir).expect("a root");
    let refused = for_init("systemd")
        .expect("known")
        .keep_off(&root, "nick")
        .expect_err("an alias");
    assert!(
        refused.contains("nick") && refused.contains("rmtfs.service"),
        "{refused}"
    );
    let _ = fs::remove_dir_all(&dir);
}

/// A runlevel that is a link out of the root is the root's own path, as the booted system reads it: nothing of the
/// host's is looked at or removed.
#[test]
fn a_runlevel_that_leads_out_of_the_root_touches_nothing_outside() {
    let dir = unpacked(ALPINE_ROOT, "outside");
    let host = common::packing::scratch("services-off-host");
    fs::write(host.join("dnsmasq"), "the host's").expect("written");
    std::os::unix::fs::symlink(&host, dir.join("etc/runlevels/odd")).expect("a level");
    let root = RootTree::open(&dir).expect("a root");
    let openrc = for_init("openrc").expect("known");
    openrc.keep_off(&root, "dnsmasq").expect("kept off");
    openrc.kept_off(&root, "dnsmasq").expect("it is off");
    assert!(host.join("dnsmasq").exists(), "the host's file is gone");
    for left in [dir, host] {
        let _ = fs::remove_dir_all(&left);
    }
}

/// What the host's systemctl says of a unit in the root at DIR.
fn systemctl_says(dir: &Path, unit: &str) -> String {
    let out = Command::new("systemctl")
        .arg("--root")
        .arg(dir)
        .args(["is-enabled", unit])
        .output()
        .expect("systemctl runs");
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

#[test]
fn verify_says_of_each_service_kept_off_whether_it_is() {
    let text = fs::read_to_string(fixture("composition/walleye-debian.json")).expect("captured");
    let mut wanted = composition::read(&text).expect("reads");
    wanted.services.retain(|s| s.name != "rmtfs");
    wanted.services_off = vec!["rmtfs".into()];
    let dir = unpacked(DEBIAN_ROOT, "verify");
    let root = RootTree::open(&dir).expect("a root");
    let answer = || {
        let lines = verify::root(&wanted, &root).expect("answers");
        let mut of = lines.into_iter().filter(|l| l.test == TEST_SERVICE_OFF);
        let line = of.next().expect("a line for the service");
        assert!(of.next().is_none(), "one line a service");
        assert_eq!(line.component, "rmtfs");
        line.outcome
    };
    assert_eq!(answer(), Outcome::Fail);
    for_init("systemd")
        .expect("known")
        .keep_off(&root, "rmtfs")
        .expect("kept off");
    assert_eq!(answer(), Outcome::Pass);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn the_root_build_keeps_it_off_after_everything_that_switches_on() {
    let shipped = fs::read_to_string(common::distribution_file("debian")).expect("debian");
    let profile = distro::read(&shipped).expect("reads");
    let on = "for = \"the modem\"\nservices = [\"rmtfs\"]\n";
    let image = composed("dry", profile, &[("modem", on), ("quiet", OFF)]).expect("composes");
    let dir = common::packing::scratch("services-off-build");
    let distro = dir.join("distribution.toml");
    fs::write(&distro, distro::write(&image.profile).expect("written")).expect("the file");
    let run = Command::new(env!("CARGO_BIN_EXE_osfact"))
        .args(["rootfs", "now", "--dry-run", "--arch", "aarch64"])
        .arg("--distro")
        .arg(&distro)
        .arg("--out")
        .arg(dir.join("out"))
        .output()
        .expect("osfact runs");
    let said = String::from_utf8_lossy(&run.stdout);
    let at = |line: &str| {
        said.find(line)
            .unwrap_or_else(|| panic!("no `{line}`:\n{said}"))
    };
    assert!(
        at(" preset --preset-mode=enable-only rmtfs.service") < at("keep service ModemManager off")
    );
    let _ = fs::remove_dir_all(&dir);
}
