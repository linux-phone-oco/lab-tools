//! The stand-in phone and the running door, shared by the tests of `phone sh` and `phone root`.

#![allow(dead_code)]

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{channel, Receiver};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// How long a test waits for what the door should give at once.
const PATIENCE: Duration = Duration::from_secs(30);

pub struct Scratch(pub PathBuf);
impl Scratch {
    pub fn new(name: &str) -> Scratch {
        let d = std::env::temp_dir().join(format!("lpoco-door-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("home")).unwrap();
        std::fs::create_dir_all(d.join("bin")).unwrap();
        Scratch(d)
    }

    /// A program of the stand-in, ahead of the machine's own on the door's PATH.
    ///
    /// Written by a child and moved into place: a file this process itself holds open for writing is inherited
    /// by whatever another test's thread starts at that moment, and the door's `exec` of it is then refused as
    /// "Text file busy" - which reads as a phone that does not answer (seen in two landings on a loaded machine).
    pub fn stand_in(&self, name: &str, body: &str) {
        let f = self.0.join("bin").join(name);
        let mut writer = Command::new("sh")
            .args([
                "-c",
                "cat > \"$1.new\" && chmod 755 \"$1.new\" && mv \"$1.new\" \"$1\"",
                "sh",
            ])
            .arg(&f)
            .stdin(Stdio::piped())
            .spawn()
            .unwrap();
        let mut text = writer.stdin.take().unwrap();
        text.write_all(format!("#!/bin/sh\n{body}\n").as_bytes())
            .unwrap();
        drop(text);
        assert!(writer.wait().unwrap().success(), "writing {}", f.display());
    }

    /// ssh, sshpass, sudo and adb that run the command they are given in a real `sh`, as the phone's shell would.
    pub fn stand_ins(&self) {
        let last = "for last; do :; done\nexec sh -c \"$last\"";
        self.stand_in("ssh", last);
        // `adb -s S shell` alone takes its script on stdin; with a command after it, that command runs
        self.stand_in(
            "adb",
            &format!("[ \"$4\" = true ] && exit 0\n[ $# -le 3 ] && exec sh -s\n{last}"),
        );
        self.stand_in(
            "sshpass",
            "shift 2\nfor last; do :; done\nexec sh -c \"$last\"",
        );
        // the password line is sudo's; `-n` asks none
        self.stand_in(
            "sudo",
            "[ \"$1\" = -S ] && { read -r _; shift 3; }\n[ \"$1\" = -n ] && shift\nexec \"$@\"",
        );
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

pub fn telnet_device(port: u16) -> String {
    format!("[device]\ncodename = \"t\"\n[connection]\ntransport = \"telnet\"\nlogin = \"none\"\nuser = \"root\"\naddresses = [\"127.0.0.1\"]\nshell_address = \"127.0.0.1\"\nshell_port = {port}\n")
}

pub fn adb_device() -> String {
    "[device]\ncodename = \"a\"\n[connection]\ntransport = \"adb\"\nuser = \"shell\"\naddresses = []\n[fastboot]\nserial = \"SER1\"\n".into()
}

/// An ssh phone reached by a key file of the scratch folder.
pub fn key_device(s: &Scratch) -> String {
    use std::os::unix::fs::PermissionsExt;
    let key = s.0.join("key");
    std::fs::write(&key, "key\n").unwrap();
    std::fs::set_permissions(&key, std::fs::Permissions::from_mode(0o600)).unwrap();
    format!("[device]\ncodename = \"k\"\n[connection]\nuser = \"lab\"\naddresses = [\"10.9.9.8\"]\nlogin = \"key\"\nidentity = \"{}\"\n", key.display())
}

/// An ssh phone reached by its user's password.
pub fn password_device() -> String {
    "[device]\ncodename = \"p\"\n[connection]\nuser = \"lab\"\naddresses = [\"10.9.9.8\"]\n".into()
}

/// The door run to its end.
pub fn run(s: &Scratch, manifest: &str, args: &[&str], script: &str) -> Ended {
    Door::start(s, manifest, args, script).end()
}

/// A phone's shell on a TCP port: a real `sh` per connection, as a passwordless telnetd would start.
pub fn serve_a_shell() -> u16 {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = l.local_addr().unwrap().port();
    std::thread::spawn(move || {
        for s in l.incoming() {
            let s = s.unwrap();
            let mut sh = Command::new("sh")
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .spawn()
                .unwrap();
            let (mut to_sh, mut from_sh) = (sh.stdin.take().unwrap(), sh.stdout.take().unwrap());
            let mut from_client = s.try_clone().unwrap();
            let mut to_client = s;
            std::thread::spawn(move || {
                let _ = pump(&mut from_client, &mut to_sh);
            });
            std::thread::spawn(move || {
                let _ = pump(&mut from_sh, &mut to_client);
                let _ = sh.wait();
                let _ = to_client.shutdown(std::net::Shutdown::Both);
            });
        }
    });
    port
}

/// Bytes from one end to the other as they come (read and write, never the kernel's splice, which waits for more).
pub fn pump(from: &mut impl Read, to: &mut impl Write) -> std::io::Result<()> {
    let mut buf = [0u8; 4096];
    loop {
        let n = from.read(&mut buf)?;
        if n == 0 {
            return Ok(());
        }
        to.write_all(&buf[..n])?;
        to.flush()?;
    }
}

/// The door while it runs: its standard output read line by line as it comes.
pub struct Door {
    child: Child,
    lines: Receiver<Vec<u8>>,
    err: Arc<Mutex<Vec<u8>>>,
    /// nothing more comes: every program that held standard error has closed it
    err_over: Receiver<()>,
}

/// How the door ended: its status, what was left of its standard output, and its standard error.
pub struct Ended {
    pub code: i32,
    pub out: Vec<u8>,
    pub err: String,
}

impl Door {
    pub fn start(s: &Scratch, manifest: &str, args: &[&str], script: &str) -> Door {
        let path = format!(
            "{}:{}",
            s.0.join("bin").display(),
            std::env::var("PATH").unwrap()
        );
        Door::start_on_path(s, manifest, args, script, &path)
    }

    /// The same, with exactly `path` as the programs the door finds.
    pub fn start_on_path(
        s: &Scratch,
        manifest: &str,
        args: &[&str],
        script: &str,
        path: &str,
    ) -> Door {
        let f = s.0.join("device.toml");
        std::fs::write(&f, manifest).unwrap();
        let mut child = Command::new(env!("CARGO_BIN_EXE_lpoco-lab"))
            .arg("--device")
            .arg(&f)
            .args(args)
            .current_dir(&s.0)
            .env("HOME", s.0.join("home"))
            .env("PATH", path)
            .env_remove("PHONE_PASS")
            .env_remove("XDG_STATE_HOME")
            .env_remove("XDG_CONFIG_HOME")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        // the door may end before it reads its input: a closed pipe is then its answer, not a failure
        let _ = child.stdin.take().unwrap().write_all(script.as_bytes());
        let mut from = BufReader::new(child.stdout.take().unwrap());
        let (tx, lines) = channel();
        std::thread::spawn(move || loop {
            let mut line = Vec::new();
            match from.read_until(b'\n', &mut line) {
                Ok(0) | Err(_) => return,
                Ok(_) => {
                    if tx.send(line).is_err() {
                        return;
                    }
                }
            }
        });
        let err = Arc::new(Mutex::new(Vec::new()));
        let (mut from_err, to_err) = (child.stderr.take().unwrap(), err.clone());
        let (over, err_over) = channel();
        std::thread::spawn(move || {
            let mut buf = [0u8; 4096];
            while let Ok(n @ 1..) = from_err.read(&mut buf) {
                to_err.lock().unwrap().extend_from_slice(&buf[..n]);
            }
            let _ = over.send(());
        });
        Door {
            child,
            lines,
            err,
            err_over,
        }
    }

    /// The next line, or a failed test: the door is ended first, so no script is left waiting.
    pub fn line(&mut self) -> String {
        match self.lines.recv_timeout(PATIENCE) {
            Ok(line) => String::from_utf8_lossy(&line).into_owned(),
            Err(e) => {
                let _ = self.child.kill();
                panic!("no line from the door: {e}; it said: {}", self.said());
            }
        }
    }

    /// What it has said on standard error so far.
    pub fn said(&self) -> String {
        String::from_utf8_lossy(&self.err.lock().unwrap()).into_owned()
    }

    /// The reader of its standard output goes away, and the door is waited for.
    pub fn hang_up(self) -> Ended {
        let Door {
            mut child,
            lines,
            err,
            err_over,
        } = self;
        drop(lines);
        let began = std::time::Instant::now();
        let status = loop {
            if let Some(status) = child.try_wait().unwrap() {
                break status;
            }
            if began.elapsed() > PATIENCE {
                let _ = child.kill();
                panic!("the door did not end");
            }
            std::thread::sleep(Duration::from_millis(20));
        };
        Ended {
            code: status.code().unwrap_or(-1),
            out: Vec::new(),
            err: all_said(&err, &err_over),
        }
    }

    pub fn end(mut self) -> Ended {
        let mut out = Vec::new();
        loop {
            match self.lines.recv_timeout(PATIENCE) {
                Ok(line) => out.extend(line),
                Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
                Err(e) => {
                    let _ = self.child.kill();
                    panic!("the door did not end: {e}; it said: {}", self.said());
                }
            }
        }
        let code = self.child.wait().unwrap().code().unwrap_or(-1);
        let err = all_said(&self.err, &self.err_over);
        Ended { code, out, err }
    }
}

/// Everything that was said on standard error, what a program outliving the door said after it too.
fn all_said(err: &Mutex<Vec<u8>>, over: &Receiver<()>) -> String {
    over.recv_timeout(PATIENCE)
        .expect("something still holds the door's standard error");
    String::from_utf8_lossy(&err.lock().unwrap()).into_owned()
}
