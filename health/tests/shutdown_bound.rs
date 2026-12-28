//! A shutdown that ends in time (parts shutdown-ends/sysrq and shutdown-ends/watchdog of the debian distribution,
//! src/shutdown_bound.rs and src/restart_watchdog.rs, health/README.md "A shutdown that ends in time"): the hook
//! systemd-shutdown runs, run here as it stands on made-up phones under LPOCO_HEALTH_ROOT with a file standing in for
//! /proc/sysrq-trigger, and the three health lines. The counting is fed with the lines the hook's own run wrote, never
//! with typed stand-ins.
//!
//! Where each expected value comes from (a check names its source):
//! - the keys: s a sync, o a power-off, b a restart with no device shutdown (linux v7.3,
//!   Documentation/admin-guide/sysrq.rst); each write to the trigger is one key (drivers/tty/sysrq.c);
//! - the verbs a hook is given (reboot, poweroff, halt, kexec): systemd-shutdown(8);
//! - the bound of 20 s where nothing else is said: the petter's own for a hung device shutdown (lpoco-lease-petter,
//!   SHUTDOWN_S); the least taken, 10 s: walleye's restart took 3.7 s from the call to "Restarting system"
//!   (google-walleye-lab research proven-8-run-79);
//! - the pstore backend's name and "(null)" with none: /sys/module/pstore/parameters/backend (fs/pstore/platform.c,
//!   kernel/params.c param_get_charp); the records' names, console-ramoops-0 and pmsg-ramoops-0: fs/pstore/inode.c;
//!   where systemd-pstore moves them: systemd-pstore.service(8), /var/lib/systemd/pstore/;
//! - WATCHDOG_USEC in a hook's environment: the restart watchdog's time in microseconds, 0 at a poweroff, set by the
//!   manager for systemd-shutdown (systemd 257.9 src/core/main.c, become_shutdown), whose hooks inherit it;
//! - busctl's answer for RebootWatchdogUSec, `t 30000000`: the form `busctl get-property` of
//!   org.freedesktop.systemd1.Manager printed on the lab host (`t 600000000` with systemd's default);
//! - the watchdog's maximum: /sys/class/watchdog/watchdog0/max_timeout in seconds (linux
//!   drivers/watchdog/watchdog_dev.c), there with CONFIG_WATCHDOG_SYSFS;
//! - systemd's default of 10 min for RebootWatchdogSec, more than surya's watchdog holds: surya-lab
//!   research/surya-reboot-hang-ends/2026-12-25-proven.

use std::fs;
use std::os::unix::fs::{symlink, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::time::{Duration, Instant};

const HOOK: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/suite/lpoco-shutdown-bound");
const PART: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../osfact/distributions/debian/parts/shutdown-ends/sysrq.toml"
);
const WATCHDOG_PART: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../osfact/distributions/debian/parts/shutdown-ends/watchdog.toml"
);
/// The check script both parts place, and no package ships.
const CHECK: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/suite/lpoco-shutdown-bound.check.sh"
);
/// Where PID 1's `exe` leads while systemd shuts down (systemd src/basic/build-path.h, SYSTEMD_SHUTDOWN_BINARY_PATH,
/// on a merged /usr).
const SHUTDOWN_EXE: &str = "/usr/lib/systemd/systemd-shutdown";
const LIB: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/suite/lib.sh");
const RUNNER: &str = env!("CARGO_BIN_EXE_lpoco-health");

