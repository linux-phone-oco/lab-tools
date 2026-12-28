//! A run ended by a signal (SIGINT, SIGTERM, SIGHUP, SIGQUIT) is a run that failed: the handlers only note which
//! signal came, and the run reads it between its calls (a call waited on, a prompt waited on, the start of a step),
//! so the way backs owed run on the run's own thread as they do for a step that returned an error. Once the way
//! backs have begun, a signal changes nothing: they are not cut short, and the calls they make leave this run's
//! process group so a Ctrl-C meant for the run does not reach them. A third SIGINT, SIGTERM or SIGQUIT in all
//! escapes a way back that hangs: the run ends (exit 3) naming the way back left unfinished. A hang-up is never
//! counted: a terminal that closes, or a connection that drops, sends more than one, and nobody meant it.
//!
//! A run is not stopped by the terminal either: Ctrl-Z (SIGTSTP), a write from the background (SIGTTOU) and a read
//! from it (SIGTTIN: the read fails instead) are ignored, by the run and by what it starts. A run held still half way
//! reads nothing of what the program writing the phone says, and that program then waits on a full pipe with the
//! phone half written.

use signal_hook::consts::{SIGHUP, SIGINT, SIGQUIT, SIGTERM, SIGTSTP, SIGTTIN, SIGTTOU};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, OnceLock};

const SIGNALS: [(i32, &str); 4] = [
    (SIGINT, "SIGINT"),
    (SIGTERM, "SIGTERM"),
    (SIGHUP, "SIGHUP"),
    (SIGQUIT, "SIGQUIT"),
];

static CAME: OnceLock<Vec<Arc<AtomicBool>>> = OnceLock::new();
static LEAVING: AtomicBool = AtomicBool::new(false);
static ENDED_BY: OnceLock<&'static str> = OnceLock::new();
static COUNT: AtomicUsize = AtomicUsize::new(0);

/// The signals in all that end a way back that hangs: the one that stopped the run, one ignored, and the escape.
const ESCAPE: usize = 3;

/// From now on a signal ends the run through its way backs instead of killing it. A handler that cannot be
/// installed stops the run: a run that cannot be stopped safely is not started.
pub(crate) fn catch() -> Result<(), String> {
    if CAME.get().is_some() {
        return Ok(());
    }
    for (sig, name) in [
        (SIGTSTP, "SIGTSTP"),
        (SIGTTOU, "SIGTTOU"),
        (SIGTTIN, "SIGTTIN"),
    ] {
        // SAFETY: SIG_IGN installs no handler; an ignored signal stays ignored in what the run starts.
        if unsafe { libc::signal(sig, libc::SIG_IGN) } == libc::SIG_ERR {
            return Err(format!("cannot ignore {name}"));
        }
    }
    let mut flags = Vec::new();
    for (sig, name) in SIGNALS {
        let flag = Arc::new(AtomicBool::new(false));
        signal_hook::flag::register(sig, Arc::clone(&flag))
            .map_err(|e| format!("cannot catch {name}: {e}"))?;
        if sig != SIGHUP {
            // SAFETY: the handler only adds to an atomic, which is async-signal-safe.
            unsafe {
                signal_hook::low_level::register(sig, || {
                    COUNT.fetch_add(1, Ordering::SeqCst);
                })
            }
            .map_err(|e| format!("cannot catch {name}: {e}"))?;
        }
        flags.push(flag);
    }
    let _ = CAME.set(flags);
    Ok(())
}

/// The first signal that came (in the order of [`SIGNALS`] when several did), as its number and name; none once the
/// way backs have begun.
pub(crate) fn came() -> Option<(i32, &'static str)> {
    if LEAVING.load(Ordering::SeqCst) {
        return None;
    }
    let flags = CAME.get()?;
    SIGNALS
        .iter()
        .zip(flags)
        .find(|(_, f)| f.load(Ordering::SeqCst))
        .map(|(s, _)| *s)
}

/// The way backs begin: no signal ends the run from here, and calls leave the run's process group. The signal that
/// came before, if one did, is what the run ends by.
pub(crate) fn leaving() {
    if let Some((_, name)) = came() {
        let _ = ENDED_BY.set(name);
    }
    LEAVING.store(true, Ordering::SeqCst);
}

/// The signal that had come when the way backs began.
pub(crate) fn ended_by() -> Option<&'static str> {
    ENDED_BY.get().copied()
}

/// While the way backs run, a thread waits for the signal that escapes a way back that hangs (the third one in
/// all) and then runs `escape`, which ends the process.
pub(crate) fn watch_for_escape(escape: impl FnOnce() + Send + 'static) {
    // a run ended by a signal has used one of them already
    let base = COUNT.load(Ordering::SeqCst);
    let needed = ESCAPE - base.min(1);
    std::thread::spawn(move || {
        while COUNT.load(Ordering::SeqCst) - base < needed {
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        escape();
    });
}

pub(crate) fn is_leaving() -> bool {
    LEAVING.load(Ordering::SeqCst)
}

/// Sleep `d`, ending early with the error a stopped run gives when a signal comes: a wait that tries again (a phone
/// that is coming back, a bus that is filling) never outlasts the signal.
pub(crate) fn sleep(d: std::time::Duration) -> Result<(), String> {
    let end = std::time::Instant::now() + d;
    loop {
        if let Some((_, name)) = came() {
            return Err(format!("stopped by {name} while waiting"));
        }
        let left = end.saturating_duration_since(std::time::Instant::now());
        if left.is_zero() {
            return Ok(());
        }
        std::thread::sleep(left.min(std::time::Duration::from_millis(100)));
    }
}
