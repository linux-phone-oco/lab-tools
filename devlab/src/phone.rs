//! Reaching the phone over SSH: commands travel as a script on standard input (`sh -s`), never
//! inside quotes on a command line, so quotes, pipes and $ in them need no escaping.

use crate::device::{candidates, Device};
use crate::door_marks::Marks;
use anyhow::{bail, Context, Result};
use lpoco_manifest::{Login, Transport};
use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::{Arc, OnceLock};

#[derive(Clone)]
pub struct Phone {
    /// Where it was reached: user@address (ssh), address:port (telnet), adb:SERIAL
    pub target: String,
    reach: Reach,
    /// the manifest, for what must never be touched on this phone
    device: Device,
    /// `adb root` and the wait for the phone to come back, done once for this Phone (user = root on adb)
    rooted: Arc<OnceLock<Result<(), RootFail>>>,
}

/// What every login of the door's is made with. No user's ssh config is read (`-F`): what is named here is what
/// logs in, and the guard's stanza there (`devlab guard ssh-config`), which refuses other logins to a phone, does
/// not stand in the door's own way.
const SSH_OPTS: [&str; 10] = [
    "-F",
    "/dev/null",
    "-o",
    "StrictHostKeyChecking=no",
    "-o",
    "UserKnownHostsFile=/dev/null",
    "-o",
    "LogLevel=ERROR",
    "-o",
    "ConnectTimeout=5",
];

/// How a session that carries a script learns that the phone is gone: ssh asks the phone's sshd after 5 s of
/// hearing nothing and ends after 6 unanswered asks. sshd answers them however long the command is silent.
pub const KEEPALIVE: [&str; 4] = ["-o", "ServerAliveInterval=5", "-o", "ServerAliveCountMax=6"];

/// `command` for a POSIX shell to run, whatever the login shell that ssh hands it to: fish takes no `$?`.
fn in_sh(command: &str) -> String {
    format!("exec sh -c '{}'", command.replace('\'', r"'\''"))
}

/// The ssh arguments to reach `target` and run `remote`.
pub fn ssh_args(target: &str, remote: &str) -> Vec<String> {
    let mut a: Vec<String> = SSH_OPTS.iter().map(|s| s.to_string()).collect();
    a.push(target.to_string());
    a.push(remote.to_string());
    a
}

/// As the user: the session's runtime directory set, the script from standard input.
pub const AS_USER: &str = "export XDG_RUNTIME_DIR=/run/user/$(id -u); sh -s";
/// As root: sudo reads exactly one line - the password - and the shell it starts reads the rest.
pub const AS_ROOT: &str = "sudo -S -p '' sh -s";

/// Which shell on the phone runs a script.
#[derive(Clone, Copy)]
pub enum Shell {
    User,
    Root,
}

/// Why a phone could not be reached: a caller tells a login that said no from a phone that says nothing.
#[derive(Debug)]
pub enum Unreached {
    Silent(String),
    Refused(String),
}

impl std::fmt::Display for Unreached {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let (Self::Silent(words) | Self::Refused(words)) = self;
        f.write_str(words)
    }
}

impl std::error::Error for Unreached {}

/// What an address said when asked whether it is there.
enum Answer {
    Yes,
    No,
    /// it is there and will not let the lab in: in its own words
    Refused(String),
    /// this machine could not ask: a program it does not have
    Broken(String),
}

/// What adb's words of a command that failed say of the phone: there and refusing this computer, or nothing.
fn adb_refusal(said: &str) -> Answer {
    match said.contains("unauthorized") {
        true => Answer::Refused("adb says this computer is unauthorized".into()),
        false => Answer::No,
    }
}

/// What a login that was refused said, from the status and standard error of `ssh ... true`: sshpass names a
/// wrong password or host key by its status, ssh a key its sshd will not have in words.
fn login_refusal(status: Option<i32>, with_password: bool, said: &str) -> Option<String> {
    match status {
        Some(5) if with_password => Some("the phone refused the password".into()),
        Some(6 | 7) if with_password => Some("the phone's host key was refused".into()),
        _ => said
            .lines()
            .find(|l| l.contains("Permission denied"))
            .map(|l| l.trim().to_string()),
    }
}

/// The way a script goes when its output is passed on as it comes (door.rs).
pub enum Way {
    /// A program (ssh, through sshpass for a password; adb) that carries the script on its standard input
    Program { command: Command, stdin: Vec<u8> },
    /// The phone's own shell on a TCP port
    Shell { address: String, port: u16 },
}

/// What a script's run on the phone came to: whether its status was zero, its standard output, and whether
/// those are the bytes it wrote - always over ssh and adb; over telnet only when they are text.
struct Output {
    ok: bool,
    bytes: Vec<u8>,
    as_written: bool,
    /// Whether it came through a tty (telnet), which adds carriage returns of its own.
    through_a_tty: bool,
}

impl Output {
    /// For a caller that stores, compares or passes on the output: the bytes the script wrote, or why not.
    fn unchanged(self) -> Result<(bool, Vec<u8>)> {
        if !self.as_written {
            bail!(
                "the phone's output is not text, and telnet carries text only: it is not passed on changed (over ssh or adb it comes byte for byte; over telnet encode it on the phone, e.g. with base64)"
            );
        }
        Ok((self.ok, self.bytes))
    }

    /// For a caller that stores, compares or passes on the words: the text `script` wrote, or an error that
    /// names it.
    fn into_text(self, script: &str) -> Result<(bool, String)> {
        let text = String::from_utf8(self.bytes)
            .ok()
            .filter(|_| self.as_written);
        let Some(text) = text else {
            bail!(
                "`{}` ran on the phone and {}, but its output is not text (UTF-8, over telnet with no telnet command in it), so it is not read as words; `lpoco-lab phone sh|root` over ssh or adb passes it on byte for byte",
                first_line(script),
                if self.ok { "succeeded" } else { "failed" }
            );
        };
        Ok((self.ok, of_lines(text, self.through_a_tty)))
    }