const AT: &str = "usr/lib/systemd/system-shutdown/lpoco-shutdown-bound";
const BOUND: &str = "etc/lpoco-health/shutdown-bound";
const TRIGGER: &str = "proc/sysrq-trigger";
const DROP_IN: &str = "etc/systemd/system.conf.d/surya-hung-restart-ends.conf";
const MAX: &str = "sys/class/watchdog/watchdog0/max_timeout";
const LAB_MAX: &str = "etc/lpoco-health/watchdog-max";
/// A made-up systemctl's neighbour: busctl, asked for the one property, answering the file `holds` beside it.
const BUSCTL: &str = "#!/bin/sh
[ \"$*\" = \"get-property org.freedesktop.systemd1 /org/freedesktop/systemd1 org.freedesktop.systemd1.Manager \
RebootWatchdogUSec\" ] || exit 64
cat \"${0%/*}/holds\"
";
/// Boot ids as the kernel writes them, made up: this start's, the next one's and a later one's.
const BOOT: &str = "00000000-0000-4000-8000-000000000001";
const NEXT_BOOT: &str = "00000000-0000-4000-8000-000000000002";
const LATER_BOOT: &str = "00000000-0000-4000-8000-000000000003";
/// The bound the runs that wait it out are given: the least the hook takes.
const SHORT_S: u64 = 10;
/// How much later than its time a key may be seen on a loaded machine.
const LATE: Duration = Duration::from_secs(4);

/// A made-up phone with the hook installed, the trigger file and the logs, and no bound asked yet.
struct Phone {
    root: PathBuf,
}

impl Phone {
    fn new(name: &str) -> Phone {
        let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("shutdown-{name}"));
        let _ = fs::remove_dir_all(&root);
        for dir in [
            "usr/bin",
            "usr/lib/systemd/system-shutdown",
            "etc/lpoco-health",
            "proc/sys/kernel/random",
            "dev",
            "sys/module/pstore/parameters",
            "sys/fs/pstore",
            "var/lib/systemd/pstore",
            "proc/1",
        ] {
            fs::create_dir_all(root.join(dir)).unwrap();
        }
        let phone = Phone { root };
        phone.pid1(Some(SHUTDOWN_EXE), None);
        symlink(RUNNER, phone.root.join("usr/bin/lpoco-health")).unwrap();
        fs::copy(HOOK, phone.root.join(AT)).unwrap();
        fs::set_permissions(phone.root.join(AT), fs::Permissions::from_mode(0o755)).unwrap();
        phone.write(TRIGGER, "");
        phone.write("dev/kmsg", "");
        phone.write("dev/pmsg0", "");
        phone.write("proc/sys/kernel/random/boot_id", &format!("{BOOT}\n"));
        phone.write("sys/module/pstore/parameters/backend", "ramoops\n");
        phone
    }

    fn asking(name: &str, bound: &str) -> Phone {
        let phone = Phone::new(name);
        phone.write(BOUND, bound);
        phone
    }

    fn write(&self, at: &str, text: &str) {
        fs::write(self.root.join(at), text).unwrap();
    }

    /// What /proc says of PID 1: where its `exe` leads and its `comm`, or neither.
    fn pid1(&self, exe: Option<&str>, comm: Option<&str>) {
        let _ = fs::remove_file(self.root.join("proc/1/exe"));
        let _ = fs::remove_file(self.root.join("proc/1/comm"));
        if let Some(exe) = exe {
            symlink(exe, self.root.join("proc/1/exe")).unwrap();
        }
        if let Some(comm) = comm {
            self.write("proc/1/comm", comm);
        }
    }

    /// A root that takes no sysrq leg: the watchdog's part alone places no hook.
    fn without_the_hook(self) -> Phone {
        fs::remove_file(self.root.join(AT)).unwrap();
        self
    }

    fn read(&self, at: &str) -> String {
        fs::read_to_string(self.root.join(at)).unwrap()
    }

    /// The hook with the verb under a runner of its own, as systemd-shutdown's runs it: it ends `then_s` seconds
    /// after the hook, as where another hook takes that long.
    fn runner(&self, verb: &str, then_s: u64) -> Command {
        let mut runner = Command::new("sh");
        runner
            .arg("-c")
            .arg("sh \"$0\" \"$1\"; status=$?; sleep \"$2\"; exit $status")
            .arg(self.root.join(AT))
            .arg(verb)
            .arg(then_s.to_string())
            .env("LPOCO_HEALTH_ROOT", &self.root)
            .env_remove("WATCHDOG_USEC");
        runner
    }

    /// The hook run as systemd-shutdown's runner hands it the watchdog's time, and what it logged.
    fn says_with_watchdog(&self, verb: &str, watchdog_usec: u64) -> String {
        let out = self
            .runner(verb, 0)
            .env("WATCHDOG_USEC", watchdog_usec.to_string())
            .output()
            .unwrap();
        assert!(out.status.success(), "{out:?}");
        self.read("dev/kmsg")
    }

    /// The watchdog leg as its part places it, and systemd answering `holds` for it.
    fn with_watchdog(&self, holds: &str) {
        let part = fs::read_to_string(WATCHDOG_PART).unwrap();
        let content = part
            .split_once(&format!("path = \"{DROP_IN}\""))
            .and_then(|(_, rest)| rest.split_once("content = '''\n"))
            .and_then(|(_, rest)| rest.split_once("'''"))
            .map(|(content, _)| content)
            .expect("the watchdog part places the drop-in");
        fs::create_dir_all(self.root.join("etc/systemd/system.conf.d")).unwrap();
        self.write(DROP_IN, content);
        self.write("usr/bin/busctl", BUSCTL);
        fs::set_permissions(
            self.root.join("usr/bin/busctl"),
            fs::Permissions::from_mode(0o755),
        )
        .unwrap();
        self.write("usr/bin/holds", &format!("{holds}\n"));
    }

    fn max(&self, seconds: u32) {
        fs::create_dir_all(self.root.join("sys/class/watchdog/watchdog0")).unwrap();
        self.write(MAX, &format!("{seconds}\n"));
    }

    /// The hook run, and how long it took to give its caller its output back.
    fn hook(&self, verb: &str) -> (Output, Duration) {
        let started = Instant::now();
        let out = self.runner(verb, 0).output().unwrap();
        (out, started.elapsed())
    }

    /// The hook returned at once and well: nothing it armed holds its caller.
    fn armed(&self, verb: &str) -> Instant {
        let started = Instant::now();
        let (out, took) = self.hook(verb);
        assert!(out.status.success(), "{out:?}");
        assert!(took < Duration::from_secs(1), "the hook took {took:?}");
        assert_eq!(self.read(TRIGGER), "", "a key before the bound");
        started
    }

    /// Waits until the trigger file says `keys`, and says when that was since `started`.
    fn keys(&self, started: Instant, keys: &str, due: Duration) -> Duration {
        while self.read(TRIGGER) != keys {
            assert!(
                started.elapsed() < due + LATE,
                "after {:?} the trigger says {:?}, not {keys:?}; the log:\n{}",
                started.elapsed(),
                self.read(TRIGGER),
                self.read("dev/kmsg")
            );
            std::thread::sleep(Duration::from_millis(100));
        }
        started.elapsed()
    }

    /// The health check's three lines, as the suite runs it.
    fn check(&self) -> Vec<String> {
        let path = format!(
            "{}:{}",
            self.root.join("usr/bin").display(),
            std::env::var("PATH").unwrap()
        );
        // as the runner runs it (src/main.rs, run_check): the script by itself, which finds the library on its own
        let out = Command::new("sh")
            .arg(CHECK)
            .env("LPOCO_HEALTH_LIB", LIB)
            .env("PATH", path)
            .env("LPOCO_HEALTH_ROOT", &self.root)
            .output()
            .unwrap();
        assert!(out.status.success(), "{out:?}");
        String::from_utf8(out.stdout)
            .unwrap()
            .lines()
            .map(String::from)
            .collect()
    }

    /// The outcome and the detail of the line of `test`.
    fn line(&self, test: &str) -> (String, String) {
        let lines = self.check();
        let found = lines.iter().find_map(|l| {
            let mut words = l.splitn(4, ' ');
            let (outcome, name, _component, detail) =
                (words.next()?, words.next()?, words.next()?, words.next()?);
            (name == test).then(|| (outcome.to_string(), detail.to_string()))
        });
        found.unwrap_or_else(|| panic!("no line of {test}: {lines:?}"))
    }

    /// Keeps `log` as the next start finds it: at `at`, each record as the kernel's console writes it.
    fn keeps(&self, at: &str, log: &str) {
        let console: String = log
            .lines()
            .map(|l| {
                let text = l.split_once('>').map_or(l, |(_, text)| text);
                format!("[ 1525.660000] {text}\n")
            })
            .collect();
        self.write(at, &console);
    }

    /// This phone at the next start: another boot id, the logs empty.
    fn next_start(&self) {
        self.write("proc/sys/kernel/random/boot_id", &format!("{NEXT_BOOT}\n"));
        self.write("dev/kmsg", "");
    }
}

