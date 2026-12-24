//! The petter is two processes of one program: one pets (main.rs), the other only waits for it and restarts the
//! phone by the line's choice however it ends (item lease-petter-guard). So a petting process ended from outside
//! leaves no phone up with no deadman, also where the init's own restart cannot follow it: the ramdisk that
//! switch_root emptied. Each watches the other: the petting process falls back itself when the waiting one ends.
//! There is no end of the petting process after which the phone is meant to go on.

use crate::way_back::{errno, WayBack, SHUTDOWN_S};
use std::fmt;
use std::os::fd::RawFd;
use std::time::Duration;

/// The exit status of a petting process that fell back as decided and saw no restart come of it.
pub const FELL_BACK: i32 = 40;

/// The statuses of a decided end, after which the waiting process sends no word of its own. Today one. A hand-over
/// of the watchdog to a root's own service would add its status here; there is none yet.
pub const DECIDED: [i32; 1] = [FELL_BACK];

/// The signal the petting process is sent when the waiting one ends. Never a kill, and it continues a process that
/// is stopped. It is kept blocked and taken by the beat's wait, so it has no handler.
const WAITER_ENDED: libc::c_int = libc::SIGCONT;

/// Which of the two processes this one is.
pub enum Side {
    /// this one pets, and watches the one that waits for it
    Pets(Waiter),
    /// this one waits for the petting process
    Waits(Petter),
}

/// Fork, before anything but the way back is opened: the waiting process then holds nothing else, the watchdog
/// least of all. With no second process there is nothing to wait with: the phone restarts at once.
pub fn split(way_back: &WayBack) -> Side {
    // SAFETY: getpid and signal take no pointers. A SIGCHLD ignored by what started us would lose the status.
    let waiter = unsafe {
        libc::signal(libc::SIGCHLD, libc::SIG_DFL);
        libc::getpid()
    };
    // SAFETY: the petter has started no thread, so both processes go on with the whole of its memory.
    match unsafe { libc::fork() } {
        -1 => {
            let why = errno();
            way_back.say(format_args!("no petting process: errno {why}: restarting"));
            way_back.restart();
            std::process::exit(1)
        }
        0 => Side::Pets(Waiter::watched(waiter)),
        petter => Side::Waits(Petter(petter)),
    }
}

/// The waiting process, as the petting one sees it.
pub struct Waiter(libc::pid_t);

impl Waiter {
    fn watched(pid: libc::pid_t) -> Waiter {
        // blocked before it is asked for: one sent from here on is still there at the next wait. One that ended
        // before is seen by `gone`, which every beat asks, the first one too.
        // SAFETY: sigprocmask reads one valid set; PR_SET_PDEATHSIG takes a signal's number.
        unsafe {
            libc::sigprocmask(libc::SIG_BLOCK, &waiter_ended(), std::ptr::null_mut());
            libc::prctl(libc::PR_SET_PDEATHSIG, WAITER_ENDED);
        }
        Waiter(pid)
    }

    /// Whether the waiting process has ended: this one's parent is then another.
    pub fn gone(&self) -> bool {
        // SAFETY: getppid takes nothing.
        unsafe { libc::getppid() != self.0 }
    }

    /// The pause between two beats, cut short when the waiting process ends.
    pub fn pause(&self, beat: Duration) {
        let time = libc::timespec {
            tv_sec: libc::time_t::try_from(beat.as_secs()).unwrap_or(libc::time_t::MAX),
            tv_nsec: 0,
        };
        // SAFETY: sigtimedwait reads a valid set and timespec and is asked for no siginfo. Whether it ends by the
        // signal or by the time, the beat follows and asks `gone`.
        unsafe { libc::sigtimedwait(&waiter_ended(), std::ptr::null_mut(), &time) };
    }
}

/// The set of [`WAITER_ENDED`] alone.
fn waiter_ended() -> libc::sigset_t {
    let mut set = std::mem::MaybeUninit::<libc::sigset_t>::uninit();
    // SAFETY: sigemptyset writes the whole set, which sigaddset then adds to.
    unsafe {
        libc::sigemptyset(set.as_mut_ptr());
        libc::sigaddset(set.as_mut_ptr(), WAITER_ENDED);
        set.assume_init()
    }
}

/// The petting process, as the waiting one sees it.
pub struct Petter(libc::pid_t);

impl Petter {
    /// The whole life of the waiting process: keep to itself, wait for the petting process's end, restart. Nothing
    /// is allocated and nothing read on the way. Ending at all means nothing restarted the phone: what started the
    /// petter does (README).
    pub fn wait_then_restart(self, way_back: &WayBack) -> ! {
        keep_only(way_back);
        match self.end() {
            End::Decided => {
                way_back.say(format_args!(
                    "the petting process fell back as decided: waiting {SHUTDOWN_S} s for its restart, no second word"
                ));
                std::thread::sleep(Duration::from_secs(SHUTDOWN_S));
                way_back.plainly();
            }
            end => {
                if let End::Stopped(_) = end {
                    // SAFETY: kill(2) takes no pointers. Continued later it would pet on a phone being restarted.
                    unsafe { libc::kill(self.0, libc::SIGKILL) };
                }
                way_back.say(format_args!("the petting process {end}: restarting"));
                way_back.restart();
            }
        }
        std::process::exit(1)
    }

