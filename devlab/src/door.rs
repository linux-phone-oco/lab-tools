//! `phone sh` and `phone root`: the script on standard input goes to the phone's shell, and its standard
//! output is passed on as it comes. Standard error is the transport's own.

use crate::phone::{telnet_pass, Phone, Shell, Shelled, Way};
use anyhow::{bail, Context, Result};
use std::io::{Read, Write};
use std::process::{Command, Stdio};

/// Sends the script and passes its output on; whether it succeeded.
pub fn run(phone: &Phone, login: Shell) -> Result<bool> {
    let mut script = String::new();
    std::io::stdin().read_to_string(&mut script)?;
    match phone.way(&script, login)? {
        Way::Program { command, stdin } => carried(command, stdin),
        Way::Shell { address, port } => shelled(&address, port, &script),
    }
}

/// The phone's standard output onto this program's, byte for byte: it is as often a file as words.
fn pass_on(output: &[u8]) -> Result<()> {
    let mut to = std::io::stdout().lock();
    to.write_all(output)?;
    to.flush()?;
    Ok(())
}

/// Through ssh or adb: each piece is passed on as it is read.
fn carried(mut command: Command, stdin: Vec<u8>) -> Result<bool> {
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
        .context("starting ssh or adb (sshpass for a password login; is it installed?)")?;
    let mut to = child.stdin.take().context("the program's stdin")?;
    // written while the answer is read: a long script whose commands print must not wait on a full pipe
    std::thread::spawn(move || {
        // a program that ends before it has read it all says why itself
        let _ = to.write_all(&stdin);
    });
    let mut from = child.stdout.take().context("the program's stdout")?;
    let mut piece = [0u8; 8192];
    loop {
        match from.read(&mut piece)? {
            0 => break,
            n => pass_on(&piece[..n])?,
        }
    }
    Ok(child.wait()?.success())
}

/// Through the phone's own shell on a port: each line is passed on as it is read.
fn shelled(address: &str, port: u16, script: &str) -> Result<bool> {
    match telnet_pass(address, port, script, pass_on)? {
        Shelled::Status(status) => Ok(status == 0),
        Shelled::Closed { .. } => bail!(
            "the phone's shell closed before the script's end marker (a script that exits the shell, or reads standard input, cannot be run over telnet)"
        ),
        Shelled::Silent { .. } => bail!("the phone's shell went silent"),
        Shelled::NotText => bail!(
            "the phone's output is not text, and telnet carries text only: it is not passed on changed (over ssh or adb it comes byte for byte; over telnet encode it on the phone, e.g. with base64)"
        ),
    }
}
