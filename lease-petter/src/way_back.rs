//! The way back: what a restart needs - the kernel log, the sysrq trigger and the line's choice - opened once at the
//! start and held, and the one restart path of both of the petter's processes (pair.rs). Held, since after the init
//! hands over with switch_root a process the ramdisk started is left in the emptied ramdisk (no /proc, no reboot
//! applet; research walleye-petter-is-stranded-after-switch-root), and a held handle still reaches what its path no
//! longer does. Nothing here allocates once opened: the process that waits may be restarting because memory ran out.
//! Nothing here may block or end the process before the restart is tried: no write to a terminal once the kernel
//! log is open.

use crate::klog::{record_in, PRIORITY, RECORD_MAX};
use crate::FallBack;
use std::ffi::CStr;
use std::fmt;
use std::fs::{File, OpenOptions};
use std::io::Write;
use std::os::fd::{AsRawFd, RawFd};
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;
use std::time::Duration;

const SYSRQ_TRIGGER: &str = "/proc/sysrq-trigger";

/// Seconds the device shutdown of a restart by the word may take: short of the watchdog's own bite (qcom_wdt's 30 s),
/// which comes without a line in the log.
pub const SHUTDOWN_S: u64 = 20;

/// The word a phone's bootloader is asked to stop in fastboot for; that walleye's or surya's stops for it from this
/// program is not shown.
const WORD: &CStr = c"bootloader";

pub struct WayBack {
    way: FallBack,
    kernel_log: Option<File>,
    sysrq_trigger: Option<File>,
}

impl WayBack {
    /// Open the kernel log at `kernel_log` and the sysrq trigger. One that is not opened is said and done without:
    /// a restart is still tried by reboot(2).
    pub fn open(way: FallBack, kernel_log: &Path) -> WayBack {
        let mut way_back = WayBack {
            way,
            kernel_log: write_only(kernel_log).ok(),
            sysrq_trigger: None,
        };
        match write_only(Path::new(SYSRQ_TRIGGER)) {
            Ok(file) => way_back.sysrq_trigger = Some(file),
            Err(e) => way_back.say(format_args!(
                "no sysrq trigger at {SYSRQ_TRIGGER}: {e} - the fall back is reboot(2) alone"
            )),
        }
        way_back
    }

    /// The descriptors the way back writes to: the kernel log, or standard error where it stands in for a missing
    /// one, and the sysrq trigger where there is one.
    pub fn descriptors(&self) -> [Option<RawFd>; 2] {
        let lines = self
            .kernel_log
            .as_ref()
            .map_or(libc::STDERR_FILENO, AsRawFd::as_raw_fd);
        [
            Some(lines),
            self.sysrq_trigger.as_ref().map(AsRawFd::as_raw_fd),
        ]
    }

    /// One record on the kernel log; on stderr, without the priority, only when there is no kernel log, and never
    /// minding whether stderr took it.
    pub fn say(&self, line: fmt::Arguments<'_>) {
        let mut buffer = [0; RECORD_MAX];
        let record = record_in(&mut buffer, line);
        match &self.kernel_log {
            Some(log) => {
                let mut log: &File = log;
                drop(log.write_all(record));
            }
            None => drop(std::io::stderr().write_all(&record[PRIORITY.len()..])),
        }
    }

    /// Restart the phone by the line's choice. Returning means it was not restarted.
    ///
    /// Plainly is by [`WayBack::plainly`]. For the bootloader the order is the other way round, since only reboot(2)
    /// carries the word: sysrq s, then RESTART2 with `bootloader`, which shuts the devices down and may hang there;
    /// a process forked before it restarts by sysrq b if it has not come in [`SHUTDOWN_S`], and the unpetted
    /// watchdog bites as well. Either may lose the word.
    pub fn restart(&self) {
        if self.way == FallBack::Bootloader {
            self.by_the_word();
        }
        self.plainly();
    }

