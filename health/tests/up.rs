//! `lpoco-health up` (docs item health-up-writes-the-lease): while the root's one well test passes, the root writes
//! the lease the petter reads, and in every other case it writes nothing. Run on made-up phones under
//! LPOCO_HEALTH_ROOT; what is written is read back and weighed by the petter's own code (lpoco-lease-petter), never
//! by a copy of its rule.
//!
//! Where each expected value comes from (a check names its source):
//! - the reach (600 s), the beat (30 s), `TimeoutStartSec=25s`, `OnActiveSec=1s`, `AccuracySec=1s`,
//!   `LogLevelMax=notice`, the file's one line, and the well test `systemctl is-active --quiet ssh.service`: surya's
//!   own part, surya-lab parts/up.toml at 3029bc5, shown on surya on 2026-12-26 (research surya-default-on-phone);
//! - the lease paths: surya's `/run/surya/lease` (that part) and walleye's `/run/walleye/lease`
//!   (google-walleye-lab device.toml, `[install.lease.*]`);
//! - the petter's line of a default boot, `--window 300 --hard-limit none --lease-ahead 660`: surya-lab device.toml,
//!   `[procedures.surya-default-boot]`; its beat of 2 s: lease-petter/README.md (`--beat`);
//! - `systemctl is-active`'s exit statuses: systemctl(1) (tests/fixtures/stand-in-systemctl);
//! - what `systemctl show` prints of the writer's service in each state, the running one included: captured on a
//!   virtual machine from the service itself, systemd 257 in surya's packed Debian root (tests/fixtures/up/show-*).

use lpoco_lease_petter::phone::LeaseFiles;
use lpoco_lease_petter::{beat, Beat, Guard, Held, Limits, Why, Written};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const SERVICE: &str = include_str!("../suite/lpoco-up.service");
const TIMER: &str = include_str!("../suite/lpoco-up.timer");
const CHECK: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/suite/checks/base/97-root-says-up.sh"
);
const LIB: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/suite/lib.sh");
const RUNNER: &str = env!("CARGO_BIN_EXE_lpoco-health");

const REACH: u64 = 600;
const WINDOW: u64 = 300;
const AHEAD: u64 = 660;
const BEAT: u64 = 2;
/// The exit status of a beat that found the root not well.
const UNWELL: i32 = 3;

/// The lab's default spelling of the well test: the one unit of a lab's root that must be active.
const SSH_ACTIVE: &str = "/usr/bin/systemctl is-active --quiet ssh.service";

/// The two phones' layouts: the lease's path.
const LEASES: [&str; 2] = ["/run/surya/lease", "/run/walleye/lease"];

/// A made-up phone of one layout.
struct Phone {
    root: PathBuf,
    lease: PathBuf,
}

impl Phone {
    fn new(name: &str) -> Phone {
        Phone::laid_out(name, LEASES[0])
    }

