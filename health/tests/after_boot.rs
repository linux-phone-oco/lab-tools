// SPDX-License-Identifier: MIT OR Apache-2.0
//! `lpoco-health after-boot` (backlog health-openrc-after-boot): under OpenRC there is no timer, so the init script
//! starts this: wait the settle time (LPOCO_HEALTH_SETTLE seconds, 120 as lpoco-health.timer's OnBootSec) and run the
//! runner once. Tested on the host with the runner pointed (LPOCO_HEALTH_RUNNER) at a script that notes each call.
//!
//! Where each expected value comes from: the 120 s settle and its reason (services start and the signal processors load
//! for about a minute and a half) are health/suite/lpoco-health.timer's own comment and OnBootSec; "runs the runner once"
//! is the item's proof line (decision 2026-12-01-bringup-on-the-composed-base, point 3).

use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output};
use std::time::{Duration, Instant};

fn rig(name: &str) -> (PathBuf, PathBuf) {
    let dir = std::env::temp_dir().join(format!("after-boot-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let calls = dir.join("calls");
    let runner = dir.join("runner");
    fs::write(
        &runner,
        format!("#!/bin/sh\necho \"$@\" >> {}\n", calls.display()),
    )
    .unwrap();
    Command::new("chmod")
        .arg("755")
        .arg(&runner)
        .status()
        .unwrap();
    (runner, calls)
}

fn after_boot(settle: Option<&str>, runner: &PathBuf) -> (Output, Duration) {
    let mut c = Command::new("timeout");
    c.arg("30")
        .arg(env!("CARGO_BIN_EXE_lpoco-health"))
        .arg("after-boot")
        .env("LPOCO_HEALTH_RUNNER", runner)
        .env_remove("LPOCO_HEALTH_SETTLE");
    if let Some(s) = settle {
        c.env("LPOCO_HEALTH_SETTLE", s);
    }
    let t = Instant::now();
    let o = c.output().unwrap();
    (o, t.elapsed())
}

#[test]
fn it_waits_the_settle_time_then_runs_the_runner_once() {
    let (runner, calls) = rig("once");
    let (o, took) = after_boot(Some("2"), &runner);
    assert_eq!(
        o.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&o.stderr)
    );
    assert!(took >= Duration::from_secs(2), "waited only {took:?}");
    assert_eq!(fs::read_to_string(calls).unwrap(), "run\n");
}

#[test]
fn the_runner_is_not_run_before_the_settle_time_has_passed() {
    let (runner, calls) = rig("early");
    let mut child = Command::new(env!("CARGO_BIN_EXE_lpoco-health"))
        .arg("after-boot")
        .env("LPOCO_HEALTH_RUNNER", &runner)
        .env("LPOCO_HEALTH_SETTLE", "5")
        .spawn()
        .unwrap();
    std::thread::sleep(Duration::from_millis(1500));
    assert!(!calls.exists(), "ran before it had settled");
    assert!(
        child.try_wait().unwrap().is_none(),
        "it ended instead of waiting"
    );
    child.kill().unwrap();
    child.wait().unwrap();
}

#[test]
fn the_runners_failing_exit_is_the_commands_exit() {
    let (runner, _) = rig("fails");
    fs::write(&runner, "#!/bin/sh\nexit 1\n").unwrap();
    let (o, _) = after_boot(Some("0"), &runner);
    assert_eq!(o.status.code(), Some(1));
}

#[test]
fn the_usage_names_the_settle_variable_and_its_default_of_120() {
    let o = Command::new(env!("CARGO_BIN_EXE_lpoco-health"))
        .arg("--help")
        .output()
        .unwrap();
    let out = String::from_utf8_lossy(&o.stdout);
    assert!(out.contains("LPOCO_HEALTH_SETTLE"), "{out}");
    assert!(out.contains("LPOCO_HEALTH_RUNNER"), "{out}");
    assert!(out.contains("120"), "{out}");
}
