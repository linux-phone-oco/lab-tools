//! What a run says to whoever is at the terminal. Nothing of the run depends on it: the text is handed to a thread
//! of its own for each stream, so a stream that is closed (a `| head`, a dead `tee`, a closed terminal, a dropped
//! ssh) is an error that thread keeps to itself, and one that takes nothing (a paused pager, Ctrl-S) is waited for a
//! few seconds, once, and not again until it takes something. `println!` panics on the first and waits for ever on
//! the second, and this crate has neither (`#![deny(clippy::print_stdout, clippy::print_stderr)]`). The loss is
//! noted in the log, which is the record of the run. What is still queued when the run ends is waited for once
//! more ([`drain`]).

use std::io::Write;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, sync_channel, RecvTimeoutError, Sender, SyncSender};
use std::sync::OnceLock;
use std::time::Duration;

/// How long a stream that takes nothing is waited for before the run stops waiting for it at all.
const PATIENCE: Duration = Duration::from_secs(5);

#[derive(Clone, Copy)]
enum To {
    Out,
    Err,
}

struct Job {
    bytes: Vec<u8>,
    done: SyncSender<std::io::Result<()>>,
}

/// One stream: its writer, and whether it took nothing for [`PATIENCE`] (what follows is queued and not waited for).
struct Stream {
    writer: OnceLock<Sender<Job>>,
    stuck: AtomicBool,
}

impl Stream {
    const fn new() -> Self {
        Stream {
            writer: OnceLock::new(),
            stuck: AtomicBool::new(false),
        }
    }
}

static STREAMS: [Stream; 2] = [Stream::new(), Stream::new()];
static NOTED: AtomicBool = AtomicBool::new(false);

fn writer(to: To) -> &'static Sender<Job> {
    let stream = &STREAMS[to as usize];
    stream.writer.get_or_init(|| {
        let (jobs, queue) = channel::<Job>();
        // the one thread that may block on this stream: nothing waits for it past PATIENCE
        std::thread::spawn(move || {
            for job in queue {
                let written = match to {
                    To::Out => put(std::io::stdout().lock(), &job.bytes),
                    To::Err => put(std::io::stderr().lock(), &job.bytes),
                };
                stream.stuck.store(false, Ordering::SeqCst);
                let _ = job.done.send(written);
            }
        });
        jobs
    })
}

fn put(mut to: impl Write, bytes: &[u8]) -> std::io::Result<()> {
    to.write_all(bytes)?;
    to.flush()
}

/// Hand `bytes` to the writer and wait for them to be written, so that they stand in order with everything else.
fn write(to: To, bytes: Vec<u8>) -> std::io::Result<()> {
    let stream = &STREAMS[to as usize];
    let (done, written) = sync_channel(1);
    if writer(to).send(Job { bytes, done }).is_err() {
        return Err(std::io::ErrorKind::BrokenPipe.into());
    }
    if stream.stuck.load(Ordering::SeqCst) {
        return Ok(());
    }
    match written.recv_timeout(PATIENCE) {
        Ok(Ok(())) => Ok(()),
        Ok(Err(e)) => {
            lost(&e.to_string());
            Err(e)
        }
        Err(RecvTimeoutError::Timeout) => {
            stream.stuck.store(true, Ordering::SeqCst);
            lost("nothing was taken for 5 s");
            Ok(())
        }
        Err(RecvTimeoutError::Disconnected) => Err(std::io::ErrorKind::BrokenPipe.into()),
    }
}

/// A panic is said the same way. The hook Rust installs writes to standard error itself, before any unwinding: with
/// that stream taken by nobody, the run would wait there for ever and no way back would run.
pub(crate) fn say_panics() {
    std::panic::set_hook(Box::new(|panic| {
        let thread = std::thread::current();
        let name = thread.name().unwrap_or("<unnamed>");
        let trace = std::backtrace::Backtrace::capture();
        match trace.status() {
            std::backtrace::BacktraceStatus::Captured => {
                crate::say_err!("thread '{name}' {panic}\n{trace}")
            }
            _ => crate::say_err!("thread '{name}' {panic}"),
        }
    }));
}

/// Before the process ends: what is queued for a stream is waited for, [`PATIENCE`] at most for each, so that a
/// terminal that takes it again is given the run's last lines.
pub(crate) fn drain() {
    for stream in &STREAMS {
        let Some(writer) = stream.writer.get() else {
            continue;
        };
        let (done, written) = sync_channel(1);
        let job = Job {
            bytes: Vec::new(),
            done,
        };
        if writer.send(job).is_ok() {
            let _ = written.recv_timeout(PATIENCE);
        }
    }
}

/// The terminal does not take what the run says: noted in the log, once.
fn lost(why: &str) {
    if NOTED.load(Ordering::SeqCst) {
        return;
    }
    let line = format!("what the run says is not read any more ({why}): the run goes on, and this log is its record");
    if crate::log::try_note("terminal", "", &line) {
        NOTED.store(true, Ordering::SeqCst);
    }
}

/// One line on standard output, however that stream stands ([`say!`](crate::say!) takes a format).
pub fn say_line(line: std::fmt::Arguments<'_>) {
    let _ = write(To::Out, format!("{line}\n").into_bytes());
}

/// One line on standard error, however that stream stands ([`say_err!`](crate::say_err!) takes a format).
pub fn say_err_line(line: std::fmt::Arguments<'_>) {
    let _ = write(To::Err, format!("{line}\n").into_bytes());
}

/// `println!` for a run: a closed or stuck terminal never stops it.
#[macro_export]
macro_rules! say {
    ($($t:tt)*) => {
        $crate::say_line(::core::format_args!($($t)*))
    };
}

/// `eprintln!` for a run: a closed or stuck terminal never stops it.
#[macro_export]
macro_rules! say_err {
    ($($t:tt)*) => {
        $crate::say_err_line(::core::format_args!($($t)*))
    };
}

/// The run's standard output or standard error as something to copy another program's words to: writing to it never
/// waits for ever, and an error says nobody reads any more.
pub struct Terminal(To);

impl Write for Terminal {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        if !bytes.is_empty() {
            write(self.0, bytes.to_vec())?;
        }
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// Standard output as a [`Terminal`].
pub fn terminal_out() -> Terminal {
    Terminal(To::Out)
}

/// Standard error as a [`Terminal`].
pub fn terminal_err() -> Terminal {
    Terminal(To::Err)
}
