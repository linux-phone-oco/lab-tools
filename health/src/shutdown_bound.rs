//! The sysrq leg of a shutdown that ends in time (part shutdown-ends/sysrq): a reboot or a poweroff from a root on
//! storage ends within a time known beforehand, also where a driver's .shutdown never returns. `systemd-shutdown`
//! runs the hook (suite/lpoco-shutdown-bound) once it has killed every process and unmounted what it could; the hook
//! runs [`arm`], which leaves a process of its own and returns at once. That process waits until the other hooks are
//! done too, and systemd-shutdown goes on to reboot(2). Where that call has not ended the start in the bound, the
//! process left ends it through /proc/sysrq-trigger. [`arm`] does this only where PID 1 is systemd-shutdown: run by
//! hand on a running system, its keys would restart it under its users. The other leg is the hardware watchdog
//! ([`crate::restart_watchdog`]); where a root takes both, the check holds the bound below the watchdog's time.
//!
//! What was read for this, and what is not known: README.md, "A shutdown that ends in time".

use crate::places::Places;
use crate::restart_watchdog;
use lpoco_lease_petter::klog::PRIORITY;
use lpoco_lease_petter::way_back::{in_a_process_of_its_own, SHUTDOWN_S};
use schemars::JsonSchema;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use std::ffi::CString;
use std::fs::{self, File, OpenOptions};
use std::io::{ErrorKind, Read, Write};
use std::os::fd::{AsRawFd, FromRawFd};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Where a root says its bound, in seconds; the part places it with the hook.
const BOUND: &str = "etc/lpoco-health/shutdown-bound";
/// The program PID 1 runs while systemd shuts down.
const SHUTDOWN_PROGRAM: &str = "systemd-shutdown";
/// The bytes of a program's name the kernel keeps in `comm` (linux include/linux/sched.h, TASK_COMM_LEN less its end).
const COMM: usize = 15;
/// The kernel's mark of procfs (linux include/uapi/linux/magic.h).
const PROC_SUPER_MAGIC: u64 = 0x9fa0;
/// Where the sysrq part places the hook: systemd-shutdown runs what is there and executable.
const HOOK: &str = "usr/lib/systemd/system-shutdown/lpoco-shutdown-bound";
/// A key written here acts whatever kernel.sysrq says (the kernel masks only the keyboard's and the serial line's).
const TRIGGER: &str = "proc/sysrq-trigger";
/// The kernel's log, and the pstore's device for messages, which only some kernels and device trees give.
const LOGS: [&str; 2] = ["dev/kmsg", "dev/pmsg0"];
/// What every line of the hook begins with, so a log is searched for one word.
const MARK: &str = "lpoco-shutdown-bound: ";
/// The priority of the lines of what was armed and what fired: an error's, which a kernel started `quiet` still
/// prints, and so still puts in its pstore record. Without the armed line there, a start with no firing could not be
/// told from a lost record.
const ERROR: &str = "<3>";
/// The priority of the other lines, the petter's.
const WARNING: &str = PRIORITY;

/// The least bound taken: walleye's device shutdown took 3.7 s from the call to the reset (google-walleye-lab,
/// research proven-8-run-79, one restart), and a shutdown that is only slow is not to be cut.
const LEAST_S: u64 = 10;
/// Past this the bound is a mistake.
const MOST_S: u64 = 300;
/// The bound where the file says none that is taken: the petter's own for a hung device shutdown.
const DEFAULT_S: u64 = SHUTDOWN_S;
/// Seconds the sync before the key has: the key that restarts comes this long after the bound.
const SYNC_S: u64 = 1;
/// Seconds a sysrq power-off has before the restart: it shuts the devices down as any power-off does.
const AFTER_OFF_S: u64 = LEAST_S;
/// The longest systemd-shutdown waits for its hooks (systemd src/shutdown/shutdown.c, DEFAULT_TIMEOUT_USEC).
const HOOKS_S: u64 = 90;
/// Where an exitrd is, systemd-shutdown changes into it after the hooks, and what they left may be killed there.
const EXITRD: &str = "run/initramfs/shutdown";

