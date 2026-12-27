//! The proof of item outside-login-check: `lpoco lab phone outside-login` reads from the lab machine what a phone's
//! sshd offers an outside login, against a real sshd on this machine. A key-only sshd offers `publickey` alone, so a
//! password and keyboard-interactive are refused, and the lab's key logs in; an sshd that offers passwords is a fail.
//!
//! Where each expected value comes from: the ways offered are what OpenSSH's own client printed against these sshd
//! configurations (`Permission denied (publickey).` and `Permission denied (publickey,password,keyboard-interactive).`,
//! OpenSSH 10.6, 2026-12-24); the words of the two lines are the health suite's contract (test, component, outcome,
//! detail), read here by the fields it names.
//!
//! The sshd runs as the test's own user on a free port of 127.0.0.1, under `timeout` so that it ends by itself; an
//! `ssh` first on PATH gives the real one that port, as device.toml names none.

use serde_json::Value;
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

struct Scratch(PathBuf);
impl Scratch {
    fn new(name: &str) -> Scratch {
        let d = std::env::temp_dir().join(format!("lpoco-outside-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("home")).unwrap();
        std::fs::create_dir_all(d.join("bin")).unwrap();
        let s = Scratch(d);
        for key in ["host", "lab", "other"] {
            keygen(&s.0.join(key));
        }
        s
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn keygen(file: &Path) {
    let ok = Command::new("ssh-keygen")
        .args(["-q", "-t", "ed25519", "-N", "", "-f"])
        .arg(file)
        .status()
        .expect("ssh-keygen runs")
        .success();
    assert!(ok, "ssh-keygen");
}

/// The program's absolute path (sshd wants one), as PATH finds it.
fn program(name: &str) -> PathBuf {
    std::env::split_paths(&std::env::var_os("PATH").unwrap())
        .map(|d| d.join(name))
        .find(|p| p.is_file())
        .unwrap_or_else(|| panic!("needs {name} on PATH: install OpenSSH's server and client"))
}

fn free_port() -> u16 {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    l.local_addr().unwrap().port()
}

/// A real sshd that authorizes the public key of `authorized`, with `lines` added to its configuration.
struct Sshd(Child);
impl Sshd {
    fn start(s: &Scratch, port: u16, authorized: &str, lines: &str) -> Sshd {
        let at = s.0.display();
        let config = s.0.join("sshd_config");
        std::fs::write(
            &config,
            format!(
                "ListenAddress 127.0.0.1\nHostKey {at}/host\nAuthorizedKeysFile {at}/{authorized}.pub\n\
                 PidFile none\nStrictModes no\nUsePAM no\n{lines}"
            ),
        )
        .unwrap();
        let sshd = program("sshd");
        let child = Command::new("timeout")
            .args(["-k", "5s", "60s"])
            .arg(sshd)
            .args(["-D", "-e", "-p", &port.to_string(), "-f"])
            .arg(&config)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("sshd starts");
        let sshd = Sshd(child);
        for _ in 0..100 {
            if TcpStream::connect(("127.0.0.1", port)).is_ok() {
                return sshd;
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        panic!("sshd does not listen on {port}");
    }
}
impl Drop for Sshd {
    fn drop(&mut self) {
        // TERM, which timeout passes on to sshd; SIGKILL would leave sshd running until timeout's own end
        let _ = Command::new("kill").arg(self.0.id().to_string()).status();
        let _ = self.0.wait();
    }
}

const KEY_ONLY: &str = "PasswordAuthentication no\nKbdInteractiveAuthentication no\n";
const PASSWORDS: &str = "PasswordAuthentication yes\nKbdInteractiveAuthentication yes\n";

/// `lpoco-lab phone outside-login` for a phone at 127.0.0.1 whose sshd is on `port`: status, standard output's lines
/// as JSON, standard error.
fn outside_login(s: &Scratch, port: u16, connection: &str) -> (i32, Vec<Value>, String) {
    let shim = s.0.join("bin/ssh");
    let ssh = program("ssh");
    std::fs::write(
        &shim,
        format!("#!/bin/sh\nexec {} -p {port} \"$@\"\n", ssh.display()),
    )
    .unwrap();
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(&shim, std::fs::Permissions::from_mode(0o755)).unwrap();
    let manifest = s.0.join("device.toml");
    std::fs::write(
        &manifest,
        format!("[device]\ncodename = \"test-phone\"\n\n[connection]\n{connection}"),
    )
    .unwrap();
    let path = format!(
        "{}:{}",
        s.0.join("bin").display(),
        std::env::var("PATH").unwrap()
    );
    let out = Command::new(env!("CARGO_BIN_EXE_lpoco-lab"))
        .arg("--device")
        .arg(&manifest)
        .args(["phone", "outside-login"])
        .current_dir(&s.0)
        .env("HOME", s.0.join("home"))
        .env("PATH", path)
        .env_remove("PHONE_PASS")
        .env_remove("XDG_STATE_HOME")
        .env_remove("XDG_CONFIG_HOME")
        .env_remove("SSH_AUTH_SOCK")
        .stdin(Stdio::null())
        .output()
        .unwrap();
    let lines = String::from_utf8_lossy(&out.stdout)
        .lines()
        .map(|l| serde_json::from_str(l).unwrap_or_else(|e| panic!("{l:?} is no JSON: {e}")))
        .collect();
    (
        out.status.code().unwrap_or(-1),
        lines,
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

/// A connection by ssh as this user with the key `key`.
fn by_key(s: &Scratch, key: &str) -> String {
    let id = Command::new("id").arg("-un").output().expect("id runs");
    let user = String::from_utf8(id.stdout).unwrap();
    format!(
        "user = \"{}\"\naddresses = [\"127.0.0.1\"]\nlogin = \"key\"\nidentity = \"{}/{key}\"\n",
        user.trim(),
        s.0.display()
    )
}

/// The outcome and detail of the line of `test`.
fn line<'a>(lines: &'a [Value], test: &str) -> (&'a str, &'a str) {
    let l = lines
        .iter()
        .find(|l| l["test"] == test && l["component"] == "ssh")
        .unwrap_or_else(|| panic!("no line of {test} in {lines:?}"));
    (
        l["outcome"].as_str().unwrap(),
        l["detail"].as_str().unwrap(),
    )
}

#[test]
fn a_key_only_sshd_offers_publickey_alone_and_the_lab_key_logs_in() {
    let s = Scratch::new("key-only");
    let port = free_port();
    let _sshd = Sshd::start(&s, port, "lab", KEY_ONLY);
    let (code, lines, err) = outside_login(&s, port, &by_key(&s, "lab"));
    assert_eq!(code, 0, "{lines:?} {err}");
    let (outcome, detail) = line(&lines, "outside-key-only");
    assert_eq!(outcome, "pass", "{detail}");
    assert!(detail.ends_with("offers: publickey"), "{detail}");
    assert_eq!(line(&lines, "outside-lab-key").0, "pass");
    assert_eq!(lines.len(), 2, "{lines:?}");
}

#[test]
fn an_sshd_offering_passwords_is_a_fail_naming_them() {
    let s = Scratch::new("passwords");
    let port = free_port();
    let _sshd = Sshd::start(&s, port, "lab", PASSWORDS);
    let (code, lines, err) = outside_login(&s, port, &by_key(&s, "lab"));
    assert_eq!(code, 1, "{lines:?} {err}");
    let (outcome, detail) = line(&lines, "outside-key-only");
    assert_eq!(outcome, "fail");
    assert!(
        detail.ends_with("offers: publickey,password,keyboard-interactive"),
        "{detail}"
    );
    assert_eq!(line(&lines, "outside-lab-key").0, "pass");
}

#[test]
fn a_key_the_phone_does_not_authorize_is_a_fail() {
    let s = Scratch::new("other-key");
    let port = free_port();
    let _sshd = Sshd::start(&s, port, "lab", KEY_ONLY);
    let (code, lines, err) = outside_login(&s, port, &by_key(&s, "other"));
    assert_eq!(code, 1, "{lines:?} {err}");
    assert_eq!(line(&lines, "outside-key-only").0, "pass");
    let (outcome, detail) = line(&lines, "outside-lab-key");
    assert_eq!(outcome, "fail");
    assert!(detail.contains("publickey"), "{detail}");
}

/// ssh will not use a private key others can read (ssh(1), FILES): that is not the phone refusing the key.
#[test]
fn a_key_ssh_will_not_use_is_said_with_ssh_s_own_words() {
    use std::os::unix::fs::PermissionsExt;
    let s = Scratch::new("open-key");
    let port = free_port();
    let _sshd = Sshd::start(&s, port, "lab", KEY_ONLY);
    std::fs::set_permissions(s.0.join("lab"), std::fs::Permissions::from_mode(0o644)).unwrap();
    let (code, lines, err) = outside_login(&s, port, &by_key(&s, "lab"));
    assert_eq!(code, 1, "{lines:?} {err}");
    let (outcome, detail) = line(&lines, "outside-lab-key");
    assert_eq!(outcome, "fail");
    assert!(
        detail.contains("did not log in") && detail.contains("private key will be ignored"),
        "{detail}"
    );
}

#[test]
fn a_phone_that_does_not_answer_is_an_error_and_no_line() {
    let s = Scratch::new("silent");
    let port = free_port();
    let (code, lines, err) = outside_login(&s, port, &by_key(&s, "lab"));
    assert_eq!(code, 1, "{lines:?} {err}");
    assert!(lines.is_empty(), "nothing was measured: {lines:?}");
    assert!(
        err.contains("127.0.0.1") && err.contains("Connection refused"),
        "{err}"
    );
}

#[test]
fn a_connection_that_is_not_ssh_is_refused_saying_so() {
    let s = Scratch::new("telnet");
    let telnet =
        "user = \"root\"\naddresses = [\"127.0.0.1\"]\ntransport = \"telnet\"\nshell_port = 23\n";
    let (code, lines, err) = outside_login(&s, free_port(), telnet);
    assert_eq!(code, 1, "{err}");
    assert!(lines.is_empty(), "{lines:?}");
    assert!(err.contains("not ssh"), "{err}");
}