    /// For a caller that only shows the output to a person, searches it for a text of our own, or reads nothing
    /// but the status: a byte that is no text shows as U+FFFD, and every valid one stays as it is.
    fn into_shown(self) -> (bool, String) {
        let text = String::from_utf8_lossy(&self.bytes).into_owned();
        (self.ok, of_lines(text, self.through_a_tty))
    }
}

/// What came through a tty has every carriage return dropped, as it always had: a reader of lines is not handed
/// a stray one.
fn of_lines(text: String, through_a_tty: bool) -> String {
    match through_a_tty {
        true => text.replace('\r', ""),
        false => text,
    }
}

/// A script as an error names it: its first line, cut short.
fn first_line(script: &str) -> String {
    script
        .trim_start()
        .lines()
        .next()
        .unwrap_or_default()
        .chars()
        .take(80)
        .collect()
}

/// How ssh proves who the lab is: the phone user's password (through sshpass) or a private key file.
#[derive(Clone)]
enum Auth {
    Password(String),
    Key(PathBuf),
}

impl Auth {
    /// `program` (ssh or scp) with `args`, authenticated: sshpass carries a password in its environment;
    /// a key is named with -i and ssh may use no other, and is never asked for a password.
    fn command(&self, program: &str, args: Vec<String>) -> Command {
        match self {
            Auth::Password(password) => {
                let mut c = Command::new("sshpass");
                c.arg("-e").arg(program).args(args).env("SSHPASS", password);
                c
            }
            Auth::Key(identity) => {
                let mut c = Command::new(program);
                c.arg("-i")
                    .arg(identity)
                    .args(["-o", "IdentitiesOnly=yes", "-o", "BatchMode=yes"])
                    .args(args);
                c
            }
        }
    }

    /// How a script runs as root, and what is sent before it: sudo reads the password as its first line;
    /// a key login is root itself, or asks sudo for no password.
    fn as_root(&self, user: &str) -> (&'static str, String) {
        match self {
            Auth::Password(password) => (AS_ROOT, format!("{password}\n")),
            Auth::Key(_) if user == "root" => ("sh -s", String::new()),
            Auth::Key(_) => ("sudo -n sh -s", String::new()),
        }
    }
}

/// How this phone is reached, as its device.toml declares ([connection] transport and login).
#[derive(Clone)]
enum Reach {
    /// ssh, by the phone user's password or by a key file
    Ssh { auth: Auth },
    /// the phone's own shell on a TCP port, no login
    Telnet { address: String, port: u16 },
    /// adb by serial, no login
    Adb { serial: String },
}

impl Phone {
    /// The manifest this phone was reached by.
    pub fn device(&self) -> &Device {
        &self.device
    }

    /// The phone at one given address, if it answers there (ssh: the address; telnet and adb: the declared one).
    pub fn at(device: &Device, addr: &str) -> Result<Phone> {
        let p = Phone::reaching(device, addr)?;
        match p.answers() {
            Answer::Yes => return Ok(p),
            Answer::Refused(why) => bail!(Unreached::Refused(why)),
            Answer::Broken(why) => bail!(why),
            Answer::No => {}
        }
        if let Some(no) = p.root_refusal() {
            bail!(Unreached::Refused(no));
        }
        bail!(Unreached::Silent(format!(
            "{} does not answer at {addr}",
            device.device.codename
        )))
    }

    /// The first address that answers: the manifest's, then the remembered Wi-Fi one; a telnet or adb
    /// phone has the one place its shell is declared at.
    pub fn find(device: &Device) -> Result<Phone> {
        let places = match device.connection.transport {
            Transport::Ssh => {
                let remembered =
                    std::fs::read_to_string(device.state_dir().join("wifi-address")).ok();
                candidates(&device.connection.addresses, remembered.as_deref())
            }
            Transport::Telnet | Transport::Adb => vec![String::new()],
        };
        // another address may be the phone: a refusal is said only when none lets the lab in
        let mut refused = None;
        for addr in places {
            let p = Phone::reaching(device, &addr)?;
            match p.answers() {
                Answer::Yes => return Ok(p),
                Answer::Refused(why) => {
                    refused.get_or_insert(why);
                }
                Answer::Broken(why) => bail!(why),
                Answer::No => {}
            }
            if let Some(no) = p.root_refusal() {
                bail!(Unreached::Refused(no));
            }
        }
        let codename = &device.device.codename;
        if let Some(why) = refused {
            bail!(Unreached::Refused(format!(
                "{codename} will not let the lab in: {why}"
            )));
        }
        bail!(Unreached::Silent(match &device.connection_name {
            Some(name) => format!(
                "{codename} does not answer on connection {name} (device.toml [connections.{name}])"
            ),
            None => format!("{codename} does not answer at any known address"),
        }))
    }

    /// The phone as its transport reaches it, not yet asked whether it answers.
    fn reaching(device: &Device, addr: &str) -> Result<Phone> {
        let c = &device.connection;
        let (target, reach) = match c.transport {
            Transport::Ssh => (
                format!("{}@{addr}", c.user),
                Reach::Ssh {
                    auth: auth(device).map_err(|e| Unreached::Refused(format!("{e:#}")))?,
                },
            ),
            Transport::Telnet => {
                let address = c
                    .shell_address
                    .clone()
                    .or_else(|| c.addresses.first().cloned())
                    .context("device.toml: transport telnet needs shell_address (or an address)")?;
                let port = c
                    .shell_port
                    .context("device.toml: transport telnet needs shell_port")?;
                (format!("{address}:{port}"), Reach::Telnet { address, port })
            }
            Transport::Adb => {
                let serial = device.adb_serial()?;
                (format!("adb:{serial}"), Reach::Adb { serial })
            }
        };
        Ok(Phone {
            target,
            reach,
            device: device.clone(),
            rooted: Arc::default(),
        })
    }

