//! `lpoco host releases` (decision 2026-11-28-bump-prs-land-without-a-session): a user timer lands a repository's
//! waiting release PR with `land --release`, so no session spends a turn on it. The clones are real git
//! repositories; `gh` prints a captured `gh pr list --json number,headRefName` (tests/fixtures/gh-pr-list-open.json,
//! taken from linux-phone-oco/lab-tools on 2026-11-28) and `land` and `systemctl` are stubs that record their calls.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const CAPTURED: &str = include_str!("fixtures/gh-pr-list-open.json");

fn git(dir: &Path, args: &[&str]) {
    let o = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["-c", "user.name=t", "-c", "user.email=t@localhost"])
        .args(args)
        .output()
        .unwrap();
    assert!(
        o.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&o.stderr)
    );
}

struct Lab {
    dir: PathBuf,
}

impl Lab {
    fn repo(&self, n: &str) -> PathBuf {
        self.dir.join("home/Projects/shared").join(n)
    }
    fn host(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_lpoco-host"))
            .args(args)
            .env_clear()
            .env("HOME", self.dir.join("home"))
            .env(
                "PATH",
                format!(
                    "{}:{}",
                    self.dir.join("stubs").display(),
                    std::env::var("PATH").unwrap()
                ),
            )
            .env(
                "LPOCO_LAB",
                self.dir.join("home/Projects/grenudi/lab-machine/lab.toml"),
            )
            .env("LPOCO_FS_ROOT", self.dir.join("fs"))
            .output()
            .unwrap()
    }
    fn calls(&self) -> String {
        fs::read_to_string(self.dir.join("calls")).unwrap_or_default()
    }
}

fn text(o: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    )
}

fn stub(dir: &Path, name: &str, body: &str) {
    let p = dir.join("stubs").join(name);
    fs::write(&p, format!("#!/bin/sh\n{body}\n")).unwrap();
    fs::set_permissions(&p, fs::Permissions::from_mode(0o755)).unwrap();
}

