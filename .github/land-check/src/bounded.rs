//! A command that cannot run for ever: it runs in a process group of its own, and at its limit that group, and
//! each group its processes have made for themselves, is told to end and then killed. A signal that ends this
//! program is passed on the same way, since one sent to this program's group no longer reaches what it runs.
//!
//! lpoco-host's `wait_or_kill` is not used here: it ends one child and not what that started, is private to its
//! crate, and land-check is a workspace of its own that builds no crate of the family.

use signal_hook::consts::{SIGHUP, SIGINT, SIGQUIT, SIGTERM};
use signal_hook::iterator::Signals;
use std::collections::BTreeSet;
use std::os::unix::process::CommandExt;
use std::process::{Child, Command, ExitStatus};
use std::sync::{Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::{Duration, Instant};

/// How long what was told to end has before it is killed.
const GRACE: Duration = Duration::from_secs(10);
/// How often an ending is looked for.
const LOOK: Duration = Duration::from_millis(50);

/// How a bounded command ended.
#[derive(Debug)]
pub enum Ran {
    Ended(ExitStatus),
    /// It still ran at its limit and was ended.
    PastLimit,
}

/// The commands running now, by process id, which is their group's too.
static RUNNING: Mutex<BTreeSet<i32>> = Mutex::new(BTreeSet::new());

fn running() -> MutexGuard<'static, BTreeSet<i32>> {
    RUNNING.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Runs `cmd` for at most `limit`.
pub fn run(cmd: &mut Command, limit: Duration) -> std::io::Result<Ran> {
    pass_signals_on()?;
    let (mut child, pid) = {
        // held over the start, so no signal finds a command started and not yet listed
        let mut running = running();
        let child = cmd.process_group(0).spawn()?;
        let pid = child.id() as i32;
        running.insert(pid);
        (child, pid)
    };
    let started = Instant::now();
    let ran = loop {
        if let Some(status) = child.try_wait()? {
            break Ran::Ended(status);
        }
        if started.elapsed() >= limit {
            end(&groups_of(pid), || {
                // collected as soon as it ends: until then its group is not empty
                let _ = child.try_wait();
            });
            leave_unless_ended(&mut child)?;
            break Ran::PastLimit;
        }
        std::thread::sleep(LOOK);
    };
    running().remove(&pid);
    Ok(ran)
}

/// Collects a killed child. One asleep in the kernel (on a dead mount or device) does not die of a kill until that
/// sleep ends, so it is said and left behind: waiting for it would be waiting without an end.
fn leave_unless_ended(child: &mut Child) -> std::io::Result<()> {
    let since = Instant::now();
    while child.try_wait()?.is_none() {
        if since.elapsed() >= GRACE {
            eprintln!(
                "land-check: process {} did not die when killed and is left behind",
                child.id()
            );
            break;
        }
        std::thread::sleep(LOOK);
    }
    Ok(())
}

/// Tells the groups to end and, after [`GRACE`], kills what has not. `reap` collects a child of this program.
fn end(groups: &BTreeSet<i32>, mut reap: impl FnMut()) {
    signal(groups, libc::SIGTERM);
    // a stopped process takes the signal only once it goes on
    signal(groups, libc::SIGCONT);
    let since = Instant::now();
    while since.elapsed() < GRACE {
        reap();
        if !groups.iter().any(|&g| send(g, 0)) {
            return;
        }
        std::thread::sleep(LOOK);
    }
    signal(groups, libc::SIGKILL);
}

fn signal(groups: &BTreeSet<i32>, signal: i32) {
    for &group in groups {
        send(group, signal);
    }
}

/// Sends `signal` to every process of `group`; false when there is none. Signal 0 only asks.
fn send(group: i32, signal: i32) -> bool {
    // SAFETY: killpg sends a signal and touches no memory of this program.
    unsafe { libc::killpg(group, signal) == 0 }
}

struct Process {
    pid: i32,
    parent: i32,
    group: i32,
}

/// Reads `pid (name) state parent group ...`, where the name may hold anything.
fn process(stat: &str) -> Option<Process> {
    let pid = stat.split_once(' ')?.0.parse().ok()?;
    let mut after = stat.rsplit_once(") ")?.1.split(' ').skip(1);
    Some(Process {
        pid,
        parent: after.next()?.parse().ok()?,
        group: after.next()?.parse().ok()?,
    })
}

/// The group `leader` leads, and the groups of what it and that group have started and can still be traced to it:
/// a `timeout`, or a shell's job, makes a group of its own. Never this program's own group.
fn groups_of(leader: i32) -> BTreeSet<i32> {
    let all: Vec<Process> = std::fs::read_dir("/proc")
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| std::fs::read_to_string(e.path().join("stat")).ok())
        .filter_map(|stat| process(&stat))
        .collect();
    let mut its: BTreeSet<i32> = all
        .iter()
        .filter(|p| p.pid == leader || p.group == leader)
        .map(|p| p.pid)
        .collect();
    loop {
        let started: Vec<i32> = all
            .iter()
            .filter(|p| its.contains(&p.parent) && !its.contains(&p.pid))
            .map(|p| p.pid)
            .collect();
        if started.is_empty() {
            break;
        }
        its.extend(started);
    }
    // SAFETY: getpgrp only reads this process's group.
    let own = unsafe { libc::getpgrp() };
    all.iter()
        .filter(|p| its.contains(&p.pid))
        .map(|p| p.group)
        .chain([leader])
        .filter(|&g| g > 1 && g != own)
        .collect()
}

/// From the first command on: a SIGINT, SIGTERM, SIGHUP or SIGQUIT that would end this program ends what it runs,
/// as at a limit, and then this program, by that signal. One this program was started to ignore stays ignored.
fn pass_signals_on() -> std::io::Result<()> {
    static ON: OnceLock<Result<(), String>> = OnceLock::new();
    ON.get_or_init(|| {
        let heeded = [SIGINT, SIGTERM, SIGHUP, SIGQUIT]
            .into_iter()
            .filter(|&s| !ignored(s));
        let mut signals = Signals::new(heeded).map_err(|e| e.to_string())?;
        std::thread::spawn(move || {
            if let Some(came) = signals.forever().next() {
                // held until the end, so nothing more is started
                let running = running();
                end(&running.iter().flat_map(|&p| groups_of(p)).collect(), || {});
                let _ = signal_hook::low_level::emulate_default_handler(came);
                std::process::exit(128 + came);
            }
        });
        Ok(())
    })
    .clone()
    .map_err(std::io::Error::other)
}

fn ignored(signal: i32) -> bool {
    // SAFETY: with no new action sigaction only writes the present one into `now`.
    unsafe {
        let mut now: libc::sigaction = std::mem::zeroed();
        libc::sigaction(signal, std::ptr::null(), &mut now) == 0
            && now.sa_sigaction == libc::SIG_IGN
    }
}