    fn laid_out(name: &str, lease: &str) -> Phone {
        let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("up-{name}"));
        let _ = fs::remove_dir_all(&root);
        for dir in ["usr/bin", "proc", "etc/lpoco-health"] {
            fs::create_dir_all(root.join(dir)).unwrap();
        }
        let phone = Phone {
            lease: root.join(lease.trim_start_matches('/')),
            root,
        };
        phone.program("usr/bin/systemctl");
        phone.declares(lease, SSH_ACTIVE);
        phone.uptime("100.42 7.00\n");
        phone
    }

    /// The stand-in, under `name` in this phone.
    fn program(&self, name: &str) {
        std::os::unix::fs::symlink(
            Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/stand-in-systemctl"),
            self.root.join(name),
        )
        .unwrap();
    }

    fn declares(&self, lease: &str, well: &str) {
        self.configured(&format!("# the phone's own\nLEASE={lease}\nWELL={well}\n"));
    }

    fn configured(&self, text: &str) {
        fs::write(self.root.join("etc/lpoco-health/up.env"), text).unwrap();
    }

    fn uptime(&self, text: &str) {
        fs::write(self.root.join("proc/uptime"), text).unwrap();
    }

    fn unit_is(&self, unit: &str, state: &str) {
        fs::write(self.root.join(format!("usr/bin/state-{unit}")), state).unwrap();
    }

    fn up(&self) -> Output {
        Command::new(RUNNER)
            .arg("up")
            .env("LPOCO_HEALTH_ROOT", &self.root)
            .output()
            .unwrap()
    }

    /// One beat of the timer: the uptime and ssh's state as they stand then.
    fn tick(&self, uptime: u64, state: &str) -> Option<i32> {
        self.uptime(&format!("{uptime}.42 7.00\n"));
        self.unit_is("ssh.service", state);
        self.up().status.code()
    }

    fn written(&self) -> Option<String> {
        fs::read_to_string(&self.lease).ok()
    }

    /// What `systemctl show` says of the writer's service.
    fn last_run(&self, shown: &str) {
        fs::write(self.root.join("usr/bin/show-lpoco-up.service"), shown).unwrap();
    }

    /// The health check's one line, run as the suite runs it, with this build's runner first on the PATH.
    fn check(&self) -> String {
        let runner = Path::new(RUNNER).parent().unwrap().display();
        let out = Command::new("sh")
            .arg(CHECK)
            .env("LPOCO_HEALTH_ROOT", &self.root)
            .env("LPOCO_HEALTH_LIB", LIB)
            .env(
                "PATH",
                format!("{runner}:{}", std::env::var("PATH").unwrap()),
            )
            .output()
            .unwrap();
        String::from_utf8_lossy(&out.stdout).trim().to_string()
    }

    /// The boot under the default petter's line until `end`, the petter's own reader and rule at each of its beats:
    /// the runner started every `OnUnitActiveSec` from `first`, with ssh's state at each uptime. The uptime and the
    /// reason of the petter's first fall back, if it has one.
    fn boot(
        &self,
        first: u64,
        end: u64,
        state: impl Fn(u64) -> &'static str,
    ) -> Option<(u64, Why)> {
        let every = seconds(line(TIMER, "OnUnitActiveSec"));
        let limits = Limits::new(WINDOW, None, AHEAD).unwrap();
        let mut files = LeaseFiles::at(self.lease.clone());
        let (mut written, mut held) = (Written::default(), Held::default());
        for now in 0..end {
            if now >= first && (now - first).is_multiple_of(every) {
                let code = self.tick(now, state(now));
                assert!(matches!(code, Some(0 | UNWELL)), "{now}: {code:?}");
            }
            if !now.is_multiple_of(BEAT) {
                continue;
            }
            let ([_, here], said) = files.texts();
            assert_eq!(said, None, "the petter opens what was written");
            let read = written
                .read(here.as_deref(), now, limits)
                .expect("a lease the petter takes");
            held = held.extended(read);
            if let Beat::FallBack(why) = beat(Some(now), held, Guard::Held, limits) {
                return Some((now, why));
            }
        }
        None
    }
}

/// The value of the one line `KEY=` of a unit.
fn line<'a>(unit: &'a str, key: &str) -> &'a str {
    let mut found = unit
        .lines()
        .filter_map(|l| l.strip_prefix(key)?.strip_prefix('='));
    let value = found.next().unwrap_or_else(|| panic!("no {key}= line"));
    assert!(found.next().is_none(), "{key}= twice");
    value
}

fn seconds(word: &str) -> u64 {
    word.trim_end_matches('s').parse().expect(word)
}

#[test]
fn a_well_root_moves_the_lease_ahead_at_each_beat() {
    for (at, lease) in LEASES.into_iter().enumerate() {
        let phone = Phone::laid_out(&format!("ticks-{at}"), lease);
        assert_eq!(phone.written(), None);
        assert_eq!(phone.tick(100, "active"), Some(0));
        assert_eq!(phone.written(), Some(format!("{}\n", 100 + REACH)));
        assert_eq!(phone.tick(130, "active"), Some(0));
        assert_eq!(phone.written(), Some(format!("{}\n", 130 + REACH)));
    }
}

