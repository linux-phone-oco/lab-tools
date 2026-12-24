//! What a phone's sshd offers an outside login, read from the lab machine (item outside-login-check): the key and no
//! password, and whether the lab's key logs in. lpoco-lab runs ssh itself, so no session needs an ssh of its own to
//! the phone. No password is asked or sent: with every way of logging in switched off on this side, ssh's refusal
//! names the ways the server offers.
//!
//! The answer is one line of the health suite's contract per thing asked (test, component `ssh`, outcome, detail):
//! `outside-key-only` passes when the server offers `publickey` alone; `outside-lab-key` when the connection's key
//! logs in (skip where the connection logs in by no key). Measured for the connection's user; what a `Match` block
//! offers another user or another source address is not.

use crate::device::{candidates, Device};
use crate::health::Check;
use crate::phone::ssh_args;
use anyhow::{bail, Context, Result};
use lpoco_manifest::{Login, Transport};
use std::path::Path;
use std::process::{Command, Stdio};

const COMPONENT: &str = "ssh";
const KEY_ONLY: &str = "outside-key-only";
const LAB_KEY: &str = "outside-lab-key";

/// ssh with no way of logging in of its own: what the server then says it takes is what it offers anyone.
const NO_WAY_IN: [&str; 6] = [
    "-o",
    "PubkeyAuthentication=no",
    "-o",
    "PasswordAuthentication=no",
    "-o",
    "KbdInteractiveAuthentication=no",
];

/// What one ssh came to.
#[derive(Debug, PartialEq)]
enum Answer {
    LoggedIn,
    /// The server refused the login and named the ways it offers.
    Offers(Vec<String>),
    /// ssh got no such answer: what it said.
    Nothing(String),
}

/// ssh's end, read: its status and what it wrote on standard error (`USER@HOST: Permission denied (A,B).`).
fn answer(logged_in: bool, said: &str) -> Answer {
    if logged_in {
        return Answer::LoggedIn;
    }
    let ways = said.lines().rev().find_map(|line| {
        let (_, rest) = line.split_once("Permission denied (")?;
        let (ways, _) = rest.split_once(')')?;
        Some(ways.split(',').map(str::to_string).collect())
    });
    match ways {
        Some(ways) => Answer::Offers(ways),
        None => Answer::Nothing(said.trim().to_string()),
    }
}

/// One ssh to `target` with `options` before the lab's own (ssh takes the first word of an option): what it came to,
/// and all it wrote on standard error. The user's ssh configuration and agent are left out, so that only what is
/// named here can log in.
fn ssh(target: &str, options: &[&str]) -> Result<(Answer, String)> {
    let out = Command::new("ssh")
        .args(["-F", "/dev/null", "-o", "BatchMode=yes"])
        .args(["-o", "IdentityAgent=none"])
        .args(options)
        .args(ssh_args(target, "true"))
        .stdin(Stdio::null())
        .output()
        .context("starting ssh (is it installed?)")?;
    let said = String::from_utf8_lossy(&out.stderr).into_owned();
    Ok((answer(out.status.success(), &said), said))
}

/// The first of the connection's addresses whose sshd answers, and what it answers a login with no way in.
fn first_that_answers(device: &Device) -> Result<(String, Answer)> {
    let c = &device.connection;
    let remembered = std::fs::read_to_string(device.state_dir().join("wifi-address")).ok();
    let mut silent = Vec::new();
    for address in candidates(&c.addresses, remembered.as_deref()) {
        let target = format!("{}@{address}", c.user);
        match ssh(&target, &NO_WAY_IN)?.0 {
            Answer::Nothing(said) => silent.push(format!("{address}: {said}")),
            offered => return Ok((target, offered)),
        }
    }
    bail!(
        "{} answers ssh at none of its addresses, so nothing is measured ({})",
        device.device.codename,
        silent.join("; ")
    )
}

/// The line of what the server offers anyone.
fn key_only(target: &str, offered: &Answer) -> Check {
    match offered {
        Answer::Offers(ways) => check(
            KEY_ONLY,
            ways == &["publickey"],
            format!("{target} offers: {}", ways.join(",")),
        ),
        Answer::LoggedIn => check(
            KEY_ONLY,
            false,
            format!("{target} lets a login in with no key and no password"),
        ),
        Answer::Nothing(said) => check(KEY_ONLY, false, format!("{target}: {said}")),
    }
}

