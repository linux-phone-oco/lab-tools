//! Each report says what its clock rests on (item lpoco-health-report-says-what-its-clock-rests-on): measured,
//! with the source and when, or the floor alone. The runner is run whole against a made-up phone under
//! LPOCO_HEALTH_ROOT, with one made-up check, and its report is read as a filer reads it.
//!
//! Captured values, both from surya-lab's research surya-root-run-timer (2026-12-23): the mark's line is what
//! its start program wrote (health.txt, `clock-measured`: "measured: set from the lab machine at
//! 2026-12-23T21:04:44Z"; the program is procedures/steps/src/root_start.rs `set_clock_marked`), and 1798059884
//! is the second the clock was moved to ("moved by 21950793 s (1776109091 to 1798059884)").

use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, UNIX_EPOCH};

const SURYA_MARK: &str = "set from the lab machine at 2026-12-23T21:04:44Z\n";
const SET: u64 = 1_798_059_884;
const SET_SAID: &str = "2026-12-23T21:04:44Z";

fn put(root: &Path, rel: &str, text: &str) -> PathBuf {
    let p = root.join(rel);
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(&p, text).unwrap();
    p
}

/// A file as somebody left it at `secs` since 1970.
fn put_at(root: &Path, rel: &str, text: &str, secs: u64) {
    let p = put(root, rel, text);
    fs::File::options()
        .write(true)
        .open(p)
        .unwrap()
        .set_modified(UNIX_EPOCH + Duration::from_secs(secs))
        .unwrap();
}

/// A phone with one check that passes, and a `logger` that keeps the lab machine's log out of it.
fn phone(name: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!("health-clock-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    put(
        &root,
        "usr/lib/lpoco-health/checks/base/10-made-up.sh",
        "echo 'pass made-up kernel here'\necho 'pass other kernel here'\n",
    );
    put(&root, "bin/logger", "#!/bin/sh\n");
    assert!(Command::new("chmod")
        .arg("755")
        .arg(root.join("bin/logger"))
        .status()
        .unwrap()
        .success());
    root
}

/// Runs the suite on the made-up phone; every line of the latest report.
fn report(root: &Path) -> Vec<Value> {
    let o = Command::new("timeout")
        .arg("60")
        .arg(env!("CARGO_BIN_EXE_lpoco-health"))
        .arg("run")
        .env("LPOCO_HEALTH_ROOT", root)
        .env(
            "PATH",
            format!(
                "{}:{}",
                root.join("bin").display(),
                std::env::var("PATH").unwrap()
            ),
        )
        .output()
        .unwrap();
    assert_eq!(
        o.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&o.stderr)
    );
    let rows: Vec<Value> = fs::read_to_string(root.join("var/lib/lpoco-health/latest.jsonl"))
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    assert_eq!(rows.len(), 2);
    rows
}

/// What a filer that orders runs by date takes of a line: the date, and what that date rests on.
fn filed(row: &Value) -> (bool, &str) {
    assert!(
        row["at"].as_str().is_some_and(|at| at.ends_with('Z')),
        "{row}"
    );
    (
        row["clock"] == "measured",
        row["clock"].as_str().unwrap_or("not said"),
    )
}

fn every_line_says_measured(rows: &[Value], source: &str, set_at: &str) {
    for row in rows {
        assert_eq!(filed(row), (true, "measured"), "{row}");
        assert_eq!(row["clock_source"], source, "{row}");
        assert_eq!(row["clock_set_at"], set_at, "{row}");
    }
}

fn every_line_says_floor(rows: &[Value]) {
    for row in rows {
        assert_eq!(filed(row), (false, "floor"), "{row}");
        assert!(row.get("clock_source").is_none(), "{row}");
        assert!(row.get("clock_set_at").is_none(), "{row}");
    }
}

#[test]
fn with_the_mark_of_a_set_clock_every_line_says_measured_by_whom_and_when() {
    let root = phone("mark");
    put_at(&root, "run/clock-measured", SURYA_MARK, SET);
    every_line_says_measured(&report(&root), SURYA_MARK.trim_end(), SET_SAID);
}

#[test]
fn with_timesyncd_s_synchronized_every_line_says_so() {
    let root = phone("timesync");
    put_at(&root, "run/systemd/timesync/synchronized", "", SET);
    every_line_says_measured(&report(&root), "systemd-timesyncd", SET_SAID);
}

#[test]
fn with_neither_every_line_says_floor() {
    every_line_says_floor(&report(&phone("floor")));
}

#[test]
fn a_mark_that_names_no_source_is_no_mark() {
    let root = phone("empty");
    put(&root, "run/clock-measured", "\n");
    every_line_says_floor(&report(&root));
}

#[test]
fn the_mark_is_said_before_timesyncd() {
    let root = phone("both");
    put_at(&root, "run/clock-measured", SURYA_MARK, SET);
    put_at(&root, "run/systemd/timesync/synchronized", "", SET + 60);
    every_line_says_measured(&report(&root), SURYA_MARK.trim_end(), SET_SAID);
}
