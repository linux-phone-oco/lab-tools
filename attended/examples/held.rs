//! A procedure that reaches nothing, for the tests of what may end a run (tests/way_back_holds.rs): its steps and
//! way backs only write files in the folder it runs in. The step "work" waits for the file `go` and then fails.
//! `panic-between` lets it pass and panics in the entry file's own code after it; `long-name` lets it pass and adds
//! a failing step whose name is longer than a pipe holds. `slow-back` makes a way back take a while and
//! `panic-back` makes the inner way back panic.

use lpoco_attended::prelude::*;
use std::io::Write;
use std::path::Path;
use std::time::{Duration, Instant};

fn wrote(file: &str, line: &str) -> Result<(), String> {
    std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(file)
        .and_then(|mut f| writeln!(f, "{line}"))
        .map_err(|e| format!("{file}: {e}"))
}

fn marks(word: &'static str) -> Step {
    Step::new(Kind::Do, &format!("leave the {word} mark"), move || {
        if word == "inner" && Path::new("panic-back").exists() {
            panic!("boom in the way back");
        }
        if Path::new("slow-back").exists() {
            wrote("backing", word)?;
            // a program the way back waits for: a signal sent to the run's process group must not end it either
            let mut sleep = std::process::Command::new("sleep");
            sleep.arg("2");
            let out = lpoco_attended::host(sleep, "", None)?;
            if !out.status.success() {
                return Err(format!("the way back's program was cut: {}", out.status));
            }
        }
        wrote("waybacks", word)
    })
}

fn work() -> Result<(), String> {
    wrote("holding", "")?;
    let until = Instant::now() + Duration::from_secs(120);
    while !Path::new("go").exists() {
        if Instant::now() > until {
            return Err("no go came".to_string());
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    if Path::new("panic-between").exists() || Path::new("long-name").exists() {
        Ok(())
    } else {
        Err("told to fail".to_string())
    }
}

fn main() {
    let _run = procedure("held", "xiaomi-surya");
    run_group(
        group(
            "reach",
            [Step::new(Kind::Check, "it is there", || {
                Ok::<(), String>(())
            })],
        )
        .way_back(marks("outer")),
    );
    run_group(group(
        "do",
        [Item::from(
            group("part", [Step::new(Kind::Do, "work", work)]).way_back(marks("inner")),
        )],
    ));
    if Path::new("panic-between").exists() {
        panic!("boom between the steps");
    }
    if Path::new("long-name").exists() {
        run_step(Step::new(Kind::Do, &"x".repeat(400_000), || {
            Err::<(), String>("told to fail".to_string())
        }));
    }
    run_step(Step::new(Kind::Do, "all done", || Ok::<(), String>(())));
}
