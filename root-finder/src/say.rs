//! Where the line goes: the kernel log, standard output, and a TCP port on the USB network for the lab machine,
//! whose answer may end the wait. Nothing here may keep the restart from coming: a write that fails is passed over,
//! and one connection has one deadline for all it does.

use crate::cli::Line;
use std::io::{Read, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::process::Command;
use std::time::{Duration, Instant};

/// Seconds one connection has, its line and its answer together.
const CONNECTION_S: u64 = 5;

/// The kernel log first: it cannot block, a console can.
pub fn on_the_logs(text: &str) {
    kernel_log(&format!("lpoco-root-finder: {text}"));
    let _ = writeln!(std::io::stdout(), "{text}");
}

/// The exit status that says one answered with the word, whatever was found: it is not a verdict, and an init that
/// enters a root does not enter it on this one.
pub const THE_WORD_CAME: i32 = 5;

/// The exit status that says the port the word was to be taken on could not be had: nobody could have said it, so an
/// init that enters a root does not enter it on this one either. Not a verdict.
pub const THE_WORD_UNHEARD: i32 = 6;

/// Whether the port's wait ended by the word, or by its time, or there was no port to take a word on.
#[derive(Debug, PartialEq, Eq)]
pub enum Heard {
    TheWord,
    Nothing,
    NoPort,
}

/// Served until the time is up or one answers with the word. A port that cannot be taken is said and not waited on:
/// the restart must still come.
pub fn on_the_cable(line: &Line, text: &str) -> Heard {
    let Some((port, for_s)) = line.serve else {
        return Heard::Nothing;
    };
    let listener = TcpListener::bind((Ipv4Addr::UNSPECIFIED, port))
        .and_then(|l| l.set_nonblocking(true).map(|()| l));
    let listener = match listener {
        Ok(listener) => listener,
        Err(e) => {
            kernel_log(&format!("lpoco-root-finder: port {port} not served: {e}"));
            return match line.word {
                Some(_) => Heard::NoPort,
                None => Heard::Nothing,
            };
        }
    };
    let until = Instant::now() + Duration::from_secs(for_s);
    while Instant::now() < until {
        match listener.accept() {
            Ok((stream, _)) => {
                let by = until.min(Instant::now() + Duration::from_secs(CONNECTION_S));
                if said_the_word(stream, text, line.word.as_deref(), by) {
                    kernel_log("lpoco-root-finder: the word came over the cable");
                    return Heard::TheWord;
                }
            }
            Err(_) => std::thread::sleep(Duration::from_millis(100)),
        }
    }
    Heard::Nothing
}

fn said_the_word(mut stream: TcpStream, text: &str, word: Option<&str>, by: Instant) -> bool {
    let sent = stream
        .set_nonblocking(false)
        .and_then(|()| stream.set_write_timeout(Some(Duration::from_secs(CONNECTION_S))))
        .and_then(|()| writeln!(stream, "{text}"));
    let Some(word) = word else {
        return false;
    };
    sent.is_ok() && answer(&mut stream, word.len(), by).trim_ascii_end() == word.as_bytes()
}

/// What the peer sends up to its line's end: no more than the word and its line end, and not past `by`.
fn answer(stream: &mut TcpStream, word: usize, by: Instant) -> Vec<u8> {
    let mut got = Vec::new();
    let mut buffer = [0; 64];
    while !got.contains(&b'\n') && got.len() <= word + 2 {
        let left = by.saturating_duration_since(Instant::now());
        if left.is_zero() || stream.set_read_timeout(Some(left)).is_err() {
            break;
        }
        match stream.read(&mut buffer) {
            Ok(0) | Err(_) => break,
            Ok(n) => got.extend_from_slice(&buffer[..n]),
        }
    }
    got
}

/// Returns only when the restart did not happen: the petter's window then ends the boot.
pub fn restart(program: &str, word: &str) {
    kernel_log(&format!("lpoco-root-finder: restarting by the word {word}"));
    let ended = Command::new(program).args(["--command", word]).status();
    std::thread::sleep(Duration::from_secs(30));
    kernel_log(&format!(
        "lpoco-root-finder: still here: {program}: {ended:?}"
    ));
    std::process::exit(4);
}

/// One record of the kernel log (priority 4, as the petter's lines); standard error where there is none.
fn kernel_log(text: &str) {
    let record = format!("<4>{text}\n");
    let written = std::fs::OpenOptions::new()
        .write(true)
        .open("/dev/kmsg")
        .and_then(|mut kmsg| kmsg.write_all(record.as_bytes()));
    if written.is_err() {
        let _ = writeln!(std::io::stderr(), "{text}");
    }
}
