//! `phone sh` and `phone root`: the script on standard input goes to the phone's shell, its standard output is
//! passed on as it comes, and the exit is the command's own status or the door's named ending (door_status.rs).
//! Standard error is the transport's own, untouched.

use crate::device::Device;
use crate::door_marks::Marks;
use crate::door_status::{exit_for, Ending};
use crate::phone::{nonce, telnet_pass, Phone, Shell, Shelled, Unreached, Way};
use std::io::{Read, Write};
use std::path::Path;
use std::process::{Command, Stdio};

/// What the command line asked of the door.
pub struct Asked<'a> {
    pub device: Option<&'a Path>,
    pub connection: Option<&'a str>,
    pub login: Shell,
}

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
    let status = match through(asked) {
        Ok(own) => {
            let status = exit_for(own);
            if status == Ending::ReservedStatus.number() {
                say(&ended(
                    Ending::ReservedStatus,
                    format!("the command exited {own}"),
                ));
            }
            status
        }
        Err(end) => {
            say(&end);
            end.ending.number()
        }
    };
    std::process::exit(status.into())
}

fn say(end: &Ended) {
    eprintln!("lpoco-lab: {}: {}", end.ending.name(), end.said);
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
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
        .map_err(|e| failed("starting (sshpass is needed for a password login)", e))?;
    let mut to = child.stdin.take().expect("piped");
    // written while the answer is read: a long script whose commands print must not wait on a full pipe
    std::thread::spawn(move || {
        // a program that ends before it has read it all says why itself
        let _ = to.write_all(&stdin);
    });
    let mut from = child.stdout.take().expect("piped");
    let mut piece = [0u8; 8192];
    loop {
        match from.read(&mut piece) {
            Ok(0) => break,
            Ok(n) => {
                if let Err(end) = pass_on(&marks.take(&piece[..n])) {
                    end_program(child.id());
                    return Err(end);
                }
            }
            Err(e) => return Err(failed("reading", e)),
        }
    }
    pass_on(&marks.rest())?;
    let code = child.wait().map_err(|e| failed("waiting for", e))?.code();
    session_end(marks.begun, marks.status, &program, code)
}

/// Ends the program that carries a session: by a signal sshpass passes on to its ssh.
fn end_program(pid: u32) {
    let _ = Command::new("kill").arg(pid.to_string()).status();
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
    let passed = telnet_pass(address, port, script, pass_on)
        .map_err(|e| ended(Ending::NoPhone, format!("{e:#}")))??;
    match passed {
        Shelled::Status(status) => Ok(status),
        Shelled::Closed { begun: true } => Err(ended(
            Ending::Cut,
            "the phone's shell closed before the script's end marker (a script that exits the shell, or reads standard input, reads so over telnet)",
        )),
        Shelled::Closed { begun: false } => Err(ended(
            Ending::NoPhone,
            "the phone's shell closed before the script began",
        )),
        Shelled::Silent { .. } => Err(ended(Ending::Timeout, "the phone's shell went silent")),
        Shelled::NotText => Err(ended(
            Ending::DoorFailed,
            "the phone's output is not text, and telnet carries text only: it is not passed on changed (over ssh or adb it comes byte for byte; over telnet encode it on the phone, e.g. with base64)",
        )),
    }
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
    fn a_session_that_never_began_is_no_phone_or_refused() {
        assert_eq!(ending(false, None, "ssh", Some(255)), Ending::NoPhone);
        assert_eq!(ending(false, None, "sshpass", Some(255)), Ending::NoPhone);
        assert_eq!(ending(false, None, "adb", Some(1)), Ending::NoPhone);
        assert_eq!(ending(false, None, "sshpass", Some(5)), Ending::Refused);
        assert_eq!(ending(false, Some(1), "ssh", Some(0)), Ending::Refused);
        assert_eq!(ending(false, None, "ssh", Some(5)), Ending::DoorFailed);
    }
}
