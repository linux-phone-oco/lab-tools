// SPDX-License-Identifier: MIT OR Apache-2.0
//! Declared host timers and the pause that stops them (backlog host-timers-replace-cron, which folds
//! lpoco-host-prepare-keeps-a-paused-timer): lab.toml `[[timers]]` names what a GitHub cron job ran as a user timer
//! (name, repo, command, every or calendar); `[pause]` names the timers stopped on purpose, which `plan` lists as
//! "paused, left disabled" and `prepare` installs but never enables.
//! The tag's units are captured text (tests/fixtures/rhizoid-bump.*, git-rhizoid packaging/systemd at 32ad265);
//! the release is a folder (`LPOCO_GITHUB=file://DIR`, then DIR/REPOSITORY/raw/TAG/packaging/systemd/FILE).

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const REPO: &str = "git-rhizoid/rhizoid";
const TAG: &str = "v0.3.21";
const ASSET: &str = "rhizoid-x86_64-unknown-linux-gnu";
const SERVICE: &str = include_str!("fixtures/rhizoid-bump.service");
const TIMER: &str = include_str!("fixtures/rhizoid-bump.timer");

const TOOL: &str = "timers = [\"rhizoid-bump\"]\n";
const FEEDS: &str = "[[timers]]\nname = \"docs-feeds\"\nrepo = \"~/Projects/linux-phone-oco/docs\"\ncommand = [\"make\", \"feeds\"]\ncalendar = \"*-*-* 04:17:00\"\n";
const FACE: &str = "[[timers]]\nname = \"docs-face\"\nrepo = \"~/Projects/linux-phone-oco/docs\"\ncommand = [\"bin/face-data\", \"/tmp/a b\"]\nevery = \"3h\"\n";

struct Lab {
    dir: PathBuf,
    github: PathBuf,
    calls: PathBuf,
}

fn exe(path: &Path, body: &str) {
    fs::write(path, format!("#!/bin/sh\n{body}\n")).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
}

/// `declared` is the lab.toml text after the rhizoid pin (which is the table `TOOL` and the `[pause]` go under).
fn lab(name: &str, tool: &str, declared: &str) -> Lab {
    let dir = std::env::temp_dir().join(format!("lpoco-host-pause-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    let stubs = dir.join("stubs");
    let github = dir.join("github");
    fs::create_dir_all(&stubs).unwrap();
    fs::create_dir_all(dir.join("home")).unwrap();
    fs::create_dir_all(&github).unwrap();
    fs::write(
        dir.join("lab.toml"),
        format!(
            "devices = \"{}/none/*/device.toml\"\n{declared}\n[tools.rhizoid]\nrepository = \"{REPO}\"\ntag = \"{TAG}\"\nasset = \"{ASSET}\"\n{tool}",
            dir.display()
        ),
    )
    .unwrap();
    let calls = dir.join("calls");
    let rec = format!("echo \"$0 $@\" >> {}", calls.display());
    for s in ["root", "cargo", "git", "systemctl"] {
        exe(&stubs.join(s), &rec);
    }
    exe(
        &stubs.join("curl"),
        &format!(
            "echo \"$0 $@\" >> {}\nwhile [ $# -gt 0 ]; do case \"$1\" in --output) out=\"$2\"; shift;; --*) ;; *) url=\"$1\";; esac; shift; done\nsrc=\"${{url#file://}}\"\n[ -f \"$src\" ] || {{ printf 404; exit 22; }}\nprintf 200\ncp \"$src\" \"$out\"",
            calls.display()
        ),
    );
    std::os::unix::fs::symlink("/usr/bin/cp", stubs.join("cp")).unwrap();
    let l = Lab { dir, github, calls };
    publish(&l);
    l
}

/// The tag's release asset and its packaging folder, as git-rhizoid ships them.
fn publish(l: &Lab) {
    let rel = l.github.join(REPO).join("releases/download").join(TAG);
    fs::create_dir_all(&rel).unwrap();
    fs::write(rel.join(ASSET), "#!/bin/sh\necho rhizoid asset\n").unwrap();
    let sum = Command::new("sha256sum")
        .arg(rel.join(ASSET))
        .output()
        .unwrap();
    let sum = String::from_utf8(sum.stdout).unwrap();
    let hash = sum.split_whitespace().next().unwrap();
    fs::write(
        rel.join(format!("{ASSET}.sha256")),
        format!("{hash}  {ASSET}\n"),
    )
    .unwrap();
    let folder = l
        .github
        .join(REPO)
        .join("raw")
        .join(TAG)
        .join("packaging/systemd");
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join("rhizoid-bump.service"), SERVICE).unwrap();
    fs::write(folder.join("rhizoid-bump.timer"), TIMER).unwrap();
}

fn host(l: &Lab, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_lpoco-host"))
        .args(args)
        .env_clear()
        .env("HOME", l.dir.join("home"))
        .env("PATH", l.dir.join("stubs"))
        .env("LPOCO_LAB", l.dir.join("lab.toml"))
        .env("LPOCO_ROOT", l.dir.join("stubs/root"))
        .env("LPOCO_FS_ROOT", l.dir.join("fs"))
        .env("LPOCO_GITHUB", format!("file://{}", l.github.display()))
        .output()
        .unwrap()
}

fn text_of(o: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    )
}

