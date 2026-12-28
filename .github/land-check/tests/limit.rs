//! A test target that does not end is ended at its limit, with what it started, and named. No bound here is on
//! how fast this machine is: a wait ends by the event it waits on, and the long sleeps only say it never would.

use land_check::changed::Changed;
use land_check::graph::Graph;
use land_check::plan::plan;
use land_check::rules::{Rules, DEFAULT_LIMIT};
use land_check::run::{choose, run, verdict, Binary, End, Outcome};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::process::ExitStatusExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// The limit a stand-in that never ends is given: time enough for a shell to write its few lines on a busy
/// machine.
const SHORT: Duration = Duration::from_secs(15);

/// The last net under a wait for an event: far over what the event takes, under the stand-ins' sleeps of 240 s.
const NEVER: Duration = Duration::from_secs(150);

/// A stand-in test binary: the shell script `script`, in a folder of its own, where it also runs.
fn stand_in(name: &str, script: &str, limit: Duration) -> Binary {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("limit-{name}"));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let program = dir.join(name);
    std::fs::write(&program, format!("#!/bin/sh\n{script}")).unwrap();
    std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
    Binary {
        package: "a".into(),
        target: name.into(),
        integration: true,
        program,
        dir,
        include_ignored: false,
        limit,
    }
}

/// A test that hangs, as libtest says it, with a child of the target's own group (`child`) and one that has made a
/// group of its own, as `timeout` does (`apart`).
const HANGS: &str = "sleep 240 &\n\
    echo $! > child\n\
    timeout 250 sleep 240 &\n\
    echo $! > apart\n\
    echo 'running 1 test'\n\
    echo 'test stuck has been running for over 60 seconds'\n\
    wait\n";

/// The process id the stand-in wrote to `file` in its folder, once it has.
fn pid_in(b: &Binary, file: &str) -> i32 {
    let until = Instant::now() + NEVER;
    loop {
        let written = std::fs::read_to_string(b.dir.join(file)).unwrap_or_default();
        if let Some(pid) = written.strip_suffix('\n') {
            return pid.parse().unwrap();
        }
        assert!(Instant::now() < until, "{file} was never written");
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Waits until `pid` leads a group of its own, as `timeout` does a moment after it starts.
fn leads_its_group(pid: i32) {
    let until = Instant::now() + NEVER;
    // SAFETY: getpgid only reads the group of a process.
    while unsafe { libc::getpgid(pid) } != pid {
        assert!(Instant::now() < until, "{pid} never led a group");
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Waits until no process `pid` runs: gone, or dead and not yet reaped.
fn gone(pid: i32) {
    let until = Instant::now() + NEVER;
    loop {
        let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).unwrap_or_default();
        let state = stat.rsplit_once(") ").and_then(|(_, s)| s.chars().next());
        if matches!(state, None | Some('Z' | 'X')) {
            return;
        }
        assert!(Instant::now() < until, "process {pid} still runs: {stat}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn past_limit(o: &Outcome) -> (Duration, &[String]) {
    match &o.end {
        End::PastLimit { limit, last } => (*limit, last),
        other => panic!("{} ended {other:?}", o.name),
    }
}

#[test]
fn a_target_past_its_limit_is_ended_with_all_it_started_and_the_run_goes_on() {
    let hung = stand_in("hangs", HANGS, SHORT);
    let after = stand_in("after", "exit 0\n", NEVER);
    let outcomes = run(&[vec![hung.clone(), after]], &[], 1);

    let (limit, last) = past_limit(&outcomes[0]);
    assert_eq!(limit, SHORT);
    // what a shell may say as it dies comes after
    assert!(
        last.len() >= 2
            && last[0] == "running 1 test"
            && last[1] == "test stuck has been running for over 60 seconds",
        "{last:?}"
    );
    assert!(outcomes[0].took >= SHORT && outcomes[0].took < NEVER);
    gone(pid_in(&hung, "child"));
    gone(pid_in(&hung, "apart"));
    // the next target of the job ran, and its result is its own
    assert_eq!(outcomes[1].end, End::Passed);

    let said = verdict(&outcomes).unwrap_err();
    assert!(
        said.contains("a hangs")
            && said.contains("limit 15 s")
            && said.contains("test stuck has been running for over 60 seconds"),
        "{said}"
    );
}

#[test]
fn a_target_that_does_not_heed_the_first_signal_is_killed() {
    let deaf = stand_in(
        "deaf",
        "trap '' TERM\nsleep 240 &\necho $! > child\nwait\n",
        SHORT,
    );
    let outcomes = run(&[vec![deaf.clone()]], &[], 1);
    past_limit(&outcomes[0]);
    assert!(outcomes[0].took < NEVER);
    gone(pid_in(&deaf, "child"));
}

#[test]
fn a_target_that_ends_in_time_has_the_result_it_had() {
    let passes = stand_in("in_time_passes", "echo ok\n", NEVER);
    let fails = stand_in("in_time_fails", "exit 101\n", NEVER);
    let outcomes = run(&[vec![passes, fails]], &[], 1);
    assert_eq!(outcomes[0].end, End::Passed);
    assert_eq!(outcomes[1].end, End::Failed);
}

/// The run itself, ended from outside: the targets are in groups of their own, so it has to pass the end on.
#[test]
fn a_run_that_is_ended_takes_its_targets_with_it() {
    const AS_THE_RUN: &str = "LAND_CHECK_TEST_RUN_OF";
    if let Some(program) = std::env::var_os(AS_THE_RUN) {
        let program = PathBuf::from(program);
        let b = Binary {
            package: "a".into(),
            target: "signalled".into(),
            integration: true,
            dir: program.parent().map(Path::to_path_buf).unwrap(),
            program,
            include_ignored: false,
            limit: NEVER * 2,
        };
        run(&[vec![b]], &[], 1);
        return;
    }
    let hung = stand_in("signalled", HANGS, NEVER);
    let mut the_run = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "a_run_that_is_ended_takes_its_targets_with_it"])
        .env(AS_THE_RUN, &hung.program)
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    let (child, apart) = (pid_in(&hung, "child"), pid_in(&hung, "apart"));
    leads_its_group(apart);
    // SAFETY: kill only sends a signal to the process this test started.
    assert_eq!(unsafe { libc::kill(the_run.id() as i32, libc::SIGTERM) }, 0);
    let status = the_run.wait().unwrap();
    assert_eq!(status.signal(), Some(libc::SIGTERM), "{status}");
    gone(child);
    gone(apart);
}

#[test]
fn the_report_names_every_target_past_its_limit_apart_from_the_failed() {
    let outcome = |name: &str, end: End| Outcome {
        name: name.into(),
        end,
        took: Duration::from_millis(1_210_400),
    };
    let past = |last: &[&str]| End::PastLimit {
        limit: DEFAULT_LIMIT,
        last: last.iter().map(|l| l.to_string()).collect(),
    };
    let said = verdict(&[
        outcome("p fine", End::Passed),
        outcome("p wrong", End::Failed),
        outcome("q stuck", past(&["running 2 tests", "test t ... ok"])),
        outcome("q mute", past(&[])),
    ])
    .unwrap_err();
    assert_eq!(
        said,
        "1 test binaries failed: p wrong\n\
         2 test binaries did not end within their limit and were ended:\n\
         \x20 q stuck: limit 1200 s, ended after 1210.4 s; its last output:\n\
         \x20   | running 2 tests\n\
         \x20   | test t ... ok\n\
         \x20 q mute: limit 1200 s, ended after 1210.4 s; it said nothing"
    );
}

fn graph() -> Graph {
    Graph::parse(
        br#"{"workspace_root":"/w","packages":[{"name":"vm","manifest_path":"/w/vm/Cargo.toml","dependencies":[],
        "targets":[{"name":"vm","kind":["lib"],"test":true},{"name":"qemu","kind":["test"],"test":true},
        {"name":"slow","kind":["test"],"test":true}]}]}"#,
    )
    .unwrap()
}

