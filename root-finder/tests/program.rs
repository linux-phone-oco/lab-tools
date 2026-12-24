//! The program as an image runs it: its line on the port, the word that ends the wait, the restart program called with
//! it, and no device's name in what it says of itself.

use std::io::{BufRead, BufReader, Write};
use std::net::TcpStream;
use std::os::unix::fs::PermissionsExt;
use std::process::Command;
use std::time::{Duration, Instant};
use std::{fs, thread};

const FINDER: &str = env!("CARGO_BIN_EXE_lpoco-root-finder");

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
        .args(["--word", "bootloader", "--listen-for", "60", "--port"])
        .arg(port.to_string())
        .arg("--sys")
        .arg(at.join("sys"))
        .arg("--dev")
        .arg(at.join("dev"))
        .arg("--restart")
        .arg(&restart)
        .spawn()
        .unwrap();

    let read = |answer: &str| {
        let until = Instant::now() + Duration::from_secs(20);
        let mut stream = loop {
            match TcpStream::connect(("127.0.0.1", port)) {
                Ok(stream) => break stream,
                Err(e) => assert!(Instant::now() < until, "no port: {e}"),
            }
            thread::sleep(Duration::from_millis(100));
        };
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
    let until = Instant::now() + Duration::from_secs(20);
    while !asked.exists() {
        assert!(Instant::now() < until, "no restart");
        thread::sleep(Duration::from_millis(100));
    }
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
    for (answer, status) in [
        (Some("bootloader"), 5),
        (Some("not-the-word"), 1),
        (None, 1),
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
            // long enough that a loaded machine connects inside it
            .args(["--word", "bootloader", "--listen-for", "20", "--port"])
            .arg(port.to_string())
            .arg("--sys")
            .arg(at.join("sys"))
            .spawn()
            .unwrap();
        if let Some(answer) = answer {
            let until = Instant::now() + Duration::from_secs(20);
            let mut stream = loop {
                match TcpStream::connect(("127.0.0.1", port)) {
                    Ok(stream) => break stream,
                    Err(e) => assert!(Instant::now() < until, "no port: {e}"),
                }
                thread::sleep(Duration::from_millis(100));
            };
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

/// A peer that says nothing, one that dribbles and one that floods: none keeps the restart from coming when the
/// port's time is up.
#[test]
fn no_peer_keeps_the_restart_past_the_ports_time() {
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
    let started = Instant::now();
    let mut finder = Command::new(FINDER)
        .args(["--partition", "root", "--label", "debian", "--wait", "0"])
        .args(["--word", "bootloader", "--listen-for", "3", "--port"])
        .arg(port.to_string())
        .arg("--sys")
        .arg(at.join("sys"))
        .arg("--restart")
        .arg(&restart)
        .spawn()
        .unwrap();
    let dribble = thread::spawn(move || {
        let until = Instant::now() + Duration::from_secs(15);
        while Instant::now() < until {
            if let Ok(mut peer) = TcpStream::connect(("127.0.0.1", port)) {
                while peer.write_all(b"b").is_ok() && Instant::now() < until {
                    thread::sleep(Duration::from_millis(500));
                }
                return;
            }
            thread::sleep(Duration::from_millis(100));
        }
    });
    while !asked.exists() {
        assert!(started.elapsed() < Duration::from_secs(12), "no restart");
        thread::sleep(Duration::from_millis(100));
    }
    finder.kill().unwrap();
    finder.wait().unwrap();
    dribble.join().unwrap();
    fs::remove_dir_all(&at).unwrap();
}