    /// Runs `script` on the phone - the one place a script's output comes from; its standard error goes to
    /// this program's. ssh and adb carry any bytes, telnet text only. `login` says which shell runs it.
    fn output(&self, script: &str, login: Shell) -> Result<Output> {
        if let Some(no) = self.device.hazard_in(script) {
            bail!(no);
        }
        let out = match &self.reach {
            Reach::Ssh { auth } => {
                let (how, prefix) = match login {
                    Shell::User => (AS_USER, String::new()),
                    Shell::Root => auth.as_root(&self.device.connection.user),
                };
                let mut child = auth
                    .command("ssh", ssh_args(&self.target, how))
                    .stdin(Stdio::piped())
                    .stdout(Stdio::piped())
                    .stderr(Stdio::inherit())
                    .spawn()
                    .context("starting ssh (sshpass for a password login; is it installed?)")?;
                let mut stdin = child.stdin.take().context("ssh stdin")?;
                stdin.write_all(prefix.as_bytes())?;
                stdin.write_all(script.as_bytes())?;
                drop(stdin);
                child.wait_with_output()?
            }
            Reach::Telnet { address, port } => return telnet_run(address, *port, script),
            Reach::Adb { serial } => {
                self.adb_ready(serial)?;
                let shell = match login {
                    Shell::User => &[],
                    Shell::Root => self.adb_root_shell(),
                };
                adb_shell(serial, shell, script, Stdio::inherit())?
            }
        };
        Ok(Output {
            ok: out.status.success(),
            bytes: out.stdout,
            as_written: true,
            through_a_tty: false,
        })
    }

    /// The way `script` goes to the `login` shell when its output is passed on as it comes: the shell the
    /// script runs in says first that it began, and the shell around it says the status it ended with.
    pub fn way(&self, script: &str, login: Shell, marks: &Marks) -> Result<Way> {
        let (before, after) = (marks.line_before(), marks.command_after());
        Ok(match &self.reach {
            Reach::Ssh { auth } => {
                let (how, prefix) = match login {
                    Shell::User => (AS_USER, String::new()),
                    Shell::Root => auth.as_root(&self.device.connection.user),
                };
                let mut args: Vec<String> = KEEPALIVE.iter().map(|s| s.to_string()).collect();
                args.extend(ssh_args(&self.target, &in_sh(&format!("{how}; {after}"))));
                Way::Program {
                    command: auth.command("ssh", args),
                    stdin: [prefix.as_str(), before.as_str(), script].concat().into(),
                }
            }
            Reach::Telnet { address, port } => Way::Shell {
                address: address.clone(),
                port: *port,
            },
            Reach::Adb { serial } => {
                self.adb_ready(serial)?;
                let runner = match login {
                    Shell::User => &[],
                    Shell::Root => self.adb_root_shell(),
                };
                let runner = match runner {
                    [] => "sh -s".to_string(),
                    words => words.join(" "),
                };
                let mut command = Command::new("adb");
                command.args(["-s", serial, "shell", &format!("{runner}; {after}")]);
                Way::Program {
                    command,
                    stdin: [before.as_str(), script].concat().into(),
                }
            }
        })
    }