const TEST: &str = "shutdown-bound";
const FIRED_TEST: &str = "shutdown-bound-fired";
const NOT_ASKED: &str =
    "this root takes no shutdown bound (no hook and no /etc/lpoco-health/shutdown-bound)";
/// The firings seen, a line each, in the reports' folder.
const COUNTED: &str = "shutdown-bound.fired";
/// Where the kernel shows what its pstore kept of earlier starts, and where systemd-pstore moves it.
const KEPT: [&str; 2] = ["sys/fs/pstore", "var/lib/systemd/pstore"];
/// The pstore's registered backend: "(null)" where it has none.
const BACKEND: &str = "sys/module/pstore/parameters/backend";

const SCHEMA: &str = concat!(
    "https://raw.githubusercontent.com/linux-phone-oco/lab-tools/lpoco-health-v",
    env!("CARGO_PKG_VERSION"),
    "/health/schema/shutdown-bound-fired.schema.json"
);

/// The two shutdowns a bound ends; a halt and a kexec are left alone.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Ends {
    Reboot,
    Poweroff,
}

impl Ends {
    /// By the verb systemd-shutdown gives its hooks.
    fn of(verb: &str) -> Option<Ends> {
        match verb {
            "reboot" => Some(Ends::Reboot),
            "poweroff" => Some(Ends::Poweroff),
            _ => None,
        }
    }

    fn verb(self) -> &'static str {
        match self {
            Ends::Reboot => "reboot",
            Ends::Poweroff => "poweroff",
        }
    }

    /// The sysrq keys that end it, in order: b restarts with no device shutdown; o powers off by another device
    /// shutdown, which waits behind a hung one, so b follows it.
    fn keys(self) -> &'static [(char, &'static str)] {
        const RESTART: (char, &str) = ('b', "the shutdown has not ended");
        match self {
            Ends::Reboot => &[RESTART],
            Ends::Poweroff => &[
                ('o', "the shutdown has not ended"),
                (
                    'b',
                    "still up after sysrq o: this poweroff ends as a restart",
                ),
            ],
        }
    }
}

/// What the armed line says of the watchdog behind the hook: its time, counted from before the hooks, and which of the
/// two comes first.
fn behind(watchdog_s: u64, bound_s: u64) -> (String, String) {
    match watchdog_s {
        0 => ("none".to_string(), String::new()),
        s if s > bound_s + SYNC_S => (
            format!("{s}s"),
            format!(
                "; first while they take under {}s, then the bite",
                s - bound_s - SYNC_S
            ),
        ),
        s => (
            format!("{s}s"),
            "; the bite comes first: the bound is not below the watchdog's time".to_string(),
        ),
    }
}

/// `lpoco-health shutdown-bound arm VERB`, what the hook runs, with WATCHDOG_USEC where the hook was handed it, as
/// systemd-shutdown hands it on. Exit 0: armed, or a shutdown that is left alone; 1: nothing bounds it, or no shutdown
/// is under way, where nothing at all is written.
pub fn arm(places: &Places, verb: &str, watchdog_usec: Option<u64>) -> i32 {
    let Some(ends) = Ends::of(verb) else {
        return 0;
    };
    if let Err(who) = under_way(places) {
        eprintln!("lpoco-health: shutdown-bound: no shutdown is under way ({who}): nothing armed");
        return 1;
    }
    let log = Log::open(places);
    let bound_s = bound(places).unwrap_or_else(|why| {
        log.say(WARNING, format_args!("refused: {why}; using {DEFAULT_S} s"));
        DEFAULT_S
    });
    let boot = crate::read(&places.boot_id);
    let bound = Duration::from_secs(bound_s);
    match leave_a_guard(places, &log, &boot, ends, bound) {
        Ok(()) => {
            let watchdog_s = match watchdog_usec {
                Some(usec) => usec / 1_000_000,
                // handed none: what the drop-in asks for a restart; the manager disarms at a poweroff
                None if ends == Ends::Reboot => restart_watchdog::asks(places).unwrap_or(0),
                None => 0,
            };
            let (watchdog, order) = behind(watchdog_s, bound_s);
            let verb = ends.verb();
            log.say(
                ERROR,
                format_args!(
                    "ARMED boot={boot} verb={verb} bound={bound_s}s watchdog={watchdog}: sysrq ends the {verb} if it \
                     has not ended that long after the hooks{order}"
                ),
            );
            0
        }
        Err(why) => {
            let verb = ends.verb();
            log.say(
                ERROR,
                format_args!("UNBOUNDED boot={boot} verb={verb} nothing bounds it: {why}"),
            );
            1
        }
    }
}

