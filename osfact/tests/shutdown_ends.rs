//! The two legs that end a shutdown that hangs, `shutdown-ends/sysrq` and `shutdown-ends/watchdog` of the debian
//! distribution: a lab takes either without the other. The hook comes with the sysrq leg alone, the drop-in with the
//! watchdog leg alone, and the watchdog leg composes what surya's own part composed. Both place the one check script, so
//! a root that takes neither carries no such line. What the hook and the health lines do is health's own test
//! (health/tests/shutdown_bound.rs).
//!
//! Where each expected value comes from (a check names its source):
//! the hook's text: health/suite/lpoco-shutdown-bound, the one the health tests run;
//! the check script and its folder: health/suite/lpoco-shutdown-bound.check.sh, the one the health tests run, under
//!   the folder lpoco-health reads its checks from (health/src/main.rs, LAYERS);
//! the folder systemd-shutdown runs, and that only an executable there is run: systemd-shutdown(8);
//! the file the hook's program reads, etc/lpoco-health/shutdown-bound, and the three test names:
//!   health/src/shutdown_bound.rs, health/src/restart_watchdog.rs;
//! surya's own part: tests/fixtures/surya-own-parts/parts/hung-restart-ends.toml, surya-lab's
//!   parts/hung-restart-ends.toml at 2d2c550, byte for byte;
//! the package name: packaging/deb/lpoco-health.nfpm.yaml.

mod common;

use osfact::compose::{self, Image};
use osfact::distro::{self, Profile};
use osfact::tree::{self, Loaded, Roots};

/// A file as composing places it: path, mode, text.
type Placed = (String, u32, String);

const SYSRQ: &str = "shutdown-ends/sysrq";
const WATCHDOG: &str = "shutdown-ends/watchdog";
const HOOK_TEXT: &str = include_str!("../../health/suite/lpoco-shutdown-bound");
const HOOK: &str = "usr/lib/systemd/system-shutdown/lpoco-shutdown-bound";
const CHECK_TEXT: &str = include_str!("../../health/suite/lpoco-shutdown-bound.check.sh");
const CHECK: &str = "usr/lib/lpoco-health/checks/base/99-shutdown-bound.sh";
const BOUND: &str = "etc/lpoco-health/shutdown-bound";
const DROP_IN: &str = "etc/systemd/system.conf.d/surya-hung-restart-ends.conf";

fn reference(name: &str) -> Profile {
    let text = std::fs::read_to_string(common::distribution_file(name)).expect("a distribution");
    distro::read(&text).expect("reads")
}

/// The parts a debian build sees: its own tree's and the commons'.
fn seen() -> Vec<Loaded> {
    tree::load(&Roots {
        device: None,
        distro: common::distribution_file("debian").parent().map(Into::into),
        commons: Some(common::manifest().join("..")),
    })
    .expect("the parts read")
}

fn composed(loaded: &[Loaded], parts: &[&str]) -> Image {
    let named: Vec<String> = parts.iter().map(|n| n.to_string()).collect();
    compose::image(reference("debian"), loaded, &named).expect("composes")
}

/// What composing added: the files (path, mode, text) and packages the distribution has not by itself.
fn added(image: &Image) -> (Vec<Placed>, Vec<String>) {
    // debian with no part named: what composing adds by itself is not a part's
    let base = composed(&[], &[]).profile;
    let files = image
        .profile
        .file
        .iter()
        .filter(|f| !base.file.iter().any(|b| b.path == f.path))
        .map(|f| (f.path.clone(), f.mode, f.content.clone()))
        .collect();
    let packages = image
        .profile
        .distro
        .packages
        .iter()
        .filter(|p| !base.distro.packages.contains(p))
        .cloned()
        .collect();
    (files, packages)
}

/// The mode and text placed at `path`.
fn file<'a>(files: &'a [Placed], path: &str) -> Option<(u32, &'a str)> {
    files
        .iter()
        .find(|(at, ..)| at == path)
        .map(|(_, mode, content)| (*mode, content.as_str()))
}

#[test]
fn the_sysrq_leg_alone_places_the_hook_and_its_bound_and_no_drop_in() {
    let image = composed(&seen(), &[SYSRQ]);
    let (files, packages) = added(&image);
    assert_eq!(file(&files, HOOK), Some((0o755, HOOK_TEXT)));
    assert_eq!(file(&files, BOUND), Some((0o644, "20\n")));
    assert_eq!(file(&files, CHECK), Some((0o644, CHECK_TEXT)));
    assert_eq!(files.len(), 3, "no drop-in, nothing else: {files:?}");
    assert_eq!(packages, ["lpoco-health"]);
    // not shutdown-bound-fired: it says "not known" where no record lasts a restart, and a named check has to pass
    assert_eq!(image.health, ["shutdown-bound"]);
}

#[test]
fn the_watchdog_leg_alone_composes_surya_s_part_as_proven_with_no_hook() {
    let own = tree::load(&Roots {
        device: Some(common::manifest().join("tests/fixtures/surya-own-parts")),
        distro: None,
        commons: None,
    })
    .expect("surya's copies read");
    let own = composed(&own, &["hung-restart-ends"]);
    let shared = composed(&seen(), &[WATCHDOG]);
    let (own_files, own_packages) = added(&own);
    let (mut files, packages) = added(&shared);
    assert_eq!(file(&files, CHECK), Some((0o644, CHECK_TEXT)));
    files.retain(|(at, ..)| at != CHECK);
    assert_eq!(files, own_files);
    assert!(file(&files, DROP_IN).is_some(), "{files:?}");
    assert_eq!(shared.health, own.health);
    // the check the health id names is lpoco-health's in the shared part, and was surya's own file in its lab part
    assert_eq!(own_packages, Vec::<String>::new());
    assert_eq!(packages, ["lpoco-health"]);
}

#[test]
fn both_legs_compose_together_and_an_alpine_build_sees_neither() {
    let image = composed(&seen(), &[SYSRQ, WATCHDOG]);
    let (files, _) = added(&image);
    for path in [HOOK, BOUND, DROP_IN, CHECK] {
        let placed = files.iter().filter(|(at, ..)| at == path).count();
        assert_eq!(placed, 1, "{path}: {files:?}");
    }
    let neither = composed(&seen(), &[]);
    assert!(!neither.profile.file.iter().any(|f| f.path == CHECK));
    let alpine = tree::load(&Roots {
        device: None,
        distro: common::distribution_file("alpine").parent().map(Into::into),
        commons: Some(common::manifest().join("..")),
    })
    .expect("the parts read");
    for name in [SYSRQ, WATCHDOG] {
        assert!(!alpine.iter().any(|l| l.name.as_str() == name), "{name}");
    }
}