    /// Whether this address answers - quietly: an address that does not is no error worth showing.
    fn answers(&self) -> Answer {
        match &self.reach {
            Reach::Ssh { auth } => {
                let mut ask = auth.command("ssh", ssh_args(&self.target, "true"));
                ask.stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::piped());
                let said = match ask.output() {
                    Ok(said) => said,
                    Err(e) => {
                        let program = ask.get_program().to_string_lossy();
                        return Answer::Broken(format!(
                            "starting {program} (is it installed?): {e}"
                        ));
                    }
                };
                if said.status.success() {
                    return Answer::Yes;
                }
                let words = String::from_utf8_lossy(&said.stderr);
                let with_password = matches!(auth, Auth::Password(_));
                login_refusal(said.status.code(), with_password, &words)
                    .map_or(Answer::No, Answer::Refused)
            }
            Reach::Telnet { address, port } => match telnet_connect(address, *port) {
                Ok(_) => Answer::Yes,
                Err(_) => Answer::No,
            },
            Reach::Adb { serial } => {
                if let Err(e) = self.adb_ready(serial) {
                    return match self.rooted.get() {
                        Some(Err(RootFail::Broken(why))) => Answer::Broken(why.clone()),
                        _ => adb_refusal(&e.to_string()),
                    };
                }
                match adb_shell(serial, &[], "true\n", Stdio::piped()) {
                    Ok(said) if said.status.success() => Answer::Yes,
                    Ok(said) => adb_refusal(&String::from_utf8_lossy(&said.stderr)),
                    Err(e) => match e.downcast_ref::<std::io::Error>() {
                        Some(io) if io.kind() == std::io::ErrorKind::NotFound => {
                            Answer::Broken(format!("{e:#}"))
                        }
                        _ => Answer::No,
                    },
                }
            }
        }
    }

    /// As the user: (succeeded, standard output as text). Output that is not text is an error.
    pub fn sh(&self, script: &str) -> Result<(bool, String)> {
        self.output(script, Shell::User)?.into_text(script)
    }

    /// As `sh`, where the output is only shown to a person or only the status is read.
    pub fn sh_shown(&self, script: &str) -> Result<(bool, String)> {
        Ok(self.output(script, Shell::User)?.into_shown())
    }

    /// As root: (succeeded, standard output as text). ssh asks sudo with the password; a shell with no login
    /// (telnet, adb) is the phone's own and runs the script as it is. Output that is not text is an error.
    pub fn root(&self, script: &str) -> Result<(bool, String)> {
        self.output(script, Shell::Root)?.into_text(script)
    }

    /// As `root`, where the output is only shown to a person or only the status is read.
    pub fn root_shown(&self, script: &str) -> Result<(bool, String)> {
        Ok(self.output(script, Shell::Root)?.into_shown())
    }

    /// As root: (succeeded, standard output as the bytes the script wrote).
    pub fn root_status_bytes(&self, script: &str) -> Result<(bool, Vec<u8>)> {
        self.output(script, Shell::Root)?.unchanged()
    }

    /// Before the first adb command of a Phone whose connection says user = root: `adb root`, then
    /// `adb wait-for-device` (adbd restarts). Done once; a refusal ("adbd cannot run as root") is kept and
    /// every later command fails with it. user = shell is left as it is.
    fn adb_ready(&self, serial: &str) -> Result<()> {
        if self.device.connection.user != "root" {
            return Ok(());
        }
        self.rooted
            .get_or_init(|| adb_root(serial))
            .clone()
            .map_err(|e| anyhow::anyhow!(e.to_string()))
    }

    /// Why this adb phone's adbd would not run as root, when that is what it said (not the same as not answering).
    fn root_refusal(&self) -> Option<String> {
        match self.rooted.get()? {
            Err(RootFail::Refused(words)) => Some(words.clone()),
            _ => None,
        }
    }

    /// What follows `adb shell` for a root script: nothing where adbd already runs as the connection's user root,
    /// on a named connection else `su -c sh` (the script on its standard input), as Android gives root to the shell user.
    fn adb_root_shell(&self) -> &'static [&'static str] {
        if self.device.connection_name.is_none() || self.device.connection.user == "root" {
            &[]
        } else {
            &["su", "-c", "sh"]
        }
    }

    /// A root command's output as bytes (a file off the phone); fails if the command fails.
    pub fn root_bytes(&self, script: &str) -> Result<Vec<u8>> {
        if matches!(self.reach, Reach::Telnet { .. }) {
            bail!("a file is not carried over telnet: it is text only");
        }
        let (ok, bytes) = self.root_status_bytes(script)?;
        if !ok {
            bail!("the phone's command failed");
        }
        Ok(bytes)
    }

    /// Copies a local file to the phone.
    pub fn put(&self, local: &str, remote: &str) -> Result<()> {
        let ok = match &self.reach {
            Reach::Ssh { auth } => {
                let mut a: Vec<String> = SSH_OPTS.iter().map(|s| s.to_string()).collect();
                a.push(local.to_string());
                a.push(format!("{}:{remote}", self.target));
                auth.command("scp", a).status()?.success()
            }
            Reach::Adb { serial } => {
                self.adb_ready(serial)?;
                Command::new("adb")
                    .args(["-s", serial, "push", local, remote])
                    .status()
                    .context("starting adb")?
                    .success()
            }
            Reach::Telnet { .. } => bail!("a file is not carried over telnet: it is text only"),
        };
        if !ok {
            bail!("copying {local} to the phone failed");
        }
        Ok(())
    }

    /// This boot's identity: a random value the kernel makes anew at every boot.
    pub fn boot_id(&self) -> Option<String> {
        let (ok, out) = self.sh("cat /proc/sys/kernel/random/boot_id").ok()?;
        ok.then(|| out.trim().to_string()).filter(|s| !s.is_empty())
    }

    pub fn uptime(&self) -> Option<u64> {
        let (ok, out) = self.sh("cut -d. -f1 /proc/uptime").ok()?;
        ok.then(|| out.trim().parse().ok()).flatten()
    }
}

/// A connection to a phone's own shell, quietly: a phone that does not answer is no error worth showing.
fn telnet_connect(address: &str, port: u16) -> Result<TcpStream> {
    let place = (address, port)
        .to_socket_addrs()?
        .next()
        .context("no address for the phone's shell")?;
    Ok(TcpStream::connect_timeout(
        &place,
        std::time::Duration::from_secs(5),
    )?)
}

/// How long a phone's shell may be silent before the lab gives up on it, in seconds.
const TELNET_SILENCE: u64 = 300;

/// A nonce of this run, so that nothing a script prints is taken for a mark of the door's.
pub fn nonce() -> String {
    format!(
        "{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos())
    )
}

/// Has a silent connection ask whether the phone is still there, as [`KEEPALIVE`] does for ssh: a phone that
/// restarts sends no close, and the session would read as silent for [`TELNET_SILENCE`] seconds.
fn keep_alive(stream: &TcpStream) -> std::io::Result<()> {
    let every = std::time::Duration::from_secs(5);
    let asking = socket2::TcpKeepalive::new()
        .with_time(every)
        .with_interval(every)
        .with_retries(6);
    socket2::SockRef::from(stream).set_tcp_keepalive(&asking)
}

/// A script on its way to a phone's shell: the connection, and the markers around its output.
struct Sent {
    stream: TcpStream,
    begin: String,
    end: String,
}

fn telnet_send(stream: TcpStream, script: &str) -> Result<Sent> {
    stream.set_read_timeout(Some(std::time::Duration::from_secs(TELNET_SILENCE)))?;
    let nonce = nonce();
    let (begin, end) = (format!("LPOCO-BEGIN-{nonce}"), format!("LPOCO-RC-{nonce}-"));
    let sent = format!("stty -echo 2>/dev/null\necho {begin}\n{script}\necho {end}$?\nexit\n");
    // written while the answer is read: a shell that echoes its input back must not wait on a full pipe
    let mut writer = stream.try_clone()?;
    std::thread::spawn(move || {
        let _ = writer.write_all(sent.as_bytes());
    });
    Ok(Sent { stream, begin, end })
}