/// Whether a shutdown is under way: PID 1 is systemd-shutdown, by its `exe`, by its `comm` where that cannot be read.
/// Otherwise who it is, or why that is not known. The /proc asked is the made-up root's only where the trigger is a
/// file of that root: the kernel's own trigger is armed on the kernel's own word.
fn under_way(places: &Places) -> Result<(), String> {
    let proc = if on_procfs(&places.root.join(TRIGGER)) {
        PathBuf::from("/proc")
    } else {
        places.root.join("proc")
    };
    let pid1 = proc.join("1");
    Err(match fs::read_link(pid1.join("exe")) {
        Ok(exe) => {
            let exe = exe.to_string_lossy();
            // a program replaced on disk, as by an upgrade, is still the one that runs
            let exe = exe.strip_suffix(" (deleted)").unwrap_or(&exe);
            if Path::new(exe).file_name() == Some(SHUTDOWN_PROGRAM.as_ref()) {
                return Ok(());
            }
            format!("PID 1 runs {exe}")
        }
        Err(link) => match fs::read_to_string(pid1.join("comm")) {
            Ok(comm) if comm.trim_end() == &SHUTDOWN_PROGRAM[..COMM] => return Ok(()),
            Ok(comm) => format!("PID 1 is {}", comm.trim_end()),
            Err(e) => format!("who PID 1 is cannot be read: exe: {link}; comm: {e}"),
        },
    })
}

/// Whether the file at `path` is one of procfs, wherever it is mounted: the kernel's own.
fn on_procfs(path: &Path) -> bool {
    let Ok(path) = CString::new(path.as_os_str().as_bytes()) else {
        return false;
    };
    // SAFETY: statfs is plain numbers, and statfs(2) reads the path and writes the one structure given.
    let (status, found) = unsafe {
        let mut found: libc::statfs = std::mem::zeroed();
        (libc::statfs(path.as_ptr(), &mut found), found)
    };
    // its type differs between C libraries and machines
    #[allow(clippy::unnecessary_cast)]
    let kind = found.f_type as u64;
    status == 0 && kind == PROC_SUPER_MAGIC
}

/// Whether the root takes the sysrq leg: the hook its part places, or a bound it says.
fn takes_the_leg(places: &Places) -> bool {
    places.root.join(HOOK).exists() || places.root.join(BOUND).exists()
}

/// The bound the root says, in seconds, or why there is none to take. The part places the file with the hook: one
/// that is not there is a fault, not a choice.
fn bound(places: &Places) -> Result<u64, String> {
    match fs::read_to_string(places.root.join(BOUND)) {
        Err(e) if e.kind() == ErrorKind::NotFound => {
            Err(format!("no /{BOUND}, which the part places"))
        }
        Err(e) => Err(format!("/{BOUND} cannot be read: {e}")),
        Ok(text) => match text.trim().parse::<u64>() {
            Ok(s) if (LEAST_S..=MOST_S).contains(&s) => Ok(s),
            _ => Err(format!(
                "/{BOUND} holds no number of seconds from {LEAST_S} to {MOST_S}"
            )),
        },
    }
}

/// Where the hook's lines go: all of [`LOGS`] that open, standard error where none does.
struct Log(Vec<File>);

impl Log {
    fn open(places: &Places) -> Log {
        Log(LOGS
            .iter()
            .filter_map(|at| {
                OpenOptions::new()
                    .append(true)
                    .open(places.root.join(at))
                    .ok()
            })
            .collect())
    }

    /// One record, one write each. A log that does not take it is no reason to do less.
    fn say(&self, priority: &str, line: std::fmt::Arguments<'_>) {
        let record = format!("{priority}{MARK}{line}\n");
        for mut log in &self.0 {
            let _ = log.write_all(record.as_bytes());
        }
        if self.0.is_empty() {
            eprint!("{record}");
        }
    }
}

