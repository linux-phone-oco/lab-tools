//! The phone is reached by the transport its device.toml declares (decision
//! 2026-11-19-phone-reached-by-its-declared-transport): telnet to its shell with no password, adb by its serial,
//! ssh as before; the suite says "not applicable" where there is no login, and asks for no password.

use std::io::Write;
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

struct Scratch(PathBuf);
impl Scratch {
    fn new(name: &str) -> Scratch {
        let d = std::env::temp_dir().join(format!("lpoco-transport-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("home")).unwrap();
        std::fs::create_dir_all(d.join("bin")).unwrap();
        Scratch(d)
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// A phone's shell on a TCP port: a real `sh` per connection, as a passwordless telnetd would start.
fn serve_a_shell() -> u16 {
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

fn run(s: &Scratch, manifest: &str, args: &[&str], stdin: &str) -> (i32, String, String) {
    let (code, out, err) = run_as_bytes(s, manifest, args, stdin);
    (code, String::from_utf8_lossy(&out).into_owned(), err)
}

/// The same, with standard output as the bytes that came out of the pipe.
fn run_as_bytes(s: &Scratch, manifest: &str, args: &[&str], stdin: &str) -> (i32, Vec<u8>, String) {
    let f = s.0.join("device.toml");
    std::fs::write(&f, manifest).unwrap();
    let path = format!(
        "{}:{}",
        s.0.join("bin").display(),
        std::env::var("PATH").unwrap()
    );
    let mut c = Command::new(env!("CARGO_BIN_EXE_lpoco-lab"))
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
    // the binary may refuse and exit before it reads its input: a closed pipe is then its answer, not a failure
    let _ = c.stdin.take().unwrap().write_all(stdin.as_bytes());
    let o = c.wait_with_output().unwrap();
    (
        o.status.code().unwrap_or(-1),
        o.stdout,
        String::from_utf8_lossy(&o.stderr).into_owned(),
    )
}

/// What a stand-in ssh or sshpass ends with: the remote command, run here as the phone would run it.
const SSH_RUNS_IT: &str = "for last; do :; done\nexec sh -c \"$last\"";
/// The same for adb, whose `shell` with no command runs its standard input.
const ADB_RUNS_IT: &str = "[ $# -le 3 ] && exec sh -s\nexec sh -c \"$4\"";

fn telnet_device(port: u16) -> String {
    format!("[device]\ncodename = \"t\"\n[connection]\ntransport = \"telnet\"\nlogin = \"none\"\nuser = \"root\"\naddresses = [\"127.0.0.1\"]\nshell_address = \"127.0.0.1\"\nshell_port = {port}\n")
}

fn stand_in(dir: &Path, name: &str, body: &str) {
    use std::os::unix::fs::PermissionsExt;
    let f = dir.join("bin").join(name);
    std::fs::write(&f, format!("#!/bin/sh\n{body}\n")).unwrap();
    std::fs::set_permissions(&f, std::fs::Permissions::from_mode(0o755)).unwrap();
}

#[test]
fn a_telnet_phone_runs_the_script_at_its_shell_address_and_port_with_no_password() {
    let s = Scratch::new("telnet");
    let port = serve_a_shell();
    let (code, out, err) = run(
        &s,
        &telnet_device(port),
        &["phone", "sh"],
        "echo hello\necho there\n",
    );
    assert_eq!((code, out.as_str()), (0, "hello\nthere\n"), "{err}");
    let (code, out, _) = run(
        &s,
        &telnet_device(port),
        &["phone", "sh"],
        "echo before\nfalse\n",
    );
    assert_eq!(
        (code, out.as_str()),
        (1, "before\n"),
        "the phone's failure is the command's"
    );
    let (code, out, err) = run(&s, &telnet_device(port), &["phone", "root"], "echo root\n");
    assert_eq!(
        (code, out.as_str()),
        (0, "root\n"),
        "no sudo, no password on a shell with no login: {err}"
    );
}

#[test]
fn the_suite_says_not_applicable_where_the_device_has_no_login_and_asks_no_password() {
    let s = Scratch::new("suite");
    let port = serve_a_shell();
    let (code, out, err) = run(&s, &telnet_device(port), &["suite", "latest"], "");
    assert_eq!(code, 0, "{err}");
    assert!(
        out.contains("not applicable: device.toml declares no login"),
        "{out}"
    );
    assert!(!err.contains("password"), "no password was asked: {err}");
    let (code, out, _) = run(&s, &telnet_device(port), &["suite", "run"], "");
    assert_ne!(code, 0, "a suite that did not run is not a pass");
    assert!(out.contains("not applicable"), "{out}");
}

#[test]
fn an_adb_phone_runs_through_adb_dash_s_its_serial_shell() {
    let s = Scratch::new("adb");
    let calls = s.0.join("calls");
    stand_in(
        &s.0,
        "adb",
        &format!(
            "printf '%s\\n' \"$*\" >> {}\n{ADB_RUNS_IT}",
            calls.display()
        ),
    );
    let manifest = "[device]\ncodename = \"a\"\n[connection]\ntransport = \"adb\"\nuser = \"root\"\naddresses = []\n[fastboot]\nserial = \"SER1\"\n";
    let (code, out, err) = run(&s, manifest, &["phone", "sh"], "echo via-adb\n");
    assert_eq!((code, out.as_str()), (0, "via-adb\n"), "{err}");
    let said = std::fs::read_to_string(&calls).unwrap();
    assert!(said.lines().all(|l| l.starts_with("-s SER1 ")), "{said}");
}

#[test]
fn an_adb_phone_with_no_serial_anywhere_is_refused_in_words() {
    let s = Scratch::new("adb-noserial");
    let manifest = "[device]\ncodename = \"a\"\n[connection]\ntransport = \"adb\"\nuser = \"root\"\naddresses = []\n";
    let (code, _, err) = run(&s, manifest, &["phone", "sh"], "true\n");
    assert_ne!(code, 0);
    assert!(err.contains("serial"), "{err}");
}

/// Bytes from one end to the other as they come (read and write, never the kernel's splice, which waits for more).
fn pump(from: &mut impl std::io::Read, to: &mut impl Write) -> std::io::Result<()> {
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

#[test]
fn an_ssh_phone_is_reached_as_before_through_sshpass_with_its_password() {
    let s = Scratch::new("ssh");
    let calls = s.0.join("calls");
    stand_in(
        &s.0,
        "sshpass",
        &format!(
            "printf '%s\\n' \"$SSHPASS $*\" >> {}\ncase \"$*\" in *' true') exit 0;; esac\n{SSH_RUNS_IT}",
            calls.display()
        ),
    );
    let manifest =
        "[device]\ncodename = \"s\"\n[connection]\nuser = \"me\"\naddresses = [\"10.9.9.9\"]\n";
    let with_pass = |script: &str| {
        std::fs::write(s.0.join("device.toml"), manifest).unwrap();
        let mut c = Command::new(env!("CARGO_BIN_EXE_lpoco-lab"))
            .args(["--device"])
            .arg(s.0.join("device.toml"))
            .args(["phone", "sh"])
            .env("HOME", s.0.join("home"))
            .env(
                "PATH",
                format!(
                    "{}:{}",
                    s.0.join("bin").display(),
                    std::env::var("PATH").unwrap()
                ),
            )
            .env("PHONE_PASS", "pw1")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        c.stdin
            .take()
            .unwrap()
            .write_all(script.as_bytes())
            .unwrap();
        c.wait_with_output().unwrap()
    };
    let o = with_pass("echo over-ssh\n");
    assert_eq!(
        String::from_utf8_lossy(&o.stdout),
        "over-ssh\n",
        "{}",
        String::from_utf8_lossy(&o.stderr)
    );
    let said = std::fs::read_to_string(&calls).unwrap();
    assert!(
        said.lines()
            .all(|l| l.starts_with("pw1 -e ssh") && l.contains("me@10.9.9.9")),
        "{said}"
    );
}

#[test]
fn a_script_that_ends_the_telnet_shell_is_an_error_saying_so_never_a_pass() {
    let s = Scratch::new("exit");
    let port = serve_a_shell();
    let (code, out, err) = run(
        &s,
        &telnet_device(port),
        &["phone", "sh"],
        "echo partial\nexit 0\n",
    );
    assert_ne!(code, 0, "{out}");
    assert_eq!(out, "partial\n", "passed on as it came");
    assert!(err.contains("end marker"), "{err}");
}

#[test]
fn test_and_health_say_not_applicable_where_the_device_has_no_login_and_are_not_a_pass() {
    let s = Scratch::new("test-health");
    let port = serve_a_shell();
    for args in [&["test"][..], &["health"][..]] {
        let (code, out, err) = run(&s, &telnet_device(port), args, "");
        assert_eq!(
            code, 2,
            "{args:?}: a suite that did not run is not a pass: {err}"
        );
        assert!(
            out.contains("not applicable: device.toml declares no login"),
            "{args:?}: {out}"
        );
        assert!(
            !err.contains("password"),
            "{args:?}: no password was asked: {err}"
        );
    }
}

#[test]
fn the_watch_of_a_device_with_no_login_says_so_and_ends_instead_of_asking_after_a_suite_every_minute(
) {
    let s = Scratch::new("watch");
    let port = serve_a_shell();
    let (code, out, err) = run(&s, &telnet_device(port), &["watch"], "");
    assert_eq!(code, 0, "nothing to watch is not a failure: {err}");
    assert!(
        out.contains("not applicable: device.toml declares no login"),
        "{out}"
    );
    assert!(!out.contains("suite is not on the phone"), "{out}");
}

fn key_device(identity: &Path) -> String {
    key_device_as(identity, "root")
}

fn key_device_as(identity: &Path, user: &str) -> String {
    format!("[device]\ncodename = \"k\"\n[connection]\nlogin = \"key\"\nidentity = \"{}\"\nuser = \"{user}\"\naddresses = [\"10.9.9.8\"]\n", identity.display())
}

fn write_key(s: &Scratch, mode: u32) -> PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let k = s.0.join("id_test");
    std::fs::write(&k, "not a real key\n").unwrap();
    std::fs::set_permissions(&k, std::fs::Permissions::from_mode(mode)).unwrap();
    k
}

#[test]
fn a_key_phone_is_reached_by_ssh_dash_i_its_identity_with_no_password_asked() {
    let s = Scratch::new("key");
    let calls = s.0.join("calls");
    stand_in(
        &s.0,
        "ssh",
        &format!(
            "printf '%s\\n' \"$*\" >> {}\ncase \"$*\" in *' true') exit 0;; esac\n{SSH_RUNS_IT}",
            calls.display()
        ),
    );
    stand_in(&s.0, "sshpass", "echo sshpass was used >&2; exit 9");
    let key = write_key(&s, 0o600);
    for verb in ["sh", "root"] {
        let (code, out, err) = run(&s, &key_device(&key), &["phone", verb], "echo over-key\n");
        assert_eq!((code, out.as_str()), (0, "over-key\n"), "{verb}: {err}");
        assert!(
            !err.contains("sshpass") && !err.contains("password"),
            "{err}"
        );
    }
    let said = std::fs::read_to_string(&calls).unwrap();
    let id = format!("-i {} -o IdentitiesOnly=yes", key.display());
    assert!(
        said.lines().all(|l| l.contains(&id)
            && l.contains("-o BatchMode=yes")
            && l.contains("root@10.9.9.8")),
        "{said}"
    );
}

#[test]
fn a_missing_or_world_readable_identity_is_refused_naming_the_path() {
    let s = Scratch::new("key-refused");
    stand_in(&s.0, "ssh", "exit 0");
    let missing = s.0.join("no_such_key");
    let (code, _, err) = run(&s, &key_device(&missing), &["phone", "sh"], "true\n");
    assert_ne!(code, 0);
    assert!(err.contains(&missing.display().to_string()), "{err}");
    let open = write_key(&s, 0o644);
    let (code, _, err) = run(&s, &key_device(&open), &["phone", "sh"], "true\n");
    assert_ne!(code, 0);
    assert!(
        err.contains(&open.display().to_string()) && err.contains("600"),
        "{err}"
    );
}

#[test]
fn a_key_phone_has_the_suite_and_asks_no_password() {
    let s = Scratch::new("key-suite");
    stand_in(&s.0, "ssh", "exit 1");
    let key = write_key(&s, 0o600);
    let (_, out, err) = run(&s, &key_device(&key), &["suite", "latest"], "");
    assert!(
        !out.contains("not applicable"),
        "a key login has a suite: {out}"
    );
    assert!(!err.contains("PHONE_PASS"), "no password was asked: {err}");
}

#[test]
fn root_over_a_key_is_the_login_itself_for_root_and_sudo_dash_n_for_another_user() {
    let s = Scratch::new("key-root");
    let calls = s.0.join("calls");
    stand_in(
        &s.0,
        "ssh",
        &format!(
            "printf '%s\\n' \"$*\" >> {}\ncase \"$*\" in *' true') exit 0;; esac\n{SSH_RUNS_IT}",
            calls.display()
        ),
    );
    stand_in(&s.0, "sudo", "[ \"$1\" = -n ] && shift\nexec \"$@\"");
    let key = write_key(&s, 0o600);
    let (code, _, err) = run(&s, &key_device(&key), &["phone", "root"], "true\n");
    assert_eq!(code, 0, "{err}");
    let said = std::fs::read_to_string(&calls).unwrap();
    assert!(!said.contains("sudo") && said.contains(" sh -s"), "{said}");
    std::fs::remove_file(&calls).unwrap();
    let (code, _, err) = run(
        &s,
        &key_device_as(&key, "lab"),
        &["phone", "root"],
        "true\n",
    );
    assert_eq!(code, 0, "{err}");
    let said = std::fs::read_to_string(&calls).unwrap();
    assert!(
        said.contains("lab@10.9.9.8") && said.contains("sudo -n sh -s"),
        "{said}"
    );
}

/// walleye's shape: telnet for its test images by default, adb for its stock Android by name.
fn two_systems(port: u16) -> String {
    format!(
        "{}[connections.android]\ntransport = \"adb\"\nuser = \"shell\"\naddresses = []\n[fastboot]\nserial = \"SER2\"\n",
        telnet_device(port)
    )
}

#[test]
fn phone_root_on_a_named_adb_connection_runs_adb_shell_su_dash_c_and_the_default_stays_telnet() {
    let s = Scratch::new("named-adb");
    let calls = s.0.join("calls");
    stand_in(
        &s.0,
        "adb",
        &format!(
            "printf '%s\\n' \"$*\" >> {}\n{ADB_RUNS_IT}",
            calls.display()
        ),
    );
    // `su -c sh`, as Android's su takes it
    stand_in(&s.0, "su", "exec sh -c \"$2\"");
    let port = serve_a_shell();
    let (code, out, err) = run(
        &s,
        &two_systems(port),
        &["phone", "root", "--connection", "android"],
        "echo on-android\n",
    );
    assert_eq!((code, out.as_str()), (0, "on-android\n"), "{err}");
    let said = std::fs::read_to_string(&calls).unwrap();
    assert!(
        said.lines()
            .any(|l| l.starts_with("-s SER2 shell su -c sh;")),
        "root on an adb shell that is not root's goes through su: {said}"
    );
    // no --connection: the default [connection], the telnet shell, adb untouched
    std::fs::remove_file(&calls).unwrap();
    let (code, out, err) = run(
        &s,
        &two_systems(port),
        &["phone", "root"],
        "echo on-telnet\n",
    );
    assert_eq!((code, out.as_str()), (0, "on-telnet\n"), "{err}");
    assert!(!calls.exists(), "the default connection reached adb");
}

#[test]
fn a_connection_the_device_does_not_declare_is_refused_naming_it() {
    let s = Scratch::new("named-undeclared");
    let (code, _, err) = run(
        &s,
        &telnet_device(1),
        &["phone", "root", "--connection", "android"],
        "true\n",
    );
    assert_ne!(code, 0);
    assert!(
        err.contains("android") && err.contains("[connections.android]"),
        "{err}"
    );
}

#[test]
fn a_named_connection_that_does_not_answer_fails_naming_the_connection() {
    let s = Scratch::new("named-silent");
    stand_in(&s.0, "adb", "exit 1");
    let port = serve_a_shell();
    let (code, _, err) = run(
        &s,
        &two_systems(port),
        &["phone", "root", "--connection", "android"],
        "true\n",
    );
    assert_ne!(code, 0);
    assert!(
        err.contains("connection android") && err.contains("does not answer"),
        "{err}"
    );
}

#[test]
fn root_on_a_named_adb_connection_whose_user_is_root_runs_without_su_and_the_default_adb_never_uses_su(
) {
    let s = Scratch::new("named-adb-root");
    let calls = s.0.join("calls");
    stand_in(
        &s.0,
        "adb",
        &format!(
            "printf '%s\\n' \"$*\" >> {}\n{ADB_RUNS_IT}",
            calls.display()
        ),
    );
    let manifest = format!(
        "{}\n",
        two_systems(1).replace("user = \"shell\"", "user = \"root\"")
    );
    let (code, out, err) = run(
        &s,
        &manifest,
        &["phone", "root", "--connection", "android"],
        "echo r\n",
    );
    assert_eq!((code, out.as_str()), (0, "r\n"), "{err}");
    let said = std::fs::read_to_string(&calls).unwrap();
    assert!(!said.contains("su"), "{said}");
    std::fs::remove_file(&calls).unwrap();
    let adb_default = "[device]\ncodename = \"a\"\n[connection]\ntransport = \"adb\"\nuser = \"shell\"\naddresses = []\n[fastboot]\nserial = \"S\"\n";
    let (code, _, err) = run(&s, adb_default, &["phone", "root"], "echo r\n");
    assert_eq!(code, 0, "{err}");
    assert!(!std::fs::read_to_string(&calls).unwrap().contains("su"));
}

#[test]
fn a_named_ssh_connection_with_no_addresses_is_refused_naming_it() {
    let s = Scratch::new("named-ssh-empty");
    let m = format!(
        "{}[connections.b]\nuser = \"u\"\naddresses = []\n",
        telnet_device(1)
    );
    let (code, _, err) = run(&s, &m, &["phone", "find"], "");
    assert_ne!(code, 0);
    assert!(err.contains("connections.b"), "{err}");
}

/// A stand-in adb that logs each call; `root_says` is what `adb root` prints (adb's own wording, as the walleye
/// lab measured it: research row google-walleye-lab 2026-11-26 walleye-android-connection-user-root).
fn logging_adb(s: &Scratch, root_says: &str) -> PathBuf {
    let calls = s.0.join("calls");
    stand_in(
        &s.0,
        "adb",
        &format!(
            "printf '%s\\n' \"$*\" >> {}\n[ \"$3\" = root ] && echo '{root_says}' && exit 0\n[ \"$3\" = wait-for-device ] && exit 0\n{ADB_RUNS_IT}",
            calls.display()
        ),
    );
    calls
}

const ADB_ROOT_USER: &str = "[device]\ncodename = \"a\"\n[connection]\ntransport = \"adb\"\nuser = \"root\"\naddresses = []\n[fastboot]\nserial = \"SER1\"\n";

#[test]
fn an_adb_connection_with_user_root_runs_adb_root_then_waits_once_before_its_commands() {
    let s = Scratch::new("adb-user-root");
    let calls = logging_adb(&s, "restarting adbd as root");
    let (code, out, err) = run(&s, ADB_ROOT_USER, &["phone", "root"], "echo r\n");
    assert_eq!((code, out.as_str()), (0, "r\n"), "{err}");
    let said = std::fs::read_to_string(&calls).unwrap();
    let lines: Vec<&str> = said.lines().collect();
    assert_eq!(
        &lines[..2],
        ["-s SER1 root", "-s SER1 wait-for-device"],
        "{said}"
    );
    assert_eq!(
        lines
            .iter()
            .filter(|l| l.ends_with(" root") || l.ends_with("wait-for-device"))
            .count(),
        2,
        "adb root and the wait once per Phone, though the phone answered and then ran: {said}"
    );
    assert!(
        lines[2..].iter().all(|l| l.starts_with("-s SER1 shell")),
        "{said}"
    );
    assert!(
        !said.contains(" su "),
        "root's adbd runs without su: {said}"
    );
}

#[test]
fn an_adb_phone_whose_adbd_cannot_run_as_root_fails_naming_it() {
    let s = Scratch::new("adb-cannot-root");
    let _ = logging_adb(&s, "adbd cannot run as root in production builds");
    let (code, out, err) = run(&s, ADB_ROOT_USER, &["phone", "root"], "echo r\n");
    assert_ne!(code, 0, "{out}");
    assert!(
        err.contains("adbd cannot run as root")
            && err.contains("SER1")
            && !err.contains("does not answer"),
        "{err}"
    );
}

#[test]
fn an_adb_connection_with_user_shell_never_runs_adb_root() {
    let s = Scratch::new("adb-user-shell");
    let calls = logging_adb(&s, "restarting adbd as root");
    let m = ADB_ROOT_USER.replace("user = \"root\"", "user = \"shell\"");
    let (code, _, err) = run(&s, &m, &["phone", "sh"], "echo s\n");
    assert_eq!(code, 0, "{err}");
    let said = std::fs::read_to_string(&calls).unwrap();
    assert!(
        said.lines().all(|l| l.starts_with("-s SER1 shell")),
        "{said}"
    );
}

#[test]
fn an_adb_root_that_exits_nonzero_fails_naming_adb_root() {
    let s = Scratch::new("adb-root-fails");
    stand_in(
        &s.0,
        "adb",
        "[ \"$3\" = root ] && echo 'error: device offline' && exit 1\nexit 0",
    );
    let (code, out, err) = run(&s, ADB_ROOT_USER, &["phone", "root"], "echo r\n");
    assert_ne!(code, 0, "{out}");
    assert!(
        err.contains("adb root") || err.contains("does not answer"),
        "{err}"
    );
}

/// A phone whose default [connection] has no login (telnet), and whose [connections.root] is ssh by key: walleye's
/// shape (google-walleye-lab #1793). Source: the walleye device.toml's [connections.root] fields (ssh, login = key).
fn two_connections(s: &Scratch, port: u16) -> String {
    let key = s.0.join("id_test");
    std::fs::write(&key, "not a real key\n").unwrap();
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&key, std::fs::Permissions::from_mode(0o600)).unwrap();
    }
    format!(
        "{}[connections.root]\ntransport = \"ssh\"\nlogin = \"key\"\nidentity = \"{}\"\nuser = \"root\"\naddresses = [\"172.16.43.1\"]\n",
        telnet_device(port),
        key.display()
    )
}

#[test]
fn suite_health_and_watch_reach_the_phone_by_the_named_connection() {
    let s = Scratch::new("named");
    let port = serve_a_shell();
    stand_in(
        &s.0,
        "ssh",
        "case \"$*\" in *' true') exit 0;; esac\nexec sh -s",
    );
    stand_in(
        &s.0,
        "lpoco-health",
        "echo \"the report of $1 over the root connection\"",
    );
    let manifest = two_connections(&s, port);
    let (code, out, err) = run(
        &s,
        &manifest,
        &["suite", "latest", "--connection", "root"],
        "",
    );
    assert_eq!(code, 0, "{err}");
    assert!(
        out.contains("the report of latest over the root connection"),
        "the suite read [connections.root], not the default: {out}"
    );
    assert!(!out.contains("not applicable"), "{out}");
    // health and watch go on past the first read (a watch never ends): they are asked what they take
    for command in ["health", "watch"] {
        let (code, out, err) = run(&s, &manifest, &[command, "--help"], "");
        assert!(
            code == 0 && out.contains("--connection <NAME>"),
            "{command}: {out} {err}"
        );
    }
}

#[test]
fn an_unknown_connection_name_is_refused_naming_the_declared_ones() {
    let s = Scratch::new("unknown");
    let port = serve_a_shell();
    let manifest = two_connections(&s, port);
    for args in [&["suite", "latest"][..], &["health"][..], &["watch"][..]] {
        let mut a = args.to_vec();
        a.extend(["--connection", "nope"]);
        let (code, _, err) = run(&s, &manifest, &a, "");
        assert_ne!(code, 0, "{a:?}");
        assert!(
            err.contains("[connections.nope]") && err.contains("declared: root"),
            "{a:?}: {err}"
        );
    }
}

#[test]
fn a_report_that_is_not_text_is_refused_by_name_and_kept_as_it_came() {
    let s = Scratch::new("report-bytes");
    stand_in(
        &s.0,
        "ssh",
        "case \"$*\" in *' true') exit 0;; esac\nexec sh -s",
    );
    // the phone's suite says a byte that is no UTF-8 (0x80) where `suite latest` reads its report
    stand_in(&s.0, "lpoco-health", "printf 'report \\200\\n'");
    let manifest = key_device(&write_key(&s, 0o600));
    let (code, out, err) = run_as_bytes(&s, &manifest, &["suite", "latest"], "");
    assert_ne!(code, 0, "{err}");
    assert!(out.is_empty(), "{out:?}");
    assert!(
        err.contains("`lpoco-health latest`") && err.contains("not text"),
        "{err}"
    );
    std::fs::write(s.0.join("checks.sh"), "printf 'check \\200\\n'\n").unwrap();
    let with_checks = format!("{manifest}[tests]\nchecks = \"checks.sh\"\n");
    let (code, _, err) = run_as_bytes(&s, &with_checks, &["test"], "");
    assert_ne!(code, 0, "{err}");
    assert!(
        err.contains("checks.sh") && err.contains("not text"),
        "{err}"
    );
    let results = s.0.join("home/.local/state/devlab/k/results");
    let kept: Vec<Vec<u8>> = std::fs::read_dir(&results)
        .unwrap_or_else(|e| panic!("{}: {e}: {err}", results.display()))
        .map(|f| std::fs::read(f.unwrap().path()).unwrap())
        .collect();
    assert_eq!(kept, [b"check \x80\n".to_vec()], "as the phone wrote it");
}

/// A script that writes every byte value once, 0x00 to 0xff, in order.
const EVERY_BYTE: &str =
    "i=0\nwhile [ $i -lt 256 ]; do printf \"\\\\$(printf %03o $i)\"; i=$((i+1)); done\n";

/// The sum of those 256 bytes as surya's keeper measured it on the phone, 2026-12-24, with lpoco-lab 0.65.4
/// (on the lab machine they arrived as 512 bytes, 0f1a0d9c...): backlog item phone-output-byte-for-byte.
const EVERY_BYTE_SHA256: &str = "40aff2e9d2d8922e47afd4648e6967497158785fbd1da870e7110266bf944880";

fn sha256(bytes: &[u8]) -> String {
    let mut c = Command::new("sha256sum")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    c.stdin.take().unwrap().write_all(bytes).unwrap();
    let out = c.wait_with_output().unwrap().stdout;
    String::from_utf8(out).unwrap()[..64].to_string()
}

#[test]
fn phone_sh_and_root_pass_the_phones_bytes_on_as_they_are() {
    let s = Scratch::new("bytes");
    stand_in(
        &s.0,
        "ssh",
        &format!("case \"$*\" in *' true') exit 0;; esac\n{SSH_RUNS_IT}"),
    );
    stand_in(&s.0, "adb", ADB_RUNS_IT);
    // root over a key as root is the login's own shell; adb's "shell" user is not root and goes through su
    stand_in(&s.0, "su", "exec sh -c \"$2\"");
    let every_byte: Vec<u8> = (0..=255).collect();
    assert_eq!(sha256(&every_byte), EVERY_BYTE_SHA256);
    let ssh = key_device(&write_key(&s, 0o600));
    let adb = "[device]\ncodename = \"a\"\n[connection]\ntransport = \"adb\"\nuser = \"shell\"\naddresses = []\n[fastboot]\nserial = \"SER1\"\n";
    let port = serve_a_shell();
    let telnet = telnet_device(port);
    for verb in ["sh", "root"] {
        for (transport, manifest) in [("ssh", ssh.as_str()), ("adb", adb)] {
            let (code, out, err) = run_as_bytes(&s, manifest, &["phone", verb], EVERY_BYTE);
            assert_eq!(code, 0, "{transport} {verb}: {err}");
            assert_eq!(
                (out.len(), sha256(&out).as_str()),
                (256, EVERY_BYTE_SHA256),
                "{transport} {verb}"
            );
            assert_eq!(out, every_byte, "{transport} {verb}");
            let failing = format!("{EVERY_BYTE}false\n");
            let (code, out, _) = run_as_bytes(&s, manifest, &["phone", verb], &failing);
            assert_eq!(
                (code, out),
                (1, every_byte.clone()),
                "{transport} {verb}: a script that failed has its bytes passed on too"
            );
        }
        // telnet goes through a tty and its own commands: it carries text only, and never changed bytes as a pass.
        // Lines that are text were passed on as they came; the one that is not, and all after it, are not.
        let (code, out, err) = run_as_bytes(&s, &telnet, &["phone", verb], EVERY_BYTE);
        assert_ne!(code, 0, "telnet {verb}: {err}");
        assert!(
            every_byte.starts_with(&out) && out.len() < 128,
            "telnet {verb}: {} bytes came out",
            out.len()
        );
        assert!(err.contains("not text"), "telnet {verb}: {err}");
        for (transport, manifest) in [
            ("ssh", ssh.as_str()),
            ("adb", adb),
            ("telnet", telnet.as_str()),
        ] {
            let text = "echo hello\necho 'gr\u{fc}\u{df} \u{2713}'\n";
            let (code, out, err) = run_as_bytes(&s, manifest, &["phone", verb], text);
            assert_eq!(
                (code, out),
                (0, "hello\ngr\u{fc}\u{df} \u{2713}\n".as_bytes().to_vec()),
                "{transport} {verb}: {err}"
            );
        }
    }
}