/// How a session on the phone's own shell ended.
#[derive(Debug, PartialEq)]
pub enum Shelled {
    Status(u32),
    /// the shell closed with no status: before the script's output began, or after
    Closed {
        begun: bool,
    },
    /// silent for [`TELNET_SILENCE`] seconds, before the script's output began, or after
    Silent {
        begun: bool,
    },
}

/// A telnet session's standard output, taken a line at a time as it comes. The script's own lines are
/// passed on once their newline has come; a last one without it at the end. From the first line that is not
/// text none is passed on: the session is still read to its end, since a telnet shell ends with its connection.
struct Passing {
    begin: String,
    end: String,
    begun: bool,
    raw: Vec<u8>,
    /// how much of `raw` is known to hold no newline
    scanned: usize,
    left_out: bool,
}

impl Passing {
    fn new(begin: String, end: String) -> Passing {
        Passing {
            begin,
            end,
            begun: false,
            raw: Vec::new(),
            scanned: 0,
            left_out: false,
        }
    }

    /// Takes in what came and puts the script's whole lines in `out`; how the session ended, once it has.
    fn take(&mut self, came: &[u8], out: &mut Vec<u8>) -> Option<Shelled> {
        self.raw.extend_from_slice(came);
        while let Some(newline) = self.raw[self.scanned..].iter().position(|&b| b == b'\n') {
            let line: Vec<u8> = self.raw.drain(..=self.scanned + newline).collect();
            self.scanned = 0;
            let Stream { bytes, commands } = without_negotiation(&line);
            if !self.begun {
                self.begun = output_start(&bytes, &self.begin).is_some();
                continue;
            }
            let end = self.end.as_bytes();
            let marked = bytes.windows(end.len()).rposition(|w| w == end);
            let status = marked.and_then(|at| {
                let after = &bytes[at + end.len()..];
                let digits = after.iter().take_while(|b| b.is_ascii_digit()).count();
                line_end(&after[digits..])?;
                let rc: u32 = std::str::from_utf8(&after[..digits]).ok()?.parse().ok()?;
                Some((at, rc))
            });
            let body = &bytes[..status.map_or(bytes.len(), |(at, _)| at)];
            self.left_out |=
                commands.iter().any(|&c| c <= body.len()) || std::str::from_utf8(body).is_err();
            if !self.left_out {
                out.extend_from_slice(body);
            }
            if let Some((_, rc)) = status {
                return Some(Shelled::Status(rc));
            }
        }
        self.scanned = self.raw.len();
        None
    }

    /// The last line, not ended, when the session ends without its status.
    fn rest(&mut self) -> Vec<u8> {
        let last = std::mem::take(&mut self.raw);
        self.scanned = 0;
        if !self.begun || self.left_out {
            return Vec::new();
        }
        let Stream { bytes, commands } = without_negotiation(&last);
        self.left_out = !commands.is_empty() || std::str::from_utf8(&bytes).is_err();
        match self.left_out {
            true => Vec::new(),
            false => bytes,
        }
    }
}

/// How a telnet session ended, and whether lines of its output were left out as no text.
pub struct Passed {
    pub ended: Shelled,
    pub left_out: bool,
}

/// Runs `script` in the phone's shell on a TCP port as [`telnet_run`] does, and gives each line of its output
/// to `pass` when it has come. `opened` has the connection before the script is sent on it, so that the caller
/// can end the session.
/// The outer error is the connection's, the inner one `pass`'s.
pub fn telnet_pass<E>(
    address: &str,
    port: u16,
    script: &str,
    opened: impl FnOnce(&TcpStream) -> std::io::Result<()>,
    mut pass: impl FnMut(&[u8]) -> Result<(), E>,
) -> Result<Result<Passed, E>> {
    let stream = telnet_connect(address, port)?;
    // before the script is sent: where this fails, no script runs
    keep_alive(&stream)?;
    opened(&stream)?;
    let Sent {
        stream: mut s,
        begin,
        end,
    } = telnet_send(stream, script)?;
    let mut passing = Passing::new(begin, end);
    let mut chunk = [0u8; 4096];
    loop {
        let (came, ended) = match s.read(&mut chunk) {
            Ok(n) if n > 0 => {
                let mut out = Vec::new();
                let ended = passing.take(&chunk[..n], &mut out);
                (out, ended)
            }
            // the read's own bound; a keepalive nothing answered reads as `TimedOut`, the session then gone
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                let begun = passing.begun;
                (passing.rest(), Some(Shelled::Silent { begun }))
            }
            _ => {
                let begun = passing.begun;
                (passing.rest(), Some(Shelled::Closed { begun }))
            }
        };
        if let Err(e) = pass(&came) {
            return Ok(Err(e));
        }
        if let Some(ended) = ended {
            let left_out = passing.left_out;
            return Ok(Ok(Passed { ended, left_out }));
        }
    }
}

/// Runs `script` in the phone's shell on a TCP port (telnet, no login). The script is bracketed by two
/// markers made for this run, so what the shell echoes back of the commands (or a prompt before them) is not
/// mistaken for their output, and the exit status of the script's last command is read from the end marker.
/// A script that ends the shell itself (`exit`) or reads the standard input never reaches its end marker: that
/// is an error saying so, never a pass; so is a shell that stays silent for `TELNET_SILENCE` seconds.
/// The stream carries text only: it has commands of its own, and a tty adds a carriage return before each
/// newline. The answer says whether its output is what the script wrote.
fn telnet_run(address: &str, port: u16, script: &str) -> Result<Output> {
    let Sent {
        stream: mut s,
        begin,
        end,
    } = telnet_send(telnet_connect(address, port)?, script)?;
    let (mut raw, mut chunk) = (Vec::new(), [0u8; 4096]);
    loop {
        let n = s.read(&mut chunk).map_err(|e| {
            anyhow::anyhow!(
                "the phone's shell went silent for {TELNET_SILENCE} s ({e}); it had said: {}",
                telnet_text(&raw, &begin).unwrap_or_default()
            )
        })?;
        if n == 0 {
            bail!(
                "the phone's shell closed before the script's end marker (a script that exits the shell, or reads standard input, cannot be run over telnet); it had said: {}",
                telnet_text(&raw, &begin).unwrap_or_default()
            );
        }
        raw.extend_from_slice(&chunk[..n]);
        // the answer ends with its marker: look at the last of what came, not at all of it at each read
        if ends_with_marker(&raw, end.as_bytes()) {
            if let Some(answer) = telnet_answer(&raw, &begin, &end) {
                return Ok(answer);
            }
        }
    }
}

