//! The petter opens a watchdog only when sysfs names the asked driver for it: opening arms it, and arming the
//! wrong one cannot be undone. Asked of a sysfs tree in surya's shape, a phone with two watchdogs of which the
//! PMIC's must never be petted or armed.
//!
//! Sources of the tree (nothing here was read off a phone by this test):
//! - surya has both, and which is watchdog0 depends on the kernel: "armed /dev/watchdog0 (PMIC wdt here; qcom_wdt
//!   is watchdog1": surya-lab research 2026-11-18-surya-pmic-bite-restarts; the other way round, qcom_wdt at
//!   17c10000.watchdog as /dev/watchdog0: surya-lab research 2026-11-17-surya-way-back-inventory;
//! - the driver names: linux v7.3 drivers/watchdog/qcom-wdt.c (name KBUILD_MODNAME: qcom_wdt, identity the same)
//!   and pm8916_wdt.c (name "pm8916-wdt", identity "QCOM PM8916 PON WDT");
//! - identity: linux Documentation/ABI/testing/sysfs-class-watchdog; dev and the device and driver links: the
//!   class device watchdogN under its parent (linux drivers/watchdog/watchdog_dev.c), and watchdog0 alone also
//!   has the legacy node /dev/watchdog, a misc device.
//!
//! No test can make a watchdog's node, so each node's number is a harmless character device's (null 1:3, zero 1:5,
//! full 1:7, urandom 1:9: linux Documentation/admin-guide/devices.txt) and the tree's dev files say those. The
//! PMIC watchdog's device name on surya is not captured: the tree's is a stand-in.

use lpoco_lease_petter::cli;
use lpoco_lease_petter::klog::{Guarding, LEASE_NOT_READ, UNGUARDED};
use lpoco_lease_petter::watchdog::open_asked;
use std::cell::RefCell;
use std::fs;
use std::io::Error;
use std::os::unix::fs::{symlink, MetadataExt};
use std::path::{Path, PathBuf};

const APSS: (&str, &str, &str) = ("17c10000.watchdog", "qcom_wdt", "qcom_wdt");
const PMIC: (&str, &str, &str) = (
    "pmic-watchdog-stand-in",
    "pm8916-wdt",
    "QCOM PM8916 PON WDT",
);

/// A folder with `sys` (the tree above) and `dev`: the nodes by their names, each a link to the character device
/// whose number stands for it. `zeroth` is watchdog0, `first` watchdog1.
fn surya(name: &str, zeroth: (&str, &str, &str), first: (&str, &str, &str)) -> (PathBuf, PathBuf) {
    let at = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("lease-petter-sys-{name}"));
    let _ = fs::remove_dir_all(&at);
    let (sys, dev) = (at.join("sys"), at.join("dev"));
    fs::create_dir_all(sys.join("class/watchdog")).unwrap();
    fs::create_dir_all(sys.join("class/misc/watchdog")).unwrap();
    fs::create_dir_all(&dev).unwrap();
    watchdog(&sys, "watchdog0", "1:3", zeroth);
    watchdog(&sys, "watchdog1", "1:5", first);
    fs::write(sys.join("class/misc/watchdog/dev"), "1:7\n").unwrap();
    for (node, device) in [
        ("watchdog0", "/dev/null"),
        ("watchdog1", "/dev/zero"),
        ("watchdog", "/dev/full"),
        ("watchdog9", "/dev/urandom"),
    ] {
        symlink(device, dev.join(node)).unwrap();
    }
    fs::write(dev.join("plain"), "").unwrap();
    (sys, dev)
}

/// surya as its kept kernel numbers them.
fn kept(name: &str) -> (PathBuf, PathBuf) {
    surya(name, APSS, PMIC)
}

/// One platform device bound to its driver, with the watchdog class device under it, as the kernel links them.
fn watchdog(sys: &Path, node: &str, number: &str, (device, driver, identity): (&str, &str, &str)) {
    let parent = sys.join("devices/platform/soc@0").join(device);
    let class = parent.join("watchdog").join(node);
    fs::create_dir_all(&class).unwrap();
    fs::create_dir_all(sys.join("bus/platform/drivers").join(driver)).unwrap();
    symlink(
        format!("../../../../bus/platform/drivers/{driver}"),
        parent.join("driver"),
    )
    .unwrap();
    symlink(format!("../../../{device}"), class.join("device")).unwrap();
    fs::write(class.join("identity"), format!("{identity}\n")).unwrap();
    fs::write(class.join("dev"), format!("{number}\n")).unwrap();
    symlink(
        format!("../../devices/platform/soc@0/{device}/watchdog/{node}"),
        sys.join("class/watchdog").join(node),
    )
    .unwrap();
}

/// What asking for `driver` at `at` did, in order (each line said before an open, each open: by the file it
/// reaches), and how it ended.
fn ask(sys: &Path, at: &Path, driver: &str) -> (Vec<String>, Result<(), String>) {
    let done = RefCell::new(Vec::new());
    let ended = open_asked(
        sys,
        at,
        driver,
        |line| done.borrow_mut().push(line.to_string()),
        |opened| {
            let reached = fs::canonicalize(opened).unwrap();
            done.borrow_mut()
                .push(format!("open {}", reached.display()));
            Ok(())
        },
    );
    (done.into_inner(), ended.map(drop))
}

