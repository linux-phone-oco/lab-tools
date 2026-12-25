//! A boot lease, kept by the host while an install plan works (`[install.lease.IMAGE]`, the image whose init reads it). A boot image that restarts the
//! device by itself (a deadman: its watchdog petter stops) may read a lease: one line in a file of the device, a
//! deadline in whole seconds of the device's own uptime. While the deadline is ahead the boot is held; a host that
//! goes quiet is followed by the device's own fall back. The host owns the lease and the device only reads it, so
//! image-install writes it and nothing else of it: every `period` seconds, from the moment the booted image's shell
//! answers to the plan's end, a deadline `reach` seconds ahead - over a connection of its own beside the steps (a
//! step may hold the run's connection for a minute), the ramdisk's shell first and the root's ssh once the root has
//! taken over. At the plan's end the writes stop and the lease lapses: the device falls back within `reach`.
//!
//! The reader is the device's own (a petter in its boot image; the first one and the line it asks for are named in
//! tests/install_lease.rs): it reads the same path in the ramdisk and in the root it entered, and it holds the
//! root's mount from then on, so a plan with a lease never unmounts an entered root (image-install unmounts none).
//! During a switch-root's handover neither shell answers: the last deadline written before it must reach across.

use crate::install::{Connection, Device, RootConnection};
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// Seconds one write of the lease may take, and the lease's own connection to answer: the run's connection
/// answered already, and a write that hangs must not outlast the lease it renews by much.
const WRITE_S: u32 = 10;

/// `[install.lease.IMAGE]` of a declaration, `[install.lease]` of a plan: the lease the host keeps while the plan's steps run.
#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Eq, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(rename = "InstallLease")]
pub struct Lease {
    /// The file of the device the deadline is written to, absolute: the same path in the booted image and in the
    /// root once it has taken over (its folder is made by the write).
    pub path: String,
    /// Seconds ahead of the device's uptime each write sets the deadline: a quiet host is followed by the device's
    /// fall back within this. Short of what the device's reader takes (a deadline further ahead is refused there).
    pub reach: u32,
    /// Seconds between two writes, on a fixed beat. `reach` is more than two of them and the 10 s one write may
    /// take, so one lost write does not let the lease lapse.
    pub period: u32,
    /// The image's hard limit: the uptime, in seconds, past which no lease holds its boot. A plan whose declared
    /// bounds sum past it is refused, as is a `reach` not short of it.
    pub hard_limit: u32,
}

impl Lease {
    /// Whether the lease can be kept at all, by its own values: the error names the value.
    pub fn check(&self) -> Result<(), String> {
        self.line()
            .map_err(|e| format!("path = {:?}: {e}", self.path))?;
        if self.period == 0 {
            return Err("period is at least 1 second".into());
        }
        // a write may take WRITE_S and one may be lost: the deadline written before it must still be ahead
        let least = self.period.saturating_mul(2).saturating_add(WRITE_S);
        if self.reach <= least {
            return Err(format!(
                "reach {} s is not more than two of its period {} s and the {WRITE_S} s one write may take ({least} s): one lost write would let the lease lapse",
                self.reach, self.period
            ));
        }
        if self.reach >= self.hard_limit {
            return Err(format!(
                "reach {} s is not short of hard_limit {} s: no lease holds the boot past the image's hard limit",
                self.reach, self.hard_limit
            ));
        }
        Ok(())
    }

    /// Whether the waits a plan declares (`bounds`: what waits, and its seconds) fit inside the hard limit: past it
    /// the device restarts under a step, whatever is written. The waits alone: what the steps run between them is
    /// not declared and comes on top, so a sum that fits is no promise.
    pub fn check_bounds(&self, bounds: &[(String, u32)]) -> Result<(), String> {
        let sum = bounds
            .iter()
            .fold(0u32, |sum, (_, s)| sum.saturating_add(*s));
        if sum <= self.hard_limit {
            return Ok(());
        }
        let said: Vec<String> = bounds
            .iter()
            .map(|(what, s)| format!("{what} {s} s"))
            .collect();
        Err(format!(
            "the plan's declared waits alone sum to {sum} s ({}), past hard_limit {} s: the device restarts by itself under a step",
            said.join(", "),
            self.hard_limit
        ))
    }

    /// The shell line that writes the lease: the folder made, then the deadline, computed on the device from its
    /// own uptime, so the host's clock and the link's delay are not in it.
    pub fn line(&self) -> Result<String, String> {
        let file = crate::install::path(&self.path)?;
        let folder = match self.path.rsplit_once('/') {
            Some((folder, name)) if !folder.is_empty() && !name.is_empty() => {
                crate::install::path(folder)?
            }
            _ => return Err("it names no file in a folder (as /run/NAME/lease)".into()),
        };
        Ok(format!(
            "mkdir -p {folder} && echo $(( $(cut -d. -f1 /proc/uptime) + {} )) > {file}",
            self.reach
        ))
    }

