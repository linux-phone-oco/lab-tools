//! The sysrq leg of a shutdown that ends in time (part shutdown-ends/sysrq): a reboot or a poweroff from a root on
//! storage ends within a time known beforehand, also where a driver's .shutdown never returns. `systemd-shutdown`
//! runs the hook (suite/lpoco-shutdown-bound) once it has killed every process and unmounted what it could; the hook
//! runs [`arm`], which leaves a process of its own and returns at once. That process waits until the other hooks are
//! done too, and systemd-shutdown goes on to reboot(2). Where that call has not ended the start in the bound, the
//! process left ends it through /proc/sysrq-trigger. The other leg is the hardware watchdog
//! ([`crate::restart_watchdog`]); where a root takes both, the check holds the bound below the watchdog's time.
//!
//! What was read for this, and what is not known: README.md, "A shutdown that ends in time".

use crate::places::Places;
use crate::restart_watchdog;
use lpoco_lease_petter::klog::PRIORITY;
use lpoco_lease_petter::way_back::{in_a_process_of_its_own, SHUTDOWN_S};
use schemars::JsonSchema;
use serde::Serialize;
use std::collections::BTreeSet;
use std::fs::{self, File, OpenOptions};
use std::io::{ErrorKind, Read, Write};
use std::os::fd::{AsRawFd, FromRawFd};
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::time::Duration;

/// Where a root asks for a bound, in seconds: without this file the hook arms nothing.
const BOUND: &str = "etc/lpoco-health/shutdown-bound";
/// Where the package installs the hook: systemd-shutdown runs what is there and executable.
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
const NOT_ASKED: &str = "this root bounds no shutdown (no /etc/lpoco-health/shutdown-bound)";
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

/// What the armed line says of the watchdog behind the hook: its time as systemd-shutdown hands it to its hooks,
/// counted from before them, and which of the two comes first.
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
        s => (format!("{s}s"), "; the bite comes first".to_string()),
    }
}

/// `lpoco-health shutdown-bound arm VERB`, what the hook runs, with WATCHDOG_USEC as the hook was handed it. Exit 0:
/// armed, or nothing to arm; 1: a bound was asked and nothing holds it.
pub fn arm(places: &Places, verb: &str, watchdog_usec: u64) -> i32 {
    let Some(ends) = Ends::of(verb) else {
        return 0;
    };
    let Some(asked) = asked(places) else {
        return 0;
    };
    let log = Log::open(places);
    let bound_s = asked.unwrap_or_else(|why| {
        log.say(WARNING, format_args!("refused: {why}; using {DEFAULT_S} s"));
        DEFAULT_S
    });
    let boot = crate::read(&places.boot_id);
    let bound = Duration::from_secs(bound_s);
    if places.root.join(EXITRD).exists() {
        log.say(
            ERROR,
            format_args!("an exitrd at /{EXITRD} may kill what bounds this shutdown"),
        );
    }
    match leave_a_guard(places, &log, &boot, ends, bound) {
        Ok(()) => {
            let (watchdog, order) = behind(watchdog_usec / 1_000_000, bound_s);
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
            log.say(
                ERROR,
                format_args!("UNBOUNDED boot={boot} verb={}: {why}", ends.verb()),
            );
            1
        }
    }
}

