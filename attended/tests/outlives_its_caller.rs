//! A run whose caller died goes on to its end as if the caller were there. On 2026-12-29 the lab machine's oomd
//! killed the whole app an agent's run had been started from: the run had stepped out to a scope of its own and
//! lived on, with the dead session's pipes as its standard output and error.
//!
//! The caller here is a process of its own that holds the read end of the run's one pipe (standard output and error
//! together, as an agent's shell takes them), killed with SIGKILL while a step is running. The run is held to one
//! CPU as the agents' runs are, so where there is a user systemd it has left for app.slice. The procedure is
//! examples/unheard.rs, which prints and starts programs as a lab's own steps do.

mod common;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::time::{Duration, Instant};

/// What tells a run that is held still from one that ends.
const BOUND: Duration = Duration::from_secs(120);

/// What the run says in its log, once, where its caller's output is gone.
const LOST: &str = "what the run says is not read any more";

fn example() -> PathBuf {
    let here = std::env::current_exe().unwrap();
    here.ancestors()
        .map(|d| d.join("examples").join("unheard"))
        .find(|p| p.is_file())
        .unwrap_or_else(|| panic!("examples/unheard is not built beside {}", here.display()))
}

fn folder(name: &str, markers: &[&str]) -> PathBuf {
    let d = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("unheard-{name}"));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    fs::write(
        d.join("device.toml"),
        "[device]\ncodename = \"xiaomi-surya\"\n",
    )
    .unwrap();
    for marker in markers {
        fs::write(d.join(marker), "").unwrap();
    }
    d
}

/// The caller of a run: a process of its own that reads the run's one pipe and keeps what it read in `heard`.
struct Caller(Child);

impl Caller {
    fn of(dir: &Path, run: &mut Command) -> Caller {
        let mut reader = Command::new("cat")
            .stdin(Stdio::piped())
            .stdout(fs::File::create(dir.join("heard")).unwrap())
            .spawn()
            .unwrap();
        let pipe = std::os::fd::OwnedFd::from(reader.stdin.take().unwrap());
        run.stdout(pipe.try_clone().unwrap()).stderr(pipe);
        Caller(reader)
    }

    /// SIGKILL: nothing is read from now on, and every write of the run to its caller fails.
    fn killed(mut self) {
        self.0.kill().unwrap();
        self.0.wait().unwrap();
    }
}

fn read(dir: &Path, file: &str) -> String {
    fs::read_to_string(dir.join(file)).unwrap_or_default()
}

/// The first CPU this test may use.
fn one_cpu() -> String {
    let status = fs::read_to_string("/proc/self/status").unwrap();
    let list = status
        .lines()
        .find_map(|l| l.strip_prefix("Cpus_allowed_list:"))
        .unwrap();
    list.trim().split([',', '-']).next().unwrap().to_string()
}

