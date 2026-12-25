//! Named step groups (examples/groups.rs, run by rust-script against this very checkout): a group is one line in
//! the entry file, its steps are logged under its name, --dry-run lists them nested, --from can name one, and a
//! group's way back runs once, innermost first, when a step after the group's start fails. The phone is a stand-in
//! devlab made of sh that runs the script it is given in the test's folder.

mod common;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

fn tmp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("lpoco-groups-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    fs::write(
        d.join("device.toml"),
        "[device]\ncodename = \"xiaomi-surya\"\n",
    )
    .unwrap();
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let src = fs::read_to_string(root.join("examples/groups.rs")).unwrap();
    let git = src
        .lines()
        .find(|l| l.starts_with("//! lpoco-attended = { git"))
        .expect("the example depends on lpoco-attended by git tag");
    let local = format!("//! lpoco-attended = {{ path = \"{}\" }}", root.display());
    fs::write(d.join("groups.rs"), src.replace(git, &local)).unwrap();
    let devlab = d.join("devlab");
    fs::write(
        &devlab,
        format!(
            "#!/bin/sh\necho \"$*\" >> {}\nexec sh -s\n",
            d.join("calls").display()
        ),
    )
    .unwrap();
    Command::new("chmod")
        .arg("+x")
        .arg(&devlab)
        .status()
        .unwrap();
    d
}

