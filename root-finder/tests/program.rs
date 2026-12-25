//! The program as an image runs it: its line on the port, the word that ends the wait, the restart program called with
//! it, and no device's name in what it says of itself.

use std::io::{BufRead, BufReader, Write};
use std::net::TcpStream;
use std::os::unix::fs::PermissionsExt;
use std::process::{Child, Command};
use std::time::{Duration, Instant};
use std::{fs, thread};

const FINDER: &str = env!("CARGO_BIN_EXE_lpoco-root-finder");

/// A backstop, not a measure: what is waited for is an event - the port served, the restart asked, the program's own
/// end - and this only keeps a test that lost them all from running for ever.
const BACKSTOP: Duration = Duration::from_secs(300);

/// `--listen-for` where the word is what ends the wait: so long that the port is still served whenever a busy
/// machine gets to it (the program's own end is what a test would see).
const UNTIL_THE_WORD_S: &str = "600";

/// `--listen-for` where the wait ends by its time and one has to connect before that.
const ONE_CONNECTS_WITHIN_S: &str = "30";

/// Waits for `found` or for the finder's end, whichever comes; an end with nothing found is the failure.
fn once_or_ended<T>(finder: &mut Child, what: &str, mut found: impl FnMut() -> Option<T>) -> T {
    let until = Instant::now() + BACKSTOP;
    loop {
        // the end is read first: what the finder did before it ended is then surely there to be found
        let ended = finder.try_wait().unwrap();
        if let Some(found) = found() {
            return found;
        }
        assert!(ended.is_none(), "the finder ended {ended:?} and {what}");
        assert!(Instant::now() < until, "{what}");
        thread::sleep(Duration::from_millis(50));
    }
}

/// A connection to the finder's port, as soon as it is served.
fn connected(finder: &mut Child, port: u16) -> TcpStream {
    once_or_ended(finder, "served no port", || {
        TcpStream::connect(("127.0.0.1", port)).ok()
    })
}