/// The line of the lab's own key: a skip where there is no key to try, or where the server lets anyone in (ssh asks
/// that first, so a login would say nothing of the key). A key that does not log in is said with ssh's own words:
/// the server's refusal, or why ssh would not use the file.
fn lab_key(target: &str, offered: &Answer, identity: Option<&str>) -> Result<Check> {
    let Some(identity) = identity else {
        return Ok(not_measured(
            "the connection logs in by no key (device.toml login, identity)".to_string(),
        ));
    };
    if *offered == Answer::LoggedIn {
        return Ok(not_measured(format!(
            "the key {identity} is not tried: {target} lets a login in without it"
        )));
    }
    let options = [
        "-i",
        identity,
        "-o",
        "IdentitiesOnly=yes",
        "-o",
        "PreferredAuthentications=publickey",
    ];
    let (answer, said) = ssh(target, &options)?;
    let detail = match answer {
        Answer::LoggedIn => format!("the key {identity} logs in"),
        Answer::Offers(_) | Answer::Nothing(_) => {
            let said: Vec<&str> = said
                .lines()
                .map(str::trim)
                .filter(|l| !l.is_empty())
                .collect();
            format!("the key {identity} did not log in: {}", said.join("; "))
        }
    };
    Ok(check(LAB_KEY, answer == Answer::LoggedIn, detail))
}

fn not_measured(detail: String) -> Check {
    Check {
        key: format!("{COMPONENT}/{LAB_KEY}"),
        outcome: "skip".to_string(),
        detail,
    }
}

fn check(test: &str, pass: bool, detail: String) -> Check {
    Check {
        key: format!("{COMPONENT}/{test}"),
        outcome: if pass { "pass" } else { "fail" }.to_string(),
        detail,
    }
}

/// The key the connection logs in by, when it declares one; a declared file that is not there is said before any
/// ssh, which would else only answer that the login was refused.
fn declared_key(device: &Device) -> Result<Option<&str>> {
    let c = &device.connection;
    if c.login() != Login::Key {
        return Ok(None);
    }
    let identity = c
        .identity
        .as_deref()
        .context("device.toml: login = key needs identity")?;
    if !Path::new(identity).is_file() {
        bail!("no identity file at {identity} (device.toml [connection] identity)");
    }
    Ok(Some(identity))
}

/// Both lines for the connection `device` has; nothing on the phone is changed (the key's login runs `true`).
pub fn measure(device: &Device) -> Result<Vec<Check>> {
    if device.connection.transport != Transport::Ssh {
        bail!(
            "{} is reached by {:?}, not ssh, by this connection: name one that is (--connection NAME, a [connections.NAME] of device.toml)",
            device.device.codename,
            device.connection.transport
        );
    }
    let identity = declared_key(device)?;
    let (target, offered) = first_that_answers(device)?;
    let key = lab_key(&target, &offered, identity)?;
    Ok(vec![key_only(&target, &offered), key])
}

/// A check as one line of the health suite's contract, as `health::parse` reads it back.
pub fn line(c: &Check) -> String {
    let (component, test) = c.key.split_once('/').unwrap_or((COMPONENT, &c.key));
    serde_json::json!({
        "test": test,
        "component": component,
        "outcome": c.outcome,
        "detail": c.detail,
    })
    .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ways(list: &[&str]) -> Answer {
        Answer::Offers(list.iter().map(|w| w.to_string()).collect())
    }

    /// The lines are OpenSSH 10.6's own, captured against a local sshd (tests/outside_login.rs says how).
    #[test]
    fn the_ways_offered_are_read_from_ssh_s_refusal() {
        assert_eq!(
            answer(false, "mll@127.0.0.1: Permission denied (publickey).\r\n"),
            ways(&["publickey"])
        );
        assert_eq!(
            answer(
                false,
                "mll@127.0.0.1: Permission denied (publickey,password,keyboard-interactive).\n"
            ),
            ways(&["publickey", "password", "keyboard-interactive"])
        );
        let refused = "ssh: connect to host 127.0.0.1 port 42739: Connection refused\n";
        assert_eq!(
            answer(false, refused),
            Answer::Nothing(refused.trim().to_string())
        );
        assert_eq!(answer(true, ""), Answer::LoggedIn);
    }

    /// An sshd that lets anyone in (an account with no password, PermitEmptyPasswords) cannot be had without root,
    /// so its lines are held here: a fail of the offer, and the key not tried (a login would not be the key's).
    #[test]
    fn a_login_with_nothing_is_a_fail() {
        let key = lab_key("root@172.16.43.1", &Answer::LoggedIn, Some("/k"))
            .expect("no ssh is run for it");
        assert_eq!(key.outcome, "skip", "{}", key.detail);
        let line_of = key_only("root@172.16.43.1", &Answer::LoggedIn);
        assert_eq!(line_of.outcome, "fail");
        assert!(line_of.detail.contains("no key and no password"));
        assert_eq!(
            key_only("root@172.16.43.1", &ways(&["publickey", "password"])).outcome,
            "fail"
        );
    }

    #[test]
    fn a_line_is_read_back_as_the_check_it_says() {
        let c = check(KEY_ONLY, true, "root@h offers: publickey".to_string());
        assert_eq!(crate::health::parse(&line(&c)), [c]);
    }
}