fn run(dir: &Path, args: &[&str]) -> (Output, String, String) {
    let log = dir.join("run.log");
    let o = common::quiet("rust-script")
        .arg(dir.join("groups.rs"))
        .args(args)
        .args(["--log", log.to_str().unwrap()])
        .env("LPOCO_ATTENDED_DEVLAB", dir.join("devlab"))
        .current_dir(dir)
        .stdin(Stdio::null())
        .output()
        .expect("rust-script is on the lab machine");
    let said = format!(
        "{}{}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    );
    let log = fs::read_to_string(&log).unwrap_or_default();
    (o, said, log)
}

/// The example built, before a test starts its clock: rust-script builds a script the first time it runs it (each
/// test's copy is its own, in a cache every check starts empty), and a bound on what a run waits is no bound on
/// that build - under load it alone took longer than the 18 s of the tail test (2026-12-14, two checks together).
/// The build is a dry run with a log of its own: it reaches nothing and leaves the test's files as they were.
fn built(dir: &Path) {
    let o = common::quiet("rust-script")
        .arg(dir.join("groups.rs"))
        .args([
            "--dry-run",
            "--log",
            dir.join("build.log").to_str().unwrap(),
        ])
        .env("LPOCO_ATTENDED_DEVLAB", dir.join("devlab"))
        .current_dir(dir)
        .stdin(Stdio::null())
        .output()
        .expect("rust-script is on the lab machine");
    assert!(
        o.status.success(),
        "the example did not build: {}",
        String::from_utf8_lossy(&o.stderr)
    );
}

fn waybacks(dir: &Path) -> String {
    fs::read_to_string(dir.join("waybacks")).unwrap_or_default()
}

#[test]
fn two_groups_and_a_step_run_in_order_each_steps_logged_under_its_group() {
    let dir = tmp("order");
    let (o, said, log) = run(&dir, &[]);
    assert_eq!(o.status.code(), Some(0), "{said}");
    let at = |t: &str| {
        said.find(t)
            .unwrap_or_else(|| panic!("{t} not said: {said}"))
    };
    assert!(
        at("reach the phone") < at("the phone answers")
            && at("the phone answers") < at("do the work")
            && at("do the work") < at("the inner part")
            && at("the inner part") < at("work unless told not to")
            && at("work unless told not to") < at("the work is done")
            && at("the work is done") < at("all done"),
        "{said}"
    );
    assert!(said.contains("all 5 steps passed"), "{said}");
    for l in [
        "begin reach the phone > the phone answers",
        "ok reach the phone > the shell is up",
        "begin do the work > the inner part > work unless told not to",
        "ok do the work > the work is done",
        "begin all done",
    ] {
        assert!(log.contains(l), "{l} not in the log:\n{log}");
    }
    assert_eq!(waybacks(&dir), "", "a way back ran on a run that passed");
}

#[test]
fn a_dry_run_lists_the_groups_nested_names_the_way_backs_and_reaches_nothing() {
    let dir = tmp("dry");
    let (o, said, _) = run(&dir, &["--dry-run"]);
    assert_eq!(o.status.code(), Some(0), "{said}");
    for l in [
        "group: reach the phone (way back: leave the outer mark)",
        "  check 1: the phone answers - dry run, not run",
        "group: do the work",
        "  group: the inner part (way back: leave the inner mark)",
        "    step 3: work unless told not to - dry run, not run",
        "  check 4: the work is done - dry run, not run",
        "step 5: all done - dry run, not run",
    ] {
        assert!(said.lines().any(|x| x == l), "{l} not listed:\n{said}");
    }
    assert!(!dir.join("calls").exists(), "the phone was reached: {said}");
}

#[test]
fn a_failing_step_runs_the_way_backs_of_its_groups_once_innermost_first_and_stops_the_run() {
    let dir = tmp("fail");
    fs::write(dir.join("fail-here"), "").unwrap();
    let (o, said, log) = run(&dir, &[]);
    assert_eq!(o.status.code(), Some(1), "{said}");
    assert!(
        said.contains("work unless told not to") && said.contains("do the work > the inner part"),
        "the failing step and its groups are not named: {said}"
    );
    assert!(
        !said.contains("the work is done"),
        "the run went on: {said}"
    );
    assert!(!said.contains("all done"), "the run went on: {said}");
    assert_eq!(waybacks(&dir), "inner\nouter\n", "{said}");
    assert!(
        log.contains("FAIL do the work > the inner part > work unless told not to"),
        "{log}"
    );
    assert!(
        log.contains("way-back") && log.contains("leave the inner mark"),
        "the way back is not in the log:\n{log}"
    );
}

#[test]
fn a_group_that_never_started_has_no_way_back_to_run() {
    let dir = tmp("later");
    fs::write(dir.join("fail-here"), "").unwrap();
    // starting at the inner part: the outer "reach the phone" group is skipped whole, so its way back is not owed
    let (o, said, _) = run(&dir, &["--from", "the inner part"]);
    assert_eq!(o.status.code(), Some(1), "{said}");
    assert_eq!(waybacks(&dir), "inner\n", "{said}");
}

#[test]
fn from_can_name_a_group_or_a_step_in_one() {
    let dir = tmp("from");
    let (o, said, _) = run(&dir, &["--from", "do the work"]);
    assert_eq!(o.status.code(), Some(0), "{said}");
    assert!(
        said.contains("the phone answers - skipped (before --from)"),
        "{said}"
    );
    assert!(said.contains("work unless told not to") && said.contains("all done"));
    assert!(
        !said.contains("work unless told not to - skipped"),
        "a group named by --from was skipped: {said}"
    );
    let (o, said, _) = run(&dir, &["--from", "the work is done"]);
    assert_eq!(o.status.code(), Some(0), "{said}");
    assert!(
        said.contains("work unless told not to - skipped (before --from)"),
        "{said}"
    );
    let (o, said, _) = run(&dir, &["--from", "no such group"]);
    assert_eq!(o.status.code(), Some(2), "{said}");
    assert!(
        said.contains("\"reach the phone\"") && said.contains("\"the inner part\""),
        "the groups are not among the names offered: {said}"
    );
}

/// The library's groups (examples/ready.rs) over a device.toml that declares its kernels.
fn ready(name: &str, manifest: &str, args: &[&str]) -> (Output, String) {
    let dir = tmp(name);
    fs::write(dir.join("device.toml"), manifest).unwrap();
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let src = fs::read_to_string(root.join("examples/ready.rs")).unwrap();
    let git = src
        .lines()
        .find(|l| l.starts_with("//! lpoco-attended = { git"))
        .unwrap();
    let local = format!("//! lpoco-attended = {{ path = \"{}\" }}", root.display());
    fs::write(dir.join("ready.rs"), src.replace(git, &local)).unwrap();
    let o = common::quiet("rust-script")
        .arg(dir.join("ready.rs"))
        .args(args)
        .args(["--log", dir.join("run.log").to_str().unwrap()])
        .env("LPOCO_ATTENDED_DEVLAB", dir.join("devlab"))
        .current_dir(&dir)
        .stdin(Stdio::null())
        .output()
        .unwrap();
    let said = format!(
        "{}{}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    );
    (o, said)
}

const KERNELS: &str =
    "[device]\ncodename = \"xiaomi-surya\"\n[kernels]\ntest = [\"pmicwdt\", \"mainline\"]\nkept = \"mainline\"\n";

#[test]
fn phone_ready_and_leave_known_good_are_groups_whose_kernels_come_from_device_toml() {
    let (o, said) = ready("lib", KERNELS, &["--dry-run"]);
    assert_eq!(o.status.code(), Some(0), "{said}");
    for l in [
        "group: the phone is ready on pmicwdt (way back: reboot into the default kernel (kept: mainline))",
        "  step 1: boot pmicwdt once - dry run, not run",
        "  check 2: the phone answers - dry run, not run",
        "  check 3: the shell answers - dry run, not run",
        "check 4: the driver is bound - dry run, not run",
        "group: leave the phone on its known good (settles the way backs of finished groups)",
        "  step 5: reboot into the default kernel (kept: mainline) - dry run, not run",
        "  check 6: the phone goes down - dry run, not run",
        "  check 7: the phone answers - dry run, not run",
    ] {
        assert!(said.lines().any(|x| x == l), "{l} not listed:\n{said}");
    }
}

#[test]
fn a_device_that_lists_no_such_test_kernel_stops_the_run_before_it_starts() {
    let (o, said) = ready(
        "lib-missing",
        "[device]\ncodename = \"xiaomi-surya\"\n[kernels]\ntest = [\"other\"]\n",
        &["--dry-run"],
    );
    assert_eq!(o.status.code(), Some(2), "{said}");
    assert!(
        said.contains("pmicwdt") && said.contains("[kernels] test"),
        "{said}"
    );
}

#[test]
fn a_step_that_panics_still_runs_the_way_backs_owed_and_exits_1() {
    let dir = tmp("panic");
    fs::write(dir.join("panic-here"), "").unwrap();
    let (o, said, log) = run(&dir, &[]);
    assert_eq!(o.status.code(), Some(1), "{said}");
    assert_eq!(waybacks(&dir), "inner\nouter\n", "{said}");
    assert!(
        log.contains("PANIC") && log.contains("FAIL"),
        "the panic is not in the log:\n{log}"
    );
}

#[test]
fn a_settling_group_that_finished_leaves_the_way_backs_of_finished_groups_settled() {
    let dir = tmp("settled");
    fs::write(dir.join("settle-here"), "").unwrap();
    fs::write(dir.join("fail-after"), "").unwrap();
    let (o, said, log) = run(&dir, &[]);
    assert_eq!(o.status.code(), Some(1), "{said}");
    assert!(said.contains("work after settling"), "{said}");
    assert_eq!(
        waybacks(&dir),
        "",
        "a way back ran after the phone was put back: {said}"
    );
    assert!(!log.contains("way-back"), "{log}");
}

#[test]
fn a_settling_group_that_failed_settles_nothing() {
    let dir = tmp("settle-failed");
    fs::write(dir.join("settle-here"), "").unwrap();
    fs::write(dir.join("fail-settling"), "").unwrap();
    let (o, said, _) = run(&dir, &[]);
    assert_eq!(o.status.code(), Some(1), "{said}");
    assert_eq!(waybacks(&dir), "inner\nouter\n", "{said}");
}

#[test]
fn without_a_settling_group_a_later_failure_still_runs_the_way_backs_of_finished_groups() {
    let dir = tmp("not-settled");
    fs::write(dir.join("fail-here"), "").unwrap();
    let (o, said, _) = run(&dir, &[]);
    assert_eq!(o.status.code(), Some(1), "{said}");
    assert_eq!(waybacks(&dir), "inner\nouter\n", "{said}");
}

#[test]
fn a_settling_group_nested_deeper_settles_the_finished_groups_but_not_the_open_one_around_it() {
    let dir = tmp("settle-nested");
    fs::write(dir.join("settle-nested"), "").unwrap();
    fs::write(dir.join("fail-after"), "").unwrap();
    let (o, said, _) = run(&dir, &[]);
    assert_eq!(o.status.code(), Some(1), "{said}");
    assert_eq!(waybacks(&dir), "wrapper\n", "{said}");
}

/// Start the example as a run of its own process group, as a terminal's foreground job is, its output in files.
fn start(dir: &Path) -> std::process::Child {
    use std::os::unix::process::CommandExt;
    let out = fs::File::create(dir.join("said")).unwrap();
    common::quiet("rust-script")
        .arg(dir.join("groups.rs"))
        .args(["--log", dir.join("run.log").to_str().unwrap()])
        .env("LPOCO_ATTENDED_DEVLAB", dir.join("devlab"))
        .current_dir(dir)
        .stdin(Stdio::null())
        .stdout(out.try_clone().unwrap())
        .stderr(out)
        .process_group(0)
        .spawn()
        .expect("rust-script is on the lab machine")
}

/// Wait up to a minute for a file the example's step or way back leaves when it begins.
fn wait_for(dir: &Path, file: &str) {
    for _ in 0..600 {
        if dir.join(file).exists() {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    panic!("{file} never appeared: {}", said_so_far(dir));
}

fn said_so_far(dir: &Path) -> String {
    fs::read_to_string(dir.join("said")).unwrap_or_default()
}

/// Send `signal` to the run's whole process group, as a terminal does for Ctrl-C.
fn send_to_group(run: &std::process::Child, signal: &str) {
    let to = format!("-{}", run.id());
    let ok = Command::new("kill")
        .args([&format!("-{signal}"), "--", &to])
        .status()
        .unwrap();
    assert!(ok.success());
}

fn ended_by(dir: &Path, signal: &str, code: i32) {
    let mut run = start(dir);
    wait_for(dir, "holding");
    send_to_group(&run, signal);
    let status = run.wait().unwrap();
    let said = said_so_far(dir);
    let log = fs::read_to_string(dir.join("run.log")).unwrap_or_default();
    assert_eq!(status.code(), Some(code), "{said}");
    assert!(
        said.contains(&format!("stopped by SIG{signal}")),
        "the signal is not named: {said}"
    );
    assert_eq!(waybacks(dir), "inner\nouter\n", "{said}");
    assert!(
        log.contains(&format!(
            "SIGNAL do the work > the inner part > work unless told not to: SIG{signal}:"
        )),
        "the signal is not in the log:\n{log}"
    );
    assert!(!said.contains("all done"), "the run went on: {said}");
}

#[test]
fn a_sigint_mid_step_runs_the_way_backs_owed_innermost_first_and_exits_130() {
    let dir = tmp("sigint");
    fs::write(dir.join("hold-here"), "").unwrap();
    ended_by(&dir, "INT", 130);
}

#[test]
fn a_sigterm_mid_step_runs_the_way_backs_owed_innermost_first_and_exits_143() {
    let dir = tmp("sigterm");
    fs::write(dir.join("hold-here"), "").unwrap();
    ended_by(&dir, "TERM", 143);
}

#[test]
fn a_second_signal_during_the_way_back_does_not_cut_it_short() {
    let dir = tmp("twice");
    fs::write(dir.join("hold-here"), "").unwrap();
    fs::write(dir.join("slow-back"), "").unwrap();
    let mut run = start(&dir);
    wait_for(&dir, "holding");
    send_to_group(&run, "INT");
    wait_for(&dir, "backing");
    send_to_group(&run, "INT");
    let status = run.wait().unwrap();
    assert_eq!(status.code(), Some(130), "{}", said_so_far(&dir));
    assert_eq!(waybacks(&dir), "inner\nouter\n", "{}", said_so_far(&dir));
}

#[test]
fn a_third_signal_during_a_way_back_that_hangs_ends_the_run_naming_the_way_back_left_unfinished() {
    let dir = tmp("thrice");
    fs::write(dir.join("hold-here"), "").unwrap();
    fs::write(dir.join("hang-back"), "").unwrap();
    let mut run = start(&dir);
    wait_for(&dir, "holding");
    send_to_group(&run, "INT");
    wait_for(&dir, "backing");
    let began = std::time::Instant::now();
    send_to_group(&run, "INT");
    send_to_group(&run, "TERM");
    let status = run.wait().unwrap();
    let said = said_so_far(&dir);
    let log = fs::read_to_string(dir.join("run.log")).unwrap_or_default();
    assert_eq!(status.code(), Some(3), "{said}");
    assert!(log.contains("left unfinished by a third signal"), "{log}");
    assert!(!waybacks(&dir).contains("outer"), "the outer way back ran");
    assert!(
        said.contains("way back \"leave the inner mark\" left unfinished"),
        "the way back left is not named: {said}"
    );
    assert!(
        said.contains("by hand"),
        "no word on the phone by hand: {said}"
    );
    assert!(
        began.elapsed() < std::time::Duration::from_secs(20),
        "the hang was waited out"
    );
}

#[test]
fn a_sighup_mid_step_runs_the_way_backs_owed_and_exits_129() {
    let dir = tmp("sighup");
    fs::write(dir.join("hold-here"), "").unwrap();
    ended_by(&dir, "HUP", 129);
}

#[test]
fn a_signal_in_a_step_that_tries_again_ends_the_run_at_once_not_after_the_tries() {
    let dir = tmp("retry");
    fs::write(dir.join("retry-here"), "").unwrap();
    built(&dir);
    let began = std::time::Instant::now();
    ended_by(&dir, "TERM", 143);
    assert!(
        began.elapsed() < std::time::Duration::from_secs(40),
        "the 60 tries were waited out"
    );
}

#[test]
fn a_call_whose_output_never_ends_fails_its_step_after_the_tail_bound_and_the_way_backs_run() {
    // the call exits at once, but a daemon it started holds its output open: the tail of the call never comes
    let dir = tmp("tail");
    fs::write(dir.join("tail-here"), "").unwrap();
    built(&dir);
    let began = std::time::Instant::now();
    let (o, said, log) = run(&dir, &["--tail-limit", "2"]);
    assert!(
        began.elapsed() < std::time::Duration::from_secs(18),
        "the tail was waited out: {said}"
    );
    assert_eq!(o.status.code(), Some(1), "{said}");
    assert!(
        said.contains("work unless told not to") && said.contains("2 s"),
        "the step and the bound are not named: {said}"
    );
    assert!(!said.contains("all done"), "the run went on: {said}");
    assert_eq!(waybacks(&dir), "inner\nouter\n", "{said}");
    assert!(
        log.contains("FAIL do the work > the inner part > work unless told not to")
            && log.contains("2 s"),
        "{log}"
    );
}

#[test]
fn a_tail_limit_that_is_not_a_number_of_seconds_is_refused_before_any_step() {
    let dir = tmp("tail-bad");
    let (o, said, _) = run(&dir, &["--tail-limit", "soon"]);
    assert_eq!(o.status.code(), Some(2), "{said}");
    assert!(said.contains("tail-limit"), "{said}");
    assert!(!dir.join("calls").exists(), "a step ran: {said}");
}

#[test]
// Item attended-bounds-enforced-at-run-time: a call inside a bounded step gets the time the step has left.
fn a_call_in_a_bounded_step_is_cut_at_the_steps_bound_naming_it_and_the_way_backs_run() {
    let dir = tmp("bound");
    fs::write(dir.join("bound-here"), "3\n").unwrap();
    built(&dir);
    let began = std::time::Instant::now();
    let (o, said, log) = run(&dir, &[]);
    assert!(
        began.elapsed() < std::time::Duration::from_secs(30),
        "the call was waited out: {said}"
    );
    assert_eq!(o.status.code(), Some(1), "{said}");
    assert!(
        said.contains("a bounded step") && said.contains("bound of 3 s"),
        "the step and its bound are not named: {said}"
    );
    assert!(!said.contains("all done"), "the run went on: {said}");
    assert_eq!(waybacks(&dir), "inner\nouter\n", "{said}");
    assert!(
        log.contains("FAIL a bounded step") && log.contains("bound of 3 s"),
        "{log}"
    );
}

#[test]
fn an_unbounded_step_keeps_its_calls_unlimited() {
    let dir = tmp("unbound");
    let (o, said, _) = run(&dir, &[]);
    assert_eq!(o.status.code(), Some(0), "{said}");
}