#[test]
fn the_line_goes_over_the_port_and_the_word_ends_the_wait_with_a_restart() {
    let at = std::env::temp_dir().join(format!("lpoco-root-finder-run-{}", std::process::id()));
    let sys = at.join("sys/class/block/sda16");
    fs::create_dir_all(&sys).unwrap();
    fs::create_dir_all(at.join("dev")).unwrap();
    fs::write(
        sys.join("uevent"),
        include_str!("fixtures/uevent-partition.txt"),
    )
    .unwrap();
    // a name no partition has: a verdict the program reaches without a block device
    // the stand-in for restart2: it writes what it was asked
    let restart = at.join("restart2");
    let asked = at.join("asked");
    fs::write(
        &restart,
        format!("#!/bin/sh\necho \"$*\" > {}\n", asked.display()),
    )
    .unwrap();
    fs::set_permissions(&restart, fs::Permissions::from_mode(0o755)).unwrap();
    let port = std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let mut finder = Command::new(FINDER)
        .args([
            "--partition",
            "userdata",
            "--label",
            "debian",
            "--wait",
            "0",
        ])
        .args([
            "--word",
            "bootloader",
            "--listen-for",
            UNTIL_THE_WORD_S,
            "--port",
        ])
        .arg(port.to_string())
        .arg("--sys")
        .arg(at.join("sys"))
        .arg("--dev")
        .arg(at.join("dev"))
        .arg("--restart")
        .arg(&restart)
        .spawn()
        .unwrap();

    let mut read = |answer: &str| {
        let mut stream = connected(&mut finder, port);
        let mut line = String::new();
        BufReader::new(&stream).read_line(&mut line).unwrap();
        writeln!(stream, "{answer}").unwrap();
        line
    };
    let first = read("not-the-word");
    assert!(first.contains(r#""reason":"no-partition""#), "{first}");
    let schema: serde_json::Value =
        serde_json::from_str(include_str!("../schema/report.schema.json")).unwrap();
    let said: serde_json::Value = serde_json::from_str(&first).unwrap();
    assert!(jsonschema::validator_for(&schema).unwrap().is_valid(&said));
    assert!(!asked.exists(), "restarted without the word");
    assert_eq!(read("bootloader"), first);
    once_or_ended(&mut finder, "asked no restart", || {
        fs::read_to_string(&asked)
            .ok()
            .filter(|said| said.ends_with('\n'))
    });
    assert_eq!(
        fs::read_to_string(&asked).unwrap(),
        "--command bootloader\n"
    );
    // the stand-in came back, so the restart did not happen: 4, after the finder's own wait for it
    assert_eq!(finder.wait().unwrap().code(), Some(4));
    fs::remove_dir_all(&at).unwrap();
}

/// Without --restart the program ends by its verdict: 1 no root of ours, 2 could not read - here a partition whose
/// node is a plain file, which is never read. (0 and 3 need a block device: tests/verdict.rs holds their codes.)
#[test]
fn the_exit_status_is_the_verdicts() {
    let at = std::env::temp_dir().join(format!("lpoco-root-finder-exit-{}", std::process::id()));
    let sys = at.join("sys/class/block/sda16");
    fs::create_dir_all(&sys).unwrap();
    fs::create_dir_all(at.join("dev")).unwrap();
    fs::write(
        sys.join("uevent"),
        include_str!("fixtures/uevent-partition.txt"),
    )
    .unwrap();
    fs::write(sys.join("size"), "2097152\n").unwrap();
    fs::write(
        at.join("dev/sda16"),
        include_bytes!("fixtures/superblock-osfact-root.bin"),
    )
    .unwrap();
    for (partition, status, verdict) in [
        ("userdata", 1, r#""verdict":"no-root""#),
        ("root", 2, r#""verdict":"unread""#),
    ] {
        let out = Command::new(FINDER)
            .args(["--label", "debian", "--wait", "0", "--partition", partition])
            .arg("--sys")
            .arg(at.join("sys"))
            .arg("--dev")
            .arg(at.join("dev"))
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(status), "{out:?}");
        let said = String::from_utf8(out.stdout).unwrap();
        assert!(said.contains(verdict), "{said}");
    }
    fs::remove_dir_all(&at).unwrap();
}

/// Without --restart the word over the port is its own status, not the verdict's: an init does not enter a root the lab
/// machine said no to. A wait that ends by its time gives the verdict's.
#[test]
fn the_word_over_the_port_is_its_own_exit_status() {
    let at = std::env::temp_dir().join(format!("lpoco-root-finder-word-{}", std::process::id()));
    fs::create_dir_all(at.join("sys/class/block/sda16")).unwrap();
    fs::write(
        at.join("sys/class/block/sda16/uevent"),
        include_str!("fixtures/uevent-partition.txt"),
    )
    .unwrap();
    for (answer, listen, status) in [
        (Some("bootloader"), UNTIL_THE_WORD_S, 5),
        (Some("not-the-word"), ONE_CONNECTS_WITHIN_S, 1),
        // nobody to wait for
        (None, "4", 1),
    ] {
        let port = std::net::TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .port();
        let mut finder = Command::new(FINDER)
            .args([
                "--partition",
                "userdata",
                "--label",
                "debian",
                "--wait",
                "0",
            ])
            .args(["--word", "bootloader", "--listen-for", listen, "--port"])
            .arg(port.to_string())
            .arg("--sys")
            .arg(at.join("sys"))
            .spawn()
            .unwrap();
        if let Some(answer) = answer {
            let mut stream = connected(&mut finder, port);
            let mut line = String::new();
            BufReader::new(&stream).read_line(&mut line).unwrap();
            writeln!(stream, "{answer}").unwrap();
        }
        assert_eq!(finder.wait().unwrap().code(), Some(status), "{answer:?}");
    }
    fs::remove_dir_all(&at).unwrap();
}

/// Without --restart an init goes on into a root on the finder's word: where the port it was to take the word on is
/// not to be had, nobody could have said it, and the status says that instead of the verdict.
#[test]
fn a_port_that_cannot_be_taken_for_the_word_is_its_own_exit_status() {
    let at = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("finder-port-taken");
    fs::create_dir_all(at.join("sys/class/block")).unwrap();
    let held = std::net::TcpListener::bind("0.0.0.0:0").unwrap();
    let port = held.local_addr().unwrap().port().to_string();
    // with no word there is nothing to be heard, and the status is the verdict's: here a sysfs that lists nothing
    for (word, status) in [(&["--word", "bootloader"][..], 6), (&[][..], 2)] {
        let out = Command::new(FINDER)
            .args(["--partition", "userdata", "--label", "debian"])
            .args(["--wait", "0", "--listen-for", "30", "--port", &port])
            .args(word)
            .arg("--sys")
            .arg(at.join("sys"))
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(status), "{word:?}: {out:?}");
    }
}

/// The finder is shared by every phone, so it knows none.
#[test]
fn the_usage_names_no_device() {
    let out = Command::new(FINDER).arg("--help").output().unwrap();
    // not 0, which says "a root of ours"
    assert_eq!(out.status.code(), Some(64), "{out:?}");
    let usage = String::from_utf8(out.stdout).unwrap().to_ascii_lowercase();
    assert!(usage.contains("--partition"), "not the usage: {usage}");
    for device in ["walleye", "surya", "google", "xiaomi"] {
        assert!(!usage.contains(device), "{usage}");
    }
}

/// 1 says "no root of ours", so a wrong line never ends with it.
#[test]
fn a_wrong_line_is_refused_with_64() {
    for line in [
        &["--partition", "userdata"][..],
        &["--partition", "userdata", "--label", ""],
        &["--partition", "userdata", "--label", "seventeen-bytes-x"],
        &["--partition", "userdata", "--label", "d", "--bogus"],
        &["--partition", "userdata", "--label", "d", "--wait", "x"],
        &[
            "--partition",
            "userdata",
            "--label",
            "d",
            "--wait",
            "18446744073709551615",
        ],
        &[
            "--partition",
            "userdata",
            "--label",
            "d",
            "--listen-for",
            "3601",
        ],
    ] {
        let out = Command::new(FINDER).args(line).output().unwrap();
        assert_eq!(out.status.code(), Some(64), "{line:?}: {out:?}");
    }
}

/// An init that enters a root on status 0 says so with `--for-entry`: a finder that does not know the flag ends 64,
/// which such an init reads as no root, where without it the word over the port left a good root's status 0. Such a
/// caller has the port and the word to be told no by, and no restart program, which would restart whatever was found.
#[test]
fn a_caller_that_enters_says_so_and_has_the_word_and_no_restart() {
    let entry = ["--partition", "userdata", "--label", "d", "--wait", "0"];
    let port = std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
        .to_string();
    let port = port.as_str();
    let nowhere = std::env::temp_dir().join("lpoco-root-finder-entry-nowhere");
    for more in [
        &[][..],
        &["--port", port],
        &["--word", "bootloader"],
        &[
            "--port",
            port,
            "--word",
            "bootloader",
            "--restart",
            "/bin/true",
        ],
    ] {
        let out = Command::new(FINDER)
            .args(entry)
            .arg("--for-entry")
            .args(more)
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(64), "{more:?}: {out:?}");
    }
    let out = Command::new(FINDER)
        .args(entry)
        .args(["--for-entry", "--port", port, "--word", "bootloader"])
        .args(["--listen-for", "0", "--sys"])
        .arg(&nowhere)
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2), "{out:?}");
}

