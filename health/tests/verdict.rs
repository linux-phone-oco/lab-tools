//! `lpoco-health verdict` (item health-verdict-command): the latest report of this start, answered by the exit
//! code - 0 healthy, 3 unhealthy, 4 no report of this start yet, 2 the report cannot be read - so that a plan's
//! check reads no words written for people.
//!
//! The fixtures are captured reports, the JSON lines of surya-lab's research surya-bare-root-first-boot:
//! `report-surya-healthy.jsonl` from 2026-12-23-root-timer/health.txt, where the phone's own words were
//! "healthy: 37 pass, 3 in known gaps, 18 not measured, 0 fail"; `report-surya-vm-unhealthy.jsonl` from
//! 2026-12-23-vm-rehearsal/health.txt, "UNHEALTHY: 15 failing of 55". The declarations are
//! `surya-health.env` (GAPS='fingerprint camera-rear camera-front') and `walleye-health.env` (GAPS='').

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const HEALTHY: &str = include_str!("fixtures/report-surya-healthy.jsonl");
const HEALTHY_RUN: &str = "20261223-210618";
const HEALTHY_BOOT: &str = "f5f9f3a1-4db2-4696-a1bb-0d8216ada113";
const UNHEALTHY: &str = include_str!("fixtures/report-surya-vm-unhealthy.jsonl");
const UNHEALTHY_RUN: &str = "20260413-193834";
const UNHEALTHY_BOOT: &str = "27a6227b-aa32-40c7-973d-26be15bf5883";
const SURYA: &str = include_str!("fixtures/surya-health.env");
const WALLEYE: &str = include_str!("fixtures/walleye-health.env");

fn put(root: &Path, rel: &str, text: &str) {
    let p = root.join(rel);
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(&p, text).unwrap();
}

/// A made-up phone in the start `boot`, declared by `env`, with no report yet.
fn phone(name: &str, env: &str, boot: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!("health-verdict-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    put(&root, "etc/lpoco-health/health.env", env);
    put(
        &root,
        "proc/sys/kernel/random/boot_id",
        &format!("{boot}\n"),
    );
    root
}

/// The report as a run leaves it: RUN.jsonl, and latest.jsonl pointing at it.
fn leave(root: &Path, run: &str, report: &str) {
    put(root, &format!("var/lib/lpoco-health/{run}.jsonl"), report);
    let latest = root.join("var/lib/lpoco-health/latest.jsonl");
    let _ = fs::remove_file(&latest);
    std::os::unix::fs::symlink(format!("{run}.jsonl"), latest).unwrap();
}

fn health(root: &Path, command: &str) -> (i32, String, String) {
    let o = Command::new("timeout")
        .arg("60")
        .arg(env!("CARGO_BIN_EXE_lpoco-health"))
        .arg(command)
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
    (
        o.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&o.stdout).into_owned(),
        String::from_utf8_lossy(&o.stderr).into_owned(),
    )
}

#[test]
fn a_healthy_report_exits_0_in_the_phone_s_own_words() {
    let root = phone("healthy", SURYA, HEALTHY_BOOT);
    leave(&root, HEALTHY_RUN, HEALTHY);
    let (code, out, err) = health(&root, "verdict");
    assert_eq!(code, 0, "{out}{err}");
    assert_eq!(
        out,
        "healthy: 37 pass, 3 in known gaps, 18 not measured, 0 fail\n"
    );
}

#[test]
fn an_unhealthy_report_exits_3_and_says_where_its_evidence_is() {
    let root = phone("unhealthy", SURYA, UNHEALTHY_BOOT);
    leave(&root, UNHEALTHY_RUN, UNHEALTHY);
    let (code, out, err) = health(&root, "verdict");
    assert_eq!(code, 3, "{out}{err}");
    assert!(
        out.starts_with("UNHEALTHY: 15 failing of 55 - display-panel/panel-connected"),
        "{out}"
    );
    let evidence = root.join(format!("var/lib/lpoco-health/{UNHEALTHY_RUN}.evidence"));
    assert!(
        out.ends_with(&format!("; evidence in {}\n", evidence.display())),
        "{out}"
    );
}

#[test]
fn the_known_gaps_are_the_declaration_s() {
    // the same report, on a phone that declares no gap: its three failing readers and sensors are ill health
    let root = phone("gaps", WALLEYE, HEALTHY_BOOT);
    leave(&root, HEALTHY_RUN, HEALTHY);
    let (code, out, _) = health(&root, "verdict");
    assert_eq!(code, 3, "{out}");
    assert!(out.starts_with("UNHEALTHY: 3 failing of 58 - "), "{out}");
}