/// Whether the marker is within the last few bytes of what came: the status after it is a few digits and a
/// newline, so a marker further back is already complete or not there.
fn ends_with_marker(raw: &[u8], marker: &[u8]) -> bool {
    let tail = &raw[raw.len().saturating_sub(marker.len() + 16)..];
    tail.windows(marker.len()).any(|w| w == marker)
}

/// A telnet stream with its commands taken out: the bytes, and where among them a command stood.
struct Stream {
    bytes: Vec<u8>,
    commands: Vec<usize>,
}

/// The bytes of a telnet stream without its commands (RFC 854): IAC IAC is one 0xff, IAC WILL/WONT/DO/DONT
/// option, IAC SB ... IAC SE and IAC with any other command are dropped. A 0xff that no command follows is the
/// phone's own byte and stays. Of the carriage returns only the one right before a newline is dropped (a tty
/// put it there); any other is the phone's own.
fn without_negotiation(raw: &[u8]) -> Stream {
    const IAC: u8 = 0xff;
    const SB: u8 = 250;
    const SE: u8 = 240;
    let mut bytes = Vec::with_capacity(raw.len());
    let mut commands = Vec::new();
    let mut i = 0;
    while i < raw.len() {
        match raw[i] {
            IAC => match raw.get(i + 1) {
                Some(&IAC) => {
                    bytes.push(IAC);
                    i += 2;
                }
                Some(251..=254) => {
                    commands.push(bytes.len());
                    i += 3;
                }
                Some(&SB) => {
                    commands.push(bytes.len());
                    i += 2;
                    while i < raw.len() && !(raw[i] == IAC && raw.get(i + 1) == Some(&SE)) {
                        i += 1;
                    }
                    i += 2;
                }
                Some(240..=249) => {
                    commands.push(bytes.len());
                    i += 2;
                }
                _ => {
                    bytes.push(IAC);
                    i += 1;
                }
            },
            b'\r' if raw.get(i + 1) == Some(&b'\n') => i += 1,
            b => {
                bytes.push(b);
                i += 1;
            }
        }
    }
    Stream { bytes, commands }
}

/// Where the script's output starts: after the begin line, none until it has come. The begin marker is the
/// end of a line that did not echo it as a command (`echo MARK`) - a prompt before it is ignored.
fn output_start(said: &[u8], begin: &str) -> Option<usize> {
    let begin = begin.as_bytes();
    said.windows(begin.len()).enumerate().find_map(|(at, w)| {
        let after = at + begin.len();
        let ends_a_line = line_end(&said[after..]).filter(|_| w == begin)?;
        let line_start = said[..at]
            .iter()
            .rposition(|&b| b == b'\n')
            .map_or(0, |n| n + 1);
        let echoed = said[line_start..at].trim_ascii_end().ends_with(b"echo");
        (!echoed).then_some(after + ends_a_line)
    })
}

/// How many bytes end a marker's line here: the newline, after any carriage return a shell left before it.
fn line_end(rest: &[u8]) -> Option<usize> {
    let returns = rest.iter().take_while(|&&b| b == b'\r').count();
    (rest.get(returns) == Some(&b'\n')).then_some(returns + 1)
}

/// What a telnet shell said after its begin line, for a person to read in an error.
fn telnet_text(raw: &[u8], begin: &str) -> Option<String> {
    let said = without_negotiation(raw).bytes;
    let start = output_start(&said, begin)?;
    Some(String::from_utf8_lossy(&said[start..]).into_owned())
}

/// The shell's answer once its end marker is whole (marker, exit status, newline): what came before the
/// marker, whether the status was zero, and whether that is what the script wrote - it is when it is text with
/// no telnet command among it. None while the answer is still coming.
fn telnet_answer(raw: &[u8], begin: &str, end: &str) -> Option<Output> {
    let Stream { bytes, commands } = without_negotiation(raw);
    let start = output_start(&bytes, begin)?;
    let body = &bytes[start..];
    let end = end.as_bytes();
    let at_the_end = body.windows(end.len()).enumerate().rev();
    at_the_end.filter(|(_, w)| *w == end).find_map(|(at, _)| {
        let after = &body[at + end.len()..];
        let digits = after.iter().take_while(|b| b.is_ascii_digit()).count();
        line_end(&after[digits..])?;
        let rc: u32 = std::str::from_utf8(&after[..digits]).ok()?.parse().ok()?;
        let output = body[..at].to_vec();
        let command_inside = commands.iter().any(|&c| c >= start && c <= start + at);
        Some(Output {
            ok: rc == 0,
            as_written: !command_inside && std::str::from_utf8(&output).is_ok(),
            through_a_tty: true,
            bytes: output,
        })
    })
}

/// What adbd says when it will not run as root (adb root on a production build).
const REFUSAL: &str = "cannot run as root";

/// Why `adb root` did not leave the phone ready: adbd refused (its words), a program this machine could not
/// start, or anything else.
#[derive(Clone, Debug)]
enum RootFail {
    Refused(String),
    Broken(String),
    Other(String),
}

impl std::fmt::Display for RootFail {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let (Self::Refused(w) | Self::Broken(w) | Self::Other(w)) = self;
        f.write_str(w)
    }
}