/// Leaves the process that waits out the bound, and returns once it stands alone: the storage it was started from
/// may be what hangs, and its caller reads its output.
fn leave_a_guard(
    places: &Places,
    log: &Log,
    boot: &str,
    ends: Ends,
    bound: Duration,
) -> Result<(), String> {
    // An exitrd takes the shutdown on after the hooks, with a teardown of its own: where that outlasts the bound, b cuts
    // it in its writes, and whether what a hook left lives through the change is not known. No phone here has one.
    if places.root.join(EXITRD).exists() {
        return Err(format!(
            "an exitrd at /{EXITRD} takes the shutdown on after the hooks"
        ));
    }
    let trigger = OpenOptions::new()
        .write(true)
        .open(places.root.join(TRIGGER))
        .map_err(|e| format!("no sysrq trigger at /{TRIGGER}: {e}"))?;
    let (mut ready, stands) = pipe().map_err(|e| format!("no pipe: {e}"))?;
    let hooks = parent();
    // SAFETY: lpoco-health has started no thread when it arms.
    unsafe {
        in_a_process_of_its_own(|| {
            stand_alone(log);
            let _ = (&stands).write_all(b"r");
            if let Some(hooks) = &hooks {
                wait_for_the_end_of(hooks, Duration::from_secs(HOOKS_S));
            }
            std::thread::sleep(bound);
            end(&trigger, log, boot, ends, bound.as_secs());
        })
    }
    .map_err(|errno| format!("no process: errno {errno}"))?;
    // the other writer is the process left: its end without a word is read as the end of the pipe
    drop(stands);
    ready
        .read_exact(&mut [0])
        .map_err(|e| format!("the process left ended before it stood: {e}"))
}

/// The process that runs this one, to be waited for: systemd-shutdown's runner of its hooks, which runs them side by
/// side, waits for all of them and ends (systemd src/shared/exec-util.c, execute_strv and do_execute; the hook execs
/// lpoco-health, so it is this process's parent). None where the kernel gives no handle on it: the bound then counts
/// from the hook.
fn parent() -> Option<File> {
    // SAFETY: getppid(2) and pidfd_open(2) take no pointers.
    let fd = unsafe { libc::syscall(libc::SYS_pidfd_open, libc::getppid(), 0) };
    let fd = i32::try_from(fd).ok().filter(|fd| *fd >= 0)?;
    // SAFETY: the descriptor is open and owned by no one else.
    Some(unsafe { File::from_raw_fd(fd) })
}

/// Returns once `process` (a pidfd) has ended, after `at_most` at the latest.
fn wait_for_the_end_of(process: &File, at_most: Duration) {
    let mut ended = libc::pollfd {
        fd: process.as_raw_fd(),
        events: libc::POLLIN,
        revents: 0,
    };
    let most_ms = i32::try_from(at_most.as_millis()).unwrap_or(i32::MAX);
    // SAFETY: poll(2) reads and writes the one structure given.
    unsafe { libc::poll(&mut ended, 1, most_ms) };
}

/// The two ends of a pipe: what is read, what is written.
fn pipe() -> std::io::Result<(File, File)> {
    let mut ends = [0; 2];
    // SAFETY: pipe2(2) writes two descriptors into the array of two.
    if unsafe { libc::pipe2(ends.as_mut_ptr(), libc::O_CLOEXEC) } != 0 {
        return Err(std::io::Error::last_os_error());
    }
    // SAFETY: both are open and owned by no one else.
    Ok(unsafe { (File::from_raw_fd(ends[0]), File::from_raw_fd(ends[1])) })
}

/// Lets go of the caller's input and output, whose reader would wait out the bound, and holds every page in memory.
fn stand_alone(log: &Log) {
    if let Ok(null) = OpenOptions::new().read(true).write(true).open("/dev/null") {
        for standard in 0..=2 {
            // SAFETY: dup2(2) takes no pointers.
            unsafe { libc::dup2(null.as_raw_fd(), standard) };
        }
    }
    // SAFETY: mlockall(2) takes no pointers.
    if unsafe { libc::mlockall(libc::MCL_CURRENT) } != 0 {
        log.say(
            WARNING,
            format_args!("not held in memory: {}", std::io::Error::last_os_error()),
        );
    }
}