#[test]
fn a_root_that_is_not_well_writes_nothing() {
    let phone = Phone::new("not-well");
    for state in ["inactive", "failed", "activating", "deactivating"] {
        assert_eq!(phone.tick(100, state), Some(UNWELL), "{state}");
        assert_eq!(phone.written(), None, "{state}");
    }
    fs::remove_file(phone.root.join("usr/bin/state-ssh.service")).unwrap();
    assert_eq!(phone.up().status.code(), Some(UNWELL), "a unit not there");
    assert_eq!(phone.written(), None);

    // the last lease is left to lapse, not moved and not taken away
    assert_eq!(phone.tick(100, "active"), Some(0));
    assert_eq!(phone.tick(400, "failed"), Some(UNWELL));
    assert_eq!(phone.written(), Some("700\n".to_string()));
}

/// What well is belongs to the phone: the declaration's program and arguments, whatever they are.
#[test]
fn the_well_test_is_the_one_line_the_phone_names() {
    let phone = Phone::new("own-test");
    phone.program("usr/bin/pocket-is-well");
    phone.declares(
        LEASES[0],
        "/usr/bin/pocket-is-well is-active --quiet modem.service",
    );
    phone.unit_is("ssh.service", "active");
    assert_eq!(phone.up().status.code(), Some(UNWELL), "ssh is not asked");
    phone.unit_is("modem.service", "active");
    assert_eq!(phone.up().status.code(), Some(0));
    assert_eq!(phone.written(), Some("700\n".to_string()));
}

/// Nothing is written and the unit fails, so that it shows among the failed units.
fn refuses(phone: &Phone, why: &str) {
    let out = phone.up();
    assert_eq!(out.status.code(), Some(1), "{why}: {out:?}");
    assert_eq!(phone.written(), None, "{why}");
    let said = String::from_utf8_lossy(&out.stderr);
    assert!(said.contains("nothing is written"), "{why}: {said}");
    // the unit's LogLevelMax=notice drops a line that names no level
    assert!(said.starts_with("<3>"), "{why}: {said}");
}

#[test]
fn an_uptime_that_is_garbage_or_cannot_be_read_writes_nothing() {
    let phone = Phone::new("uptime");
    phone.unit_is("ssh.service", "active");
    for text in [
        "",
        "soon 7.00\n",
        "-3 1.00\n",
        "18446744073709551615.00 1.00\n",
    ] {
        phone.uptime(text);
        refuses(&phone, text);
    }
    fs::remove_file(phone.root.join("proc/uptime")).unwrap();
    refuses(&phone, "no /proc/uptime");
}

#[test]
fn a_declaration_that_cannot_be_taken_writes_nothing() {
    let phone = Phone::new("declaration");
    phone.unit_is("ssh.service", "active");
    let well = format!("WELL={SSH_ACTIVE}\n");
    for text in [
        String::new(),
        well.clone(),
        "LEASE=/run/surya/lease\n".to_string(),
        format!("LEASE=run/surya/lease\n{well}"),
        format!("LEASE=/run/../etc/lease\n{well}"),
        format!("LEASE=/\n{well}"),
        "LEASE=/run/surya/lease\nWELL=\n".to_string(),
        "LEASE=/run/surya/lease\nWELL=systemctl is-active --quiet ssh.service\n".to_string(),
        "LEASE=/run/surya/lease\nWELL=\"/usr/bin/systemctl is-active ssh.service\"\n".to_string(),
        "LEASE=/run/surya/lease\nWELL=/usr/bin/test ! -e \"/run/stop\"\n".to_string(),
        "LEASE=/run/surya/lease\nWELL=/usr/bin/test ! -e '/run/stop'\n".to_string(),
        format!("LEASE=/run/surya/lease\n{well}{well}"),
        format!("LEASE=/run/surya/lease\n{well}REACH=999999\n"),
        format!("LEASE=/run/surya/lease\n{well}and more\n"),
    ] {
        phone.configured(&text);
        refuses(&phone, &text);
    }
    fs::remove_file(phone.root.join("etc/lpoco-health/up.env")).unwrap();
    refuses(&phone, "no up.env");
}