/// `adb -s SERIAL root`, then `adb -s SERIAL wait-for-device` (bounded, 30 s); adb's refusal in its own words.
fn adb_root(serial: &str) -> Result<(), RootFail> {
    let no_adb =
        |e: std::io::Error| RootFail::Broken(format!("starting adb (is it installed?): {e}"));
    let said = Command::new("adb")
        .args(["-s", serial, "root"])
        .stdin(Stdio::null())
        .output()
        .map_err(no_adb)?;
    let words = format!(
        "{}{}",
        String::from_utf8_lossy(&said.stdout),
        String::from_utf8_lossy(&said.stderr)
    );
    let failed = format!("adb root on {serial} failed: {}", words.trim());
    if words.contains(REFUSAL) {
        return Err(RootFail::Refused(failed));
    }
    if !said.status.success() {
        return Err(RootFail::Other(failed));
    }
    let waited = Command::new("timeout")
        .args(["30", "adb", "-s", serial, "wait-for-device"])
        .stdin(Stdio::null())
        .status()
        .map_err(|e| RootFail::Broken(format!("starting timeout: {e}")))?;
    if !waited.success() {
        return Err(RootFail::Other(format!(
            "adb wait-for-device on {serial} failed or ran past 30 s after adb root"
        )));
    }
    Ok(())
}

/// `adb -s SERIAL shell` with the script on its standard input.
fn adb_shell(
    serial: &str,
    shell: &[&str],
    script: &str,
    stderr: Stdio,
) -> Result<std::process::Output> {
    let mut child = Command::new("adb")
        .args(["-s", serial, "shell"])
        .args(shell)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(stderr)
        .spawn()
        .context("starting adb (is it installed?)")?;
    let mut stdin = child.stdin.take().context("adb stdin")?;
    stdin.write_all(script.as_bytes())?;
    drop(stdin);
    Ok(child.wait_with_output()?)
}

/// How ssh logs in: a declared key (its file must exist and be private to the lab user), else the password.
fn auth(device: &Device) -> Result<Auth> {
    let c = &device.connection;
    if c.login() != Login::Key {
        return Ok(Auth::Password(password(device)?));
    }
    let identity = PathBuf::from(
        c.identity
            .as_deref()
            .context("device.toml: login = key needs identity")?,
    );
    private_key(&identity)?;
    Ok(Auth::Key(identity))
}

/// A key file that exists and that no one else can read (mode 600): ssh would refuse it anyway, and the lab says which.
fn private_key(identity: &std::path::Path) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let meta = std::fs::metadata(identity).with_context(|| {
        format!(
            "no identity file at {} (device.toml [connection] identity)",
            identity.display()
        )
    })?;
    if !meta.is_file() {
        bail!("identity {} is not a file", identity.display());
    }
    let mode = meta.permissions().mode();
    if mode & 0o077 != 0 {
        bail!(
            "identity file {} is readable by others (mode {:o}): chmod 600 it",
            identity.display(),
            mode & 0o777
        );
    }
    Ok(())
}

/// The phone's password: $PHONE_PASS, else ~/.config/devlab/CODENAME/password (keep it mode 600).
fn password(device: &Device) -> Result<String> {
    if let Some(p) = crate::cli::env().phone_pass.clone() {
        return Ok(p);
    }
    let f = device.config_dir().join("password");
    Ok(std::fs::read_to_string(&f)
        .with_context(|| {
            format!(
                "no password: set PHONE_PASS or write {} (mode 600)",
                f.display()
            )
        })?
        .trim_end_matches('\n')
        .to_string())
}

/// Whether the phone answering is a new boot: a different boot id than before the reboot. Uptime
/// cannot tell - a young boot still shutting down looks just like a new one.
pub fn rebooted(before: Option<&str>, now: Option<&str>) -> bool {
    matches!((before, now), (Some(b), Some(n)) if b != n)
}

/// Reboots the phone and waits until a new boot answers.
pub fn reboot(device: &Device, phone: &Phone) -> Result<Phone> {
    let before = phone
        .boot_id()
        .context("reading the boot id before rebooting")?;
    phone.root_shown("systemd-run --on-active=2 systemctl reboot >/dev/null\n")?;
    std::thread::sleep(std::time::Duration::from_secs(20));
    for _ in 0..90 {
        if let Ok(p) = Phone::find(device) {
            if rebooted(Some(&before), p.boot_id().as_deref()) {
                return Ok(p);
            }
        }
        std::thread::sleep(std::time::Duration::from_secs(4));
    }
    bail!("the phone did not come back")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_different_boot_id_is_a_new_boot() {
        assert!(rebooted(Some("a"), Some("b")));
        assert!(
            !rebooted(Some("a"), Some("a")),
            "the old boot, still shutting down"
        );
        assert!(!rebooted(Some("a"), None), "no answer yet");
    }

    /// The stanza `devlab guard ssh-config` prints refuses an ssh to a phone that reads the user's ssh config, so
    /// the door's own reads none.
    #[test]
    fn the_doors_ssh_reads_no_users_ssh_config() {
        let a = ssh_args("user@172.16.42.1", "true");
        assert!(a.windows(2).any(|w| w == ["-F", "/dev/null"]), "{a:?}");
    }

    #[test]
    fn the_script_never_rides_on_the_command_line() {
        let a = ssh_args("user@172.16.42.1", AS_ROOT);
        assert_eq!(a[a.len() - 2], "user@172.16.42.1");
        assert_eq!(
            a[a.len() - 1],
            "sudo -S -p '' sh -s",
            "only the fixed runner - the script goes on stdin"
        );
    }
}

#[cfg(test)]
mod telnet_tests {
    use super::*;

    /// The status and output of a whole answer that is text.
    fn said(raw: &[u8]) -> (bool, Vec<u8>) {
        telnet_answer(raw, "B1", "E1-")
            .unwrap()
            .unchanged()
            .unwrap()
    }