    /// Wait until the petting process ends or stops.
    fn end(&self) -> End {
        let mut status = 0;
        loop {
            // SAFETY: waitpid writes one status through a valid pointer.
            if unsafe { libc::waitpid(self.0, &mut status, libc::WUNTRACED) } == self.0 {
                if !libc::WIFSTOPPED(status) || self.stays_stopped(&mut status) {
                    return End::of(status);
                }
                continue;
            }
            match errno() {
                libc::EINTR => {}
                why => return End::Unknown(why),
            }
        }
    }

    /// A stop that a stop-all and continue-all leaves behind is stale by the time it is read, this process having
    /// been stopped itself: asked again a second on. False: it was continued. Else `status` says how it stands now.
    fn stays_stopped(&self, status: &mut libc::c_int) -> bool {
        std::thread::sleep(Duration::from_secs(1));
        let mut now = 0;
        let asked = libc::WNOHANG | libc::WCONTINUED | libc::WUNTRACED;
        // SAFETY: waitpid writes one status through a valid pointer.
        match unsafe { libc::waitpid(self.0, &mut now, asked) } {
            0 => true,
            pid if pid == self.0 && libc::WIFCONTINUED(now) => false,
            pid => {
                if pid == self.0 {
                    *status = now;
                }
                true
            }
        }
    }
}

/// The waiting process holds the way back and no other file, its memory is locked and it is the last to be chosen
/// when memory runs out. A part the kernel refuses is said, and the wait goes on without it.
fn keep_only(way_back: &WayBack) {
    if let Err(why) = close_all_but(way_back.descriptors()) {
        way_back.say(format_args!(
            "the waiting process keeps what it was started with: errno {why}"
        ));
    }
    // SAFETY: mlockall takes no pointers.
    if unsafe { libc::mlockall(libc::MCL_CURRENT | libc::MCL_FUTURE) } != 0 {
        let why = errno();
        way_back.say(format_args!(
            "the waiting process's memory is not locked: errno {why}"
        ));
    }
    // /proc is here now, in the ramdisk; it may not be later
    if let Err(e) = std::fs::write("/proc/self/oom_score_adj", "-1000") {
        let why = e.raw_os_error().unwrap_or(0);
        way_back.say(format_args!(
            "the waiting process may be chosen when memory runs out: errno {why}"
        ));
    }
}

/// Close every descriptor but the ones in `kept` (close_range(2)): those the petter opened and those what started
/// it left. A `None` keeps nothing. The error is the errno.
fn close_all_but(mut kept: [Option<RawFd>; 2]) -> Result<(), i32> {
    kept.sort_unstable();
    let mut from = 0;
    for fd in kept.into_iter().flatten() {
        let fd = fd.unsigned_abs();
        if fd > from {
            close_range(from, fd - 1)?;
        }
        from = fd + 1;
    }
    close_range(from, libc::c_uint::MAX)
}

fn close_range(first: libc::c_uint, last: libc::c_uint) -> Result<(), i32> {
    // SAFETY: close_range takes no pointers; this process uses none of the descriptors in the range again.
    match unsafe { libc::syscall(libc::SYS_close_range, first, last, 0) } {
        0 => Ok(()),
        _ => Err(errno()),
    }
}

/// How the petting process ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum End {
    /// with a status of [`DECIDED`]
    Decided,
    Exited(i32),
    Killed(i32),
    Stopped(i32),
    /// it could not be waited for: the errno
    Unknown(i32),
}

impl End {
    /// What a status of waitpid, asked with WUNTRACED, says.
    pub fn of(status: libc::c_int) -> End {
        if libc::WIFSTOPPED(status) {
            End::Stopped(libc::WSTOPSIG(status))
        } else if libc::WIFSIGNALED(status) {
            End::Killed(libc::WTERMSIG(status))
        } else if DECIDED.contains(&libc::WEXITSTATUS(status)) {
            End::Decided
        } else {
            End::Exited(libc::WEXITSTATUS(status))
        }
    }
}

impl fmt::Display for End {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            End::Decided => write!(f, "fell back as decided"),
            End::Exited(status) => write!(f, "ended with status {status}"),
            End::Killed(signal) => write!(f, "ended by signal {signal}"),
            End::Stopped(signal) => write!(
                f,
                "was stopped by signal {signal}: a stopped petter holds nothing"
            ),
            End::Unknown(errno) => write!(f, "cannot be waited for (errno {errno})"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Of every end a process can have, only an exit with a declared status is waited out without the word.
    #[test]
    fn only_a_declared_status_is_a_decided_end() {
        for status in 0..=255 {
            let end = End::of(status << 8);
            if DECIDED.contains(&status) {
                assert_eq!(end, End::Decided);
            } else {
                assert_eq!(end, End::Exited(status));
            }
        }
        for signal in 1..=64 {
            assert_eq!(End::of(signal), End::Killed(signal));
            assert_eq!(End::of((signal << 8) | 0x7f), End::Stopped(signal));
            // with a core dumped
            assert_eq!(End::of(signal | 0x80), End::Killed(signal));
        }
    }
}
