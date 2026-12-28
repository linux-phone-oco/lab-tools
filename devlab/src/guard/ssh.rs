//! ssh's own refusal of a way round the door. The stanza `guard ssh-config` prints, in the lab user's
//! ~/.ssh/config, has ssh ask this program before each login whether it is an agent's to a lab phone, and then
//! run it in the login's place - whatever in an agent's session started ssh: a script, a variable that holds the
//! word, scp or rsync. What passes all the same is in the README's table. Nothing here writes under ~/.ssh.

use super::{phone_addresses, state_root, ADDRESS_FILES};
use anyhow::{Context, Result};
use lpoco_host::ssh_tries;
use lpoco_host::watch_status::At;
use std::path::Path;
use std::process::Command;

/// The program as the stanza names it, where `follow` installs it.
const PROGRAM: &str = "~/.local/bin/devlab";

/// Who the stanza holds to the door.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Held {
    /// what runs in an agent's session: the harness's CLAUDECODE is in its environment, its children's too
    Agents,
    /// those, and whatever has no controlling terminal: a user unit an agent started, and a person's timer too
    AlsoTerminalless,
}

impl Held {
    pub fn of(also_without_a_terminal: bool) -> Held {
        match also_without_a_terminal {
            true => Held::AlsoTerminalless,
            false => Held::Agents,
        }
    }

    fn flag(self) -> &'static str {
        match self {
            Held::Agents => "",
            Held::AlsoTerminalless => " --also-without-a-terminal",
        }
    }

    fn who(self) -> &'static str {
        match self {
            Held::Agents => "from an agent's session",
            Held::AlsoTerminalless => "from an agent's session, or with no terminal,",
        }
    }
}

/// What ssh is told to run in the login's place.
fn refusal_command(held: Held) -> String {
    format!("{PROGRAM} guard ssh-refuses{} %h", held.flag())
}

pub fn stanza(held: Held) -> String {
    let (flag, who, refusal) = (held.flag(), held.who(), refusal_command(held));
    format!(
        "# lpoco lab (devlab guard ssh-config{flag}): ssh to a lab phone {who} is refused - the door holds it.\n\
         # It stands above any other Host or Match block; `devlab guard ssh-config --check` says whether ssh reads it.\n\
         Match exec \"{PROGRAM} guard ssh-meets{flag} %h\"\n    ProxyCommand {refusal}\n    ControlPath none\n\
         Match all\n"
    )
}

/// The stanza's `Match exec`: whether it is to apply to a login to `host`.
pub fn meets(held: Held, host: &str) -> bool {
    let agent = crate::cli::env().agent_session;
    // /dev/tty opens only for a process that has a controlling terminal, and ssh's `exec` inherits ssh's
    let terminalless =
        || held == Held::AlsoTerminalless && std::fs::File::open("/dev/tty").is_err();
    (agent || terminalless()) && phone_addresses(&state_root()).contains(host)
}

/// The codename of the lab phone devlab has met at `host`.
fn phone_at(root: &Path, host: &str) -> Option<String> {
    std::fs::read_dir(root)
        .ok()?
        .flatten()
        .find(|dir| {
            ADDRESS_FILES.iter().any(|name| {
                std::fs::read_to_string(dir.path().join(name))
                    .is_ok_and(|text| text.split_whitespace().any(|a| a == host))
            })
        })
        .map(|dir| dir.file_name().to_string_lossy().into_owned())
}

/// The name of the program that ran ssh: ssh is this program's parent (its shell `exec`s it), and that one's
/// parent is asked for.
fn caller() -> String {
    let ssh = std::os::unix::process::parent_id();
    std::fs::read_to_string(format!("/proc/{ssh}/status"))
        .ok()
        .and_then(|status| {
            let parent = status.lines().find_map(|l| l.strip_prefix("PPid:"))?;
            std::fs::read_to_string(format!("/proc/{}/comm", parent.trim())).ok()
        })
        .map_or_else(|| "?".to_string(), |comm| comm.trim().to_string())
}

