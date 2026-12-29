//! A run's standard output and error are its own: a pipe this process holds, copied to whoever called it by a thread
//! of its own. A caller that dies takes nothing with it (2026-12-29: oomd killed the whole app a run had stepped out
//! of, and the run lived on with the dead session's pipes): what the run says, what a lab's own code prints with
//! `println!` (which panics on a closed pipe) and what every program inheriting the run's output writes (which dies
//! of SIGPIPE) goes into a pipe that cannot close under it. What the caller no longer takes is dropped, and filed
//! in the log once.
//!
//! Only a pipe or a socket is taken: a terminal or a file stays as it is, so that a program the run starts still sees
//! the person's terminal.
//!
//! The pipe lasts as long as the run: a program that inherited it and still writes after the run's process is gone
//! (killed, ended by a third signal, or ended with a program left running) finds nobody there.
//! Twin of image-install/src/own_output.rs (the two share no code): change both.

use std::fs::File;
use std::io::{ErrorKind, PipeReader, Read, Write};
use std::os::fd::{AsFd, AsRawFd};
use std::os::unix::fs::{FileTypeExt, MetadataExt};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// How long the end of the run waits for a caller that takes nothing.
const PATIENCE: Duration = Duration::from_secs(5);
/// How often, in milliseconds, a copying thread with nothing to copy looks whether the process ends.
const LOOK_MS: libc::c_int = 50;

/// Files why the caller no longer takes what the run says; false where it could not be filed yet.
type Lost = dyn Fn(&str) -> bool + Send + Sync;

/// The caller's loss, filed once however it is found.
struct Loss {
    lost: Box<Lost>,
    filed: Mutex<bool>,
}

impl Loss {
    fn file(&self, why: &str) {
        let mut filed = self.filed.lock().unwrap_or_else(|e| e.into_inner());
        *filed = *filed || (self.lost)(why);
    }
}

/// Set as the process ends: a copying thread that then finds its pipe empty is done.
static ENDING: AtomicBool = AtomicBool::new(false);
/// Each copying thread's end, waited for by [`hand_over`], and where the caller's loss goes.
static COPYING: Mutex<Vec<(Receiver<()>, Arc<Loss>)>> = Mutex::new(Vec::new());

/// Take standard output and standard error where they are a caller's pipes (one pipe of the run's for both where the
/// caller gave one, so that their order stays). Call once, before the run does anything. `lost` files that the
/// caller no longer takes what the run says. What is still on its way is handed over when the process exits.
pub(crate) fn take(lost: impl Fn(&str) -> bool + Send + Sync + 'static) -> Result<(), String> {
    let failed = |e: std::io::Error| format!("the run cannot hold its own output: {e}");
    let loss = Arc::new(Loss {
        lost: Box::new(lost),
        filed: Mutex::new(false),
    });
    // what is buffered goes to the caller before the descriptor is the run's
    let _ = std::io::stdout().flush();
    let streams = [
        (
            libc::STDOUT_FILENO,
            std::io::stdout().as_fd().try_clone_to_owned(),
        ),
        (
            libc::STDERR_FILENO,
            std::io::stderr().as_fd().try_clone_to_owned(),
        ),
    ];
    let mut own = Vec::new();
    let mut copying = COPYING.lock().unwrap_or_else(|e| e.into_inner());
    for (fd, caller) in streams {
        let caller = File::from(caller.map_err(failed)?);
        let about = caller.metadata().map_err(failed)?;
        if !about.file_type().is_fifo() && !about.file_type().is_socket() {
            continue;
        }
        let which = (about.dev(), about.ino());
        let at = match own.iter().position(|(id, _)| *id == which) {
            Some(at) => at,
            None => {
                let (from, to) = std::io::pipe().map_err(failed)?;
                let (done, ended) = channel();
                let its_loss = loss.clone();
                std::thread::Builder::new()
                    .spawn(move || {
                        copy(from, caller, &its_loss);
                        let _ = done.send(());
                    })
                    .map_err(failed)?;
                copying.push((ended, loss.clone()));
                own.push((which, to));
                own.len() - 1
            }
        };
        // SAFETY: both are open descriptors of this process; dup2 leaves `fd` open across exec, as it was
        if unsafe { libc::dup2(own[at].1.as_raw_fd(), fd) } == -1 {
            return Err(failed(std::io::Error::last_os_error()));
        }
    }
    // SAFETY: `hand_over` is a plain function that stays for the life of the process
    if !own.is_empty() && unsafe { libc::atexit(hand_over) } != 0 {
        return Err("the run cannot hold its own output: no handler for its exit".into());
    }
    Ok(())
}

