//! The real device of an install run (`install::Device`): `fastboot boot` of the image, a root shell over TCP
//! (a telnetd with no login: one command at a time, its end marked), and a file pushed as a stream to a port.
//! Nothing here is written to the device beyond what the plan's own commands do in its RAM.

use crate::install::{
    Apart, Connection, Device, Gone, Part, Pieces, RootConnection, SendLimits, Shell, WayBack,
};
use std::io::{Read, Seek, SeekFrom, Write};
use std::net::{Shutdown, TcpStream, ToSocketAddrs};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// The end of a command's text in the shell: spelled in two quoted halves in the line sent, so the shell's echo
/// of that line never holds the whole word and only the command's own output does.
const MARK: &str = "__OSFACT";

/// Seconds another session may take to open after one was ended.
const AGAIN_S: u32 = 5;
/// Seconds a fastboot call may take before it is killed: it waits for a device for ever otherwise.
const FASTBOOT_S: u64 = 60;

/// How long a line or a host command is waited for.
#[derive(Clone, Copy)]
enum Limit {
    /// Ended within this many seconds in all.
    Total(u32),
    /// No total: given up once it finishes no further piece for this many seconds.
    Still(u32),
}

/// The pieces a line has said done: its lines that are `PIECE`, and nothing else it prints. The echo of a command
/// that says them spells the word in halves or inside a longer line.
pub(crate) fn pieces_done(said: &[u8]) -> u64 {
    said.split(|b| *b == b'\n')
        .filter(|line| line.trim_ascii() == b"PIECE")
        .count() as u64
}

/// One line's limit as it runs.
struct Clock {
    limit: Limit,
    since: Instant,
    pieces: u64,
}

impl Clock {
    fn of(limit: Limit) -> Clock {
        Clock {
            limit,
            since: Instant::now(),
            pieces: 0,
        }
    }

    /// All that was said so far: a line held to standing still starts its seconds over with each further piece done,
    /// and tells `done` how many are.
    fn hears(&mut self, said: &[u8], done: Pieces) {
        if matches!(self.limit, Limit::Total(_)) {
            return;
        }
        let pieces = pieces_done(said);
        if pieces > self.pieces {
            (self.pieces, self.since) = (pieces, Instant::now());
            done(pieces);
        }
    }

    fn passed(&self) -> bool {
        let (Limit::Total(s) | Limit::Still(s)) = self.limit;
        self.since.elapsed() >= Duration::from_secs(s.into())
    }

    /// What a line that passed its limit did.
    fn gave_up(&self) -> String {
        match self.limit {
            Limit::Total(s) => format!("did not end within {s} s"),
            Limit::Still(s) => format!(
                "finished no further piece for {s} s, after {} of them, and is given up",
                self.pieces
            ),
        }
    }
}

pub struct Live {
    serial: String,
    connection: Option<Connection>,
    root: Option<RootConnection>,
    session: Option<TcpStream>,
    pending: Vec<u8>,
    /// The commands this session was told: each command's end mark carries its number, so a late answer to a
    /// command given up is never read as the next one's.
    asked: u64,
    /// The session's connection ended: nothing more is heard over it.
    lost: bool,
    /// A session was ended: the next command opens another.
    again: bool,
    /// The last shell line or `said` command was given up by its own limit.
    timed_out: bool,
    booted: bool,
}

impl Live {
    pub fn new(serial: String, connection: Option<Connection>) -> Live {
        Live {
            serial,
            connection,
            root: None,
            session: None,
            pending: Vec::new(),
            asked: 0,
            lost: false,
            timed_out: false,
            again: false,
            booted: false,
        }
    }

    /// The root's ssh connection (an enter by switch-root).
    pub fn with_root(mut self, root: Option<RootConnection>) -> Live {
        self.root = root;
        self
    }

