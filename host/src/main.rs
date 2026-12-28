//! lpoco-host: the lab host prepared from declarations (run as `lpoco host ...`). `plan` (the default) changes
//! nothing; `prepare now` changes only what differs; `check` reads. See cli.rs for the invocation surface.
//!
//! This file is the dispatcher: the invocation parsed into a command, the lock a changing run holds, one call a
//! verb (verbs/), each reached by its `run` only. What the verbs share is a module each: state (the declarations,
//! read once), measure, host_files, needs_report, root_commands, root_steps, share_check, follow_success, github,
//! release_install, timer_units.

mod cli;
mod follow_success;
mod github;
mod host_files;
mod host_lock;
mod measure;
mod needs_report;
mod release_install;
mod root_commands;
mod root_steps;
mod share_check;
mod state;
mod timer_units;
mod verbs;

use argenv_resolve::{InputResolveExt, OnProblems, Resolution};
use cli::{Command, Contract};
use host_lock::Taken;

const VERSION: &str = env!("CARGO_PKG_VERSION");

fn main() {
    let r = Contract::parse_and_lint(OnProblems::FailOnError);
    if Contract::HELP.get_from(&r).unwrap_or(false) {
        print!("{}", cli::usage("lpoco-host", "The lab host prepared from declarations (run as lpoco host). Commands: plan (the default; changes nothing on the host, only fetches each declaration's clone), prepare now (changes only what differs), follow [now] (a newer family release installed when no keeper holds a phone, checked, its pin landed), clones [now] (the shared clones under lab.toml [clones] fast-forwarded when clean and on main, any other named), releases [now] (the release PR waiting in each lab.toml [releases] repository landed with land --release), check (reads, and exercises the share as the lab user), revoke now (removes the standing grant once the check passes)."));
        return;
    }
    if Contract::VERSION.get_from(&r).unwrap_or(false) {
        println!("lpoco-host {VERSION}");
        return;
    }
    let code = match run(&r) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("lpoco-host: {e}");
            2
        }
    };
    std::process::exit(code);
}

fn run(r: &Resolution) -> Result<i32, String> {
    let command = Contract::COMMAND.get_from(r).unwrap_or(Command::Plan);
    let now = Contract::NOW.get_from(r).as_deref() == Some("now");
    if matches!(command, Command::Family) {
        // answered before the lab is read
        return verbs::family::run();
    }
    let _lock = match host_lock::take_for(r, command, now)? {
        Taken::Go(lock) => lock,
        Taken::Waits => return Ok(0),
    };
    let st = state::load(r)?;
    match command {
        Command::Plan => {
            verbs::plan::run(&st);
            Ok(0)
        }
        Command::Prepare => verbs::prepare::run(&st, now),
        Command::Check => verbs::check::run(&st),
        Command::Follow => verbs::follow::run(&st, now),
        Command::Clones => verbs::clones::run(&st, now),
        Command::Releases => verbs::releases::run(&st, now),
        Command::Targets => verbs::targets::run(&st),
        Command::Family => unreachable!("answered before the lab is read"),
        Command::Revoke => verbs::revoke::run(&st, now),
    }
}