/// What the run said, to the caller for as long as it takes it; then read on and dropped, so that no write of the run
/// ever fails for a caller that is gone.
fn copy(mut from: PipeReader, mut caller: File, loss: &Loss) {
    let mut chunk = [0; 4096];
    let mut closed: Option<String> = None;
    loop {
        // read before the pipe is looked at: all the run wrote itself is in it by then
        let ending = ENDING.load(Ordering::SeqCst);
        match waiting(&from) {
            Ok(true) => {}
            Ok(false) if ending => break,
            Ok(false) => continue,
            Err(e) if e.kind() == ErrorKind::Interrupted => continue,
            Err(_) => break,
        }
        let n = match from.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => n,
            Err(e) if e.kind() == ErrorKind::Interrupted => continue,
            Err(_) => break,
        };
        if closed.is_none() && pass(&mut caller, &chunk[..n]).is_err() {
            let said = String::from_utf8_lossy(&chunk[..n]);
            let first = said.lines().next().unwrap_or_default();
            closed = Some(format!(
                "it is closed; the first line it did not take: {first:?}"
            ));
        }
        if let Some(why) = &closed {
            loss.file(why);
        }
    }
    if let Some(why) = &closed {
        loss.file(why);
    }
}

/// Whether a read of `from` has something to give, or its end, after at most [`LOOK_MS`].
fn waiting(from: &PipeReader) -> std::io::Result<bool> {
    let mut at = libc::pollfd {
        fd: from.as_raw_fd(),
        events: libc::POLLIN,
        revents: 0,
    };
    // SAFETY: one pollfd, of an open descriptor
    match unsafe { libc::poll(&mut at, 1, LOOK_MS) } {
        -1 => Err(std::io::Error::last_os_error()),
        ready => Ok(ready > 0),
    }
}

/// All of `bytes` to the caller; a descriptor the caller left non-blocking is waited for.
fn pass(caller: &mut File, mut bytes: &[u8]) -> std::io::Result<()> {
    while !bytes.is_empty() {
        match caller.write(bytes) {
            Ok(0) => return Err(ErrorKind::WriteZero.into()),
            Ok(n) => bytes = &bytes[n..],
            Err(e) if e.kind() == ErrorKind::Interrupted => {}
            Err(e) if e.kind() == ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(10))
            }
            Err(e) => return Err(e),
        }
    }
    Ok(())
}

/// The process ends: what is still in the run's pipes is given to the caller, [`PATIENCE`] at most (a caller that
/// takes nothing is not waited for longer). A program left running that holds a pipe is not waited for.
extern "C" fn hand_over() {
    ENDING.store(true, Ordering::SeqCst);
    let copying = COPYING.lock().unwrap_or_else(|e| e.into_inner());
    let until = Instant::now() + PATIENCE;
    for (ended, loss) in copying.iter() {
        let waited = ended.recv_timeout(until.saturating_duration_since(Instant::now()));
        if waited == Err(RecvTimeoutError::Timeout) {
            let patience = PATIENCE.as_secs();
            loss.file(&format!(
                "it did not take the end of what was said within {patience} s"
            ));
        }
    }
}