fn unit(l: &Lab, name: &str) -> PathBuf {
    l.dir.join("home/.config/systemd/user").join(name)
}

fn calls(l: &Lab) -> String {
    fs::read_to_string(&l.calls).unwrap_or_default()
}

/// What an enabled timer leaves in the user's units folder (`systemctl enable` makes the link; the stub does not).
fn enable_by_hand(l: &Lab, timer: &str) {
    let wants = l.dir.join("home/.config/systemd/user/timers.target.wants");
    fs::create_dir_all(&wants).unwrap();
    fs::write(wants.join(timer), "").unwrap();
}

#[test]
fn a_paused_tool_timer_is_installed_never_enabled_and_prepare_says_so() {
    let l = lab("tool", TOOL, "[pause]\ntimers = [\"rhizoid-bump\"]\n");
    let o = host(&l, &["prepare", "now"]);
    let s = text_of(&o);
    assert!(o.status.success(), "{s}");
    assert_eq!(
        fs::read_to_string(unit(&l, "rhizoid-bump.timer")).unwrap(),
        TIMER,
        "the units are installed"
    );
    assert!(unit(&l, "rhizoid-bump.service").exists());
    let c = calls(&l);
    assert!(c.contains("--user daemon-reload"), "{c}");
    assert!(
        !c.contains("enable"),
        "a paused timer is never enabled: {c}"
    );
    assert!(
        s.contains("rhizoid-bump.timer: paused, left disabled"),
        "prepare says so: {s}"
    );
}

#[test]
fn plan_lists_a_paused_timer_as_paused_left_disabled_and_changes_nothing() {
    let l = lab(
        "plan",
        TOOL,
        "[pause]\ntimers = [\"rhizoid-bump\"]\nwhy = \"the lanes' pause, 2026-12-06\"\n",
    );
    let o = host(&l, &["plan"]);
    let s = text_of(&o);
    assert!(o.status.success(), "{s}");
    assert!(
        s.contains("rhizoid-bump.timer: paused, left disabled (the lanes' pause, 2026-12-06)"),
        "{s}"
    );
    assert!(!unit(&l, "rhizoid-bump.timer").exists());
    assert!(
        !s.contains("enable --now rhizoid-bump.timer"),
        "plan offers no enable for a paused timer: {s}"
    );
}

#[test]
fn lifting_the_pause_makes_prepare_enable_the_timer() {
    let l = lab("lifted", TOOL, "[pause]\ntimers = []\n");
    let o = host(&l, &["prepare", "now"]);
    let s = text_of(&o);
    assert!(o.status.success(), "{s}");
    assert!(
        calls(&l).contains("--user enable --now rhizoid-bump.timer"),
        "{s}"
    );
    assert!(!s.contains("paused"), "{s}");
}