/// `waiting` has a release PR (gh prints the captured list), `quiet` has none (gh prints `[]`), `dirty` has one but
/// a checkout with uncommitted changes, `private` is no commons place (no AGENTS.md). `land` records its directory.
fn lab(name: &str, releases_toml: &str) -> Lab {
    let dir = std::env::temp_dir().join(format!("lpoco-releases-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    let l = Lab { dir: dir.clone() };
    fs::create_dir_all(dir.join("stubs")).unwrap();
    let calls = dir.join("calls");
    stub(
        &dir,
        "systemctl",
        &format!("echo \"systemctl $@\" >> {}", calls.display()),
    );
    stub(
        &dir,
        "land",
        &format!(
            "echo \"land $@ in $(pwd)\" >> {}\necho 'land: released'",
            calls.display()
        ),
    );
    // gh answers by the checkout it runs in
    stub(
        &dir,
        "gh",
        &format!(
            "case \"$(basename \"$(pwd)\")\" in quiet) echo '[]' ;; *) cat {} ;; esac",
            dir.join("captured.json").display()
        ),
    );
    fs::write(dir.join("captured.json"), CAPTURED).unwrap();
    for n in ["waiting", "quiet", "dirty", "private"] {
        let origin = dir.join(format!("{n}.git"));
        git(
            &dir,
            &[
                "init",
                "-q",
                "--bare",
                "-b",
                "main",
                origin.to_str().unwrap(),
            ],
        );
        let r = l.repo(n);
        fs::create_dir_all(r.parent().unwrap()).unwrap();
        git(
            &dir,
            &["clone", "-q", origin.to_str().unwrap(), r.to_str().unwrap()],
        );
        if n != "private" {
            fs::write(r.join("AGENTS.md"), "x").unwrap();
        }
        fs::write(r.join("first"), "x").unwrap();
        git(&r, &["add", "."]);
        git(&r, &["commit", "-q", "-m", "first"]);
        git(&r, &["push", "-q", "origin", "HEAD:main"]);
    }
    fs::write(l.repo("dirty").join("first"), "edited").unwrap();
    let lab_dir = dir.join("home/Projects/grenudi/lab-machine");
    fs::create_dir_all(&lab_dir).unwrap();
    fs::write(
        lab_dir.join("lab.toml"),
        format!(
            "devices = \"{}/none/[x]*/device.toml\"\n{releases_toml}",
            dir.display()
        ),
    )
    .unwrap();
    l
}

const DECLARED: &str = "[releases]\nrepos = [\"~/Projects/shared/waiting\", \"~/Projects/shared/quiet\", \"~/Projects/shared/dirty\", \"~/Projects/shared/private\"]\nevery = \"5min\"\n";

#[test]
fn a_waiting_release_pr_is_landed_with_land_release_in_its_clone() {
    let l = lab("run", DECLARED);
    let o = l.host(&["releases", "now"]);
    let s = text(&o);
    let want = format!(
        "land --release in {}",
        fs::canonicalize(l.repo("waiting")).unwrap().display()
    );
    assert!(l.calls().contains(&want), "{}\n{s}", l.calls());
    assert!(
        s.contains("waiting: release PR #530 (release-plz-2026-11-28T19-19-31Z) landed"),
        "{s}"
    );
    assert_eq!(
        l.calls().matches("land --release").count(),
        1,
        "only the waiting one: {}\n{s}",
        l.calls()
    );
    assert!(s.contains("quiet: no release PR"), "{s}");
    assert!(s.contains("dirty: left alone (uncommitted changes)"), "{s}");
    assert!(s.contains("private: not a commons place, left"), "{s}");
    assert_eq!(
        o.status.code(),
        Some(0),
        "a repository left alone is named, not a failed unit: {s}"
    );
}

#[test]
fn without_now_nothing_is_landed_and_it_says_what_it_would_do() {
    let l = lab("dry", DECLARED);
    let s = text(&l.host(&["releases"]));
    assert!(!l.calls().contains("land"), "{}\n{s}", l.calls());
    assert!(s.contains("waiting: would land release PR #530"), "{s}");
}

#[test]
fn a_land_that_refuses_fails_the_unit_and_says_so() {
    let l = lab("refused", DECLARED);
    stub(
        &l.dir,
        "land",
        "echo 'land: a check failed - not merged' >&2; exit 1",
    );
    let o = l.host(&["releases", "now"]);
    let s = text(&o);
    assert!(
        s.contains("waiting: land refused (exit 1)") && s.contains("a check failed"),
        "{s}"
    );
    assert_eq!(o.status.code(), Some(1), "{s}");
}

#[test]
fn nothing_declared_is_said_and_nothing_is_landed() {
    let l = lab("none", "");
    let o = l.host(&["releases", "now"]);
    assert!(text(&o).contains("no [releases] declared"), "{}", text(&o));
    assert!(!l.calls().contains("land"));
    assert_eq!(o.status.code(), Some(0));
}

#[test]
fn a_declared_releases_job_is_planned_as_a_user_timer_and_prepare_writes_and_enables_it() {
    let l = lab("timer", DECLARED);
    let plan = text(&l.host(&["plan"]));
    assert!(
        plan.contains("lpoco-host-releases.timer") && plan.contains("OnUnitActiveSec=5min"),
        "{plan}"
    );
    let prep = text(&l.host(&["prepare", "now"]));
    let units = l.dir.join("home/.config/systemd/user");
    let service = fs::read_to_string(units.join("lpoco-host-releases.service")).unwrap_or_default();
    assert!(
        service.contains("ExecStart=%h/.local/bin/lpoco-host releases now"),
        "{service}\n{prep}"
    );
    assert!(
        l.calls()
            .contains("systemctl --user enable --now lpoco-host-releases.timer"),
        "{}\n{prep}",
        l.calls()
    );
}

/// A release that queues behind a landing waits for its turn inside this limit; unset, it is what the unit always had.
#[test]
fn the_service_may_take_as_long_as_the_declared_limit_and_thirty_minutes_without_one() {
    let limited = format!("{DECLARED}limit = \"120min\"\n");
    for (name, declared, want) in [
        ("limited", limited.as_str(), "TimeoutStartSec=120min\n"),
        ("unlimited", DECLARED, "TimeoutStartSec=30min\n"),
    ] {
        let l = lab(name, declared);
        let prep = text(&l.host(&["prepare", "now"]));
        let service = fs::read_to_string(
            l.dir
                .join("home/.config/systemd/user/lpoco-host-releases.service"),
        )
        .unwrap_or_default();
        assert!(service.contains(want), "{service}\n{prep}");
    }
}

#[test]
fn a_limit_that_is_no_time_span_or_would_end_nothing_is_refused() {
    // systemd reads a TimeoutStartSec of 0 as no limit at all
    for bad in ["120min\\nExecStart=x", "120", "0min", "infinity", ""] {
        let l = lab(
            "bad-limit",
            &format!("[releases]\nrepos = [\"~/a\"]\nevery = \"1h\"\nlimit = \"{bad}\"\n"),
        );
        let o = l.host(&["releases", "now"]);
        assert_eq!(o.status.code(), Some(2), "{bad}: {}", text(&o));
        assert!(
            text(&o).contains("[releases] limit = "),
            "{bad}: {}",
            text(&o)
        );
    }
}

#[test]
fn a_repository_or_interval_that_would_reach_a_unit_file_is_refused() {
    for bad in [
        "[releases]\nrepos = [\"~/a\"]\nevery = \"1h\\nExecStart=x\"\n",
        "[releases]\nrepos = []\nevery = \"1h\"\n",
        "[releases]\nrepos = [\"/etc\"]\nevery = \"1h\"\n",
    ] {
        let l = lab("bad", bad);
        let o = l.host(&["releases", "now"]);
        assert_eq!(o.status.code(), Some(2), "{bad}: {}", text(&o));
        assert!(text(&o).contains("[releases]"), "{bad}: {}", text(&o));
    }
}

#[test]
fn the_service_signs_what_it_lands_as_itself() {
    let l = lab("signed", DECLARED);
    let _ = l.host(&["prepare", "now"]);
    let service = fs::read_to_string(
        l.dir
            .join("home/.config/systemd/user/lpoco-host-releases.service"),
    )
    .unwrap_or_default();
    assert!(
        service.contains("Environment=AGENT_NAME=lpoco-host-releases"),
        "{service}"
    );
}
