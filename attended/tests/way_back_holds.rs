//! A way back depends on nothing around the run: not on a terminal that reads what is said, not on the signals a
//! caller, a shell or a closing connection send, and not on the way backs before it (examples/held.rs, a
//! procedure that only writes files).

mod common;

use std::fs;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

/// The longest a run of this file may take: it is what tells a run that is held still from one that ends.
const BOUND: Duration = Duration::from_secs(90);

fn example() -> PathBuf {
    let here = std::env::current_exe().unwrap();
    here.ancestors()
        .map(|d| d.join("examples").join("held"))
        .find(|p| p.is_file())
        .unwrap_or_else(|| panic!("examples/held is not built beside {}", here.display()))
}

fn folder(name: &str, markers: &[&str]) -> PathBuf {
    let d = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("held-{name}"));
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

/// A run in a process group of its own, as a terminal's foreground job is, its output in pipes of this test.
fn start(dir: &Path) -> Child {
    common::quiet(example())
        .args(["--log", "run.log"])
        .current_dir(dir)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .process_group(0)
        .spawn()
        .unwrap()
}

/// The terminal goes away: nobody reads what the run says, and every write of it from now on is an error.
fn close_output(run: &mut Child) {
    drop(run.stdout.take());
    drop(run.stderr.take());
}

fn send(run: &Child, signal: &str) {
    let ok = Command::new("kill")
        .args([&format!("-{signal}"), "--", &format!("-{}", run.id())])
        .status()
        .unwrap();
    assert!(ok.success(), "kill -{signal}");
}