/// The count of a health line's detail, without the schema it names first.
fn record(detail: &str) -> serde_json::Value {
    let mut said: serde_json::Value =
        serde_json::from_str(detail).unwrap_or_else(|e| panic!("{detail}: {e}"));
    let schema = said.as_object_mut().and_then(|o| o.remove("$schema"));
    assert!(
        schema.is_some_and(|s| s
            .as_str()
            .is_some_and(|s| s.ends_with("/health/schema/shutdown-bound-fired.schema.json"))),
        "{detail}"
    );
    said
}

#[test]
fn a_reboot_that_has_not_ended_is_restarted_by_sysrq_b_after_the_bound_and_counted_at_the_next_start(
) {
    let phone = Phone::asking("reboot", &format!("{SHORT_S}\n"));
    let started = phone.armed("reboot");
    let armed = phone.read("dev/kmsg");
    // an error's priority, which a kernel started `quiet` still keeps: the next start counts by these lines
    assert!(
        armed.contains(&format!(
            "<3>lpoco-shutdown-bound: ARMED boot={BOOT} verb=reboot bound={SHORT_S}s"
        )),
        "{armed}"
    );
    // s ahead of b: what is still dirty is written first
    let at = phone.keys(started, "sb", Duration::from_secs(SHORT_S + 1));
    assert!(at >= Duration::from_secs(SHORT_S), "b after {at:?}");
    std::thread::sleep(Duration::from_secs(2));
    assert_eq!(phone.read(TRIGGER), "sb", "b once");
    let log = phone.read("dev/kmsg");
    assert!(
        log.contains(&format!(
            "<3>lpoco-shutdown-bound: FIRED boot={BOOT} verb=reboot key=b"
        )),
        "{log}"
    );
    assert!(
        phone.read("dev/pmsg0").contains("FIRED"),
        "pmsg keeps it too"
    );

    phone.keeps("sys/fs/pstore/console-ramoops-0", &log);
    phone.next_start();
    let (outcome, detail) = phone.line("shutdown-bound-fired");
    assert_eq!(outcome, "pass", "{detail}");
    assert_eq!(
        record(&detail),
        serde_json::json!({"armed": 1, "fired": 1, "poweroffs_ended_as_restart": 0, "unbounded": 0})
    );
}

