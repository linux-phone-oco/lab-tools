//! A procedure that reaches nothing, for the tests of a run whose caller dies (tests/outlives_its_caller.rs): its
//! steps and way back only write files in the folder it runs in. The step "hold" waits for the file `go`. Then, as
//! a lab's own steps do: with `own-words` the entry file's code prints with `println!` and `eprintln!`; with
//! `own-child` a program of the lab's own, which inherits the run's standard output and error, says something on
//! both and must succeed. With `much` the entry file says some 100 KiB. With `fails` the last step fails.

use lpoco_attended::prelude::*;
use std::io::Write;
use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant};

fn wrote(file: &str, line: &str) -> Result<(), String> {
    std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(file)
        .and_then(|mut f| writeln!(f, "{line}"))
        .map_err(|e| format!("{file}: {e}"))
}

fn hold() -> Result<(), String> {
    wrote("ran", "hold")?;
    let read = |file| std::fs::read_to_string(file).unwrap_or_default();
    wrote("inside", &read("/proc/self/cgroup"))?;
    wrote("holding", "")?;
    let until = Instant::now() + Duration::from_secs(120);
    while !Path::new("go").exists() {
        if Instant::now() > until {
            return Err("no go came".to_string());
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    Ok(())
}

fn own_words() -> Result<(), String> {
    if Path::new("much").exists() {
        // more than one pipe holds, less than the caller's and the run's own hold together
        for line in 0..1000 {
            println!("line {line:04} of much said {}", "x".repeat(72));
        }
    }
    if Path::new("own-words").exists() {
        println!("the lab's own words");
        eprintln!("and its own on standard error");
    }
    wrote("ran", "words")
}

fn own_child() -> Result<(), String> {
    if Path::new("own-child").exists() {
        // as a lab's step starts one: its output is the run's
        let said = Command::new("sh")
            .args([
                "-c",
                "echo the program says && echo and on standard error >&2",
            ])
            .status()
            .map_err(|e| format!("sh: {e}"))?;
        if !said.success() {
            return Err(format!("the lab's program ended with {said}"));
        }
    }
    wrote("ran", "child")
}

fn last() -> Result<(), String> {
    wrote("ran", "last")?;
    match Path::new("fails").exists() {
        true => Err("told to fail".to_string()),
        false => Ok(()),
    }
}

fn main() {
    let _run = procedure("unheard", "xiaomi-surya");
    run_group(
        group(
            "the run",
            [
                Step::new(Kind::Do, "hold", hold),
                Step::new(Kind::Do, "the lab's own words", own_words),
                Step::new(Kind::Do, "a program of the lab's own", own_child),
                Step::new(Kind::Do, "last", last),
            ],
        )
        .way_back(Step::new(Kind::Do, "leave the mark", || {
            wrote("waybacks", "back")
        })),
    );
}