    fn fastboot(&self, args: &[&str]) -> Result<(), String> {
        let mut child = Command::new("fastboot")
            .args(fastboot_args(&self.serial, args))
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| format!("fastboot: {e}"))?;
        let until = Instant::now() + Duration::from_secs(FASTBOOT_S);
        while child
            .try_wait()
            .map_err(|e| format!("fastboot: {e}"))?
            .is_none()
        {
            if Instant::now() >= until {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!(
                    "fastboot {} did not end within {FASTBOOT_S} s (no device in the bootloader?)",
                    args.join(" ")
                ));
            }
            std::thread::sleep(Duration::from_millis(200));
        }
        let out = child
            .wait_with_output()
            .map_err(|e| format!("fastboot: {e}"))?;
        if out.status.success() {
            Ok(())
        } else {
            Err(format!(
                "fastboot {} ended with {}: {}",
                args.join(" "),
                out.status,
                String::from_utf8_lossy(&out.stderr).trim()
            ))
        }
    }

    /// One command in the root shell, waited for as `limit` says and given up once `gone` says why the device is.
    fn line(
        &mut self,
        command: &str,
        limit: Limit,
        gone: Gone,
        done: Pieces,
    ) -> Result<Shell, String> {
        self.timed_out = false;
        // a session a command was given up in is ended: this one opens another, so nothing is typed into a shell
        // that may still be stuck in the last line
        if self.session.is_none() && self.again {
            let (Limit::Total(s) | Limit::Still(s)) = limit;
            self.connect(s.min(AGAIN_S))?;
        }
        let (first, second) = MARK.split_at(MARK.len() / 2);
        // each command's mark carries its number: nothing else is ever read as its answer
        self.asked += 1;
        let asked = self.asked;
        let line = format!("{command}\nprintf '\\n{first}''{second} %s %s\\n' {asked} \"$?\"\n");
        if let Err(e) = self.stream()?.write_all(line.as_bytes()) {
            self.end_session(true);
            return Err(format!("the shell: {e}"));
        }
        let mut clock = Clock::of(limit);
        loop {
            let said = clean(&self.pending);
            clock.hears(&said, done);
            if let Some((status, text)) = marked(&said, asked) {
                self.pending.clear();
                return Ok(Shell { status, text });
            }
            if let Some(why) = gone() {
                self.end_session(false);
                return Err(format!("`{command}` was given up: {why}"));
            }
            if clock.passed() {
                self.timed_out = true;
                self.end_session(false);
                return Err(format!(
                    "`{command}` {}; its text so far: {}",
                    clock.gave_up(),
                    String::from_utf8_lossy(&said).trim()
                ));
            }
            let mut buf = [0u8; 4096];
            match self.stream()?.read(&mut buf) {
                Ok(0) => {
                    self.end_session(true);
                    return Err("the shell closed the connection".into());
                }
                Ok(n) => self.pending.extend_from_slice(&buf[..n]),
                Err(e)
                    if e.kind() == std::io::ErrorKind::WouldBlock
                        || e.kind() == std::io::ErrorKind::TimedOut => {}
                Err(e) => {
                    self.end_session(true);
                    return Err(format!("the shell: {e}"));
                }
            }
        }
    }

    /// A host command of the plan, its `{serial}` filled in, keeping whether its own limit is what ended it.
    fn host_said(&mut self, argv: &[String], limit: Limit, done: Pieces) -> Result<Shell, String> {
        self.host_apart(argv, limit, done).map(Apart::joined)
    }

    /// [`Live::host_said`], its two streams apart.
    fn host_apart(&mut self, argv: &[String], limit: Limit, done: Pieces) -> Result<Apart, String> {
        self.timed_out = false;
        let argv = back_on_argv(argv, &self.serial);
        let (program, args) = argv.split_first().ok_or("no command named")?;
        let mut clock = Clock::of(limit);
        let said = run_apart(program, args, Stdio::null(), &mut clock, done);
        self.timed_out = said.is_err() && clock.passed();
        said
    }

    /// The session ended: the next command opens another. `lost`: it ended by itself, not by us.
    fn end_session(&mut self, lost: bool) {
        self.session = None;
        self.again = true;
        self.lost = lost;
        self.pending.clear();
    }

    fn stream(&mut self) -> Result<&mut TcpStream, String> {
        self.session
            .as_mut()
            .ok_or_else(|| "no shell is open: the connection step has not run".to_string())
    }
}

/// Seconds one try of a host command that is tried again (the way back's `back_on`, a wait for the phone) may take
/// before it is killed (adb waits for ever otherwise), where none is declared for it.
const TRY_S: u32 = 10;

/// The `back_on` command's words with `{serial}` replaced by the device's serial: argv, never a shell line.
pub fn back_on_argv(argv: &[String], serial: &str) -> Vec<String> {
    argv.iter().map(|a| a.replace("{serial}", serial)).collect()
}