#[test]
fn a_paused_timer_that_is_enabled_is_disabled_by_prepare_and_plan_says_it_will_be() {
    let l = lab("enabled", TOOL, "[pause]\ntimers = [\"rhizoid-bump\"]\n");
    enable_by_hand(&l, "rhizoid-bump.timer");
    let s = text_of(&host(&l, &["plan"]));
    assert!(
        s.contains("rhizoid-bump.timer: paused, but enabled: prepare disables it"),
        "{s}"
    );
    let o = host(&l, &["prepare", "now"]);
    let s = text_of(&o);
    assert!(o.status.success(), "{s}");
    let c = calls(&l);
    assert!(c.contains("--user disable --now rhizoid-bump.timer"), "{c}");
    assert!(!c.contains("enable --now"), "{c}");
}

#[test]
fn a_declared_timer_is_written_as_user_units_enabled_and_listed_by_plan() {
    let l = lab("declared", "", &format!("{FEEDS}{FACE}"));
    let s = text_of(&host(&l, &["plan"]));
    assert!(
        s.contains("docs-feeds.timer (new)") && s.contains("docs-face.service (new)"),
        "{s}"
    );
    assert!(
        !unit(&l, "docs-feeds.timer").exists(),
        "plan writes nothing"
    );
    let o = host(&l, &["prepare", "now"]);
    let s = text_of(&o);
    assert!(o.status.success(), "{s}");
    let feeds_timer = fs::read_to_string(unit(&l, "docs-feeds.timer")).unwrap();
    assert!(
        feeds_timer.contains("OnCalendar=*-*-* 04:17:00\nPersistent=true\n")
            && !feeds_timer.contains("OnUnitActiveSec"),
        "{feeds_timer}"
    );
    let face_timer = fs::read_to_string(unit(&l, "docs-face.timer")).unwrap();
    assert!(
        face_timer.contains("OnBootSec=4min\nOnUnitActiveSec=3h\n")
            && !face_timer.contains("OnCalendar"),
        "{face_timer}"
    );
    let service = fs::read_to_string(unit(&l, "docs-face.service")).unwrap();
    assert!(
        service.contains("Type=oneshot\n")
            && service.contains("Environment=AGENT_NAME=lpoco-host-docs-face\n")
            && service.contains("WorkingDirectory=%h/Projects/linux-phone-oco/docs\n")
            && service.contains("ExecStart=/usr/bin/env \"bin/face-data\" \"/tmp/a b\"\n"),
        "{service}"
    );
    let c = calls(&l);
    assert!(c.contains("--user enable --now docs-feeds.timer"), "{c}");
    assert!(c.contains("--user enable --now docs-face.timer"), "{c}");
    let s = text_of(&host(&l, &["plan"]));
    assert!(s.contains("docs-feeds.timer (as declared)"), "{s}");
}

#[test]
fn a_paused_declared_timer_is_installed_and_never_enabled() {
    let l = lab(
        "declared-paused",
        "",
        &format!("{FEEDS}{FACE}[pause]\ntimers = [\"docs-feeds\"]\n"),
    );
    let o = host(&l, &["prepare", "now"]);
    let s = text_of(&o);
    assert!(o.status.success(), "{s}");
    assert!(unit(&l, "docs-feeds.timer").exists());
    assert!(s.contains("docs-feeds.timer: paused, left disabled"), "{s}");
    let c = calls(&l);
    assert!(!c.contains("docs-feeds.timer"), "{c}");
    assert!(c.contains("--user enable --now docs-face.timer"), "{c}");
}

#[test]
fn a_pause_naming_a_timer_nothing_declares_stops_the_run() {
    let l = lab("typo", TOOL, "[pause]\ntimers = [\"rhizoid-bumb\"]\n");
    let o = host(&l, &["plan"]);
    let s = text_of(&o);
    assert!(!o.status.success(), "{s}");
    assert!(s.contains("[pause] timers: rhizoid-bumb"), "{s}");
}