fn wait_for(dir: &Path, file: &str) {
    let until = Instant::now() + BOUND;
    while !dir.join(file).exists() {
        assert!(Instant::now() < until, "no {file}: {}", log(dir));
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// The exit code, or a panic with the log where the run does not end.
fn end(dir: &Path, run: &mut Child) -> Option<i32> {
    let until = Instant::now() + BOUND;
    loop {
        if let Some(status) = run.try_wait().unwrap() {
            return status.code();
        }
        if Instant::now() > until {
            send(run, "KILL");
            panic!(
                "the run is held still:\n{}",
                log(dir).replace(&"x".repeat(1000), "x..")
            );
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn read(dir: &Path, file: &str) -> String {
    fs::read_to_string(dir.join(file)).unwrap_or_default()
}

fn log(dir: &Path) -> String {
    read(dir, "run.log")
}

fn go(dir: &Path) {
    fs::write(dir.join("go"), "").unwrap();
}

/// Both way backs ran to their end, and the log says so.
fn put_back(dir: &Path) {
    let log = log(dir);
    assert_eq!(read(dir, "waybacks"), "inner\nouter\n", "{log}");
    assert!(log.contains("way-back leave the inner mark: ok"), "{log}");
    assert!(log.contains("way-back leave the outer mark: ok"), "{log}");
}

#[test]
fn a_run_whose_output_is_closed_mid_step_still_runs_the_way_backs_and_the_log_says_the_terminal_is_lost(
) {
    let dir = folder("closed", &[]);
    let mut run = start(&dir);
    wait_for(&dir, "holding");
    close_output(&mut run);
    go(&dir);
    assert_eq!(end(&dir, &mut run), Some(1), "{}", log(&dir));
    put_back(&dir);
    let said = log(&dir)
        .matches("what the run says is not read any more")
        .count();
    assert_eq!(said, 1, "{}", log(&dir));
}

#[test]
fn hang_ups_however_many_never_cut_a_way_back_short() {
    let dir = folder("hang-up", &["slow-back"]);
    let mut run = start(&dir);
    wait_for(&dir, "holding");
    // the terminal closes: the hang-up first, the output gone with it
    send(&run, "HUP");
    close_output(&mut run);
    go(&dir);
    wait_for(&dir, "backing");
    for _ in 0..4 {
        send(&run, "HUP");
        std::thread::sleep(Duration::from_millis(100));
    }
    assert_eq!(end(&dir, &mut run), Some(129), "{}", log(&dir));
    put_back(&dir);
}

#[test]
fn a_ctrl_backslash_ends_the_run_through_its_way_backs() {
    let dir = folder("quit", &[]);
    let mut run = start(&dir);
    wait_for(&dir, "holding");
    send(&run, "QUIT");
    std::thread::sleep(Duration::from_millis(200));
    go(&dir);
    assert_eq!(end(&dir, &mut run), Some(131), "{}", log(&dir));
    put_back(&dir);
}

#[test]
fn what_a_step_failed_for_reaches_the_terminal_where_a_signal_came_meanwhile() {
    let dir = folder("why", &[]);
    let mut run = start(&dir);
    wait_for(&dir, "holding");
    send(&run, "INT");
    std::thread::sleep(Duration::from_millis(200));
    let err = all_of(run.stderr.take().unwrap());
    go(&dir);
    assert_eq!(end(&dir, &mut run), Some(130), "{}", log(&dir));
    let err = err.join().unwrap();
    assert!(err.contains("told to fail"), "{err}");
}

#[test]
fn a_ctrl_z_does_not_hold_the_run_still() {
    let dir = folder("stop", &[]);
    let mut run = start(&dir);
    wait_for(&dir, "holding");
    // and what a read of the terminal from the background sends
    send(&run, "TSTP");
    send(&run, "TTIN");
    std::thread::sleep(Duration::from_millis(200));
    go(&dir);
    assert_eq!(end(&dir, &mut run), Some(1), "{}", log(&dir));
    put_back(&dir);
}

#[test]
fn output_nobody_takes_does_not_hold_the_run_still() {
    // the pipes are kept open and never read, as behind a paused pager: a step's name fills them
    let dir = folder("stuck", &["long-name", "go"]);
    let mut run = start(&dir);
    let code = end(&dir, &mut run);
    let log = log(&dir);
    assert_eq!(code, Some(1), "{}", log.len());
    assert_eq!(read(&dir, "waybacks"), "inner\nouter\n");
    assert!(log.contains("way-back leave the outer mark: ok"));
}

#[test]
fn a_panic_while_nobody_takes_the_output_does_not_hold_the_run_still() {
    let dir = folder("stuck-panic", &["long-name", "go", "panic-back"]);
    // both streams in the one pipe nobody reads, as `2>&1 | less` is
    let mut run = common::quiet("sh")
        .args(["-c", "exec \"$0\" --log run.log 2>&1"])
        .arg(example())
        .current_dir(&dir)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .process_group(0)
        .spawn()
        .unwrap();
    assert_eq!(end(&dir, &mut run), Some(1), "{}", log(&dir).len());
    assert_eq!(read(&dir, "waybacks"), "outer\n");
}

/// What a stream gives, read to its end.
fn all_of(stream: impl std::io::Read + Send + 'static) -> std::thread::JoinHandle<String> {
    std::thread::spawn(move || {
        let mut stream = stream;
        let mut said = Vec::new();
        let _ = stream.read_to_end(&mut said);
        String::from_utf8_lossy(&said).into_owned()
    })
}

#[test]
fn a_terminal_that_takes_output_again_is_given_what_was_said_meanwhile_before_the_run_ends() {
    let dir = folder("paused", &["long-name", "go"]);
    let mut run = start(&dir);
    let until = Instant::now() + BOUND;
    while !log(&dir).contains("way-back leave the outer mark: ok") {
        assert!(Instant::now() < until, "{}", log(&dir).len());
        std::thread::sleep(Duration::from_millis(20));
    }
    // the pager is paused no longer, just as the run is about to end
    std::thread::sleep(Duration::from_millis(500));
    let out = all_of(run.stdout.take().unwrap());
    let err = all_of(run.stderr.take().unwrap());
    assert_eq!(end(&dir, &mut run), Some(1));
    let (out, _) = (out.join().unwrap(), err.join().unwrap());
    // the way back's own line, not the group's header that names it
    assert!(
        out.contains("\nway back: leave the outer mark\n"),
        "lost with the run's end: {}",
        out.len()
    );
}

#[test]
fn an_output_nobody_takes_does_not_silence_the_errors() {
    let dir = folder("one-stuck", &["long-name", "go", "panic-back"]);
    let mut run = start(&dir);
    let err = all_of(run.stderr.take().unwrap());
    assert_eq!(end(&dir, &mut run), Some(1), "{}", log(&dir).len());
    let err = err.join().unwrap();
    assert!(
        err.contains("the way back \"leave the inner mark\" failed"),
        "{}",
        err.len()
    );
}

#[test]
fn a_way_back_that_panics_fails_alone_and_the_ones_owed_before_it_run() {
    let dir = folder("back-panics", &["panic-back", "go"]);
    let mut run = start(&dir);
    assert_eq!(end(&dir, &mut run), Some(1), "{}", log(&dir));
    let log = log(&dir);
    assert_eq!(read(&dir, "waybacks"), "outer\n", "{log}");
    assert!(
        log.contains("FAIL way back leave the inner mark: the way back panicked"),
        "{log}"
    );
    assert!(log.contains("way-back leave the outer mark: ok"), "{log}");
}

#[test]
fn a_panic_between_steps_and_a_way_back_that_panics_leave_the_others_to_run() {
    let dir = folder("between-and-back", &["panic-between", "panic-back", "go"]);
    let mut run = start(&dir);
    assert_eq!(end(&dir, &mut run), Some(101), "{}", log(&dir));
    let log = log(&dir);
    assert_eq!(read(&dir, "waybacks"), "outer\n", "{log}");
    assert!(
        log.contains("FAIL way back leave the inner mark: the way back panicked"),
        "{log}"
    );
    assert!(log.contains("way-back leave the outer mark: ok"), "{log}");
}

#[test]
fn a_panic_in_the_entry_files_own_code_still_runs_the_way_backs_owed() {
    let dir = folder("between", &["panic-between", "go"]);
    let mut run = start(&dir);
    assert_eq!(end(&dir, &mut run), Some(101), "{}", log(&dir));
    assert!(log(&dir).contains("PANIC"), "{}", log(&dir));
    put_back(&dir);
}
