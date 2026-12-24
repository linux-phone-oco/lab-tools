//! A real run starts outside the agents' CPU pin (backlog phone-runs-start-outside-the-agents-slice). Each run here
//! is held by `taskset` to one CPU, as lab-machine #361 holds what the agents start (systemd/agents.slice, and
//! setup/agents-slice.sh's taskset on the app running), and says from inside a step where it is: the stand-in
//! devlab, a child of the run, reads its own /proc. Where there is a user systemd the run has left for app.slice
//! with every CPU; where there is none (a CI container) it says so in a line and runs where it is.

mod common;

use std::fs;
use std::io::Write;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};

const LEAVING: &str = "stepping out to a scope of its own in app.slice";
const STAYING: &str = "cannot step outside";

/// The two files of /proc the proof reads, from the process that asks.
const WHERE: &str = "cat /proc/self/cgroup; grep Cpus_allowed_list /proc/self/status";

/// A procedure of one step that says where it is, with a way back that says where it is.
fn procedure_in(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "lpoco-attended-{}-outside-{name}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    fs::write(
        dir.join("device.toml"),
        "[device]\ncodename = \"xiaomi-surya\"\n",
    )
    .unwrap();
    let inside = format!(
        "{{ {WHERE}; printf 'word=%s\\n' \"$OUTSIDE_WORD\"; }} > inside; if [ -e hold ]; then touch holding; sleep 30; fi"
    );
    let back = format!("{{ {WHERE}; }} > back");
    fs::write(
        dir.join("where.rs"),
        format!(
            r##"#!/usr/bin/env rust-script
//! ```cargo
//! [dependencies]
//! lpoco-attended = {{ path = "{krate}" }}
//! ```

use lpoco_attended::prelude::*;

fn main() {{
    let _run = procedure("where", "xiaomi-surya");
    run_group(
        group(
            "the run",
            [
                Step::new(Kind::Do, "say where it is", || phone().sh(r#"{inside}"#)),
                Step::new(Kind::Do, "ask", || ask_author("type ok / nothing to see")),
            ],
        )
        .way_back(Step::new(Kind::Do, "say where the way back is", || {{
            phone().sh(r#"{back}"#)
        }})),
    );
}}
"##,
            krate = env!("CARGO_MANIFEST_DIR"),
        ),
    )
    .unwrap();
    let devlab = dir.join("devlab");
    fs::write(&devlab, "#!/bin/sh\nexec sh -s\n").unwrap();
    assert!(Command::new("chmod")
        .arg("+x")
        .arg(&devlab)
        .status()
        .unwrap()
        .success());
    // built by a dry run, not held: rust-script's build is no part of the run
    let o = command(&dir, "rust-script", &["--dry-run", "--log", "build.log"])
        .output()
        .expect("rust-script is on the lab machine");
    assert!(o.status.success(), "did not build: {}", said(&o));
    dir
}

/// The procedure run by `program` (rust-script, or taskset in front of it), in its folder.
fn command(dir: &Path, program: &str, args: &[&str]) -> Command {
    let mut c = common::quiet(program);
    match program {
        "taskset" => c.args(["-c", &one_cpu(), "rust-script"]),
        "systemd-run" => c.args([
            "--user",
            "--scope",
            "--slice=agents.slice",
            "--quiet",
            "rust-script",
        ]),
        _ => &mut c,
    };
    c.arg(dir.join("where.rs"))
        .args(args)
        .env("LPOCO_ATTENDED_DEVLAB", dir.join("devlab"))
        .env("LPOCO_ATTENDED_PROMPT_DIR", dir.join("prompts"))
        .env("OUTSIDE_WORD", "as given ${HOME} $$")
        .current_dir(dir);
    c
}

/// The real run held to one CPU, its own process group as a terminal's foreground job is, `ok` on its input.
fn start(dir: &Path, c: &mut Command) -> Child {
    let out = fs::File::create(dir.join("said")).unwrap();
    let mut child = c
        .stdin(Stdio::piped())
        .stdout(out.try_clone().unwrap())
        .stderr(out)
        .process_group(0)
        .spawn()
        .expect("taskset and rust-script are on the lab machine");
    child.stdin.take().unwrap().write_all(b"ok\n").unwrap();
    child
}

fn held(dir: &Path, log: &str) -> Command {
    command(dir, "taskset", &["--log", log])
}

fn said(o: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    )
}

fn read(dir: &Path, file: &str) -> String {
    fs::read_to_string(dir.join(file)).unwrap_or_default()
}

/// The first CPU this test may use: every host has one, held or not.
fn one_cpu() -> String {
    let status = fs::read_to_string("/proc/self/status").unwrap();
    let list = status
        .lines()
        .find_map(|l| l.strip_prefix("Cpus_allowed_list:"))
        .unwrap();
    list.trim().split([',', '-']).next().unwrap().to_string()
}

/// Every CPU of the machine, as the kernel says them.
fn all_cpus() -> String {
    fs::read_to_string("/sys/devices/system/cpu/online")
        .unwrap()
        .trim()
        .to_string()
}

fn there_is_a_user_systemd() -> bool {
    Command::new("systemd-run")
        .args(["--user", "--scope", "--slice=app.slice", "--quiet", "true"])
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

/// What a file the run wrote from inside says: it left, or (no user systemd) it stayed on its one CPU.
fn assert_where(text: &str, left: bool) {
    if left {
        assert!(
            text.contains("/app.slice/") && !text.contains("agents.slice"),
            "not in app.slice:\n{text}"
        );
        assert!(
            text.contains(&format!("Cpus_allowed_list:\t{}\n", all_cpus())),
            "not on all CPUs ({}):\n{text}",
            all_cpus()
        );
    } else {
        let own = fs::read_to_string("/proc/self/cgroup").unwrap();
        assert!(text.starts_with(&own), "moved:\n{text}\nfrom:\n{own}");
        assert!(
            text.contains(&format!("Cpus_allowed_list:\t{}\n", one_cpu())),
            "no longer held:\n{text}"
        );
    }
}

#[test]
fn a_real_run_that_is_held_goes_on_in_app_slice_with_all_cpus() {
    let dir = procedure_in("left");
    let left = there_is_a_user_systemd();
    // a `${...}` in an argument or in the environment reaches the run as it was written
    let log = "run-${HOME}.log";
    let status = start(&dir, &mut held(&dir, log)).wait().unwrap();
    let said = read(&dir, "said");
    assert_eq!(status.code(), Some(0), "{said}");
    assert_eq!(
        said.matches(if left { LEAVING } else { STAYING }).count(),
        1,
        "which happened is not said once: {said}"
    );
    let inside = read(&dir, "inside");
    assert_where(&inside, left);
    assert!(inside.contains("word=as given ${HOME} $$\n"), "{inside}");
    assert!(read(&dir, log).contains("end : all steps passed"), "{said}");
}

#[test]
fn a_run_started_in_a_scope_of_agents_slice_leaves_it() {
    if !there_is_a_user_systemd() {
        println!("no user systemd here: no agents.slice to start in");
        return;
    }
    let dir = procedure_in("agents-slice");
    // the slice's cpuset holds it, and it is already in a scope that has its process's name
    let mut c = command(&dir, "systemd-run", &["--log", "run.log"]);
    let status = start(&dir, &mut c).wait().unwrap();
    let said = read(&dir, "said");
    assert_eq!(status.code(), Some(0), "{said}");
    assert_eq!(said.matches(LEAVING).count(), 1, "{said}");
    assert_where(&read(&dir, "inside"), true);
}

#[test]
fn a_signal_reaches_the_run_that_left_and_its_way_back_runs_there() {
    let dir = procedure_in("signal");
    let left = there_is_a_user_systemd();
    fs::write(dir.join("hold"), "").unwrap();
    let mut run = start(&dir, &mut held(&dir, "run.log"));
    for _ in 0..600 {
        if dir.join("holding").exists() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    assert!(dir.join("holding").exists(), "{}", read(&dir, "said"));
    assert!(Command::new("kill")
        .args(["-INT", "--", &format!("-{}", run.id())])
        .status()
        .unwrap()
        .success());
    let status = run.wait().unwrap();
    assert_eq!(status.code(), Some(130), "{}", read(&dir, "said"));
    assert_where(&read(&dir, "back"), left);
    let log = read(&dir, "run.log");
    assert!(log.contains("SIGNAL the run > say where it is"), "{log}");
}

#[test]
fn without_a_user_systemd_a_held_run_says_so_and_goes_on_where_it_is() {
    let dir = procedure_in("no-systemd");
    let mut c = held(&dir, "run.log");
    // what systemd-run finds the user's manager by
    c.env_remove("XDG_RUNTIME_DIR")
        .env_remove("DBUS_SESSION_BUS_ADDRESS");
    let status = start(&dir, &mut c).wait().unwrap();
    let said = read(&dir, "said");
    assert_eq!(status.code(), Some(0), "{said}");
    assert_eq!(said.matches(STAYING).count(), 1, "{said}");
    assert!(!said.contains(LEAVING), "{said}");
    assert_where(&read(&dir, "inside"), false);
}

#[test]
fn a_dry_run_stays_where_it_is_and_says_nothing_of_it() {
    let dir = procedure_in("dry");
    for how in ["--dry-run", "--export", "--help"] {
        let o = command(&dir, "taskset", &[how, "--log", "dry.log"])
            .output()
            .unwrap();
        let said = said(&o);
        assert!(o.status.success(), "{how}: {said}");
        assert!(
            !said.contains(LEAVING) && !said.contains(STAYING),
            "{how}: {said}"
        );
    }
}