#[test]
fn the_bound_counts_from_the_end_of_all_hooks_so_a_slow_one_is_not_cut() {
    const SLOW_S: u64 = 13;
    let phone = Phone::asking("slow-neighbour", &format!("{SHORT_S}\n"));
    let started = Instant::now();
    let mut runner = phone.runner("reboot", SLOW_S).spawn().unwrap();
    std::thread::sleep(Duration::from_secs(SHORT_S + 2));
    assert_eq!(phone.read(TRIGGER), "", "a key while a hook still runs");
    let at = phone.keys(started, "sb", Duration::from_secs(SLOW_S + SHORT_S + 1));
    assert!(
        at >= Duration::from_secs(SLOW_S + SHORT_S),
        "b after {at:?}"
    );
    assert!(runner.wait().unwrap().success());
}

#[test]
fn a_poweroff_that_has_not_ended_is_tried_by_o_then_restarted_by_b_and_counted_as_that() {
    let phone = Phone::asking("poweroff", &format!("{SHORT_S}\n"));
    let started = phone.armed("poweroff");
    phone.keys(started, "so", Duration::from_secs(SHORT_S + 1));
    let at = phone.keys(started, "sob", Duration::from_secs(2 * SHORT_S + 1));
    assert!(at >= Duration::from_secs(SHORT_S + 10), "b after {at:?}");
    let log = phone.read("dev/kmsg");
    for said in ["verb=poweroff key=o", "verb=poweroff key=b"] {
        assert!(log.contains(&format!("FIRED boot={BOOT} {said}")), "{log}");
    }

    // systemd-pstore has moved the record
    phone.keeps("var/lib/systemd/pstore/console-ramoops-0", &log);
    phone.next_start();
    let one = serde_json::json!({"armed": 1, "fired": 1, "poweroffs_ended_as_restart": 1, "unbounded": 0});
    assert_eq!(record(&phone.line("shutdown-bound-fired").1), one);
    assert_eq!(
        record(&phone.line("shutdown-bound-fired").1),
        one,
        "one firing is counted once, however often it is read"
    );
    // the record is gone, the count stays
    fs::remove_file(phone.root.join("var/lib/systemd/pstore/console-ramoops-0")).unwrap();
    assert_eq!(record(&phone.line("shutdown-bound-fired").1), one);
    // a record that came back damaged is not another start
    phone.keeps(
        "sys/fs/pstore/console-ramoops-0",
        &log.replace(BOOT, &BOOT.replace('4', "#")),
    );
    assert_eq!(record(&phone.line("shutdown-bound-fired").1), one);
    // another start's firing is another count
    phone.keeps(
        "sys/fs/pstore/pmsg-ramoops-0",
        &log.replace(BOOT, LATER_BOOT),
    );
    assert_eq!(
        record(&phone.line("shutdown-bound-fired").1),
        serde_json::json!({"armed": 2, "fired": 2, "poweroffs_ended_as_restart": 2, "unbounded": 0})
    );
}

#[test]
fn a_hook_handed_no_watchdog_time_names_the_one_the_drop_in_asks_at_a_reboot() {
    for (name, verb, says) in [
        ("asked-reboot", "reboot", "watchdog=30s: "),
        // the manager disarms the watchdog at a poweroff
        ("asked-poweroff", "poweroff", "watchdog=none: "),
    ] {
        let phone = Phone::asking(name, "30\n");
        phone.with_watchdog("t 30000000");
        phone.armed(verb);
        let log = phone.read("dev/kmsg");
        assert!(log.contains(says), "{name}: {log}");
        let first = log.contains("the bite comes first");
        assert_eq!(first, verb == "reboot", "{name}: {log}");
    }
}