/// The bound has passed and the start still stands. A sync first, as the petter's way back does: the kernel's own,
/// which does not wait on a stuck filesystem; a second for it.
fn end(trigger: &File, log: &Log, boot: &str, ends: Ends, bound_s: u64) {
    for (nth, (key, why)) in ends.keys().iter().enumerate() {
        let after = bound_s + nth as u64 * AFTER_OFF_S;
        if nth > 0 {
            std::thread::sleep(Duration::from_secs(AFTER_OFF_S));
        }
        log.say(
            ERROR,
            format_args!(
                "FIRED boot={boot} verb={} key={key} after={after}s: {why}",
                ends.verb()
            ),
        );
        if nth == 0 {
            press(trigger, 's');
            std::thread::sleep(Duration::from_secs(SYNC_S));
        }
        press(trigger, *key);
    }
}

/// One write is one key. A write that fails leaves nothing else to try.
fn press(mut trigger: &File, key: char) {
    let _ = trigger.write_all(&[key as u8]);
}

/// `lpoco-health shutdown-bound check`: the health check's lines, those of the sysrq leg and the watchdog leg's.
pub fn check(places: &Places) {
    let ledger = takes_the_leg(places).then(|| {
        kept(places)
            .and_then(|seen| count(places, seen))
            .map_err(|why| format!("not known: the record of earlier shutdowns: {why}"))
    });
    let (outcome, detail) = match &ledger {
        Some(ledger) => guarded(places, ledger),
        None => ("skip", NOT_ASKED.to_string()),
    };
    println!("{outcome} {TEST} power {detail}");
    let (outcome, detail) = match ledger {
        Some(ledger) => fired(places, ledger),
        None => ("skip", NOT_ASKED.to_string()),
    };
    println!("{outcome} {FIRED_TEST} power {detail}");
    restart_watchdog::check(places);
}

/// Whether the next shutdown is bounded, and the last ones on record were.
fn guarded(places: &Places, ledger: &Result<Ledger, String>) -> (&'static str, String) {
    let this_start = crate::read(&places.boot_id);
    let found = installed(places)
        .and_then(|()| {
            bound(places).map_err(|why| format!("{why}: the hook would use {DEFAULT_S} s"))
        })
        .and_then(|bound_s| before_the_bite(places, bound_s).map(|order| (bound_s, order)))
        .and_then(|found| {
            let was_not = ledger
                .as_ref()
                .map_err(String::clone)?
                .iter()
                .any(|(line, found_at)| line.said == Said::Unbounded && *found_at == this_start);
            if was_not {
                return Err(
                    "a shutdown before this start was not bounded (UNBOUNDED on its kernel log, which says why)"
                        .to_string(),
                );
            }
            Ok(found)
        });
    match found {
        Ok((bound_s, order)) => (
            "pass",
            format!(
                "a reboot that has not ended {bound_s} s after the shutdown's hooks is restarted, a poweroff {} s after them{order}",
                bound_s + AFTER_OFF_S
            ),
        ),
        Err(why) => ("fail", why),
    }
}

/// Where the root takes the watchdog leg too, the bound is below the watchdog's time, so that the hook comes first and
/// the bite is what stands behind it. What it says of the order, or why the order is refused.
fn before_the_bite(places: &Places, bound_s: u64) -> Result<String, String> {
    let Some(bite_s) = restart_watchdog::Leg::of(places).and_then(|leg| leg.bite_s(places)) else {
        return Ok(String::new());
    };
    if bound_s + SYNC_S >= bite_s {
        return Err(format!(
            "the hook's {bound_s} s and the {SYNC_S} s of its sync are not below the watchdog's {bite_s} s: the bite \
             would come first"
        ));
    }
    Ok(format!(
        "; at a restart before the watchdog's bite at {bite_s} s while the shutdown's hooks take under {} s",
        bite_s - bound_s - SYNC_S
    ))
}