#[test]
fn a_well_test_that_gives_no_answer_writes_nothing() {
    let phone = Phone::new("no-answer");
    phone.unit_is("ssh.service", "active");
    phone.declares(LEASES[0], "/usr/bin/systemctl die");
    refuses(&phone, "killed by a signal");
    fs::remove_file(phone.root.join("usr/bin/systemctl")).unwrap();
    phone.declares(LEASES[0], SSH_ACTIVE);
    refuses(&phone, "no such program");
}

/// Opening a watchdog's node arms it: what stands at the lease's place is written only where it is a plain file,
/// which is all the petter reads there.
#[test]
fn a_lease_place_that_is_no_plain_file_is_not_written() {
    let phone = Phone::new("not-a-file");
    phone.unit_is("ssh.service", "active");
    fs::create_dir_all(&phone.lease).unwrap();
    let not_written = |what: &str| {
        let out = phone.up();
        assert_eq!(out.status.code(), Some(1), "{what}: {out:?}");
        let said = String::from_utf8_lossy(&out.stderr);
        assert!(said.contains("no plain file"), "{what}: {said}");
    };
    not_written("a folder");

    fs::remove_dir(&phone.lease).unwrap();
    let elsewhere = phone.root.join("elsewhere");
    fs::write(&elsewhere, "kept\n").unwrap();
    std::os::unix::fs::symlink(&elsewhere, &phone.lease).unwrap();
    not_written("a link");
    assert_eq!(fs::read_to_string(&elsewhere).unwrap(), "kept\n");
}

#[test]
fn a_lease_that_cannot_be_written_is_said() {
    let phone = Phone::new("cannot-write");
    phone.unit_is("ssh.service", "active");
    fs::create_dir_all(phone.root.join("run")).unwrap();
    fs::write(phone.root.join("run/surya"), "a file where the folder goes").unwrap();
    refuses(&phone, "no folder");
}

/// What systemd says of a unit killed once at `killed` and started again: `activating` meanwhile. 45 s is far
/// longer than a restart takes, so that a beat of the timer surely finds it so.
fn killed_once_at(killed: u64) -> impl Fn(u64) -> &'static str {
    move |now| {
        if (killed..killed + 45).contains(&now) {
            "activating"
        } else {
            "active"
        }
    }
}

#[test]
fn the_petter_holds_a_well_root_and_a_restart_of_its_unit_costs_nothing() {
    let phone = Phone::new("killed-once");
    assert_eq!(phone.boot(40, 4000, killed_once_at(1000)), None);
}

#[test]
fn a_root_no_longer_well_lets_the_petter_fall_back_within_the_reach() {
    let phone = Phone::new("stopped");
    let stopped = 1000;
    let ended = phone.boot(
        40,
        4000,
        |now| {
            if now < stopped {
                "active"
            } else {
                "inactive"
            }
        },
    );
    let Some((at, Why::LeaseLapsed { deadline })) = ended else {
        panic!("not a lapsed lease: {ended:?}");
    };
    // the last write was at most one period before the stop, and reaches `REACH`
    assert!(
        (stopped - 30 + REACH..=stopped + REACH).contains(&deadline),
        "{deadline}"
    );
    assert!(at >= deadline && at < deadline + BEAT, "{at} {deadline}");
}

#[test]
fn a_root_that_never_comes_up_ends_at_the_window() {
    let phone = Phone::new("never-up");
    assert_eq!(
        phone.boot(20, 4000, |_| "failed"),
        Some((WINDOW, Why::NoLease))
    );
    assert_eq!(phone.written(), None);
}

/// The units are surya's shown ones, run by the package's program; the status of a root not well is no failure of
/// the unit, as surya's `ExecCondition=` skipped such a start.
#[test]
fn the_units_beat_and_end_as_surya_showed() {
    assert_eq!(line(SERVICE, "Type"), "oneshot");
    assert_eq!(line(SERVICE, "TimeoutStartSec"), "25s");
    assert_eq!(line(SERVICE, "ExecStart"), "/usr/bin/lpoco-health up");
    assert_eq!(line(SERVICE, "SuccessExitStatus"), UNWELL.to_string());
    assert_eq!(line(SERVICE, "LogLevelMax"), "notice");
    assert_eq!(
        line(SERVICE, "ConditionPathExists"),
        "/etc/lpoco-health/up.env"
    );
    assert_eq!(line(TIMER, "OnActiveSec"), "1s");
    assert_eq!(line(TIMER, "OnUnitActiveSec"), "30s");
    assert_eq!(line(TIMER, "AccuracySec"), "1s");
    assert_eq!(line(TIMER, "WantedBy"), "timers.target");
}