#[test]
fn the_armed_line_says_which_of_the_hook_and_the_watchdog_comes_first() {
    for (name, bound, verb, watchdog_usec, says) in [
        (
            "hook-first",
            "20\n",
            "reboot",
            30_000_000,
            "watchdog=30s: sysrq ends the reboot if it has not ended that long after the hooks; first while they take \
             under 9s, then the bite",
        ),
        (
            "bite-at-the-sync",
            "29\n",
            "reboot",
            30_000_000,
            "watchdog=30s: sysrq ends the reboot if it has not ended that long after the hooks; the bite comes first",
        ),
        (
            "bite-first",
            "30\n",
            "reboot",
            30_000_000,
            "watchdog=30s: sysrq ends the reboot if it has not ended that long after the hooks; the bite comes first",
        ),
        (
            "no-watchdog",
            "20\n",
            "poweroff",
            0,
            "watchdog=none: sysrq ends the poweroff",
        ),
    ] {
        let phone = Phone::asking(name, bound);
        let log = phone.says_with_watchdog(verb, watchdog_usec);
        assert!(log.contains(says), "{name}: {log}");
    }
}

#[test]
fn the_watchdog_leg_is_held_to_what_systemd_holds_and_the_drivers_maximum() {
    let without = Phone::new("no-drop-in");
    let (outcome, detail) = without.line("hung-restart-ends");
    assert_eq!(outcome, "skip", "{detail}");

    let alone = Phone::new("watchdog-alone").without_the_hook();
    alone.with_watchdog("t 30000000");
    let (outcome, detail) = alone.line("hung-restart-ends");
    assert_eq!(outcome, "pass", "{detail}");
    assert!(detail.contains("30 s"), "{detail}");
    // the watchdog leg alone: nothing of the hook's is held to the root
    for test in ["shutdown-bound", "shutdown-bound-fired"] {
        assert_eq!(alone.line(test).0, "skip", "{test}");
    }
    alone.max(32);
    let (outcome, detail) = alone.line("hung-restart-ends");
    assert_eq!(outcome, "pass", "{detail}");
    assert!(detail.contains("maximum 32 s"), "{detail}");
    // 0 is the kernel's "no maximum stated", not a maximum of nothing
    alone.max(0);
    let (outcome, detail) = alone.line("hung-restart-ends");
    assert_eq!(outcome, "pass", "{detail}");
    assert!(detail.contains("maximum not told"), "{detail}");

    // a phone that takes less: a later drop-in of its own, and its maximum stated
    let shorter = Phone::new("watchdog-shorter");
    shorter.with_watchdog("t 16000000");
    shorter.write(LAB_MAX, "16\n");
    let (outcome, detail) = shorter.line("hung-restart-ends");
    assert_eq!(outcome, "pass", "{detail}");

    for (name, holds, max, lab_max, says) in [
        ("default", "t 600000000", None, None, "not what"),
        (
            "above-max",
            "t 600000000",
            Some(31),
            None,
            "more than the driver's 31 s",
        ),
        (
            "above-lab-max",
            "t 30000000",
            None,
            Some("29\n"),
            "more than the driver's 29 s",
        ),
        (
            "lab-max-words",
            "t 30000000",
            None,
            Some("a lot\n"),
            "watchdog-max",
        ),
        ("off", "t 0", Some(32), None, "no watchdog"),
        ("no-answer", "", None, None, "systemd does not say"),
    ] {
        let phone = Phone::new(name);
        phone.with_watchdog(holds);
        if name == "no-answer" {
            fs::remove_file(phone.root.join("usr/bin/holds")).unwrap();
        }
        if let Some(seconds) = max {
            phone.max(seconds);
        }
        if let Some(stated) = lab_max {
            phone.write(LAB_MAX, stated);
        }
        let (outcome, detail) = phone.line("hung-restart-ends");
        assert_eq!(outcome, "fail", "{name}: {detail}");
        assert!(detail.contains(says), "{name}: {detail}");
    }
}

#[test]
fn a_hook_bound_at_or_above_the_watchdogs_is_refused_where_both_are_composed() {
    for (name, bound, outcome, says) in [
        ("both", "20\n", "pass", "under 9 s"),
        // the key that restarts comes the sync's second after the bound
        (
            "bound-at-the-sync",
            "29\n",
            "fail",
            "the bite would come first",
        ),
        (
            "bound-as-watchdog",
            "30\n",
            "fail",
            "the bite would come first",
        ),
        ("bound-above", "40\n", "fail", "the bite would come first"),
    ] {
        let phone = Phone::asking(name, bound);
        phone.with_watchdog("t 30000000");
        let (found, detail) = phone.line("shutdown-bound");
        assert_eq!(found, outcome, "{name}: {detail}");
        assert!(detail.contains(says), "{name}: {detail}");
    }
    // where there is no bite, none is claimed and no bound is refused for it
    for (name, holds) in [("watchdog-off", "t 0"), ("watchdog-refused", "t 600000000")] {
        let phone = Phone::asking(name, "20\n");
        phone.with_watchdog(holds);
        let (found, detail) = phone.line("shutdown-bound");
        assert_eq!(found, "pass", "{name}: {detail}");
        assert!(!detail.contains("watchdog"), "{name}: {detail}");
        assert_eq!(phone.line("hung-restart-ends").0, "fail", "{name}");
    }
}