#[test]
fn a_declared_timer_that_cannot_be_a_unit_is_refused_with_why() {
    for (declared, why) in [
        (
            FEEDS.replace("calendar = \"*-*-* 04:17:00\"\n", ""),
            "needs `every` or `calendar`",
        ),
        (
            FEEDS.replace("calendar", "every = \"1h\"\ncalendar"),
            "`every` and `calendar` both",
        ),
        (FEEDS.replace("docs-feeds", "docs feeds"), "name"),
        (
            FEEDS.replace("~/Projects/linux-phone-oco/docs", "/etc"),
            "repo",
        ),
        (FEEDS.replace("[\"make\", \"feeds\"]", "[]"), "command"),
        (
            FEEDS.replace("[\"make\", \"feeds\"]", "[\"A=b\", \"make\"]"),
            "command",
        ),
        (format!("{FEEDS}{FEEDS}"), "twice"),
        (
            FEEDS.replace("docs-feeds", "lpoco-host-follow"),
            "is the name of a timer lpoco host makes",
        ),
    ] {
        let l = lab("bad", "", &declared);
        let o = host(&l, &["plan"]);
        let s = text_of(&o);
        assert!(!o.status.success(), "{declared}: {s}");
        assert!(s.contains(why), "{declared}: wanted {why:?} in {s}");
    }
}

#[test]
fn a_second_prepare_changes_nothing_and_a_changed_schedule_restarts_the_running_timer() {
    let l = lab("again", "", FACE);
    assert!(host(&l, &["prepare", "now"]).status.success());
    enable_by_hand(&l, "docs-face.timer");
    fs::remove_file(&l.calls).unwrap();
    let o = host(&l, &["prepare", "now"]);
    assert!(o.status.success(), "{}", text_of(&o));
    let c = calls(&l);
    assert!(
        !c.contains("systemctl"),
        "nothing to do the second time: {c}"
    );
    let lab_toml = l.dir.join("lab.toml");
    let text = fs::read_to_string(&lab_toml).unwrap();
    fs::write(&lab_toml, text.replace("every = \"3h\"", "every = \"1h\"")).unwrap();
    let o = host(&l, &["prepare", "now"]);
    assert!(o.status.success(), "{}", text_of(&o));
    let c = calls(&l);
    assert!(c.contains("--user restart docs-face.timer"), "{c}");
    assert!(fs::read_to_string(unit(&l, "docs-face.timer"))
        .unwrap()
        .contains("OnUnitActiveSec=1h"));
}

#[test]
fn a_paused_follow_is_no_stale_follow_for_check() {
    let l = lab(
        "follow",
        "",
        "[follow]\nevery = \"15min\"\n[pause]\ntimers = [\"lpoco-host-follow\"]\n",
    );
    let s = text_of(&host(&l, &["plan"]));
    assert!(
        s.contains("lpoco-host-follow.timer: paused, left disabled"),
        "{s}"
    );
    let o = host(&l, &["prepare", "now"]);
    let s = text_of(&o);
    assert!(o.status.success(), "{s}");
    assert!(unit(&l, "lpoco-host-follow.timer").exists());
    assert!(!calls(&l).contains("enable"), "{s}");
    let s = text_of(&host(&l, &["check"]));
    assert!(
        s.contains(
            "lpoco-host-follow.timer: paused, left disabled; its last success is not judged"
        ),
        "{s}"
    );
}

#[test]
fn a_declaration_a_unit_would_misread_is_refused() {
    for (declared, why) in [
        (FACE.replace("\"3h\"", "\"0s\""), "every"),
        (
            FEEDS.replace("[\"make\", \"feeds\"]", "[\"make\", \";\", \"x\"]"),
            "`;` word",
        ),
        (
            format!("{FEEDS}[pause]\ntimers = [\"docs-feeds\", \"docs-feeds\"]\n"),
            "named twice",
        ),
        (
            format!("{FEEDS}[pause]\ntimers = []\nwhy = \"a\\nb\"\n"),
            "one line",
        ),
    ] {
        let l = lab("misread", "", &declared);
        let o = host(&l, &["plan"]);
        let s = text_of(&o);
        assert!(!o.status.success(), "{declared}: {s}");
        assert!(s.contains(why), "{declared}: wanted {why:?} in {s}");
    }
}

#[test]
fn a_timezone_calendar_and_a_missing_repository_are_told_by_plan() {
    let l = lab(
        "zone",
        "",
        &FEEDS.replace("*-*-* 04:17:00", "*-*-* 04:17:00 America/New_York"),
    );
    let s = text_of(&host(&l, &["plan"]));
    assert!(s.contains("docs-feeds.timer (new)"), "{s}");
    assert!(
        s.contains("Projects/linux-phone-oco/docs: not found"),
        "{s}"
    );
}