/// The bound the root asks: none where it asks none, else the seconds, or why what it says is no bound.
fn asked(places: &Places) -> Option<Result<u64, String>> {
    match fs::read_to_string(places.root.join(BOUND)) {
        Err(e) if e.kind() == ErrorKind::NotFound => None,
        Err(e) => Some(Err(format!("/{BOUND} cannot be read: {e}"))),
        Ok(text) => Some(match text.trim().parse::<u64>() {
            Ok(s) if (LEAST_S..=MOST_S).contains(&s) => Ok(s),
            _ => Err(format!(
                "/{BOUND} holds no number of seconds from {LEAST_S} to {MOST_S}"
            )),
        }),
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
    let (outcome, detail) = guarded(places);
    println!("{outcome} {TEST} power {detail}");
    let (outcome, detail) = fired(places);
    println!("{outcome} {FIRED_TEST} power {detail}");
    restart_watchdog::check(places);
}

/// Whether the next shutdown is bounded.
fn guarded(places: &Places) -> (&'static str, String) {
    let Some(asked) = asked(places) else {
        return ("skip", NOT_ASKED.to_string());
    };
    let found = installed(places)
        .and_then(|()| asked.map_err(|why| format!("{why}: the hook would use {DEFAULT_S} s")))
        .and_then(|bound_s| before_the_bite(places, bound_s).map(|order| (bound_s, order)));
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
            "an exitrd at /{EXITRD}: systemd-shutdown changes into it after the hooks, where what they left may be \
             killed, and a hung shutdown is not bounded"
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
    /// Starts whose armed or fired shutdown is on record: those of them not counted in `fired` ended by themselves.
    pub armed: usize,
    /// Starts whose shutdown the bound had to end.
    pub fired: usize,
    /// Those of them that were a poweroff and were restarted.
    pub poweroffs_ended_as_restart: usize,
}

/// What one line of the hook says of one start's shutdown.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Said {
    Armed,
    /// fired: sysrq o
    Off,
    /// fired: sysrq b
    Restart,
}

impl Said {
    const ALL: [Said; 3] = [Said::Armed, Said::Off, Said::Restart];

    /// The word of the ledger, and of a fired line's `key=`.
    fn word(self) -> &'static str {
        match self {
            Said::Armed => "armed",
            Said::Off => "o",
            Said::Restart => "b",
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

fn fired(places: &Places) -> (&'static str, String) {
    if asked(places).is_none() {
        return ("skip", NOT_ASKED.to_string());
    }
    if let Err(why) = pstore(places) {
        return ("skip", format!("not known: no pstore ({why})"));
    }
    let counted = match count(places, kept(places)) {
        Ok(counted) => counted,
        Err(why) => return ("fail", why),
    };
    if counted.is_empty() {
        return (
            "skip",
            "not known: the pstore holds nothing of a shutdown, and none was counted before"
                .to_string(),
        );
    }
    let starts = |of: &dyn Fn(&Line) -> bool| {
        let starts: BTreeSet<&str> = counted
            .iter()
            .filter(|line| of(line))
            .map(|line| line.boot.as_str())
            .collect();
        starts.len()
    };
    let record = Record {
        schema: SCHEMA,
        armed: starts(&|_| true),
        fired: starts(&|line| line.said != Said::Armed),
        poweroffs_ended_as_restart: starts(&|line| {
            line.ends == Ends::Poweroff && line.said == Said::Restart
        }),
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
fn kept(places: &Places) -> Vec<Line> {
    let this_start = crate::read(&places.boot_id);
    let mut text = String::new();
    for folder in KEPT {
        read_under(&places.root.join(folder), &mut text);
    }
    text.lines()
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
                _ => return None,
            };
            Line::of(value("boot="), value("verb="), what)
        })
        .filter(|line| line.boot != this_start)
        .collect()
}

/// The text of every file under `folder`, as far as it can be read.
fn read_under(folder: &Path, into: &mut String) {
    let Ok(entries) = fs::read_dir(folder) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            read_under(&path, into);
        } else if let Ok(bytes) = fs::read(&path) {
            into.push_str(&String::from_utf8_lossy(&bytes));
            into.push('\n');
        }
    }
}

/// The lines counted before and `seen` now, each once; kept again where one is new.
fn count(places: &Places, seen: Vec<Line>) -> Result<BTreeSet<Line>, String> {
    let file = places.out.join(COUNTED);
    let before = match fs::read_to_string(&file) {
        Ok(text) => text,
        Err(e) if e.kind() == ErrorKind::NotFound => String::new(),
        Err(e) => return Err(format!("cannot read the count: {e}")),
    };
    let mut counted: BTreeSet<Line> = before
        .lines()
        .filter_map(|line| {
            let mut words = line.split(' ');
            Line::of(words.next()?, words.next()?, words.next()?)
        })
        .collect();
    let were = counted.len();
    counted.extend(seen);
    if counted.len() != were {
        let text: String = counted
            .iter()
            .map(|l| format!("{} {} {}\n", l.boot, l.ends.verb(), l.said.word()))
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
