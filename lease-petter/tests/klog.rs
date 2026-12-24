//! The two kernel-log lines a run reads to know whether the boot is guarded, word for word (linux-phone-oco/docs
//! item lease-petter-shared): the whole record as written, when each is due (at every change, and once a minute of
//! uptime while it stays), and a petter's own writes. What each says is the contract; the README shows the same.
//!
//! The stand-in watchdog is /dev/null (1:3, linux Documentation/admin-guide/devices.txt) behind a node named
//! watchdog0, and a file stands for /dev/kmsg.

use lpoco_lease_petter::klog::{record_in, Guarding, Stated, LEASE_NOT_READ, PREFIX, RECORD_MAX};
use lpoco_lease_petter::phone::Phone;
use lpoco_lease_petter::way_back::WayBack;
use lpoco_lease_petter::{FallBack, Guard};
use std::fs;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};

const GUARDED_RECORD: &str =
    "<4>lpoco-lease-petter: GUARDED: /dev/watchdog0 qcom_wdt 17c10000.watchdog\n";
const WHY: &str = "no watchdog at /dev/watchdog0: there is no such device";
const UNGUARDED_RECORD: &str = "<4>lpoco-lease-petter: UNGUARDED: no watchdog at /dev/watchdog0: there is no such device - no watchdog guards the boot and the lease is not read: it ends at the window unless a watchdog is taken first; asked again every beat\n";

fn guarded() -> Guarding {
    Guarding::Guarded {
        device: "/dev/watchdog0".into(),
        driver: "qcom_wdt".into(),
        node: "17c10000.watchdog".into(),
    }
}

fn unguarded(why: &str) -> Guarding {
    Guarding::Unguarded { why: why.into() }
}

/// The record the petter writes for `line`.
fn record(line: &str) -> String {
    let mut buffer = [0; RECORD_MAX];
    String::from_utf8(record_in(&mut buffer, format_args!("{line}")).to_vec()).unwrap()
}

/// The kernel takes no longer write: a long line is cut between characters and still ends as a line.
#[test]
fn a_record_longer_than_the_kernel_takes_is_cut() {
    let cut = record(&"é".repeat(RECORD_MAX));
    assert!(
        cut.len() <= RECORD_MAX && cut.len() > RECORD_MAX - 3,
        "{}",
        cut.len()
    );
    assert!(cut.starts_with(PREFIX) && cut.ends_with("é\n"), "{cut}");
}

#[test]
fn the_two_records_word_for_word() {
    assert_eq!(record(&guarded().to_string()), GUARDED_RECORD);
    assert_eq!(record(&unguarded(WHY).to_string()), UNGUARDED_RECORD);
    assert_eq!(PREFIX, "<4>lpoco-lease-petter: ");
    assert!(UNGUARDED_RECORD.contains(LEASE_NOT_READ));
}

/// One word is inside the other, so a reader matches from the prefix: what stands before the word is the same.
#[test]
fn a_search_from_the_prefix_tells_them_apart() {
    let search = "lpoco-lease-petter: GUARDED: ";
    assert!(GUARDED_RECORD.contains(search));
    assert!(!UNGUARDED_RECORD.contains(search));
    assert!(UNGUARDED_RECORD.contains("lpoco-lease-petter: UNGUARDED: "));
}

/// The clock is the caller's: uptime in seconds, whatever the beat.
#[test]
fn a_line_is_due_at_every_change_and_once_a_minute_while_it_stays() {
    let mut said = Stated::default();
    let why = unguarded(WHY);
    let line = why.to_string();
    assert_eq!(said.due(&why, 5), Some(line.clone()));
    for now_s in [5, 6, 30, 64] {
        assert_eq!(said.due(&why, now_s), None, "at {now_s} s");
    }
    assert_eq!(said.due(&why, 65), Some(line.clone()));
    assert_eq!(said.due(&why, 124), None);
    // a beat that comes late writes then, and the next minute counts from there
    assert_eq!(said.due(&why, 190), Some(line.clone()));
    assert_eq!(said.due(&why, 249), None);
    // another reason is a change, and so is holding the watchdog
    let other = unguarded("another reason");
    assert_eq!(said.due(&other, 249), Some(other.to_string()));
    assert_eq!(said.due(&why, 250), Some(line));
    assert_eq!(said.due(&guarded(), 251), Some(guarded().to_string()));
    assert_eq!(said.due(&guarded(), 310), None);
    assert_eq!(said.due(&guarded(), 311), Some(guarded().to_string()));
}