    /// What the dry run says of it.
    pub fn said(&self, c: &Connection, root: Option<&RootConnection>) -> Result<String, String> {
        let over_ssh = root.map_or(String::new(), |rc| {
            format!(
                ", then over ssh to {} once the root has taken over",
                rc.destination()
            )
        });
        Ok(format!(
            "from the connection's answer to the plan's end, every {} s, in a shell of its own at {}:{}{over_ssh}: {} (then the lease lapses: the device falls back by itself within {} s; never held past {} s of uptime; while a root hands over neither answers: the deadline written before it must reach across, or the handover lie inside the image's own window; the lease's reader holds the root's mount once it is entered: nothing unmounts it)",
            self.period,
            c.address,
            c.shell_port,
            self.line()?,
            self.reach,
            self.hard_limit
        ))
    }
}

/// Whether the root has taken over, as the run tells the lease's keeper: the writes go over ssh from then on.
#[derive(Clone, Default)]
pub struct HandedOver(Arc<AtomicBool>);

impl HandedOver {
    pub fn set(&self) {
        self.0.store(true, Ordering::SeqCst);
    }
    /// The line that would have handed over answered that it failed: the image's shell is still the place.
    pub fn take_back(&self) {
        self.0.store(false, Ordering::SeqCst);
    }
    pub fn get(&self) -> bool {
        self.0.load(Ordering::SeqCst)
    }
}

/// What the writes came to.
#[derive(Default)]
struct Tally {
    written: u32,
    failed: u32,
    last_written: Option<Instant>,
    /// when the writes began
    began: Option<Instant>,
    /// why the last write failed, when it did
    last_failure: Option<String>,
}

/// The lease's keeper over one run: made before anything is booted (a device that opens no second connection
/// stops the run there), started when the booted image's shell answers, ended at the plan's end.
pub struct Keeper(State);

enum State {
    /// The plan declares no lease.
    None,
    Ready {
        lease: Lease,
        own: Box<dyn Device + Send>,
    },
    Writing {
        lease: Lease,
        stop: Sender<()>,
        writer: JoinHandle<()>,
        tally: Arc<Mutex<Tally>>,
    },
    Ended,
}

impl Keeper {
    /// The keeper of the plan's lease, with a connection of its own to the device; nothing is sent yet.
    pub fn of(lease: Option<&Lease>, device: &mut dyn Device) -> Result<Keeper, String> {
        let Some(lease) = lease else {
            return Ok(Keeper(State::None));
        };
        let own = device.second().map_err(|why| {
            format!("the lease is written beside the steps and needs a second connection to the device: {why}")
        })?;
        Ok(Keeper(State::Ready {
            lease: lease.clone(),
            own,
        }))
    }

    /// The writes begin: one now - tried before this returns, so a step that follows at once (a handover, during
    /// which nothing answers) does not race it - then one every period, until `end`. A first write that fails is
    /// counted like any other and said at the end; it does not stop the run.
    pub fn start(&mut self, handed_over: &HandedOver) -> Result<(), String> {
        let State::Ready { lease, own } = std::mem::replace(&mut self.0, State::Ended) else {
            return Ok(());
        };
        let line = lease.line()?;
        let period = Duration::from_secs(lease.period.into());
        let tally: Arc<Mutex<Tally>> = Arc::new(Mutex::new(Tally {
            began: Some(Instant::now()),
            ..Tally::default()
        }));
        let (stop, stopped) = channel::<()>();
        let (handed_over, counted) = (handed_over.clone(), tally.clone());
        let mut writer = Writer {
            own,
            line,
            connected: false,
        };
        let note = move |wrote| {
            counted
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .note(wrote)
        };
        // a fixed beat: the time a write took is not added to the wait for the next
        let mut next = Instant::now();
        note(writer.write(handed_over.get()));
        let writer = std::thread::spawn(move || loop {
            next += period;
            let wait = next.saturating_duration_since(Instant::now());
            // a word, or the run's end of the channel dropped: the writes stop
            if stopped.recv_timeout(wait) != Err(RecvTimeoutError::Timeout) {
                break;
            }
            note(writer.write(handed_over.get()));
        });
        self.0 = State::Writing {
            lease,
            stop,
            writer,
            tally,
        };
        Ok(())
    }