/// The kernel log's line when nothing is held, with why.
fn unguarded(why: &str) -> String {
    Guarding::Unguarded { why: why.into() }.to_string()
}

/// Nothing was said to be found and nothing was opened; why, as it ends.
fn refused(sys: &Path, at: &Path, driver: &str) -> String {
    let (done, ended) = ask(sys, at, driver);
    assert_eq!(done, Vec::<String>::new(), "{driver} at {}", at.display());
    ended.expect_err(driver)
}

#[test]
fn the_asked_driver_is_said_to_be_found_and_only_then_opened() {
    let (sys, dev) = kept("found");
    let at = dev.join("watchdog0");
    let (done, ended) = ask(&sys, &at, "qcom_wdt");
    assert_eq!(ended, Ok(()));
    assert_eq!(
        done,
        [
            format!(
                "found the watchdog {}: watchdog0, driver qcom_wdt, device 17c10000.watchdog, identity qcom_wdt - opening it",
                at.display()
            ),
            "open /dev/null".to_string(),
        ]
    );
}

#[test]
fn another_driver_is_not_opened_and_is_said_with_what_was_asked() {
    let (sys, dev) = kept("another");
    let at = dev.join("watchdog1");
    assert_eq!(
        refused(&sys, &at, "qcom_wdt"),
        format!(
            "not opening the watchdog {}: sysfs says watchdog1, driver pm8916-wdt, device pmic-watchdog-stand-in, identity QCOM PM8916 PON WDT; the driver asked for is qcom_wdt",
            at.display()
        )
    );
}

/// The whole name and nothing else: no prefix, no case, no hyphen for underscore, and never the identity text.
#[test]
fn the_driver_name_is_compared_whole_and_exactly() {
    let (sys, dev) = kept("exact");
    for near in ["qcom", "qcom-wdt", "QCOM_WDT", "qcom_wdt ", "qcom_wdt2", ""] {
        refused(&sys, &dev.join("watchdog0"), near);
    }
    for near in ["pm8916_wdt", "pm8916", "QCOM PM8916 PON WDT"] {
        refused(&sys, &dev.join("watchdog1"), near);
    }
    assert_eq!(ask(&sys, &dev.join("watchdog1"), "pm8916-wdt").1, Ok(()));
}

/// The kernel that numbers the PMIC's first: surya's own line then opens nothing, and says so findably.
#[test]
fn with_the_watchdogs_swapped_the_line_for_the_apss_one_opens_nothing() {
    let (sys, dev) = surya("swapped", PMIC, APSS);
    let why = refused(&sys, &dev.join("watchdog0"), "qcom_wdt");
    assert!(
        why.contains("sysfs says watchdog0, driver pm8916-wdt,"),
        "{why}"
    );
    let line = unguarded(&why);
    assert!(
        line.starts_with(&format!("{UNGUARDED}: not opening the watchdog ")),
        "{line}"
    );
    assert_eq!(line.lines().count(), 1, "{line}");
}

/// What an open reaches is the node's device number, whatever the node is called.
#[test]
fn a_node_is_what_its_number_reaches() {
    let (sys, dev) = kept("numbers");
    // the legacy node is watchdog0
    let (done, ended) = ask(&sys, &dev.join("watchdog"), "qcom_wdt");
    assert_eq!(ended, Ok(()), "{done:?}");
    assert!(
        done[0].contains(": watchdog0, driver qcom_wdt,"),
        "{done:?}"
    );
    // a node called watchdog0 made with the PMIC watchdog's number is the PMIC watchdog
    fs::remove_file(dev.join("watchdog0")).unwrap();
    symlink("/dev/zero", dev.join("watchdog0")).unwrap();
    let why = refused(&sys, &dev.join("watchdog0"), "qcom_wdt");
    assert!(
        why.contains("sysfs says watchdog1, driver pm8916-wdt,"),
        "{why}"
    );
}

/// No driver is guessed. walleye's earlier init (google-walleye-lab build/initramfs-mainline/init-wdt1) took a
/// watchdog with no identity whose device link ended in ".watchdog" for qcom_wdt; the petter takes the driver from
/// the driver link alone.
#[test]
fn a_device_named_like_a_watchdog_with_no_driver_is_not_opened() {
    let (sys, dev) = kept("no-driver");
    fs::remove_file(sys.join("devices/platform/soc@0/17c10000.watchdog/driver")).unwrap();
    let identity = sys.join("class/watchdog/watchdog0/identity");
    for (identity_is, said) in [(Some("qcom_wdt\n"), "qcom_wdt"), (None, "not known")] {
        match identity_is {
            Some(text) => fs::write(&identity, text).unwrap(),
            None => fs::remove_file(&identity).unwrap(),
        }
        let why = refused(&sys, &dev.join("watchdog0"), "qcom_wdt");
        assert!(
            why.ends_with(&format!(
                "sysfs says watchdog0, driver not known, device 17c10000.watchdog, identity {said}; the driver asked for is qcom_wdt"
            )),
            "{why}"
        );
        assert!(unguarded(&why).starts_with(UNGUARDED), "{why}");
    }
}