/// What `systemctl show` printed of lpoco-up.service after a beat that wrote, one that found the root not well,
/// one that could not tell, before any beat and while one runs.
const WROTE: &str = include_str!("fixtures/up/show-wrote");
const RUNNING: &str = include_str!("fixtures/up/show-running");
const UNWELL_RUN: &str = include_str!("fixtures/up/show-unwell");
const FAILED_RUN: &str = include_str!("fixtures/up/show-failed");
const NO_RUN: &str = include_str!("fixtures/up/show-none");

#[test]
fn the_check_passes_only_when_the_last_beat_wrote_and_the_lease_is_ahead() {
    let phone = Phone::new("check");
    phone.uptime("500.10 900.00\n");
    fs::create_dir_all(phone.lease.parent().unwrap()).unwrap();
    fs::write(&phone.lease, "1090\n").unwrap();
    phone.unit_is("lpoco-up.timer", "active");
    phone.last_run(WROTE);
    let good = phone.check();
    assert!(good.starts_with("pass root-says-up power "), "{good}");

    for (timer, run, lease) in [
        ("inactive", WROTE, Some("1090\n")),
        // a lab machine writes the same file: the lease alone does not say the root does
        ("active", UNWELL_RUN, Some("1090\n")),
        ("active", FAILED_RUN, Some("1090\n")),
        ("active", NO_RUN, Some("1090\n")),
        ("active", WROTE, Some("499\n")),
        ("active", WROTE, Some("soon\n")),
        ("active", WROTE, None),
    ] {
        phone.unit_is("lpoco-up.timer", timer);
        phone.last_run(run);
        match lease {
            Some(text) => fs::write(&phone.lease, text).unwrap(),
            None => {
                let _ = fs::remove_file(&phone.lease);
            }
        }
        let said = phone.check();
        assert!(
            said.starts_with("fail root-says-up power "),
            "{timer} {run:?} {lease:?}: {said}"
        );
    }

    phone.configured("LEASE=/run/surya/lease\n");
    let said = phone.check();
    assert!(said.starts_with("fail root-says-up power "), "{said}");
}

/// While a beat runs, systemd's result and status read as a success: the check waits for its end, and fails one that
/// does not end.
#[test]
fn a_running_beat_is_not_taken_for_one_that_wrote() {
    let phone = Phone::new("running");
    phone.uptime("500.10 900.00\n");
    fs::create_dir_all(phone.lease.parent().unwrap()).unwrap();
    fs::write(&phone.lease, "1090\n").unwrap();
    phone.unit_is("lpoco-up.timer", "active");

    let once = phone.root.join("usr/bin/show-lpoco-up.service.once");
    fs::write(&once, RUNNING).unwrap();
    phone.last_run(UNWELL_RUN);
    let said = phone.check();
    assert!(said.contains("found the root not well"), "{said}");

    fs::write(&once, RUNNING).unwrap();
    phone.last_run(WROTE);
    let said = phone.check();
    assert!(said.starts_with("pass root-says-up power "), "{said}");

    phone.last_run(RUNNING);
    let said = phone.check();
    assert!(said.starts_with("fail root-says-up power "), "{said}");
    assert!(said.contains("still running"), "{said}");
}

/// A root without the part is not ill: nothing says it writes a lease of its own.
#[test]
fn the_check_skips_a_root_that_declares_no_writer() {
    let phone = Phone::new("check-none");
    fs::remove_file(phone.root.join("etc/lpoco-health/up.env")).unwrap();
    let said = phone.check();
    assert!(said.starts_with("skip root-says-up power "), "{said}");
}