/// The hook is there to be run, and what it writes to is there.
fn installed(places: &Places) -> Result<(), String> {
    let mode = fs::metadata(places.root.join(HOOK))
        .map_err(|e| format!("/{HOOK}: {e}: nothing runs at a shutdown"))?
        .permissions()
        .mode();
    if mode & 0o111 == 0 {
        return Err(format!(
            "/{HOOK} is not executable: systemd-shutdown does not run it"
        ));
    }
    if !places.root.join(TRIGGER).exists() {
        return Err(format!(
            "no /{TRIGGER}: the kernel lacks CONFIG_MAGIC_SYSRQ, and a hung shutdown is not bounded"
        ));
    }
    if places.root.join(EXITRD).exists() {
        return Err(format!(
            "an exitrd at /{EXITRD}: systemd-shutdown changes into it after the hooks, the hook arms nothing under one, \
             and a hung shutdown is not bounded"
        ));
    }
    Ok(())
}

/// The detail of the line `shutdown-bound-fired`: earlier starts, counted from what the kernel kept of them over a
/// restart and from what was counted before. Each count is the least there was: a lost record counts nothing, and
/// what was counted before lasts as long as the root keeps its writes.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Record {
    #[serde(rename = "$schema")]
    pub schema: &'static str,
    /// Starts whose armed or fired shutdown is on record. For those of them not counted in `fired` there is no firing
    /// on record, which is not that they ended by themselves: a watchdog's bite or a held key leaves only the same.
    pub armed: usize,
    /// Starts whose shutdown the bound had to end.
    pub fired: usize,
    /// Those of them that were a poweroff and were restarted.
    pub poweroffs_ended_as_restart: usize,
    /// Starts whose shutdown nothing bounded, as the hook said it then.
    pub unbounded: usize,
}

/// What one line of the hook says of one start's shutdown.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Said {
    Armed,
    /// fired: sysrq o
    Off,
    /// fired: sysrq b
    Restart,
    /// nothing bounded it
    Unbounded,
}

impl Said {
    const ALL: [Said; 4] = [Said::Armed, Said::Off, Said::Restart, Said::Unbounded];

    /// The word of the ledger, and of a fired line's `key=`.
    fn word(self) -> &'static str {
        match self {
            Said::Armed => "armed",
            Said::Off => "o",
            Said::Restart => "b",
            Said::Unbounded => "unbounded",
        }
    }

    fn of(word: &str) -> Option<Said> {
        Said::ALL.into_iter().find(|said| said.word() == word)
    }
}

#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
struct Line {
    boot: String,
    ends: Ends,
    said: Said,
}

impl Line {
    /// None where a word of it is not one the hook writes: a record that came back damaged counts as nothing,
    /// never as another start.
    fn of(boot: &str, verb: &str, said: &str) -> Option<Line> {
        let whole = boot.len() == 36
            && boot.bytes().enumerate().all(|(at, byte)| match at {
                8 | 13 | 18 | 23 => byte == b'-',
                _ => byte.is_ascii_hexdigit(),
            });
        Some(Line {
            boot: whole.then(|| boot.to_string())?,
            ends: Ends::of(verb)?,
            said: Said::of(said)?,
        })
    }
}

fn fired(places: &Places, ledger: Result<Ledger, String>) -> (&'static str, String) {
    // a record that cannot be read is said with or without a pstore: the count of before is asked for either way
    let counted = match ledger {
        Ok(counted) => counted,
        Err(why) => return ("fail", why),
    };
    if let Err(why) = pstore(places) {
        return ("skip", format!("not known: no pstore ({why})"));
    }
    if counted.is_empty() {
        return (
            "skip",
            "not known: the pstore holds nothing of a shutdown, and none was counted before"
                .to_string(),
        );
    }
    let starts = |of: &dyn Fn(&Line) -> bool| {
        let starts: BTreeSet<&str> = counted
            .keys()
            .filter(|line| of(line))
            .map(|line| line.boot.as_str())
            .collect();
        starts.len()
    };
    let record = Record {
        schema: SCHEMA,
        armed: starts(&|line| line.said != Said::Unbounded),
        fired: starts(&|line| matches!(line.said, Said::Off | Said::Restart)),
        poweroffs_ended_as_restart: starts(&|line| {
            line.ends == Ends::Poweroff && line.said == Said::Restart
        }),
        unbounded: starts(&|line| line.said == Said::Unbounded),
    };
    match serde_json::to_string(&record) {
        Ok(line) => ("pass", line),
        Err(e) => ("fail", e.to_string()),
    }
}