#[test]
fn what_sysfs_cannot_say_is_not_opened() {
    let (sys, dev) = kept("cannot");
    let asked = |at: &Path, why: &str| {
        assert_eq!(
            refused(&sys, at, "qcom_wdt"),
            format!(
                "not opening the watchdog {}: {why}; the driver asked for is qcom_wdt",
                at.display()
            )
        );
    };
    asked(&dev.join("plain"), "it is no character device");
    asked(
        &dev.join("watchdog9"),
        "sysfs knows no watchdog of its device number 1:9",
    );
    let at = dev.join("watchdog0");
    let driver = sys.join("devices/platform/soc@0/17c10000.watchdog/driver");
    let unknown =
        "sysfs says watchdog0, driver not known, device 17c10000.watchdog, identity qcom_wdt";
    fs::remove_file(&driver).unwrap();
    asked(&at, unknown);
    symlink("nowhere", &driver).unwrap();
    asked(&at, unknown);
    fs::remove_file(sys.join("class/watchdog/watchdog0/dev")).unwrap();
    asked(&at, "sysfs knows no watchdog of its device number 1:3");
}

/// surya's own shape: its kernel is built without CONFIG_WATCHDOG_SYSFS, which adds identity, state and timeout
/// (linux drivers/watchdog/watchdog_dev.c, wdt_groups), so none is there. dev (the driver core's) and the device
/// and driver links are, and they decide.
#[test]
fn without_config_watchdog_sysfs_the_driver_link_decides() {
    let (sys, dev) = kept("no-identity");
    for node in ["watchdog0", "watchdog1"] {
        fs::remove_file(sys.join("class/watchdog").join(node).join("identity")).unwrap();
    }
    let at = dev.join("watchdog0");
    let (done, ended) = ask(&sys, &at, "qcom_wdt");
    assert_eq!(ended, Ok(()));
    assert_eq!(
        done,
        [
            format!(
                "found the watchdog {}: watchdog0, driver qcom_wdt, device 17c10000.watchdog, identity not known - opening it",
                at.display()
            ),
            "open /dev/null".to_string(),
        ]
    );
    refused(&sys, &dev.join("watchdog1"), "qcom_wdt");
}

#[test]
fn a_device_that_is_not_there_is_said_by_its_path() {
    let (sys, dev) = kept("absent");
    let at = dev.join("watchdog7");
    assert_eq!(
        refused(&sys, &at, "qcom_wdt"),
        format!("no watchdog at {}: there is no such device", at.display())
    );
}

/// A watchdog that is there and not to be had (another process holds it).
#[test]
fn an_open_that_fails_holds_nothing() {
    let (sys, dev) = kept("busy");
    let at = dev.join("watchdog0");
    let ended = open_asked(
        &sys,
        &at,
        "qcom_wdt",
        |_| {},
        |_| Err::<(), _>(Error::from_raw_os_error(libc::EBUSY)),
    );
    assert_eq!(
        ended,
        Err(format!(
            "the watchdog {} did not open through /proc: {}",
            at.display(),
            Error::from_raw_os_error(libc::EBUSY)
        ))
    );
}

/// What the check weighed is what gets opened: the node re-pointed between the two (here while the found line is
/// said, to the PMIC watchdog's number) is not followed.
#[test]
fn a_node_changed_after_the_check_is_not_what_gets_opened() {
    let (sys, dev) = kept("changed");
    let at = dev.join("watchdog0");
    let reached = RefCell::new(None);
    let ended = open_asked(
        &sys,
        &at,
        "qcom_wdt",
        |_| {
            fs::remove_file(&at).unwrap();
            symlink("/dev/zero", &at).unwrap();
        },
        |opened| {
            *reached.borrow_mut() = Some(fs::metadata(opened)?.rdev());
            Ok(())
        },
    );
    let (_, named) = ended.expect("opened");
    assert_eq!(
        (named.driver.as_str(), named.node.as_str()),
        ("qcom_wdt", "17c10000.watchdog")
    );
    let checked = fs::metadata("/dev/null").unwrap().rdev();
    assert_eq!(reached.into_inner(), Some(checked));
}

/// A run finds the line by one word, and the line says the lease is not read; the README names both, the usage too.
#[test]
fn the_unguarded_line_says_its_two_facts_where_a_reader_looks() {
    assert!(!UNGUARDED.contains(char::is_whitespace));
    let line = unguarded("x");
    let readme =
        fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("README.md")).unwrap();
    let usage = cli::usage();
    for said in [UNGUARDED, LEASE_NOT_READ] {
        assert!(line.contains(said), "{line}");
        assert!(usage.contains(said), "{usage}");
        assert!(readme.contains(&format!("`{said}`")), "the README: {said}");
    }
    assert_eq!(LEASE_NOT_READ, "the lease is not read");
}