/// One run of a host command: ended with status 0 within `limit_s` seconds, or why not.
fn try_once(program: &str, args: &[String], limit_s: u64) -> Result<(), String> {
    let mut child = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("{program}: {e}"))?;
    let until = Instant::now() + Duration::from_secs(limit_s);
    loop {
        match child.try_wait().map_err(|e| format!("{program}: {e}"))? {
            Some(s) if s.success() => return Ok(()),
            Some(s) => return Err(format!("{program} ended with {s}")),
            None if Instant::now() >= until => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!("{program} did not end within {limit_s} s"));
            }
            None => std::thread::sleep(Duration::from_millis(200)),
        }
    }
}

/// fastboot's arguments for one call: the serial always named, so a second device on the bus is never touched.
pub fn fastboot_args<'a>(serial: &'a str, args: &[&'a str]) -> Vec<&'a str> {
    let mut v = vec!["-s", serial];
    v.extend_from_slice(args);
    v
}

fn target(address: &str, port: u16) -> Result<std::net::SocketAddr, String> {
    (address, port)
        .to_socket_addrs()
        .map_err(|e| format!("{address}:{port}: {e}"))?
        .next()
        .ok_or_else(|| format!("{address}:{port} names no address"))
}

fn open(address: &str, port: u16, wait: Duration) -> Result<TcpStream, String> {
    let until = Instant::now() + wait;
    let to = target(address, port)?;
    loop {
        match TcpStream::connect_timeout(&to, Duration::from_secs(3)) {
            Ok(s) => return Ok(s),
            Err(e) if Instant::now() >= until => {
                return Err(format!(
                    "{address}:{port} did not answer within {} s: {e}",
                    wait.as_secs()
                ))
            }
            Err(_) => std::thread::sleep(Duration::from_millis(500)),
        }
    }
}

/// The bytes of a telnet stream without its commands (RFC 854): IAC IAC is one 0xff; IAC WILL/WONT/DO/DONT with its
/// option, IAC SB ... IAC SE and IAC with any other command are dropped. A 0xff that no command follows is the
/// device's own byte and stays, with the byte after it. The rule is devlab's for a phone's output
/// (devlab/src/phone.rs, `without_negotiation`).
pub fn clean(raw: &[u8]) -> Vec<u8> {
    const IAC: u8 = 0xff;
    const SB: u8 = 250;
    const SE: u8 = 240;
    let mut out = Vec::with_capacity(raw.len());
    let mut k = 0;
    while k < raw.len() {
        if raw[k] != IAC {
            out.push(raw[k]);
            k += 1;
            continue;
        }
        match raw.get(k + 1) {
            Some(&IAC) => {
                out.push(IAC);
                k += 2;
            }
            Some(251..=254) => k += 3,
            Some(&SB) => {
                k += 2;
                while k < raw.len() && !(raw[k] == IAC && raw.get(k + 1) == Some(&SE)) {
                    k += 1;
                }
                k += 2;
            }
            Some(240..=249) => k += 2,
            _ => {
                out.push(IAC);
                k += 1;
            }
        }
    }
    out
}

/// The status after the mark of the command numbered `asked` - anywhere in the output, a prompt or an unended line
/// before it - once its line is ended, and what came before that mark since the mark of any other command: an answer
/// that came late, to a command given up, is dropped with its mark. Read as bytes: the output is kept as it came.
fn marked(said: &[u8], asked: u64) -> Option<(i32, Vec<u8>)> {
    let mark = format!("{MARK} {asked} ");
    let at = said
        .windows(mark.len())
        .position(|w| w == mark.as_bytes())?;
    let rest = &said[at + mark.len()..];
    let end = rest.iter().position(|&b| b == b'\n')?;
    let status = std::str::from_utf8(&rest[..end])
        .ok()?
        .trim()
        .parse()
        .ok()?;
    let from = said[..at]
        .windows(MARK.len())
        .rposition(|w| w == MARK.as_bytes())
        .and_then(|other| {
            let end = said[other..at].iter().position(|&b| b == b'\n')?;
            Some(other + end + 1)
        })
        .unwrap_or(0);
    Some((status, said[from..at].to_vec()))
}

impl Device for Live {
    fn second(&mut self) -> Result<Box<dyn Device + Send>, String> {
        // the same device by the same declared ways: a shell session and ssh calls of its own
        Ok(Box::new(
            Live::new(self.serial.clone(), self.connection.clone()).with_root(self.root.clone()),
        ))
    }

    fn connect_root(&mut self, wait_s: u32) -> Result<(), String> {
        let rc = self
            .root
            .clone()
            .ok_or("the plan declares no root connection")?;
        let args = ssh_args(&rc, "true");
        let until = Instant::now() + Duration::from_secs(wait_s.into());
        loop {
            let why = match try_once("ssh", &args, SSH_TRY_S) {
                Ok(()) => return Ok(()),
                Err(why) => why,
            };
            if Instant::now() >= until {
                return Err(format!(
                    "{} did not answer within {wait_s} s: {why}",
                    rc.destination()
                ));
            }
            std::thread::sleep(Duration::from_secs(2));
        }
    }

    fn timed_out(&self) -> bool {
        self.timed_out
    }

    fn root_shell(&mut self, command: &str, wait_s: u32) -> Result<Shell, String> {
        let rc = self
            .root
            .clone()
            .ok_or("the plan declares no root connection")?;
        run_captured(
            "ssh",
            &ssh_args(&rc, command),
            Stdio::null(),
            &mut Clock::of(Limit::Total(wait_s)),
            &mut |_| {},
        )
    }

    fn root_send(&mut self, file: &str, to: &str, wait_s: u32) -> Result<(), String> {
        let rc = self
            .root
            .clone()
            .ok_or("the plan declares no root connection")?;
        let to = crate::install::path(to).map_err(|why| format!("{to:?}: {why}"))?;
        let from = std::fs::File::open(file).map_err(|e| format!("{file}: {e}"))?;
        // the file is ssh's standard input and `cat` writes it: no second program (scp, sftp) is asked of the root
        let sent = run_captured(
            "ssh",
            &ssh_args(&rc, &format!("cat > {to}")),
            Stdio::from(from),
            &mut Clock::of(Limit::Total(wait_s)),
            &mut |_| {},
        )?;
        match sent.status {
            0 => Ok(()),
            status => Err(format!(
                "sending {file} over ssh ended with status {status}: {}",
                sent.shown().trim()
            )),
        }
    }

    fn boot(&mut self, file: &str) -> Result<(), String> {
        self.fastboot(&["boot", file])?;
        self.booted = true;
        Ok(())
    }

    fn booted(&self) -> bool {
        self.booted
    }

    fn connect(&mut self, wait_s: u32) -> Result<(), String> {
        let c = self
            .connection
            .clone()
            .ok_or("the plan declares no connection")?;
        let s = open(&c.address, c.shell_port, Duration::from_secs(wait_s.into()))?;
        s.set_read_timeout(Some(Duration::from_secs(1)))
            .map_err(|e| format!("the shell: {e}"))?;
        self.session = Some(s);
        self.lost = false;
        self.again = false;
        self.pending.clear();

        Ok(())
    }

    fn shell(&mut self, command: &str, wait_s: u32) -> Result<Shell, String> {
        self.shell_unless(command, wait_s, &mut || None)
    }

    fn lost(&self) -> bool {
        self.lost
    }

    fn shell_unless(&mut self, command: &str, wait_s: u32, gone: Gone) -> Result<Shell, String> {
        self.line(command, Limit::Total(wait_s), gone, &mut |_| {})
    }

    fn shell_moving(
        &mut self,
        command: &str,
        still_s: u32,
        gone: Gone,
        done: Pieces,
    ) -> Result<Shell, String> {
        self.line(command, Limit::Still(still_s), gone, done)
    }

    fn send(&mut self, port: u16, file: &str, wait_s: u32) -> Result<u64, String> {
        let address = self
            .connection
            .as_ref()
            .ok_or("the plan declares no connection")?
            .address
            .clone();
        let mut stream = open(&address, port, Duration::from_secs(wait_s.into()))?;
        stream
            .set_write_timeout(Some(Duration::from_secs(10)))
            .map_err(|e| format!("the push: {e}"))?;
        let mut f = std::fs::File::open(file).map_err(|e| format!("{file}: {e}"))?;
        let n = std::io::copy(&mut f, &mut stream).map_err(|e| format!("pushing {file}: {e}"))?;
        stream.flush().map_err(|e| format!("pushing {file}: {e}"))?;
        // the write side closed: the receiver's `nc -l` ends on it
        stream
            .shutdown(Shutdown::Write)
            .map_err(|e| format!("closing the push: {e}"))?;
        Ok(n)
    }

    fn send_part(
        &mut self,
        port: u16,
        file: &str,
        part: Part,
        limits: SendLimits,
        gone: Gone,
    ) -> Result<u64, String> {
        let address = self
            .connection
            .as_ref()
            .ok_or("the plan declares no connection")?
            .address
            .clone();
        let at = |e: std::io::Error| format!("sending {file}: {e}");
        let mut f = std::fs::File::open(file).map_err(at)?;
        f.seek(SeekFrom::Start(part.offset)).map_err(at)?;
        let mut stream = open(&address, port, Duration::from_secs(limits.connect_s.into()))?;
        // a second at a time: between them the device is asked after, and the limits counted
        stream
            .set_write_timeout(Some(Duration::from_secs(1)))
            .map_err(at)?;
        let until = Instant::now() + Duration::from_secs(limits.total_s.into());
        let stall = Duration::from_secs(limits.stall_s.max(1).into());
        let mut moved = Instant::now();
        let mut buffer = vec![0; 64 * 1024];
        let mut sent = 0;
        while sent < part.length {
            let want = usize::try_from(part.length - sent)
                .map_or(buffer.len(), |left| left.min(buffer.len()));
            f.read_exact(&mut buffer[..want]).map_err(at)?;
            let mut from = 0;
            while from < want {
                if let Some(why) = gone() {
                    return Err(format!(
                        "sending {file} was given up: {why}; {sent} of {} bytes were handed over",
                        part.length
                    ));
                }
                if Instant::now() >= until {
                    return Err(format!(
                        "sending {file} did not end within {} s (`send_wait`, one send's total): {sent} of {} bytes were handed over",
                        limits.total_s, part.length
                    ));
                }
                match stream.write(&buffer[from..want]) {
                    Ok(0) => return Err(format!("sending {file}: the connection closed")),
                    Ok(n) => {
                        from += n;
                        moved = Instant::now();
                    }
                    Err(e)
                        if e.kind() == std::io::ErrorKind::WouldBlock
                            || e.kind() == std::io::ErrorKind::TimedOut =>
                    {
                        if moved.elapsed() >= stall {
                            return Err(format!(
                                "sending {file} stood still for {} s (`stall_wait`): {sent} of {} bytes were handed over",
                                limits.stall_s, part.length
                            ));
                        }
                    }
                    Err(e) => return Err(at(e)),
                }
            }
            sent += want as u64;
        }
        stream.flush().map_err(at)?;
        // the write side closed: the receiver's `nc -l` ends on it
        stream.shutdown(Shutdown::Write).map_err(at)?;
        Ok(sent)
    }

    fn way_back(&mut self, back: &WayBack) -> Result<(), String> {
        match back.via {
            crate::install::Transport::Shell if self.booted => {
                let command = back.command.as_deref().ok_or("no way-back command")?;
                if self.session.is_none() {
                    self.connect(3)?;
                }
                // the shell ends with the device: only the sending is waited for
                self.stream()?
                    .write_all(format!("{command}\n").as_bytes())
                    .map_err(|e| format!("the way back: {e}"))
            }
            // not booted yet: the device is still in the bootloader, whatever the plan's way back says
            _ => self.fastboot(&["reboot"]),
        }
    }

    fn back_on(&mut self, argv: &[String], wait_s: u32) -> Result<(), String> {
        self.host(argv, wait_s)
    }

    fn once(&mut self, argv: &[String], limit_s: u32) -> Result<(), String> {
        let argv = back_on_argv(argv, &self.serial);
        let (program, args) = argv.split_first().ok_or("no command named")?;
        try_once(program, args, limit_s.into())
    }

    fn said(&mut self, argv: &[String], limit_s: u32) -> Result<Shell, String> {
        self.host_said(argv, Limit::Total(limit_s), &mut |_| {})
    }

    fn said_moving(
        &mut self,
        argv: &[String],
        still_s: u32,
        done: Pieces,
    ) -> Result<Shell, String> {
        self.host_said(argv, Limit::Still(still_s), done)
    }

    fn said_apart(&mut self, argv: &[String], still_s: u32) -> Result<Apart, String> {
        self.host_apart(argv, Limit::Still(still_s), &mut |_| {})
    }

    fn host(&mut self, argv: &[String], wait_s: u32) -> Result<(), String> {
        self.host_tries(argv, wait_s, TRY_S)
    }

    fn host_tries(&mut self, argv: &[String], wait_s: u32, try_s: u32) -> Result<(), String> {
        let argv = back_on_argv(argv, &self.serial);
        let (program, args) = argv.split_first().ok_or("no command named")?;
        let until = Instant::now() + Duration::from_secs(wait_s.into());
        loop {
            let left = until
                .saturating_duration_since(Instant::now())
                .as_secs()
                .max(1);
            let why = match try_once(program, args, u64::from(try_s).min(left)) {
                Ok(()) => return Ok(()),
                Err(why) => why,
            };
            if Instant::now() >= until {
                return Err(format!("the last try: {why}"));
            }
            std::thread::sleep(Duration::from_secs(2));
        }
    }
}

/// Seconds one try of the root's ssh may take (ConnectTimeout is 5).
const SSH_TRY_S: u64 = 15;

/// The host `ssh`'s arguments for one command in the root: argv, never a shell line. The root is a throwaway image on
/// a point-to-point link, so its host key is neither checked nor kept; the key is the declared one and nothing else.
pub fn ssh_args(rc: &RootConnection, command: &str) -> Vec<String> {
    let mut v: Vec<String> = [
        "-F",
        "/dev/null",
        "-i",
        rc.key.as_str(),
        "-p",
        &rc.port.to_string(),
        "-o",
        "IdentitiesOnly=yes",
        "-o",
        "BatchMode=yes",
        "-o",
        "ConnectTimeout=5",
        "-o",
        "StrictHostKeyChecking=no",
        "-o",
        "UserKnownHostsFile=/dev/null",
        "-o",
        "LogLevel=ERROR",
        "-o",
        "ControlPath=none",
        "-o",
        "IdentityAgent=none",
        "-o",
        "ServerAliveInterval=2",
        "-o",
        "ServerAliveCountMax=2",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    v.push("--".to_string());
    v.push(format!("{}@{}", rc.user, rc.address));
    v.push(command.to_string());
    v
}

/// A host command run to its end as `clock`'s limit says, reading `stdin`: its status and its text (stdout then
/// stderr).
fn run_captured(
    program: &str,
    args: &[String],
    stdin: Stdio,
    clock: &mut Clock,
    done: Pieces,
) -> Result<Shell, String> {
    run_apart(program, args, stdin, clock, done).map(Apart::joined)
}

/// [`run_captured`], its two streams apart.
fn run_apart(
    program: &str,
    args: &[String],
    stdin: Stdio,
    clock: &mut Clock,
    done: Pieces,
) -> Result<Apart, String> {
    let mut child = Command::new(program)
        .args(args)
        .stdin(stdin)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("{program}: {e}"))?;
    // both pipes are drained while the child runs: a child that writes more than a pipe holds would block for ever
    let drain = |mut p: Box<dyn Read + Send>| {
        let held = Arc::new(Mutex::new(Vec::new()));
        let into = held.clone();
        let done = std::thread::spawn(move || {
            let mut buf = [0u8; 4096];
            loop {
                match p.read(&mut buf) {
                    Ok(0) => break,
                    Ok(n) => into.lock().expect("no panic").extend_from_slice(&buf[..n]),
                    Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
                    Err(_) => break,
                }
            }
        });
        (held, done)
    };
    let out = drain(Box::new(child.stdout.take().expect("piped")));
    let err = drain(Box::new(child.stderr.take().expect("piped")));
    let said = |held: &Mutex<Vec<u8>>| held.lock().expect("no panic").clone();
    let length = |held: &Mutex<Vec<u8>>| held.lock().expect("no panic").len();
    let mut heard = 0;
    let status = loop {
        if let Some(s) = child.try_wait().map_err(|e| format!("{program}: {e}"))? {
            break s;
        }
        // pieces are said on standard output alone
        let now = length(&out.0);
        if now > heard {
            clock.hears(&said(&out.0), done);
            heard = now;
        }
        if clock.passed() {
            let _ = child.kill();
            let _ = child.wait();
            let so_far = match clock.limit {
                Limit::Total(_) => String::new(),
                Limit::Still(_) => format!(
                    "; its text so far: {}",
                    String::from_utf8_lossy(&[said(&out.0), said(&err.0)].concat()).trim()
                ),
            };
            return Err(format!("{program} {}{so_far}", clock.gave_up()));
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    let _ = (out.1.join(), err.1.join());
    // the pieces said between the last look and the end
    clock.hears(&said(&out.0), done);
    Ok(Apart {
        status: status.code().unwrap_or(-1),
        out: said(&out.0),
        err: said(&err.0),
    })
}
