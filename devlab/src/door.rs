//! `phone sh` and `phone root`: the script on standard input goes to the phone's shell, its standard output is
//! passed on as it comes, and the exit is the command's own status or the door's named ending (door_status.rs).
//! Standard error is the transport's own, untouched.

use crate::device::Device;
use crate::door_marks::Marks;
use crate::door_status::{exit_for, reserved_line, Ending};
use crate::phone::{nonce, telnet_pass, Passed, Phone, Shell, Shelled, Unreached, Way};
use std::io::{Read, Write};
use std::net::{Shutdown, TcpStream};
use std::path::Path;
use std::process::{ChildStdout, Command, Stdio};
use std::sync::{Mutex, PoisonError, TryLockError};
use std::time::{Duration, Instant};

/// What the command line asked of the door.
pub struct Asked<'a> {
    pub device: Option<&'a Path>,
    pub connection: Option<&'a str>,
    pub login: Shell,
    /// `--within SECONDS`, as said
    pub within: Option<&'a str>,
}

/// Held by whoever ends the door: the run of the verb, or its bound.
static ENDING: Mutex<()> = Mutex::new(());
/// The command's status, once the session has said it.
static SAID: Mutex<Option<u32>> = Mutex::new(None);
/// Held while a session is open: its program writes on this program's standard error, and the last of its
/// output is still to be passed on.
static SESSION: Mutex<()> = Mutex::new(());
/// The connection to a telnet shell: no program stands between, so the bound hangs it up itself.
static LINE: Mutex<Option<TcpStream>> = Mutex::new(None);

/// How long a session the door ended is waited for.
const GOING: Duration = Duration::from_secs(5);

/// An ending that is the door's own, with what it says of it.
#[derive(Debug)]
struct Ended {
    ending: Ending,
    said: String,
}

fn ended(ending: Ending, said: impl std::fmt::Display) -> Ended {
    Ended {
        ending,
        said: said.to_string(),
    }
}

/// The door, from the script to the exit.
pub fn run(asked: &Asked) -> ! {
    let outcome = bound(asked.within).and_then(|()| through(asked));
    let _ending = ENDING.lock();
    leave(outcome)
}

/// `--within`: the whole verb is over in that time, or the door ends it.
fn bound(within: Option<&str>) -> Result<(), Ended> {
    let Some(said) = within else {
        return Ok(());
    };
    let seconds: u64 = said.parse().ok().filter(|s| *s >= 1).ok_or_else(|| {
        ended(
            Ending::DoorFailed,
            format!("--within takes whole seconds, 1 or more: {said}"),
        )
    })?;
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(seconds));
        let _ending = ENDING.lock();
        end_programs();
        hang_up_the_shell();
        wait_for_the_session_to_go();
        // a command that ended keeps its status, though something it left behind holds the session open
        let status = *SAID.lock().unwrap_or_else(PoisonError::into_inner);
        leave(status.ok_or_else(|| ended(Ending::Timeout, format!("--within {seconds} passed"))))
    });
    Ok(())
}

/// Ends a telnet session: its reading is then over.
fn hang_up_the_shell() {
    if let Some(line) = LINE.lock().unwrap_or_else(PoisonError::into_inner).take() {
        // one the phone has already closed cannot be shut down again, and needs no end
        let _ = line.shutdown(Shutdown::Both);
    }
}