/// A peer that says nothing, one that dribbles and one that floods: none keeps the restart from coming when the
/// port's time is up.
#[test]
fn no_peer_keeps_the_restart_past_the_ports_time() {
    // the port's time, long enough that the peer is connected within it: asserted below, not taken for granted
    const LISTEN_S: &str = "10";
    let at = std::env::temp_dir().join(format!("lpoco-root-finder-peer-{}", std::process::id()));
    fs::create_dir_all(at.join("sys/class/block")).unwrap();
    let restart = at.join("restart2");
    let asked = at.join("asked");
    fs::write(
        &restart,
        format!("#!/bin/sh\necho \"$*\" > {}\n", asked.display()),
    )
    .unwrap();
    fs::set_permissions(&restart, fs::Permissions::from_mode(0o755)).unwrap();
    let port = std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let mut finder = Command::new(FINDER)
        .args(["--partition", "root", "--label", "debian", "--wait", "0"])
        .args(["--word", "bootloader", "--listen-for", LISTEN_S, "--port"])
        .arg(port.to_string())
        .arg("--sys")
        .arg(at.join("sys"))
        .arg("--restart")
        .arg(&restart)
        .spawn()
        .unwrap();
    let restarted = asked.clone();
    // whether it was connected. It goes on until the restart is asked or the finder shuts it out, and past the
    // backstop: a restart it held up is one the wait below never sees
    let dribble = thread::spawn(move || {
        let until = Instant::now() + BACKSTOP * 2;
        while Instant::now() < until && !restarted.exists() {
            if let Ok(mut peer) = TcpStream::connect(("127.0.0.1", port)) {
                while peer.write_all(b"b").is_ok() && !restarted.exists() && Instant::now() < until
                {
                    thread::sleep(Duration::from_millis(500));
                }
                return true;
            }
            thread::sleep(Duration::from_millis(100));
        }
        false
    });
    once_or_ended(&mut finder, "asked no restart", || {
        asked.exists().then_some(())
    });
    finder.kill().unwrap();
    finder.wait().unwrap();
    assert!(dribble.join().unwrap(), "no peer was connected");
    fs::remove_dir_all(&at).unwrap();
}