/// A sysfs tree with watchdog0 bound to no driver yet, its node, and an empty kernel log.
fn phone(name: &str) -> (PathBuf, PathBuf, PathBuf) {
    let at = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("lease-petter-klog-{name}"));
    let _ = fs::remove_dir_all(&at);
    let sys = at.join("sys");
    let device = sys.join("devices/17c10000.watchdog");
    let class = sys.join("class/watchdog/watchdog0");
    fs::create_dir_all(&device).unwrap();
    fs::create_dir_all(sys.join("drivers/qcom_wdt")).unwrap();
    fs::create_dir_all(&class).unwrap();
    fs::write(class.join("dev"), "1:3\n").unwrap();
    symlink(&device, class.join("device")).unwrap();
    let node = at.join("watchdog0");
    symlink("/dev/null", &node).unwrap();
    let log = at.join("kmsg");
    fs::write(&log, "").unwrap();
    (sys, node, log)
}

/// The records of the two lines in the log, as written.
fn contract(log: &Path) -> Vec<String> {
    fs::read_to_string(log)
        .unwrap()
        .split_inclusive('\n')
        .filter(|r| r.contains(": GUARDED: ") || r.contains(": UNGUARDED: "))
        .map(str::to_string)
        .collect()
}

#[test]
fn a_petter_writes_the_line_at_each_change_of_state() {
    let (sys, node, log) = phone("change");
    let way_back = WayBack::open(FallBack::Restart, &log);
    let mut petter = Phone::open(node.clone(), "qcom_wdt".into(), sys.clone(), way_back);
    let why = format!(
        "not opening the watchdog {}: sysfs says watchdog0, driver not known, device 17c10000.watchdog, identity not known; the driver asked for is qcom_wdt",
        node.display()
    );
    let first = record(&unguarded(&why).to_string());
    assert_eq!(contract(&log), [first.as_str()]);
    assert_eq!(petter.guard(), Guard::Unguarded);
    assert_eq!(
        contract(&log),
        [first.as_str()],
        "unchanged, within a minute"
    );

    // the driver is bound: taken on the next beat, and said
    symlink(
        sys.join("drivers/qcom_wdt"),
        sys.join("devices/17c10000.watchdog/driver"),
    )
    .unwrap();
    assert_eq!(petter.guard(), Guard::Held);
    let second = format!(
        "<4>lpoco-lease-petter: GUARDED: {} qcom_wdt 17c10000.watchdog\n",
        node.display()
    );
    assert_eq!(contract(&log), [first.as_str(), second.as_str()]);
    assert_eq!(petter.guard(), Guard::Held);
    assert_eq!(contract(&log), [first.as_str(), second.as_str()]);
    // every record of the petter's starts the same way, and no other one starts with either word
    for line in fs::read_to_string(&log).unwrap().split_inclusive('\n') {
        let said = line.strip_prefix(PREFIX).expect(line);
        assert!(
            contract(&log).iter().any(|c| c == line)
                || !(said.starts_with("GUARDED") || said.starts_with("UNGUARDED")),
            "{line}"
        );
    }
}

#[test]
fn the_readme_gives_both_lines_exactly() {
    let readme =
        fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("README.md")).unwrap();
    for record in [GUARDED_RECORD, UNGUARDED_RECORD] {
        assert!(readme.contains(record.trim_end()), "the README: {record}");
    }
}
