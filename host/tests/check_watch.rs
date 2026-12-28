//! `lpoco host check` says what a watched device's watcher could not do, read from the status the watcher writes
//! (~/.local/state/devlab/DEVICE/watch.json, lpoco_host::watch_status): filing that keeps failing fails the check,
//! a start of a system that is not known is said and fails nothing.
//!
//! The words of the failed filing are the ones devlab-watch@surya-lab logged on 2026-12-28.

use lpoco_host::check_answer::{read_check, Checked};
use lpoco_host::watch_status::{At, Failure, SeenBoot, System, WatchStatus};
use std::path::PathBuf;
use std::process::Command;

const SAID: &str = "tad render refused: tad: 'render' is not a command";

struct Lab(PathBuf);

impl Drop for Lab {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

impl Lab {
    fn new(name: &str) -> Lab {
        let d = std::env::temp_dir().join(format!("lpoco-watch-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let repo = d.join("home/Projects/linux-phone-oco/surya-lab");
        std::fs::create_dir_all(&repo).unwrap();
        std::fs::create_dir_all(d.join("fs")).unwrap();
        std::fs::write(
            repo.join("device.toml"),
            "[device]\ncodename = \"xiaomi-surya\"\n[host]\nwatch = true\n",
        )
        .unwrap();
        std::fs::write(
            d.join("lab.toml"),
            format!("devices = \"{}\"\n", repo.join("device.toml").display()),
        )
        .unwrap();
        Lab(d)
    }

    fn wrote(&self, status: &WatchStatus) {
        status
            .write(&lpoco_host::watch_status::path(
                &self.0.join("home").display().to_string(),
                "xiaomi-surya",
            ))
            .unwrap();
    }

    /// The watcher's lines of `check`.
    fn check(&self) -> Vec<String> {
        let o = Command::new(env!("CARGO_BIN_EXE_lpoco-host"))
            .arg("check")
            .env_clear()
            .env("HOME", self.0.join("home"))
            .env("PATH", std::env::var("PATH").unwrap())
            .env("LPOCO_LAB", self.0.join("lab.toml"))
            .env("LPOCO_FS_ROOT", self.0.join("fs"))
            .output()
            .unwrap();
        String::from_utf8_lossy(&o.stdout)
            .lines()
            .filter(|l| l.starts_with("watch "))
            .map(String::from)
            .collect()
    }
}

/// 2026-12-28T09:08:00Z.
const MORNING: At = At(1_798_448_880);

fn failed(times: u32) -> WatchStatus {
    let mut status = WatchStatus::new("xiaomi-surya");
    status.filing.failed = Some(Failure {
        since: MORNING,
        said: SAID.to_string(),
        times,
    });
    status
}

#[test]
fn filing_that_keeps_failing_fails_the_check_with_its_words() {
    let lab = Lab::new("failing");
    lab.wrote(&failed(3));
    assert_eq!(
        lab.check(),
        [format!(
            "watch xiaomi-surya: FAIL, cannot file since 2026-12-28T09:08:00Z (3 tries): {SAID}"
        )]
    );
}

#[test]
fn a_filing_that_failed_once_is_said_and_fails_nothing() {
    let lab = Lab::new("once");
    lab.wrote(&failed(1));
    assert_eq!(
        lab.check(),
        [format!(
            "watch xiaomi-surya: not measured, filing failed since 2026-12-28T09:08:00Z (1 try), not filed: {SAID}"
        )]
    );
}

/// What a tool said is carried on the watcher's line: it makes no line `follow` counts as failing, names no home
/// folder, and does not run on.
#[test]
fn what_a_tool_said_makes_no_failing_line() {
    let lab = Lab::new("said");
    let mut status = failed(1);
    status.filing.failed.as_mut().unwrap().said = format!(
        "tad refused: rule x: FAIL, 1 row\nsee {}/Projects/lab",
        lab.0.join("home").display()
    );
    lab.wrote(&status);
    let lines = lab.check();
    assert_eq!(
        lines,
        ["watch xiaomi-surya: not measured, filing failed since 2026-12-28T09:08:00Z (1 try), not filed: tad refused: rule x: fail, 1 row see ~/Projects/lab"]
    );
    assert_eq!(
        read_check(Some(0), &lines.join("\n")),
        Checked::Ran(Vec::new())
    );
    status.filing.failed.as_mut().unwrap().said =
        format!("starts here {} ends here", "word ".repeat(200));
    lab.wrote(&status);
    let line = lab.check().remove(0);
    assert!(line.len() < 450, "{}: {line}", line.len());
    assert!(
        line.contains("starts here") && line.ends_with("ends here"),
        "{line}"
    );
}

/// A root written with an lpoco-health that does not say what it was written on: nobody is pinged, so it is said here.
#[test]
fn a_start_of_a_system_not_known_is_said_with_its_health() {
    let lab = Lab::new("not-known");
    let mut status = WatchStatus::new("xiaomi-surya");
    status.own_system_declared = true;
    status.last_boot = Some(SeenBoot {
        boot_id: "f5f9f3a1-4db2-4696-a1bb-0d8216ada113".to_string(),
        seen_at: MORNING,
        system: System::NotKnown,
        why: "written by an lpoco-health that does not say what it was written on".to_string(),
        verdict: Some("UNHEALTHY: 2 failing of 40".to_string()),
        failing: vec!["wifi/interface".to_string(), "audio/sound-card".to_string()],
    });
    lab.wrote(&status);
    assert_eq!(
        lab.check(),
        [
            "watch xiaomi-surya: ok, nothing filed yet",
            "watch xiaomi-surya: not measured, last boot: not known which system (written by an lpoco-health that does not say what it was written on); its health: 2 failed (wifi/interface, audio/sound-card)",
        ]
    );
}

#[test]
fn a_watched_device_with_no_status_is_not_measured() {
    let lab = Lab::new("none");
    assert_eq!(
        lab.check(),
        ["watch xiaomi-surya: not measured, no watcher has written its status here"]
    );
}