#[test]
fn a_shutdown_that_armed_and_did_not_fire_is_told_apart_from_one_of_which_nothing_is_held() {
    let phone = Phone::asking("armed-only", &format!("{SHORT_S}\n"));
    let (outcome, detail) = phone.line("shutdown-bound-fired");
    assert_eq!(outcome, "skip", "{detail}");
    assert!(detail.starts_with("not known"), "{detail}");

    phone.armed("reboot");
    phone.keeps("sys/fs/pstore/console-ramoops-0", &phone.read("dev/kmsg"));
    phone.next_start();
    let (outcome, detail) = phone.line("shutdown-bound-fired");
    assert_eq!(outcome, "pass", "{detail}");
    assert_eq!(
        record(&detail),
        serde_json::json!({"armed": 1, "fired": 0, "poweroffs_ended_as_restart": 0, "unbounded": 0})
    );
}

#[test]
fn a_shutdown_that_was_not_bounded_fails_the_check_through_the_start_that_finds_it() {
    let phone = Phone::asking("was-unbounded", "20\n");
    fs::remove_file(phone.root.join(TRIGGER)).unwrap();
    let (out, _) = phone.hook("reboot");
    assert!(!out.status.success(), "{out:?}");
    phone.keeps("sys/fs/pstore/console-ramoops-0", &phone.read("dev/kmsg"));
    phone.next_start();
    phone.write(TRIGGER, "");

    for read in ["the start's first read", "a later read of the same start"] {
        let (outcome, detail) = phone.line("shutdown-bound");
        assert_eq!(outcome, "fail", "{read}: {detail}");
        assert!(detail.contains("was not bounded"), "{read}: {detail}");
        let (_, detail) = phone.line("shutdown-bound-fired");
        assert_eq!(
            record(&detail),
            serde_json::json!({"armed": 0, "fired": 0, "poweroffs_ended_as_restart": 0, "unbounded": 1}),
            "{read}"
        );
    }
    // the start after: old news, still counted
    phone.write("proc/sys/kernel/random/boot_id", &format!("{LATER_BOOT}\n"));
    let (outcome, detail) = phone.line("shutdown-bound");
    assert_eq!(outcome, "pass", "{detail}");
    let (_, detail) = phone.line("shutdown-bound-fired");
    assert_eq!(record(&detail)["unbounded"], 1, "{detail}");
}

#[test]
fn the_hook_arms_only_where_pid_1_is_systemd_shutdown() {
    let replaced = format!("{SHUTDOWN_EXE} (deleted)");
    for (name, exe, comm) in [
        ("replaced", Some(replaced.as_str()), None),
        // the kernel keeps 15 bytes of a program's name
        ("by-comm", None, Some("systemd-shutdow\n")),
    ] {
        let phone = Phone::asking(name, &format!("{SHORT_S}\n"));
        phone.pid1(exe, comm);
        phone.armed("reboot");
        let log = phone.read("dev/kmsg");
        assert!(log.contains("ARMED"), "{name}: {log}");
    }

    for (name, exe, comm) in [
        // a running phone: the hook or the verb run by hand
        ("running", Some("/usr/lib/systemd/systemd"), None),
        // the link says who it is, whatever the name claims
        (
            "other-exe",
            Some("/usr/bin/sleep"),
            Some("systemd-shutdow\n"),
        ),
        ("other-comm", None, Some("systemd\n")),
        ("unreadable", None, None),
    ] {
        let phone = Phone::asking(name, &format!("{SHORT_S}\n"));
        phone.pid1(exe, comm);
        let (out, took) = phone.hook("reboot");
        refused(&phone, name, &out, took);
    }

    // a made-up PID 1 never arms the kernel's own trigger: a trigger that lies on procfs is answered by the real
    // /proc, whose PID 1 is not systemd-shutdown. /proc/self/comm stands for it, a file of procfs a test may write.
    let mixed = Phone::asking("mixed", &format!("{SHORT_S}\n"));
    fs::remove_file(mixed.root.join(TRIGGER)).unwrap();
    symlink("/proc/self/comm", mixed.root.join(TRIGGER)).unwrap();
    let out = mixed.runner("reboot", 0).output().unwrap();
    assert!(!out.status.success(), "{out:?}");
    assert!(
        String::from_utf8_lossy(&out.stderr).contains("no shutdown is under way"),
        "{out:?}"
    );
    assert_eq!(mixed.read("dev/kmsg"), "");
}

