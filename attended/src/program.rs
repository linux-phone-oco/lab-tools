//! What a program built on this library asks of its own run, beside the steps: the device's file and the lab
//! program the run was given, a line of the run's log, and a host command run as the run's calls are (a signal cuts
//! it, a step's bound cuts it). A procedure's entry file needs none of this.

use crate::config::config;
use std::path::PathBuf;
use std::process::{Command, Output};

/// The run as it was asked for.
pub struct RunInfo {
    /// the device.toml of the procedure's device, absolute
    pub device: PathBuf,
    /// `--dry-run` (or `--export`): nothing is reached and nothing is changed
    pub dry: bool,
    /// the lab program that reaches the phone (`LPOCO_ATTENDED_DEVLAB`, else `devlab`)
    pub devlab: String,
    /// the log the run writes
    pub log: PathBuf,
}

/// Ask it after `procedure(..)`.
pub fn run_info() -> RunInfo {
    let c = config();
    RunInfo {
        device: c.device.clone(),
        dry: c.dry,
        devlab: c.devlab.clone(),
        log: c.log.clone(),
    }
}

/// A line of the run's log, under `kind` (a word) and `name`.
pub fn record(kind: &str, name: &str, detail: &str) {
    crate::log::note(kind, name, detail);
}

/// Run a host command with `stdin` on its standard input: its output when it ended, whatever its status. A signal
/// ends the wait, the running step's bound cuts it, and `limit` does where one is given.
pub fn host(
    command: Command,
    stdin: &str,
    limit: Option<std::time::Duration>,
) -> Result<Output, String> {
    crate::bounds::host_call(command, stdin, limit, config().tail_limit).map_err(|e| e.to_string())
}