/// The login's place: say why and what to do instead, and write the try down. It never connects.
pub fn refuses(held: Held, host: &str) -> ! {
    let phone = phone_at(&state_root(), host).unwrap_or_else(|| "unknown".to_string());
    let home = crate::cli::env().home.clone().unwrap_or_default();
    if let Err(e) = ssh_tries::record(&home, At::now(), &phone, &caller()) {
        eprintln!("devlab guard: the try was not written down: {e}");
    }
    eprintln!(
        "devlab guard: ssh to the phone ({host}) {who} is refused - reach it through the door, which holds it for \
         each change: devlab phone sh|root (commands on standard input), devlab phone put, with --connection NAME \
         for another declared way in, or the MCP door (devlab mcp).",
        who = held.who()
    );
    std::process::exit(1)
}

/// What ssh makes of the user's config for a lab phone, held against the stanza.
#[derive(Debug, PartialEq, Eq)]
pub enum InEffect {
    AsPrinted(Held),
    /// a refusal of this program's, but not as this version prints it
    Otherwise(String),
    /// not the stanza's: the ProxyCommand ssh has there, if any
    Not(Option<String>),
}

fn in_effect(effective: &str) -> InEffect {
    let proxy = effective
        .lines()
        .find_map(|l| l.strip_prefix("proxycommand "));
    for held in [Held::Agents, Held::AlsoTerminalless] {
        if proxy == Some(&refusal_command(held)) {
            return InEffect::AsPrinted(held);
        }
    }
    match proxy {
        Some(p) if p.contains("guard ssh-refuses") => InEffect::Otherwise(p.to_string()),
        other => InEffect::Not(other.map(str::to_string)),
    }
}

/// `ssh-config --check`: ssh itself is asked (`ssh -G`, which connects to nothing) what an agent's login to each
/// address devlab has met for a lab phone would do, with `config` in the user's config's place where one is
/// named. An earlier block of the config may take one address and not another.
pub fn check(config: Option<&Path>) -> Result<bool> {
    let mut stanza = None;
    for address in phone_addresses(&state_root()) {
        let found = effective(config, &address)?;
        if !matches!(found, InEffect::AsPrinted(_)) {
            println!("{} (for {address})", said(&found));
            return Ok(false);
        }
        stanza = Some(found);
    }
    // there is at least the address every phone has on USB
    stanza.iter().for_each(|found| println!("{}", said(found)));
    Ok(stanza.is_some())
}

/// What ssh says it would do at a login to `address`.
fn effective(config: Option<&Path>, address: &str) -> Result<InEffect> {
    let mut ssh = Command::new("ssh");
    if let Some(file) = config {
        ssh.arg("-F").arg(file);
    }
    let out = ssh
        .args(["-G", address])
        .env("CLAUDECODE", "1")
        .output()
        .context("starting ssh (is it installed?)")?;
    anyhow::ensure!(
        out.status.success(),
        "ssh does not read its config: {}",
        String::from_utf8_lossy(&out.stderr).trim()
    );
    Ok(in_effect(&String::from_utf8_lossy(&out.stdout)))
}

fn said(found: &InEffect) -> String {
    match found {
        InEffect::AsPrinted(Held::Agents) => {
            "ssh config: in effect, the stanza for agents' sessions".to_string()
        }
        InEffect::AsPrinted(Held::AlsoTerminalless) => {
            "ssh config: in effect, the stanza for agents' sessions and logins with no terminal"
                .to_string()
        }
        InEffect::Otherwise(p) => format!("ssh config: differs from this version's stanza: {p}"),
        InEffect::Not(None) => "ssh config: the stanza is not in effect for a lab phone".to_string(),
        InEffect::Not(Some(p)) => format!(
            "ssh config: the stanza is not in effect for a lab phone, ssh takes another ProxyCommand first: {p}"
        ),
    }
}
