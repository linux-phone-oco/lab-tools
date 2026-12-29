//! A run whose caller died goes on to its end as if the caller were there. On 2026-12-29 the lab machine's oomd
//! killed the whole app an agent's run had been started from: the run had stepped out to a scope of its own and
//! lived on, with the dead session's pipes as its standard output and error.
//!
//! The caller here is a process of its own that holds the read end of the run's one pipe (standard output and error
//! together, as an agent's shell takes them), killed with SIGKILL while the boot is running. The run is held to one
//! CPU as the agents' runs are, so where there is a user systemd it has left for app.slice. The phone is a stand-in:
//! `fastboot` and `adb` on PATH, which record what they were asked, and the loopback shell and receiver of
//! tests/common/loopback.rs. The plan is tests/fixtures/plans/walleye-root-in-ram.toml: boot, push, enter.

mod common;

use common::loopback::{hex, receiver, shell_server};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::time::{Duration, Instant};

/// What tells a run that is held still from one that ends.
const BOUND: Duration = Duration::from_secs(120);

/// What the run says in its log, once, where its caller's output is gone.
const LOST: &str = "the caller no longer takes the run's output";

/// The stand-in fastboot: it records the call, says something on both of its outputs, and its `boot` waits for the
/// file `go`, so that the caller can be killed while a step is running.
const FASTBOOT: &str = "#!/bin/sh\n\
    echo \"fastboot $*\" >> calls\n\
    echo \"the stand-in fastboot says: $*\"; echo \"and on standard error: $*\" >&2\n\
    case \"$3\" in boot)\n\
      { cat /proc/self/cgroup; grep Cpus_allowed_list /proc/self/status; } > inside; touch holding\n\
      while [ ! -e go ]; do sleep 0.05; done;;\n\
    esac\n";

const ADB: &str =
    "#!/bin/sh\necho \"adb $*\" >> calls\necho device; echo \"adb on standard error\" >&2\n";

/// The plan, its stand-ins and images in a folder of this test's own; `check` is the check of its last step.
fn lab(name: &str, check: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("unheard-{name}"));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("bin")).unwrap();
    let root: Vec<u8> = (0..100_000u32).map(|i| (i % 247) as u8).collect();
    fs::write(dir.join("boot.img"), b"boot").unwrap();
    fs::write(dir.join("root.tar.gz"), &root).unwrap();
    for (program, script) in [("fastboot", FASTBOOT), ("adb", ADB)] {
        let file = dir.join("bin").join(program);
        fs::write(&file, script).unwrap();
        assert!(Command::new("chmod")
            .arg("+x")
            .arg(&file)
            .status()
            .unwrap()
            .success());
    }
    let (push_port, held, _receiving) = receiver();
    let shell_port = shell_server(held);
    let plan = include_str!("fixtures/plans/walleye-root-in-ram.toml")
        .replace("172.16.43.1", "127.0.0.1")
        .replace("shell_port = 23", &format!("shell_port = {shell_port}"))
        .replace("port = 9001", &format!("port = {push_port}"))
        .replace(&"0".repeat(64), &hex(b"boot"))
        .replace(&"1".repeat(64), &hex(&root))
        .replace("check = \"test -e /mm/sbin/init\"", check);
    fs::write(dir.join("install.toml"), plan).unwrap();
    dir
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
            read(dir, "install.log")
        );
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// The stand-ins before every other program of the name.
fn path_of(dir: &Path) -> String {
    format!(
        "{}:{}",
        dir.join("bin").display(),
        std::env::var("PATH").unwrap()
    )
}

/// `image-install run now` in `dir`, held to one CPU, with no input.
fn run_now(dir: &Path) -> Command {
    let mut command = Command::new("taskset");
    command
        .args(["-c", &one_cpu(), env!("CARGO_BIN_EXE_image-install")])
        .args(["run", "now", "--plan", "install.toml"])
        .env("PATH", path_of(dir))
        .env("WALLEYE_SERIAL", "no-such-phone")
        .current_dir(dir)
        .stdin(Stdio::null());
    command
}

/// What is still on its way when the run ends reaches a caller that reads.
#[test]
fn a_caller_that_reads_gets_every_line_to_the_end() {
    let dir = lab("read", "check = \"test -e /mm/sbin/init\"");
    fs::write(dir.join("go"), "").unwrap();
    let output = run_now(&dir).output().unwrap();
    let said = String::from_utf8_lossy(&output.stdout);
    let log = read(&dir, "install.log");
    assert_eq!(output.status.code(), Some(0), "{log}");
    assert!(said.contains("the run is done"), "{said}");
    assert!(!log.contains(LOST), "{log}");
}