#[test]
fn no_report_yet_exits_4() {
    let (code, out, err) = health(&phone("none", SURYA, HEALTHY_BOOT), "verdict");
    assert_eq!(code, 4, "{out}{err}");
    assert_eq!(out, "no report of this start yet\n");
}

#[test]
fn a_report_of_an_earlier_start_is_no_report_of_this_one() {
    let root = phone("earlier", SURYA, UNHEALTHY_BOOT);
    leave(&root, HEALTHY_RUN, HEALTHY);
    let (code, out, err) = health(&root, "verdict");
    assert_eq!(code, 4, "{out}{err}");
    assert!(out.contains(HEALTHY_RUN), "{out}");
}

#[test]
fn a_report_with_no_line_is_none() {
    let root = phone("empty", SURYA, HEALTHY_BOOT);
    leave(&root, HEALTHY_RUN, "");
    assert_eq!(health(&root, "verdict").0, 4);
}

#[test]
fn a_report_cut_short_is_neither_healthy_nor_unhealthy() {
    let root = phone("cut", SURYA, HEALTHY_BOOT);
    leave(&root, HEALTHY_RUN, &HEALTHY[..HEALTHY.len() - 40]);
    let (code, out, err) = health(&root, "verdict");
    assert_eq!(code, 2, "{out}{err}");
    assert!(err.contains("latest.jsonl"), "{err}");
}

#[test]
fn a_start_nobody_can_name_is_neither() {
    let root = phone("noboot", SURYA, HEALTHY_BOOT);
    leave(&root, HEALTHY_RUN, HEALTHY);
    fs::remove_file(root.join("proc/sys/kernel/random/boot_id")).unwrap();
    assert_eq!(health(&root, "verdict").0, 2);
}

#[test]
fn an_outcome_no_run_writes_is_not_counted_healthy() {
    let root = phone("outcome", SURYA, HEALTHY_BOOT);
    let report = HEALTHY.replacen("\"outcome\":\"pass\"", "\"outcome\":\"broke\"", 1);
    leave(&root, HEALTHY_RUN, &report);
    let (code, out, err) = health(&root, "verdict");
    assert_eq!(code, 2, "{out}{err}");
}

#[test]
fn a_declaration_that_cannot_be_read_names_no_gaps_of_none() {
    let root = phone("env", SURYA, HEALTHY_BOOT);
    leave(&root, HEALTHY_RUN, HEALTHY);
    // a folder where the file belongs: there, and unreadable
    let env = root.join("etc/lpoco-health/health.env");
    fs::remove_file(&env).unwrap();
    fs::create_dir(&env).unwrap();
    let (code, out, err) = health(&root, "verdict");
    assert_eq!(code, 2, "{out}{err}");
    assert!(err.contains("health.env"), "{err}");
}

/// A program of the made-up phone, ahead of the lab machine's own.
fn program(root: &Path, name: &str, script: &str) {
    let rel = format!("bin/{name}");
    put(root, &rel, &format!("#!/bin/sh\n{script}\n"));
    assert!(Command::new("chmod")
        .arg("755")
        .arg(root.join(rel))
        .status()
        .unwrap()
        .success());
}

/// The two halves meet: what a run writes, `verdict` reads - and not before the run has kept its evidence,
/// since an unhealthy answer may end a try and restart the phone at once.
#[test]
fn what_a_run_found_is_what_verdict_answers() {
    for (name, outcome, ran, answered) in [("pass", "pass", 0, 0), ("fail", "fail", 1, 3)] {
        let root = phone(&format!("run-{name}"), SURYA, HEALTHY_BOOT);
        put(
            &root,
            "usr/lib/lpoco-health/checks/base/10-made-up.sh",
            &format!("echo '{outcome} made-up kernel here'\n"),
        );
        program(&root, "logger", "exit 0");
        program(
            &root,
            "journalctl",
            "test -e \"$LPOCO_HEALTH_ROOT/var/lib/lpoco-health/latest.jsonl\" && : > \"$LPOCO_HEALTH_ROOT/answered-early\"\nexit 0",
        );
        program(&root, "systemctl", "exit 1");
        let (code, _, err) = health(&root, "run");
        assert_eq!(code, ran, "{err}");
        assert!(
            !root.join("answered-early").exists(),
            "the report was answerable before its evidence was kept"
        );
        let (code, out, err) = health(&root, "verdict");
        assert_eq!(code, answered, "{out}{err}");
    }
}