    /// Through the held sysrq trigger: s (the kernel's own sync, which does not wait on a stuck filesystem), a
    /// second for it, then b - a restart with no device shutdown. The reason is walleye's: there a 'reboot -f' never
    /// ended, its device shutdown hanging in the IPA driver (google-walleye-lab's research
    /// walleye-modem-way-back-slow-read-reboot-f-hangs-with-ipa). Then reboot(2).
    pub fn plainly(&self) {
        if self.sysrq_trigger.is_some() {
            self.sysrq(b"s");
            std::thread::sleep(Duration::from_secs(1));
            self.sysrq(b"b");
            std::thread::sleep(Duration::from_secs(5));
        }
        self.say(format_args!("sysrq b did not restart the phone: reboot(2)"));
        // SAFETY: reboot(RB_AUTOBOOT) takes no pointers.
        unsafe { libc::reboot(libc::RB_AUTOBOOT) };
    }

    /// Returns only when the word could not be tried, or RESTART2 came back.
    fn by_the_word(&self) {
        // the shutdown is not started without the sysrq b behind it: unguarded, nothing else would end a hung one.
        // With no trigger at all there is no plain restart without a shutdown either, so the word is tried
        let mut backstop = None;
        if self.sysrq_trigger.is_some() {
            self.sysrq(b"s");
            std::thread::sleep(Duration::from_secs(1));
            match self.sysrq_b_later() {
                Ok(armed) => backstop = Some(armed),
                Err(errno) => {
                    self.say(format_args!(
                        "no sysrq b behind a restart by the word: errno {errno}; restarting plainly"
                    ));
                    return;
                }
            }
        }
        self.say(format_args!("restarting by the word bootloader"));
        // SAFETY: reboot(2) with RESTART2 reads the NUL-terminated string, which is static.
        unsafe {
            libc::syscall(
                libc::SYS_reboot,
                libc::LINUX_REBOOT_MAGIC1,
                libc::LINUX_REBOOT_MAGIC2,
                libc::LINUX_REBOOT_CMD_RESTART2,
                WORD.as_ptr(),
            );
        }
        let why = errno();
        self.say(format_args!(
            "the restart by the word came back: errno {why}; restarting plainly"
        ));
        if let Some(armed) = backstop {
            // SAFETY: kill(2) takes no pointers; the process is the one forked above, not yet waited for.
            unsafe { libc::kill(armed, libc::SIGKILL) };
        }
    }

    /// A process of its own that restarts by sysrq b [`SHUTDOWN_S`] from now, whatever holds this one: RESTART2
    /// runs the device shutdown in its caller. A fork and not a thread: nothing is allocated for it, so the process
    /// that waits can arm it too. An error is the errno.
    fn sysrq_b_later(&self) -> Result<libc::pid_t, i32> {
        // SAFETY: the petter starts no thread.
        unsafe {
            in_a_process_of_its_own(|| {
                std::thread::sleep(Duration::from_secs(SHUTDOWN_S));
                self.say(format_args!(
                    "the device shutdown has not ended: sysrq b, without the word"
                ));
                self.sysrq(b"b");
            })
        }
    }

    fn sysrq(&self, key: &[u8]) {
        if let Some(trigger) = &self.sysrq_trigger {
            let mut trigger: &File = trigger;
            let _ = trigger.write_all(key);
        }
    }
}

/// Runs `child` in a process of its own, which ends with it: what is to act whatever holds this one - a restart
/// behind a device shutdown that may hang its caller (the petter's by the word here, and lpoco-health's bound on a
/// shutdown). A fork and not a thread: nothing is allocated here for it. An error is the errno.
///
/// # Safety
/// The process has no other thread: the new one then finds every lock free.
pub unsafe fn in_a_process_of_its_own(child: impl FnOnce()) -> Result<libc::pid_t, i32> {
    // SAFETY: the caller says there is no other thread, and the new process ends by _exit.
    match unsafe { libc::fork() } {
        -1 => Err(errno()),
        0 => {
            child();
            // SAFETY: _exit ends this process, which owns nothing to be put away.
            unsafe { libc::_exit(0) }
        }
        forked => Ok(forked),
    }
}

/// The error of the system call that just failed, as its number: its words would be allocated.
pub(crate) fn errno() -> i32 {
    std::io::Error::last_os_error().raw_os_error().unwrap_or(0)
}

pub(crate) fn write_only(path: &Path) -> std::io::Result<File> {
    OpenOptions::new()
        .write(true)
        .custom_flags(libc::O_NONBLOCK | libc::O_NOCTTY)
        .open(path)
}