    #[test]
    fn a_shell_that_echoes_its_input_is_not_mistaken_for_its_output() {
        let raw = b"\xff\xfd\x01echo B1\r\necho hi\r\necho E1-$?\r\nB1\r\nhi\r\nE1-0\r\n";
        assert_eq!(said(raw), (true, b"hi\n".to_vec()));
        let (ok, _) = said(b"B1\nE1-3\n");
        assert!(!ok, "the script's own failure");
    }

    #[test]
    fn an_answer_is_not_whole_until_its_end_marker_is() {
        assert!(telnet_answer(b"B1\nhi\n", "B1", "E1-").is_none());
        assert!(
            telnet_answer(b"B1\nhi\nE1-1", "B1", "E1-").is_none(),
            "the status may still grow"
        );
        assert_eq!(said(b"B1\nno newline E1-0\n").1, b"no newline ");
    }
}

#[cfg(test)]
mod telnet_review_tests {
    use super::*;

    #[test]
    fn a_prompt_before_the_markers_is_ignored_and_the_echoed_command_is_not_the_marker() {
        let raw =
            b"sh$ echo B1\r\nsh$ echo hi\r\nsh$ echo E1-$?\r\nsh$ B1\r\nsh$ hi\r\nsh$ E1-0\r\n";
        let answer = telnet_answer(raw, "B1", "E1-").unwrap();
        let (ok, output) = answer.unchanged().unwrap();
        let text = String::from_utf8(output).unwrap();
        assert!(ok);
        assert!(text.contains("hi") && !text.contains("echo E1-0"), "{text}");
    }

    #[test]
    fn negotiation_of_every_kind_is_dropped_whole() {
        // the commands are RFC 854's: WILL, SB ... SE, NOP
        let raw = b"\xff\xfb\x01\xff\xfa\x18\x01\xff\xf0\xff\xf1B1\nok\nE1-0\n";
        let (ok, output) = telnet_answer(raw, "B1", "E1-")
            .unwrap()
            .unchanged()
            .unwrap();
        assert_eq!((ok, output), (true, b"ok\n".to_vec()));
    }

    #[test]
    fn only_the_carriage_return_a_tty_puts_before_a_newline_is_dropped() {
        // a tty (onlcr) writes \n as \r\n, so the phone's own \r\n comes as \r\r\n
        for (came, wrote) in [
            (&b"a\r\n"[..], &b"a\n"[..]),
            (b"a\rb\r\n", b"a\rb\n"),
            (b"\x01\r\x02\x00", b"\x01\r\x02\x00"),
            (b"a\r\r\n", b"a\r\n"),
        ] {
            let raw = [b"B1\r\n", came, b"E1-0\r\n"].concat();
            let answer = telnet_answer(&raw, "B1", "E1-").unwrap();
            assert_eq!(answer.bytes, wrote, "{came:?}");
        }
        // markers that came through two translations are still found
        let answer = telnet_answer(b"B1\r\r\nhi\nE1-0\r\r\n", "B1", "E1-").unwrap();
        assert_eq!((answer.ok, answer.bytes), (true, b"hi\n".to_vec()));
    }

    #[test]
    fn a_reader_of_lines_gets_no_carriage_return_from_a_tty_as_before() {
        // the phone's own \r\n comes as \r\r\n through a tty: read as text it is the line alone
        let answer = telnet_answer(b"B1\r\nhi\r\r\na\rb\r\nE1-0\r\n", "B1", "E1-").unwrap();
        assert_eq!(answer.into_shown(), (true, "hi\nab\n".to_string()));
    }

    #[test]
    fn output_read_as_words_is_the_text_the_script_wrote_or_an_error_naming_the_script() {
        let answer = |bytes: &[u8]| Output {
            ok: true,
            bytes: bytes.to_vec(),
            as_written: true,
            through_a_tty: false,
        };
        let read = answer(b"7.1.0\n").into_text("uname -r\n").unwrap();
        assert_eq!(read, (true, "7.1.0\n".to_string()));
        let why = answer(b"7.1\x80\n")
            .into_text("uname -r\nrest\n")
            .expect_err("not text")
            .to_string();
        assert!(
            why.contains("`uname -r`") && why.contains("not text") && why.contains("succeeded"),
            "{why}"
        );
        assert_eq!(
            answer(b"7.1\x80\n").into_shown(),
            (true, "7.1\u{fffd}\n".to_string()),
            "a person is shown what there is"
        );
    }

    #[test]
    fn output_that_is_not_text_is_refused_never_passed_on_changed() {
        // a doubled 0xff is the data byte 0xff (RFC 854), which no text holds; a 0xff that no command follows
        // is the phone's own; a command among the output would take the phone's bytes with it; 0x80 is no UTF-8,
        // and c3 0d a9 is none either, though without its carriage return it would read as one letter
        let outputs: [&[u8]; 6] = [
            b"ok\xff\xffx\n",
            b"ok\xffx\n",
            b"ok\xff",
            b"ok\xff\xf1x\n",
            b"ok\x80\n",
            b"\xc3\r\xa9\n",
        ];
        for output in outputs {
            let raw = [b"B1\n", output, b"E1-0\n"].concat();
            let refused = telnet_answer(&raw, "B1", "E1-")
                .unwrap_or_else(|| panic!("no answer for {output:?}"))
                .unchanged();
            let why = refused.expect_err("not text").to_string();
            assert!(why.contains("not text"), "{output:?}: {why}");
        }
    }

    #[test]
    fn a_status_split_across_reads_is_found_when_it_is_whole() {
        assert!(ends_with_marker(b"...\nE1-", b"E1-"));
        assert!(ends_with_marker(b"...\nE1-12\n", b"E1-"));
        assert!(!ends_with_marker(&[b'x'; 100], b"E1-"));
    }
}