    /// Whether the lease is being written: where the plan has one, its writes began and the last one was taken. What
    /// cannot be undone is begun only when it holds. A plan with no lease holds.
    pub fn holds(&self) -> Result<(), String> {
        let (lease, tally) = match &self.0 {
            State::None => return Ok(()),
            State::Writing { lease, tally, .. } => (lease, tally),
            State::Ready { lease, .. } => {
                return Err(format!("the lease {} is not being written yet", lease.path))
            }
            State::Ended => return Err("the lease is no longer written".into()),
        };
        let t = tally.lock().unwrap_or_else(PoisonError::into_inner);
        match &t.last_failure {
            None if t.written > 0 => Ok(()),
            why => Err(format!(
                "the lease {} was not written ({}): the image from memory would restart by itself",
                lease.path,
                why.as_deref().unwrap_or("no write of it has been taken")
            )),
        }
    }

    /// The longest a lease written every `period` s goes without a write taken while the device is there: two of its
    /// periods and the time one write may take, so one slow or lost write is not taken for a device that left.
    pub fn longest_quiet(period: u32) -> Duration {
        Duration::from_secs(u64::from(period.saturating_mul(2).saturating_add(WRITE_S)))
    }

    /// How long ago a write of the lease was last taken, or, where none was yet, how long ago the writes began: for
    /// ever where none is being written.
    pub fn silent_for(&self) -> Duration {
        let State::Writing { tally, .. } = &self.0 else {
            return Duration::MAX;
        };
        let t = tally.lock().unwrap_or_else(PoisonError::into_inner);
        // none taken yet: quiet since the writes began, not for ever - one lost first write is not a device gone
        t.last_written
            .or(t.began)
            .map_or(Duration::MAX, |at| at.elapsed())
    }

    /// The writes stop, the write in hand ended first: what the run says of the lease, or nothing where the plan
    /// has none or its writes never began.
    pub fn end(&mut self) -> Option<String> {
        let State::Writing {
            lease,
            stop,
            writer,
            tally,
        } = std::mem::replace(&mut self.0, State::Ended)
        else {
            return None;
        };
        drop(stop);
        let ended = match writer.join() {
            Ok(()) => "",
            Err(_) => " (its writer stopped by a fault of image-install's before the end)",
        };
        let t = tally.lock().unwrap_or_else(PoisonError::into_inner);
        let failed = match (&t.last_failure, t.failed) {
            (_, 0) => String::new(),
            (Some(why), n) => format!(", {n} writes failed, the last one too: {why}"),
            (None, n) => format!(", {n} writes failed (the last one was written)"),
        };
        Some(format!(
            "the lease {} was written {} times{failed}{ended}; it is no longer renewed: the device falls back by itself within {} s",
            lease.path, t.written, lease.reach
        ))
    }
}

impl Tally {
    fn note(&mut self, wrote: Result<(), String>) {
        match wrote {
            Ok(()) => {
                self.last_written = Some(Instant::now());
                self.written += 1;
                self.last_failure = None;
            }
            Err(why) => {
                self.failed += 1;
                self.last_failure = Some(why);
            }
        }
    }
}

/// The lease's own connection and the line it writes.
struct Writer {
    own: Box<dyn Device + Send>,
    line: String,
    /// its shell in the booted image is open
    connected: bool,
}

impl Writer {
    /// One write: in the booted image's shell, or over ssh once the root has taken over. Where the root does not
    /// take it, the shell is tried only while it is still open (a handover that did not happen leaves it alive):
    /// a shell the handover ended is never opened again, so the wait for the root's sshd is not spent on it.
    fn write(&mut self, handed_over: bool) -> Result<(), String> {
        if !handed_over {
            return self.in_the_shell();
        }
        let over_ssh = match self.own.root_shell(&self.line, WRITE_S) {
            Ok(s) if s.status == 0 => return Ok(()),
            Ok(s) => format!(
                "over ssh it ended with status {}: {}",
                s.status,
                s.shown().trim()
            ),
            Err(why) => format!("over ssh: {why}"),
        };
        if !self.connected {
            return Err(over_ssh);
        }
        self.in_the_shell()
            .map_err(|shell| format!("{over_ssh}; in the booted image's shell: {shell}"))
    }

    fn in_the_shell(&mut self) -> Result<(), String> {
        if !self.connected {
            self.own.connect(WRITE_S)?;
            self.connected = true;
        }
        match self.own.shell(&self.line, WRITE_S) {
            Ok(s) if s.status == 0 => Ok(()),
            Ok(s) => Err(format!(
                "it ended with status {}: {}",
                s.status,
                s.shown().trim()
            )),
            Err(why) => {
                // a shell that closed is opened again at the next write
                self.connected = false;
                Err(why)
            }
        }
    }
}
