//! The petter's lines on the kernel log. Two of them are a contract that a run reads to know whether the boot is
//! guarded, kept word for word (README, "Kernel-log lines"; tests/klog.rs):
//!
//! ```text
//! GUARDED: DEVICE DRIVER NODE
//! UNGUARDED: WHY - ...
//! ```
//!
//! One is written at every change of it, and again once a minute of uptime while it stays. The last of the two in
//! the log is the truth.

use std::fmt::{self, Write};

/// Where userspace writes to the kernel log.
pub const KERNEL_LOG: &str = "/dev/kmsg";

/// What stands before the text in every record the petter writes: the priority (4, a warning, so the console shows
/// it; the kernel takes it off the text) and the program.
pub const PREFIX: &str = "<4>lpoco-lease-petter: ";

/// The priority at the start of [`PREFIX`], which only the kernel log takes.
pub const PRIORITY: &str = "<4>";

/// The longest record the kernel takes in one write (PRINTKRB_RECORD_MAX): a longer line is cut.
pub const RECORD_MAX: usize = 1024;

/// The word of the line for a petter that holds its watchdog.
pub const GUARDED: &str = "GUARDED";

/// The word of the line for a petter that holds none: nothing bites the phone should the petter die.
pub const UNGUARDED: &str = "UNGUARDED";

/// What the unguarded line, and the fall back after it, say of the lease: while nothing is held it is not read,
/// whatever the host renews.
pub const LEASE_NOT_READ: &str = "the lease is not read";

/// Seconds of uptime after which a line that has not changed is written again.
pub const REPEAT_S: u64 = 60;

/// One line as one write to the kernel log, built in the caller's buffer: nothing is allocated, so it is said also
/// when nothing can be.
pub fn record_in<'a>(buffer: &'a mut [u8; RECORD_MAX], line: fmt::Arguments<'_>) -> &'a [u8] {
    let mut cut = Cut {
        buffer: &mut buffer[..RECORD_MAX - 1],
        len: 0,
    };
    // a `Cut` takes all it has room for and never fails
    let _ = cut.write_fmt(format_args!("{PREFIX}{line}"));
    let len = cut.len;
    buffer[len] = b'\n';
    &buffer[..=len]
}

/// Text written into a buffer as far as it goes, whole characters only.
struct Cut<'a> {
    buffer: &'a mut [u8],
    len: usize,
}

impl fmt::Write for Cut<'_> {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        let mut taken = text.len().min(self.buffer.len() - self.len);
        while !text.is_char_boundary(taken) {
            taken -= 1;
        }
        self.buffer[self.len..self.len + taken].copy_from_slice(&text.as_bytes()[..taken]);
        self.len += taken;
        Ok(())
    }
}

/// What guards the boot, as the kernel log says it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Guarding {
    /// the watchdog is held: the `--watchdog` path as given, the driver its device/driver link ends in, and what
    /// its device link ends in
    Guarded {
        device: String,
        driver: String,
        node: String,
    },
    /// none is, and why
    Unguarded { why: String },
}

impl fmt::Display for Guarding {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Guarding::Guarded {
                device,
                driver,
                node,
            } => write!(f, "{GUARDED}: {device} {driver} {node}"),
            Guarding::Unguarded { why } => write!(
                f,
                "{UNGUARDED}: {why} - no watchdog guards the boot and {LEASE_NOT_READ}: it ends at the window unless a watchdog is taken first; asked again every beat"
            ),
        }
    }
}

/// When the line is due: the state last written, and the uptime it was written at.
#[derive(Debug, Default)]
pub struct Stated(Option<(Guarding, u64)>);

impl Stated {
    /// The line to write at `now_s` for `state`: at a change, and `REPEAT_S` after the last write of the same.
    pub fn due(&mut self, state: &Guarding, now_s: u64) -> Option<String> {
        if let Some((written, at)) = &self.0 {
            if written == state && now_s < at.saturating_add(REPEAT_S) {
                return None;
            }
        }
        self.0 = Some((state.clone(), now_s));
        Some(state.to_string())
    }
}
