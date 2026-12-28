//! What a host program says about the lab, asked of it as a process: what its `check` answers and what its `plan`
//! lists as root commands. The installed host gives the baseline; the one just installed is set against it.

use crate::state::State;
use lpoco_host::check_answer::{read_check, Carried, Checked};
use lpoco_host::follow;
use std::path::Path;
use std::process::Command as Proc;

/// What a host program says about the lab: its `check`'s answer, and the root commands its `plan` lists (None when
/// the plan failed or has no such section).
pub(super) struct Judged {
    pub(super) check: Checked,
    pub(super) root: Option<Vec<String>>,
}

impl Judged {
    pub(super) fn of(host: &str, lab: &str) -> Result<Judged, String> {
        let run = |verb: &str| {
            Proc::new(host)
                .args([verb, "--lab", lab])
                .output()
                .map_err(|e| format!("cannot run {host} {verb}: {e}"))
        };
        let check = run("check")?;
        let plan = run("plan")?;
        Ok(Judged {
            check: read_check(check.status.code(), &String::from_utf8_lossy(&check.stdout)),
            root: plan
                .status
                .success()
                .then(|| follow::plan_root_commands(&String::from_utf8_lossy(&plan.stdout)))
                .flatten(),
        })
    }
}

/// What the installed host says before anything is touched: what an install is set against, not a gate of its own.
pub(super) struct Baseline {
    pub(super) failed: Vec<String>,
    pub(super) root: Option<Vec<String>>,
}

impl Baseline {
    /// None, and said, when the check gives nothing to compare `what` with.
    pub(super) fn take(host: &str, lab: &str, what: &str) -> Result<Option<Baseline>, String> {
        let said = Judged::of(host, lab)
            .map_err(|e| format!("{e}; nothing to compare {what} with, nothing is changed"))?;
        match said.check {
            Checked::Ran(failed) => Ok(Some(Baseline {
                failed,
                root: said.root,
            })),
            Checked::NoAnswer(why) => {
                println!("waits: the host's own check gives nothing to compare {what} with ({why}); it is followed once the check answers");
                Ok(None)
            }
        }
    }
}

/// Each fault follow carried past, one line each, so none is followed over in silence.
pub(super) fn say_carried(followed: &str, carried: &[Carried]) {
    let said = format!("follows {followed} although the host's check failed before and after");
    for fault in carried {
        match fault {
            Carried::Same(line) => println!("{said}: {line} (not this release's)"),
            Carried::Reworded { before, now } => println!(
                "{said}; same check, different words - not judged: before: {before}; now: {now}"
            ),
        }
    }
}

/// The installed host, else this very program.
pub(super) fn host_program(st: &State) -> String {
    let installed = format!("{}/.local/bin/lpoco-host", st.home);
    if Path::new(&installed).exists() {
        installed
    } else {
        std::env::current_exe()
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or(installed)
    }
}