fn built(target: &str, integration: bool) -> Binary {
    Binary {
        package: "vm".into(),
        target: target.into(),
        integration,
        program: PathBuf::from("/w/target/x"),
        dir: PathBuf::from("/w/vm"),
        include_ignored: false,
        limit: DEFAULT_LIMIT,
    }
}

fn rules(more: &str) -> Result<Rules, String> {
    Rules::parse(&format!("whole-names = []\n{more}"))
}

fn limit_of(targets: &str, seconds: &str) -> String {
    format!(
        "[[limit]]\npackage = \"vm\"\ntargets = [{targets}]\nseconds = {seconds}\nwhy = \"x\"\n"
    )
}

#[test]
fn a_named_target_has_the_limit_rules_give_it_and_the_others_the_default() {
    let rules = rules(&limit_of("\"slow\", \"(unit)\"", "7")).unwrap();
    rules.check(Path::new("/w"), &graph()).unwrap();
    let p = plan(&Changed::Unknown("x".into()), &graph(), &rules);
    let all = [built("vm", false), built("qemu", true), built("slow", true)];
    let (jobs, _) = choose(&all, &p, &rules).unwrap();
    let mut got: Vec<(&str, u64)> = jobs
        .iter()
        .flatten()
        .map(|b| (b.target.as_str(), b.limit.as_secs()))
        .collect();
    got.sort_unstable();
    assert_eq!(got, [("qemu", 1200), ("slow", 7), ("vm", 7)]);
}

#[test]
fn a_limit_of_nothing_is_refused_when_the_rules_are_read() {
    let e = rules(&limit_of("\"slow\"", "0")).unwrap_err();
    assert!(e.contains("nonzero"), "{e}");
}

#[test]
fn a_limit_on_what_is_not_there_is_refused() {
    let refused = |targets: &str| {
        rules(&limit_of(targets, "7"))
            .unwrap()
            .check(Path::new("/w"), &graph())
            .unwrap_err()
    };
    let e = refused("\"gone\"");
    assert!(e.contains("no such test target: vm gone"), "{e}");
    let e = rules("[[limit]]\npackage = \"nobody\"\ntargets = [\"x\"]\nseconds = 7\nwhy = \"x\"\n")
        .unwrap()
        .check(Path::new("/w"), &graph())
        .unwrap_err();
    assert!(e.contains("no such crate: nobody"), "{e}");
    let e = refused("\"slow\", \"slow\"");
    assert!(e.contains("two limits: vm slow"), "{e}");
    // a test target that was not built
    let rules = rules(&limit_of("\"slow\"", "7")).unwrap();
    let p = plan(&Changed::Unknown("x".into()), &graph(), &rules);
    let e = choose(&[built("vm", false)], &p, &rules).unwrap_err();
    assert!(e.contains("vm slow"), "{e}");
}