/// The hook that found no shutdown under way: it said so to its caller, failed, and wrote nothing anywhere.
fn refused(phone: &Phone, name: &str, out: &Output, took: Duration) {
    assert!(!out.status.success(), "{name}: {out:?}");
    assert!(took < Duration::from_secs(1), "{name}: took {took:?}");
    assert!(
        String::from_utf8_lossy(&out.stderr).contains("no shutdown is under way"),
        "{name}: {out:?}"
    );
    for at in [TRIGGER, "dev/kmsg", "dev/pmsg0"] {
        assert_eq!(phone.read(at), "", "{name}: {at}");
    }
}

#[test]
fn with_the_hook_installed_and_no_bound_file_the_default_is_armed_and_the_check_fails() {
    let phone = Phone::new("no-bound-file");
    phone.armed("reboot");
    let log = phone.read("dev/kmsg");
    assert!(log.contains("no /etc/lpoco-health/shutdown-bound"), "{log}");
    assert!(log.contains("verb=reboot bound=20s"), "{log}");
    let (outcome, detail) = phone.line("shutdown-bound");
    assert_eq!(outcome, "fail", "{detail}");
    assert!(
        detail.contains("no /etc/lpoco-health/shutdown-bound"),
        "{detail}"
    );
}

#[test]
fn an_lpoco_health_without_the_verb_fails_the_check() {
    let phone = Phone::asking("old-package", "20\n");
    // what an older release does with a word it does not know: says so on standard error and fails
    fs::remove_file(phone.root.join("usr/bin/lpoco-health")).unwrap();
    phone.write(
        "usr/bin/lpoco-health",
        "#!/bin/sh\necho 'unknown command' >&2\nexit 2\n",
    );
    fs::set_permissions(
        phone.root.join("usr/bin/lpoco-health"),
        fs::Permissions::from_mode(0o755),
    )
    .unwrap();
    let (outcome, detail) = phone.line("shutdown-bound");
    assert_eq!(outcome, "fail", "{detail}");
    assert!(detail.contains("shutdown-bound"), "{detail}");
}

#[test]
fn with_no_pstore_the_count_is_said_not_known() {
    for (name, backend) in [("no-backend", Some("(null)\n")), ("no-module", None)] {
        let phone = Phone::asking(name, "20\n");
        match backend {
            Some(said) => phone.write("sys/module/pstore/parameters/backend", said),
            None => fs::remove_dir_all(phone.root.join("sys/module/pstore")).unwrap(),
        }
        let (outcome, detail) = phone.line("shutdown-bound-fired");
        assert_eq!(outcome, "skip", "{detail}");
        assert!(detail.starts_with("not known: no pstore"), "{detail}");
    }
}

#[test]
fn a_bound_that_is_no_bound_is_said_and_the_default_armed() {
    for (name, asked) in [
        ("zero", "0\n"),
        ("words", "soon\n"),
        ("empty", ""),
        ("too-short", "9\n"),
        ("absurd", "100000\n"),
        ("negative", "-20\n"),
    ] {
        let phone = Phone::asking(name, asked);
        phone.armed("reboot");
        let log = phone.read("dev/kmsg");
        assert!(log.contains("refused"), "{name}: {log}");
        assert!(log.contains("verb=reboot bound=20s"), "{name}: {log}");
        let (outcome, detail) = phone.line("shutdown-bound");
        assert_eq!(outcome, "fail", "{name}: {detail}");
    }
}

#[test]
fn halt_and_kexec_are_left_alone_and_a_root_without_the_leg_is_skipped() {
    let halt = Phone::asking("halt", &format!("{SHORT_S}\n"));
    let kexec = Phone::asking("kexec", &format!("{SHORT_S}\n"));
    for (phone, verb) in [(&halt, "halt"), (&kexec, "kexec")] {
        phone.armed(verb);
    }
    std::thread::sleep(Duration::from_secs(SHORT_S + 2));
    for phone in [&halt, &kexec] {
        assert_eq!(phone.read(TRIGGER), "");
        assert_eq!(phone.read("dev/kmsg"), "");
    }
    let unasked = Phone::new("unasked").without_the_hook();
    for test in ["shutdown-bound", "shutdown-bound-fired"] {
        assert_eq!(unasked.line(test).0, "skip", "{test}");
    }
}

