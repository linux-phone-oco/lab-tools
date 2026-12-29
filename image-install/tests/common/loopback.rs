//! A stand-in phone on the loopback, for the tests that run the real device (`device::Live`): a shell that sends
//! telnet negotiation bytes, echoes the lines it is sent as a pty does, ends each command with its marker and
//! answers the few commands the run asks; and a receiver that keeps what is pushed to it.

use sha2::{Digest, Sha256};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};

pub fn hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

pub type Held = Arc<Mutex<Vec<u8>>>;

/// The receiver: one connection, read to the end (it ends only when the sender closes its side).
pub fn receiver() -> (u16, Held, std::thread::JoinHandle<()>) {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = l.local_addr().unwrap().port();
    let held: Held = Arc::default();
    let keep = held.clone();
    let t = std::thread::spawn(move || {
        let (mut c, _) = l.accept().unwrap();
        let mut got = Vec::new();
        c.read_to_end(&mut got).unwrap();
        *keep.lock().unwrap() = got;
    });
    (port, held, t)
}

/// The shell: negotiation bytes first, then every line echoed, the answers of the commands the run asks.
pub fn shell_server(held: Held) -> u16 {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = l.local_addr().unwrap().port();
    std::thread::spawn(move || {
        // one session after another, as telnetd serves them: the device opens a new one after a command it gave up
        for c in l.incoming() {
            let mut c = c.unwrap();
            let held = held.clone();
            std::thread::spawn(move || {
                c.write_all(&[0xff, 0xfb, 0x01, 0xff, 0xfb, 0x03]).unwrap();
                let mut lines = BufReader::new(c.try_clone().unwrap());
                let mut line = String::new();
                let mut status = 0;
                while {
                    line.clear();
                    lines.read_line(&mut line).unwrap_or(0) > 0
                } {
                    let cmd = line.trim_end().to_string();
                    let mut say = format!("{cmd}\r\n"); // the pty's echo
                    if cmd.starts_with("printf '\\n__OS''FACT") {
                        // after a prompt, with the command's number
                        say.push_str(&format!("\r\n/ # __OSFACT {} {status}\r\n", numbered(&cmd)));
                    } else if let Some(path) = cmd.strip_prefix("sha256sum ") {
                        say.push_str(&format!("{}  {path}\r\n", hex(&held.lock().unwrap())));
                    } else if cmd.starts_with("cat ") && cmd.ends_with(".status") {
                        say.push_str("0\r\n");
                    }
                    if !cmd.starts_with("printf '\\n__OS") {
                        status = status_of(&cmd);
                    }
                    if c.write_all(say.as_bytes()).is_err() {
                        break;
                    }
                }
            });
        }
    });
    port
}

/// The number of the command a mark line ends: the first word after its format.
pub fn numbered(mark_line: &str) -> u64 {
    mark_line
        .split("\\n' ")
        .nth(1)
        .and_then(|rest| rest.split_whitespace().next())
        .and_then(|n| n.parse().ok())
        .unwrap_or_else(|| panic!("no number in {mark_line}"))
}

/// The status the stand-in ends a command with: 1 for a mountpoint that is none, 3 for `false`, N for
/// `( exit N )`, else 0.
fn status_of(cmd: &str) -> i32 {
    if cmd.starts_with("mountpoint ") {
        1
    } else if is_false(cmd) {
        3
    } else if let Some(n) = cmd
        .strip_prefix("( exit ")
        .and_then(|rest| rest.strip_suffix(" )"))
    {
        n.parse().expect("( exit N ) names a number")
    } else {
        0
    }
}

/// A command the stand-in answers with status 3: `false` itself or the check `false` as the device is told it.
fn is_false(cmd: &str) -> bool {
    cmd.starts_with("false") || cmd.starts_with("sh -c false")
}