/// Whether the kernel keeps anything over a restart at all.
fn pstore(places: &Places) -> Result<(), String> {
    match fs::read_to_string(places.root.join(BACKEND)) {
        Ok(backend) if !["", "(null)"].contains(&backend.trim()) => Ok(()),
        Ok(_) => Err(format!("/{BACKEND} names none")),
        Err(e) => Err(format!("/{BACKEND}: {e}")),
    }
}

/// The hook's lines the pstore holds of earlier starts.
fn kept(places: &Places) -> Result<Vec<Line>, String> {
    let this_start = crate::read(&places.boot_id);
    let mut text = String::new();
    for folder in KEPT {
        read_under(&places.root.join(folder), &mut text)?;
    }
    Ok(text
        .lines()
        .filter_map(|line| {
            let (_, said) = line.split_once(MARK)?;
            let value = |key: &str| {
                said.split_whitespace()
                    .find_map(|w| w.strip_prefix(key))
                    .unwrap_or_default()
            };
            let what = match said.split_whitespace().next()? {
                "ARMED" => Said::Armed.word(),
                "FIRED" => value("key="),
                "UNBOUNDED" => Said::Unbounded.word(),
                _ => return None,
            };
            Line::of(value("boot="), value("verb="), what)
        })
        .filter(|line| line.boot != this_start)
        .collect())
}

/// The text of every file under `folder`; a folder that is not there holds none.
fn read_under(folder: &Path, into: &mut String) -> Result<(), String> {
    let unread = |e: std::io::Error| format!("cannot read {}: {e}", folder.display());
    let entries = match fs::read_dir(folder) {
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(()),
        entries => entries.map_err(unread)?,
    };
    for entry in entries {
        let path = entry.map_err(unread)?.path();
        if path.is_dir() {
            read_under(&path, into)?;
        } else {
            let bytes = fs::read(&path).map_err(unread)?;
            into.push_str(&String::from_utf8_lossy(&bytes));
            into.push('\n');
        }
    }
    Ok(())
}

/// Every line counted, with the start that found it.
type Ledger = BTreeMap<Line, String>;

/// The lines counted before and `seen` now, each once; kept again where one is new.
fn count(places: &Places, seen: Vec<Line>) -> Result<Ledger, String> {
    let file = places.out.join(COUNTED);
    let this_start = crate::read(&places.boot_id);
    let before = match fs::read_to_string(&file) {
        Ok(text) => text,
        Err(e) if e.kind() == ErrorKind::NotFound => String::new(),
        Err(e) => return Err(format!("cannot read the count: {e}")),
    };
    let mut counted: Ledger = before
        .lines()
        .filter_map(|line| {
            let mut words = line.split(' ');
            let line = Line::of(words.next()?, words.next()?, words.next()?)?;
            Some((line, words.next()?.to_string()))
        })
        .collect();
    let were = counted.len();
    for line in seen {
        counted.entry(line).or_insert_with(|| this_start.clone());
    }
    if counted.len() != were {
        let text: String = counted
            .iter()
            .map(|(l, found_at)| {
                let (verb, said) = (l.ends.verb(), l.said.word());
                format!("{} {verb} {said} {found_at}\n", l.boot)
            })
            .collect();
        let next = file.with_extension("fired-next");
        fs::create_dir_all(&places.out)
            .and_then(|()| fs::write(&next, text))
            .and_then(|()| fs::rename(&next, &file))
            .map_err(|e| format!("cannot keep the count: {e}"))?;
    }
    Ok(counted)
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_record_has_the_committed_schema() {
        schema_from_types::hold::<super::Record>("schema/shutdown-bound-fired.schema.json");
    }

    #[test]
    fn the_record_names_its_schema_at_this_release() {
        assert_eq!(
            super::SCHEMA,
            schema_from_types::raw_url(
                "linux-phone-oco/lab-tools",
                &format!("lpoco-health-v{}", env!("CARGO_PKG_VERSION")),
                "health/schema/shutdown-bound-fired.schema.json",
            )
        );
    }
}
