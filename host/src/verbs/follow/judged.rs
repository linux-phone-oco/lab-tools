//! What a host program says about the lab, asked of it as a process: whether its `check` passes and what its `plan`
//! lists as root commands. The installed host judges the baseline; the one just installed judges the release.

use crate::state::State;
use lpoco_host::follow;
use std::path::Path;
use std::process::Command as Proc;

/// What a host program says about the lab: whether its `check` passes, the tail of what it printed, and the root
/// commands its `plan` lists (None when the plan failed or has no such section).
pub(super) struct Judged {
    pub(super) check_ok: bool,
    pub(super) check_tail: String,
    pub(super) root: Option<Vec<String>>,
}

impl Judged {
    pub(super) fn of(host: &str, lab: &str) -> Result<Judged, String> {
        Self::run_judged(host, lab, &[])
    }

    /// The baseline before a tool is followed: the moved tools are off their pins by definition, so their own FAIL
    /// lines are not held against the host.
    pub(super) fn before_tools(host: &str, lab: &str, tools: &[String]) -> Result<Judged, String> {
        Self::run_judged(host, lab, tools)
    }

    fn run_judged(host: &str, lab: &str, ignore: &[String]) -> Result<Judged, String> {
        let run = |verb: &str| {
            Proc::new(host)
                .args([verb, "--lab", lab])
                .output()
                .map_err(|e| format!("cannot run {host} {verb}: {e}"))
        };
        let check = run("check")?;
        let plan = run("plan")?;
        let (check_ok, check_tail) = follow::judge_check_without(
            check.status.code(),
            &String::from_utf8_lossy(&check.stdout),
            ignore,
        );
        Ok(Judged {
            check_ok,
            check_tail,
            root: plan
                .status
                .success()
                .then(|| follow::plan_root_commands(&String::from_utf8_lossy(&plan.stdout)))
                .flatten(),
        })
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