/// What the session's program says as it goes, and the last of its output, come before the door's last line.
fn wait_for_the_session_to_go() {
    let began = Instant::now();
    while matches!(SESSION.try_lock(), Err(TryLockError::WouldBlock)) && began.elapsed() < GOING {
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// The exit, and the door's ending on standard error where it is one.
fn leave(outcome: Result<u32, Ended>) -> ! {
    // held to the end: no other part of this program writes after the door's last line
    let _last = std::io::stderr().lock();
    let status = match outcome {
        Ok(own) => {
            let status = exit_for(own);
            if status == Ending::ReservedStatus.number() {
                let why = ended(
                    Ending::ReservedStatus,
                    "the command's status is one of the door's own numbers",
                );
                say(&why, &reserved_line(own));
            }
            status
        }
        Err(end) => {
            say(&end, &end.ending.line());
            end.ending.number()
        }
    };
    std::process::exit(status.into())
}

/// Why, in words, and then the declared line. The words also end a line a program left unfinished, so the
/// declared line begins one.
fn say(end: &Ended, line: &str) {
    note(&format!("{}: {}", end.ending.name(), end.said));
    write_error(line);
}

/// A line of the door's own on standard error.
fn note(words: &str) {
    write_error(&format!("lpoco-lab: {words}"));
}

/// A line on standard error. One that cannot be written changes no status.
fn write_error(line: &str) {
    let _ = writeln!(std::io::stderr(), "{line}");
}

/// The command's status, or the door's ending.
fn through(asked: &Asked) -> Result<u32, Ended> {
    let device = load(asked)?;
    let script = read_script()?;
    refuse_forbidden(&device, &script)?;
    let _held = one_at_a_time(asked.login, &device)?;
    let phone = reach(&device)?;
    send(&phone, asked.login, &script)
}

fn load(asked: &Asked) -> Result<Device, Ended> {
    let loaded = crate::load_device(asked.device, asked.connection);
    loaded
        .map(|(device, _)| device)
        .map_err(|e| ended(Ending::DoorFailed, format!("{e:#}")))
}

fn read_script() -> Result<String, Ended> {
    let mut script = String::new();
    std::io::stdin().read_to_string(&mut script).map_err(|e| {
        ended(
            Ending::DoorFailed,
            format!("reading the script on standard input: {e}"),
        )
    })?;
    Ok(script)
}

fn refuse_forbidden(device: &Device, script: &str) -> Result<(), Ended> {
    match device.hazard_in(script) {
        Some(no) => Err(ended(Ending::Refused, no)),
        None => Ok(()),
    }
}

/// Root's commands change the phone: one change at a time.
fn one_at_a_time(login: Shell, device: &Device) -> Result<Option<std::fs::File>, Ended> {
    match login {
        Shell::User => Ok(None),
        Shell::Root => crate::hold::hold(device)
            .map(Some)
            .map_err(|e| ended(Ending::DoorFailed, format!("{e:#}"))),
    }
}

fn reach(device: &Device) -> Result<Phone, Ended> {
    Phone::find(device).map_err(|e| {
        let ending = match e.downcast_ref::<Unreached>() {
            Some(Unreached::Silent(_)) => Ending::NoPhone,
            Some(Unreached::Refused(_)) => Ending::Refused,
            None => Ending::DoorFailed,
        };
        ended(ending, format!("{e:#}"))
    })
}

fn send(phone: &Phone, login: Shell, script: &str) -> Result<u32, Ended> {
    let marks = Marks::new(nonce());
    let way = phone.way(script, login, &marks);
    match way.map_err(|e| ended(Ending::DoorFailed, format!("{e:#}")))? {
        Way::Program { command, stdin } => carried(command, stdin, marks),
        Way::Shell { address, port } => shelled(&address, port, script),
    }
}

/// The phone's standard output onto this program's, byte for byte: it is as often a file as words.
fn pass_on(output: &[u8]) -> Result<(), Ended> {
    let mut to = std::io::stdout().lock();
    to.write_all(output).and_then(|()| to.flush()).map_err(|e| {
        ended(
            Ending::DoorFailed,
            format!("passing the phone's output on: {e}"),
        )
    })
}

/// Through ssh or adb: each piece is passed on as it is read, the door's marks taken out.
fn carried(mut command: Command, stdin: Vec<u8>, mut marks: Marks) -> Result<u32, Ended> {
    let program = command.get_program().to_string_lossy().into_owned();
    let failed =
        |what: &str, e: std::io::Error| ended(Ending::DoorFailed, format!("{what} {program}: {e}"));
    command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit());
    // not while the bound is ending the door: a session started after that would outlive it
    let (spawned, running) = {
        let _not_ending = ENDING.lock();
        let running = SESSION.lock();
        (command.spawn(), running)
    };
    let mut child = spawned.map_err(|e| failed("starting", e))?;
    let mut to = child.stdin.take().expect("piped");
    // written while the answer is read: a long script whose commands print must not wait on a full pipe
    std::thread::spawn(move || {
        // a program that ends before it has read it all says why itself
        let _ = to.write_all(&stdin);
    });
    let from = child.stdout.take().expect("piped");
    let relayed = relay(from, &mut marks, &program);
    if relayed.is_err() {
        end_programs();
    }
    // however it went, the program is gone before anything is said of the ending
    let gone = child.wait();
    let rest = pass_on(&marks.rest());
    drop(running);
    relayed?;
    rest?;
    let code = gone.map_err(|e| failed("waiting for", e))?.code();
    session_end(marks.begun, marks.status, &program, code)
}

/// The session's standard output, until it closes.
fn relay(mut from: ChildStdout, marks: &mut Marks, program: &str) -> Result<(), Ended> {
    let mut piece = [0u8; 8192];
    loop {
        let n = from
            .read(&mut piece)
            .map_err(|e| ended(Ending::DoorFailed, format!("reading {program}: {e}")))?;
        if n == 0 {
            return Ok(());
        }
        pass_on(&marks.take(&piece[..n]))?;
        if marks.status.is_some() {
            *SAID.lock().unwrap_or_else(PoisonError::into_inner) = marks.status;
        }
    }
}

/// Ends what the door started (ssh, sshpass, adb): by a signal that sshpass passes on to its ssh.
fn end_programs() {
    let us = std::process::id().to_string();
    if let Err(e) = Command::new("pkill").args(["-TERM", "-P", &us]).status() {
        note(&format!(
            "the session's program may still run: starting pkill: {e}"
        ));
    }
}

/// What a session over ssh or adb came to, from what the phone's shells said and how the program ended. A
/// script that began and left no status is cut; one that never began is never cut.
fn session_end(
    begun: bool,
    status: Option<u32>,
    program: &str,
    code: Option<i32>,
) -> Result<u32, Ended> {
    match (begun, status) {
        (true, Some(status)) => Ok(status),
        (true, None) => Err(ended(
            Ending::Cut,
            "the script began and the session ended without its status",
        )),
        (false, Some(_)) => Err(ended(
            Ending::Refused,
            "the shell the script runs in did not start: sudo or su said no",
        )),
        (false, None) => {
            let (ending, why) = match (program, code) {
                ("sshpass", Some(5..=7)) => {
                    (Ending::Refused, "the password or host key was refused")
                }
                ("adb", _) | (_, Some(255) | None) => {
                    (Ending::NoPhone, "the session ended before the script began")
                }
                _ => (Ending::DoorFailed, "it ended before the script began"),
            };
            let code = code.map_or("a signal".to_string(), |c| format!("status {c}"));
            Err(ended(ending, format!("{why} ({program}: {code})")))
        }
    }
}

/// Through the phone's own shell on a port: each line is passed on as it is read.
fn shelled(address: &str, port: u16, script: &str) -> Result<u32, Ended> {
    let mut running = None;
    let opened = |line: &TcpStream| {
        // not while the bound is ending the door: a script sent after that would run with no bound on it
        let _not_ending = ENDING.lock();
        running = Some(SESSION.lock());
        *LINE.lock().unwrap_or_else(PoisonError::into_inner) = Some(line.try_clone()?);
        Ok(())
    };
    let passed = telnet_pass(address, port, script, opened, pass_on)
        .map_err(|e| ended(Ending::NoPhone, format!("{e:#}")))??;
    shell_end(passed)
}

const NOT_TEXT: &str = "the phone's output is not text, and telnet carries text only: from the first such line none is passed on changed (over ssh or adb it comes byte for byte; over telnet encode it on the phone, e.g. with base64)";

/// What a session on the phone's own shell came to. Output left out is the door's failure where the status
/// came; where it did not, that it did not is said, and the lines left out beside it.
fn shell_end(passed: Passed) -> Result<u32, Ended> {
    let Passed {
        ended: how,
        left_out,
    } = passed;
    let failed = match how {
        Shelled::Status(status) if !left_out => return Ok(status),
        Shelled::Status(status) => {
            let said = format!("{NOT_TEXT}; the command ended with {status}");
            return Err(ended(Ending::DoorFailed, said));
        }
        Shelled::Closed { begun: true } => ended(
            Ending::Cut,
            "the phone's shell closed before the script's end marker (a script that exits the shell, or reads standard input, reads so over telnet)",
        ),
        Shelled::Silent { begun: true } => {
            ended(Ending::Timeout, "the phone's shell went silent")
        }
        Shelled::Closed { begun: false } | Shelled::Silent { begun: false } => ended(
            Ending::NoPhone,
            "the phone's shell closed or said nothing before the script began",
        ),
    };
    if left_out {
        note(NOT_TEXT);
    }
    Err(failed)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ending(begun: bool, status: Option<u32>, program: &str, code: Option<i32>) -> Ending {
        session_end(begun, status, program, code)
            .expect_err("an ending of the door's")
            .ending
    }

    #[test]
    fn only_a_script_that_began_and_left_no_status_is_cut() {
        for code in [Some(0), Some(1), Some(255), None] {
            assert_eq!(ending(true, None, "ssh", code), Ending::Cut, "{code:?}");
            assert_ne!(ending(false, None, "ssh", code), Ending::Cut, "{code:?}");
        }
        assert_eq!(
            session_end(true, Some(3), "ssh", Some(255)).unwrap(),
            3,
            "the status was said before the session failed"
        );
    }

    #[test]
    fn a_shell_that_went_silent_is_a_timeout_only_once_the_script_began() {
        let came_to = |how, left_out| {
            shell_end(Passed {
                ended: how,
                left_out,
            })
            .map_err(|e| e.ending)
        };
        for (begun, silent) in [(true, Ending::Timeout), (false, Ending::NoPhone)] {
            assert_eq!(came_to(Shelled::Silent { begun }, false), Err(silent));
        }
        assert_eq!(
            came_to(Shelled::Closed { begun: true }, true),
            Err(Ending::Cut),
            "lines left out do not hide that the status never came"
        );
        assert_eq!(came_to(Shelled::Status(0), true), Err(Ending::DoorFailed));
    }

    #[test]
    fn a_session_that_never_began_is_no_phone_or_refused() {
        assert_eq!(ending(false, None, "ssh", Some(255)), Ending::NoPhone);
        assert_eq!(ending(false, None, "sshpass", Some(255)), Ending::NoPhone);
        assert_eq!(ending(false, None, "adb", Some(1)), Ending::NoPhone);
        assert_eq!(ending(false, None, "sshpass", Some(5)), Ending::Refused);
        assert_eq!(ending(false, Some(1), "ssh", Some(0)), Ending::Refused);
        assert_eq!(ending(false, None, "ssh", Some(5)), Ending::DoorFailed);
    }
}
