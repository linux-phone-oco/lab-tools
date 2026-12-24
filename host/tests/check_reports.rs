//! `lpoco host check` names a phone's stale pieces from its last gathered report: the one `lpoco lab gather` keeps in
//! the lab machine's state (~/.local/state/devlab/DEVICE/reports), and, for a lab whose reports are still in its
//! repository and of which the lab machine holds none, the newest under origin/main:tests/results (docs item
//! gather-keeps-reports-in-the-lab-machines-state). No phone; the lab is a real git repository.

use std::path::{Path, PathBuf};
use std::process::Command;

struct Lab(PathBuf);

impl Drop for Lab {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// A report whose lab-tools package is `version`, off the manifest's pin unless it starts with 0.9.
fn report(version: &str) -> String {
    format!(
        "{{\"component\":\"lab-pieces\",\"test\":\"piece-package-lpoco-health\",\"outcome\":\"pass\",\"detail\":\"lpoco-health {version}-r0\"}}\n"
    )
}

impl Lab {
    fn new(name: &str) -> Lab {
        let d = std::env::temp_dir().join(format!("lpoco-reports-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let repo = d.join("home/Projects/surya-lab");
        std::fs::create_dir_all(&repo).unwrap();
        std::fs::create_dir_all(d.join("fs")).unwrap();
        std::fs::write(
            repo.join("device.toml"),
            "[device]\ncodename = \"xiaomi-surya\"\n[tools]\nlpoco = \"0.9\"\n",
        )
        .unwrap();
        std::fs::write(
            d.join("lab.toml"),
            format!("devices = \"{}\"\n", repo.join("device.toml").display()),
        )
        .unwrap();
        let lab = Lab(d);
        lab.git(&["init", "-q", "-b", "main"]);
        lab.commit();
        lab
    }

    fn repo(&self) -> PathBuf {
        self.0.join("home/Projects/surya-lab")
    }

    fn git(&self, args: &[&str]) {
        let o = Command::new("git")
            .arg("-C")
            .arg(self.repo())
            .args(["-c", "user.name=t", "-c", "user.email=t@t"])
            .args(args)
            .output()
            .unwrap();
        assert!(o.status.success(), "git {args:?}: {o:?}");
    }

    fn commit(&self) {
        self.git(&["add", "."]);
        self.git(&["commit", "-qm", "the lab"]);
        self.git(&["update-ref", "refs/remotes/origin/main", "HEAD"]);
    }

    fn in_git(&self, run: &str, version: &str) {
        let dir = self.repo().join("tests/results");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(format!("{run}.jsonl")), report(version)).unwrap();
        self.commit();
    }

    /// A report gathered here, the phone's latest: as `lpoco lab gather` leaves it. The path `check` reads it by.
    fn in_state(&self, run: &str, version: &str) -> PathBuf {
        let dir = self.0.join("home/.local/state/devlab/xiaomi-surya/reports");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(format!("{run}.jsonl")), report(version)).unwrap();
        let latest = dir.join("latest.jsonl");
        let _ = std::fs::remove_file(&latest);
        std::os::unix::fs::symlink(format!("{run}.jsonl"), &latest).unwrap();
        dir.join(format!("{run}.jsonl"))
    }

    fn check(&self) -> String {
        let o = Command::new(env!("CARGO_BIN_EXE_lpoco-host"))
            .arg("check")
            .env_clear()
            .env("HOME", self.0.join("home"))
            .env("PATH", std::env::var("PATH").unwrap())
            .env("LPOCO_LAB", self.0.join("lab.toml"))
            .env("LPOCO_FS_ROOT", self.0.join("fs"))
            .output()
            .unwrap();
        String::from_utf8_lossy(&o.stdout).into_owned()
    }
}

fn pieces(said: &str) -> Vec<&str> {
    said.lines()
        .filter(|l| l.starts_with("xiaomi-surya phone "))
        .collect()
}

fn named(said: &str, version: &str, per: &Path) {
    let wanted = format!(
        "xiaomi-surya phone package lpoco-health: STALE, {version} is off the pin 0.9 (per {})",
        per.display()
    );
    assert_eq!(pieces(said), [wanted], "{said}");
}

#[test]
fn the_report_the_lab_machine_holds_is_read() {
    let lab = Lab::new("state");
    let held = lab.in_state("20261224-101500", "0.8.1");
    named(&lab.check(), "0.8.1", &held);
}

#[test]
fn a_lab_that_has_not_moved_is_read_from_its_repository_until_a_report_is_gathered_here() {
    let lab = Lab::new("unmoved");
    lab.in_git("20261223-090000", "0.7.0");
    lab.in_git("20261223-120000", "0.8.0");
    named(
        &lab.check(),
        "0.8.0",
        Path::new("tests/results/20261223-120000.jsonl"),
    );
    // what is gathered here since is read, whatever its name says: a phone with no clock stamps 1970
    let held = lab.in_state("19700101-000218", "0.8.1");
    named(&lab.check(), "0.8.1", &held);
}

#[test]
fn the_phones_latest_report_is_read_not_the_file_written_last() {
    let lab = Lab::new("latest");
    let latest = lab.in_state("19700101-000218", "0.8.1");
    // an older run brought after it: its file is the newer, its run is not
    std::fs::write(
        latest.with_file_name("20261223-120000.jsonl"),
        report("0.8.0"),
    )
    .unwrap();
    named(&lab.check(), "0.8.1", &latest);
}

#[test]
fn with_no_report_anywhere_it_is_not_measured() {
    let lab = Lab::new("none");
    let said = lab.check();
    assert_eq!(
        pieces(&said),
        ["xiaomi-surya phone pieces: not measured, no report gathered here or at origin/main"],
        "{said}"
    );
}