#[test]
fn with_no_trigger_the_hook_says_that_nothing_bounds_the_shutdown() {
    let phone = Phone::asking("no-trigger", "20\n");
    fs::remove_file(phone.root.join(TRIGGER)).unwrap();
    let (out, took) = phone.hook("reboot");
    assert!(!out.status.success(), "{out:?}");
    assert!(took < Duration::from_secs(1), "the hook took {took:?}");
    let log = phone.read("dev/kmsg");
    assert!(log.contains("UNBOUNDED"), "{log}");
    assert!(!log.contains("ARMED"), "{log}");
}

#[test]
fn the_check_fails_where_the_hook_or_the_trigger_is_missing() {
    let whole = Phone::asking("whole", "20\n");
    let (outcome, detail) = whole.line("shutdown-bound");
    assert_eq!(outcome, "pass", "{detail}");

    let no_hook = Phone::asking("no-hook", "20\n");
    fs::remove_file(no_hook.root.join(AT)).unwrap();
    let not_run = Phone::asking("not-executable", "20\n");
    fs::set_permissions(not_run.root.join(AT), fs::Permissions::from_mode(0o644)).unwrap();
    let no_trigger = Phone::asking("check-no-trigger", "20\n");
    fs::remove_file(no_trigger.root.join(TRIGGER)).unwrap();
    let exitrd = Phone::asking("exitrd", "20\n");
    fs::create_dir_all(exitrd.root.join("run/initramfs")).unwrap();
    exitrd.write("run/initramfs/shutdown", "");
    for (phone, says) in [
        (&exitrd, "exitrd"),
        (&no_hook, "lpoco-shutdown-bound"),
        (&not_run, "not executable"),
        (&no_trigger, "CONFIG_MAGIC_SYSRQ"),
    ] {
        let (outcome, detail) = phone.line("shutdown-bound");
        assert_eq!(outcome, "fail", "{detail}");
        assert!(detail.contains(says), "{detail}");
    }
}

#[test]
fn under_an_exitrd_nothing_is_armed_and_it_is_said() {
    let phone = Phone::asking("armed-exitrd", &format!("{SHORT_S}\n"));
    fs::create_dir_all(phone.root.join("run/initramfs")).unwrap();
    phone.write("run/initramfs/shutdown", "");
    let (out, took) = phone.hook("reboot");
    assert!(!out.status.success(), "{out:?}");
    assert!(took < Duration::from_secs(1), "took {took:?}");
    let log = phone.read("dev/kmsg");
    assert!(log.contains("UNBOUNDED"), "{log}");
    assert!(log.contains("exitrd"), "{log}");
    assert!(!log.contains("ARMED"), "{log}");
    assert_eq!(phone.read(TRIGGER), "");
}

#[test]
fn a_record_that_cannot_be_read_is_not_known_never_a_pass() {
    // a folder where the count is kept: no read of it says anything
    let count = Phone::asking("unread-count", "20\n");
    fs::create_dir_all(count.root.join("var/lib/lpoco-health/shutdown-bound.fired")).unwrap();
    // a record that leads to itself: the pstore holds it and it cannot be read
    let kept = Phone::asking("unread-record", "20\n");
    let record = "sys/fs/pstore/console-ramoops-0";
    symlink("console-ramoops-0", kept.root.join(record)).unwrap();
    // and with no pstore, the count before is still asked and its error still said
    let no_pstore = Phone::asking("unread-count-no-pstore", "20\n");
    fs::create_dir_all(
        no_pstore
            .root
            .join("var/lib/lpoco-health/shutdown-bound.fired"),
    )
    .unwrap();
    fs::remove_file(no_pstore.root.join("sys/module/pstore/parameters/backend")).unwrap();

    for (name, phone) in [("count", &count), ("record", &kept), ("none", &no_pstore)] {
        for test in ["shutdown-bound", "shutdown-bound-fired"] {
            let (outcome, detail) = phone.line(test);
            assert_eq!(outcome, "fail", "{name} {test}: {detail}");
            assert!(detail.contains("not known"), "{name} {test}: {detail}");
        }
    }
}

#[test]
fn the_bound_the_part_places_is_one_the_hook_takes() {
    let part = fs::read_to_string(PART).unwrap();
    let placed = part
        .split_once(&format!("path = \"{BOUND}\"\ncontent = \""))
        .and_then(|(_, rest)| rest.split_once('"'))
        .map(|(content, _)| content.replace("\\n", "\n"))
        .expect("the part places the bound");
    let phone = Phone::asking("part", &placed);
    let (outcome, detail) = phone.line("shutdown-bound");
    assert_eq!(outcome, "pass", "{detail}");
}