/// `image-install run now`, its caller killed while the boot runs; how it ended and what it left.
fn run_past_its_caller(dir: &Path) -> (ExitStatus, String) {
    let mut command = run_now(dir);
    let caller = Caller::of(dir, &mut command);
    let mut run = command.spawn().unwrap();
    drop(command);
    wait_until("boot running", dir, || {
        dir.join("holding").exists() && read(dir, "heard").contains("step 1 (boot boot)")
    });
    caller.killed();
    fs::write(dir.join("go"), "").unwrap();
    wait_until("end of the run", dir, || run.try_wait().unwrap().is_some());
    let status = run.wait().unwrap();
    let left = format!(
        "status: {status}\n--- heard before the caller was killed\n{}--- the stand-ins' calls\n{}--- inside\n{}--- install.log\n{}",
        read(dir, "heard"),
        read(dir, "calls"),
        read(dir, "inside"),
        read(dir, "install.log"),
    );
    (status, left)
}

/// The bridge the labs use: `CMD > run.out 2>&1 < /dev/null`, watched by a `tail -f run.out` of a second call, the
/// caller and the tail killed while the boot runs. The caller is a shell that waits for the run; the shell between
/// them outlives it and keeps the run's status in `status`. The status, and what was left.
fn run_by_the_bridge(dir: &Path) -> (String, String) {
    let mut caller = Command::new("sh")
        .args([
            "-c",
            "sh -c '\"$@\"; echo $? > status' run \"$@\" > run.out 2>&1 < /dev/null & wait",
            "caller",
        ])
        .args([
            "taskset",
            "-c",
            &one_cpu(),
            env!("CARGO_BIN_EXE_image-install"),
        ])
        .args(["run", "now", "--plan", "install.toml"])
        .env("PATH", path_of(dir))
        .env("WALLEYE_SERIAL", "no-such-phone")
        .current_dir(dir)
        .spawn()
        .unwrap();
    wait_until("output's file", dir, || dir.join("run.out").exists());
    let mut tail = Command::new("tail")
        .args(["-f", "run.out"])
        .current_dir(dir)
        .stdout(fs::File::create(dir.join("heard")).unwrap())
        .spawn()
        .unwrap();
    wait_until("boot running", dir, || {
        dir.join("holding").exists() && read(dir, "heard").contains("step 1 (boot boot)")
    });
    for watcher in [&mut caller, &mut tail] {
        watcher.kill().unwrap();
        watcher.wait().unwrap();
    }
    fs::write(dir.join("go"), "").unwrap();
    wait_until("end of the run", dir, || {
        read(dir, "status").ends_with('\n')
    });
    let left = format!(
        "status: {}--- the stand-ins' calls\n{}--- run.out\n{}--- install.log\n{}",
        read(dir, "status"),
        read(dir, "calls"),
        read(dir, "run.out"),
        read(dir, "install.log"),
    );
    (read(dir, "status"), left)
}

#[test]
fn a_run_whose_output_is_a_file_runs_every_step_when_its_caller_is_killed() {
    let dir = lab("bridge-passes", "check = \"test -e /mm/sbin/init\"");
    let (status, left) = run_by_the_bridge(&dir);
    println!("{left}");
    assert_eq!(status, "0\n", "{left}");
    assert!(left.contains("> sh -c 'test -e /mm/sbin/init'"), "{left}");
    assert!(!left.contains(LOST), "{left}");
}

#[test]
fn a_run_whose_output_is_a_file_takes_its_way_back_and_says_why_when_its_caller_is_killed() {
    let dir = lab("bridge-fails", "check = \"false\"\ncheck_wait = 2");
    let (status, left) = run_by_the_bridge(&dir);
    println!("{left}");
    assert_eq!(status, "2\n", "{left}");
    assert!(left.contains("< back on answered"), "{left}");
    assert!(
        read(&dir, "run.out").contains("image-install: step 3 (enter root) failed"),
        "{left}"
    );
    assert!(!left.contains(LOST), "{left}");
}

#[test]
fn a_run_whose_caller_is_killed_runs_every_later_step_and_ends_as_it_would() {
    let dir = lab("passes", "check = \"test -e /mm/sbin/init\"");
    let (status, left) = run_past_its_caller(&dir);
    println!("{left}");
    assert_eq!(status.code(), Some(0), "{left}");
    for step in [
        "> sha256sum /tmp/root.tar.gz",
        "> sh -c 'test -e /mm/sbin/init'",
    ] {
        assert!(left.contains(step), "no `{step}`:\n{left}");
    }
    assert_eq!(left.matches(LOST).count(), 1, "{left}");
}

#[test]
fn a_run_that_fails_after_its_caller_is_killed_takes_its_way_back_and_keeps_its_status() {
    let dir = lab("fails", "check = \"false\"\ncheck_wait = 2");
    let (status, left) = run_past_its_caller(&dir);
    println!("{left}");
    assert_eq!(status.code(), Some(2), "{left}");
    for step in ["> way back", "< way back sent", "< back on answered"] {
        assert!(left.contains(step), "no `{step}`:\n{left}");
    }
    assert!(left.contains("adb -s no-such-phone get-state"), "{left}");
    // the run's end, which only the caller would have been told
    assert!(
        left.contains("the run failed: step 3 (enter root)"),
        "{left}"
    );
    assert_eq!(left.matches(LOST).count(), 1, "{left}");
}
