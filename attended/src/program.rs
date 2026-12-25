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
    /// `--stage NAME`, where the run was asked for a part of its procedure. Reading it here is not looking at it as
    /// the entry file does ([`crate::stage`]): a procedure with no stages still refuses the flag
    pub stage: Option<String>,
}

/// Ask it after `procedure(..)`.
pub fn run_info() -> RunInfo {
    let c = config();
    RunInfo {
        device: c.device.clone(),
        dry: c.dry,
        devlab: c.devlab.clone(),
        log: c.log.clone(),
        stage: c.stage.clone(),
    }
}

/// A line of the run's log, under `kind` (a word) and `name`.
pub fn record(kind: &str, name: &str, detail: &str) {
    crate::log::note(kind, name, detail);
}

/// Lines of the run's log that must be there whatever happens to this process or to the machine's power: written and
/// synced, the file and its folder, before this returns. A procedure writes so what puts a phone back, before it
/// changes anything; an error says it may not be on the disk, and nothing is to be changed then.
pub fn record_synced(kind: &str, name: &str, lines: &[String]) -> Result<(), String> {
    crate::log::note_synced(kind, name, lines)
}

/// The signal that asked this run to end, where one came and the way backs have not begun. The run ends by itself at
/// the end of the step; a step that waits on something a signal must not cut asks this to say that it waits.
pub fn signalled() -> Option<&'static str> {
    crate::stop::came().map(|(_, name)| name)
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