fn wait_until(what: &str, dir: &Path, mut done: impl FnMut() -> bool) {
    let until = Instant::now() + BOUND;
    while !done() {
        assert!(
            Instant::now() < until,
            "no {what}:\n{}{}",
            read(dir, "heard"),
            read(dir, "run.log")
        );
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// The procedure, held to one CPU, in the folder `dir`, with no input.
fn procedure_in(dir: &Path) -> Command {
    let mut command = common::quiet("taskset");
    command
        .args(["-c", &one_cpu()])
        .arg(example())
        .args(["--log", "run.log"])
        .current_dir(dir)
        .stdin(Stdio::null());
    command
}

/// The procedure run, its caller killed while its first step is running; how it ended and what it left.
fn run_past_its_caller(dir: &Path) -> (ExitStatus, String) {
    let mut command = procedure_in(dir);
    let caller = Caller::of(dir, &mut command);
    let mut run = command.spawn().unwrap();
    drop(command);
    wait_until("first step", dir, || {
        dir.join("holding").exists() && read(dir, "heard").contains("step 1: hold")
    });
    caller.killed();
    fs::write(dir.join("go"), "").unwrap();
    wait_until("end of the run", dir, || run.try_wait().unwrap().is_some());
    let status = run.wait().unwrap();
    let left = format!(
        "status: {status}\n--- heard before the caller was killed\n{}--- steps that ran\n{}--- way back\n{}--- inside\n{}--- run.log\n{}",
        read(dir, "heard"),
        read(dir, "ran"),
        read(dir, "waybacks"),
        read(dir, "inside"),
        read(dir, "run.log"),
    );
    (status, left)
}

/// The run went through: every step, no way back, the status and the log's last line of a run that passed, and the
/// caller's loss said once.
fn went_through(dir: &Path, status: ExitStatus, left: &str) {
    assert_eq!(status.code(), Some(0), "{left}");
    assert_eq!(read(dir, "ran"), "hold\nwords\nchild\nlast\n", "{left}");
    assert_eq!(read(dir, "waybacks"), "", "{left}");
    assert!(left.contains("end : all steps passed"), "{left}");
    assert_eq!(left.matches(LOST).count(), 1, "{left}");
}

/// What is still on its way when the run ends reaches a caller that reads.
#[test]
fn a_caller_that_reads_gets_every_line_to_the_end() {
    let dir = folder("read", &["much", "own-words", "own-child", "go"]);
    let output = procedure_in(&dir).output().unwrap();
    let said = String::from_utf8_lossy(&output.stdout);
    let log = read(&dir, "run.log");
    assert_eq!(output.status.code(), Some(0), "{log}");
    assert_eq!(said.matches(" of much said ").count(), 1000, "{log}");
    assert!(said.contains("the program says"), "{said}");
    assert!(said.contains("all 4 steps passed"), "{said}");
    assert!(!log.contains(LOST), "{log}");
}

/// A caller that is alive and takes nothing, as a paused pager, holds the run's end for a moment only, and what it
/// loses by that is in the log.
#[test]
fn a_caller_that_takes_nothing_does_not_hold_the_run_and_the_log_says_so() {
    let dir = folder("takes-nothing", &["much", "go"]);
    let mut run = procedure_in(&dir)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    wait_until("end of the run", &dir, || run.try_wait().unwrap().is_some());
    let log = read(&dir, "run.log");
    assert_eq!(run.wait().unwrap().code(), Some(0), "{log}");
    assert_eq!(read(&dir, "ran"), "hold\nwords\nchild\nlast\n", "{log}");
    assert_eq!(log.matches(LOST).count(), 1, "{log}");
    assert!(log.contains("did not take the end"), "{log}");
}

/// The bridge the labs use: `CMD > run.out 2>&1 < /dev/null`, watched by a `tail -f run.out` of a second call, the
/// caller and the tail killed. The caller is a shell that waits for the run; the shell between them outlives it and
/// keeps the run's status in `status`.
#[test]
fn a_run_whose_outputs_are_a_file_goes_through_when_its_caller_is_killed() {
    let dir = folder("bridge", &["own-words", "own-child"]);
    let mut caller = common::quiet("sh")
        .args([
            "-c",
            "sh -c '\"$@\"; echo $? > status' run \"$@\" > run.out 2>&1 < /dev/null & wait",
            "caller",
        ])
        .args(["taskset", "-c", &one_cpu()])
        .arg(example())
        .args(["--log", "run.log"])
        .current_dir(&dir)
        .spawn()
        .unwrap();
    wait_until("output's file", &dir, || dir.join("run.out").exists());
    let mut tail = Command::new("tail")
        .args(["-f", "run.out"])
        .current_dir(&dir)
        .stdout(fs::File::create(dir.join("watched")).unwrap())
        .spawn()
        .unwrap();
    wait_until("first step", &dir, || {
        dir.join("holding").exists() && read(&dir, "watched").contains("step 1: hold")
    });
    for watcher in [&mut caller, &mut tail] {
        watcher.kill().unwrap();
        watcher.wait().unwrap();
    }
    fs::write(dir.join("go"), "").unwrap();
    wait_until("end of the run", &dir, || {
        read(&dir, "status").ends_with('\n')
    });
    let left = format!(
        "status: {}--- steps that ran\n{}--- way back\n{}--- the output's file\n{}--- run.log\n{}",
        read(&dir, "status"),
        read(&dir, "ran"),
        read(&dir, "waybacks"),
        read(&dir, "run.out"),
        read(&dir, "run.log"),
    );
    println!("{left}");
    assert_eq!(read(&dir, "status"), "0\n", "{left}");
    assert_eq!(read(&dir, "ran"), "hold\nwords\nchild\nlast\n", "{left}");
    assert_eq!(read(&dir, "waybacks"), "", "{left}");
    for line in [
        "step 1: hold",
        "the lab's own words",
        "and its own on standard error",
        "the program says",
        "and on standard error",
        "step 4: last",
    ] {
        assert!(read(&dir, "run.out").contains(line), "no `{line}`:\n{left}");
    }
    assert!(left.contains("end : all steps passed"), "{left}");
    assert!(!left.contains(LOST), "{left}");
}

#[test]
fn a_run_whose_caller_is_killed_goes_through_and_says_it_once_in_the_log() {
    let dir = folder("library", &[]);
    let (status, left) = run_past_its_caller(&dir);
    println!("{left}");
    went_through(&dir, status, &left);
}

#[test]
fn a_labs_own_println_does_not_end_a_run_whose_caller_is_killed() {
    let dir = folder("own-words", &["own-words"]);
    let (status, left) = run_past_its_caller(&dir);
    println!("{left}");
    went_through(&dir, status, &left);
}

#[test]
fn a_program_that_inherits_the_runs_output_does_not_die_of_the_callers_death() {
    let dir = folder("own-child", &["own-child"]);
    let (status, left) = run_past_its_caller(&dir);
    println!("{left}");
    went_through(&dir, status, &left);
}

#[test]
fn a_run_that_fails_after_its_caller_is_killed_takes_its_way_back_and_keeps_its_status() {
    let dir = folder("fails", &["fails", "own-words", "own-child"]);
    let (status, left) = run_past_its_caller(&dir);
    println!("{left}");
    assert_eq!(status.code(), Some(1), "{left}");
    assert_eq!(read(&dir, "ran"), "hold\nwords\nchild\nlast\n", "{left}");
    assert_eq!(read(&dir, "waybacks"), "back\n", "{left}");
    assert!(left.contains("way-back leave the mark: ok"), "{left}");
    assert_eq!(left.matches(LOST).count(), 1, "{left}");
}
