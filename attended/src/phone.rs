//! The phone and the programs that reach it: devlab, and `lpoco-bringup image ensure`.

use crate::bounds::host_call;
use crate::config::config;
use crate::log::{note, note_out};
use crate::state::STATE;
use std::process::Command;

/// The phone, reached through devlab: by the device's default connection, or by one it names ([connections.NAME]).
#[derive(Clone, Debug)]
pub struct Phone(Option<String>);

/// The phone by its default connection (device.toml [connection]).
pub fn phone() -> Phone {
    Phone(None)
}

/// The phone by the connection NAME the device declares ([connections.NAME]): the system that answers there, for a
/// phone that boots more than one (walleye's Android beside its test images). A step that reaches a system not
/// answering on it fails saying which connection it tried.
pub fn phone_on(name: &str) -> Phone {
    Phone(Some(name.to_string()))
}

impl Phone {
    /// Run a script on the phone as the user; its output (standard output and error) when it exits 0.
    pub fn sh(&self, script: &str) -> Result<String, String> {
        self.via("sh", script)
    }

    /// Run a script on the phone as root.
    pub fn root(&self, script: &str) -> Result<String, String> {
        self.via("root", script)
    }

    fn via(&self, who: &str, script: &str) -> Result<String, String> {
        match &self.0 {
            None => call_devlab(&["phone", who], script, "the phone", "the phone's script"),
            Some(name) => call_devlab(
                &["phone", who, "--connection", name],
                script,
                "the phone",
                &format!("the phone's script on connection {name}"),
            ),
        }
    }
}

/// Run devlab itself on this computer (`devlab ARGS`, e.g. `kernel try NAME`): its output when it exits 0, its
/// output named when it does not. A dry run reaches nothing.
pub(crate) fn devlab(args: &[&str]) -> Result<String, String> {
    call_devlab(args, "", "devlab", &format!("devlab {}", args.join(" ")))
}

/// `lpoco-bringup image ensure NAME` for the device of this run (`--dry-run`: only where it would come from, which
/// reads and changes nothing, so a dry run asks it too): what it said on standard output, trimmed, when it exits 0.
/// A build takes minutes, so no limit is put on it, except the deadline of a bounded step.
pub(crate) fn ensure_image(name: &str, dry_run: bool) -> Result<String, String> {
    let mut cmd = Command::new(&config().bringup);
    cmd.args(["image", "ensure", name]);
    if dry_run {
        cmd.arg("--dry-run");
    }
    cmd.arg("--device").arg(&config().device);
    let failed = format!("lpoco-bringup image ensure {name}");
    let o = host_call(cmd, "", None, config().tail_limit).map_err(|e| format!("{failed}: {e}"))?;
    let (out, err) = (
        String::from_utf8_lossy(&o.stdout).trim().to_string(),
        String::from_utf8_lossy(&o.stderr).trim().to_string(),
    );
    if o.status.success() {
        if !err.is_empty() {
            note_out(&format!("{err}\n"));
            eprintln!("{err}");
        }
        // the answer is the last line: one store path (absolute, and there), or one `NAME: ORIGIN (PATH)` line
        let line = out.lines().last().unwrap_or("").trim().to_string();
        let absolute = dry_run || std::path::Path::new(&line).is_absolute();
        if line.is_empty() || !absolute || (!dry_run && !std::path::Path::new(&line).exists()) {
            return Err(format!("{failed} gave no path to an image: {out:?}"));
        }
        Ok(line)
    } else {
        Err(format!("{failed} exited {}: {err}", o.status))
    }
}

/// One call to devlab for the device of this run, its input on standard input; what it said (standard output and
/// error) when it exits 0. `reached` names what a dry run does not reach, `failed` how a failure is worded. A
/// call past the call limit is cut and fails.
fn call_devlab(args: &[&str], stdin: &str, reached: &str, failed: &str) -> Result<String, String> {
    if config().export && matches!(args, ["phone", "sh" | "root", ..]) {
        // the script is the check's: filed under the step, not sent, and answered with nothing
        let step = STATE.lock().unwrap_or_else(|e| e.into_inner()).step.clone();
        // one log line: a backslash is written `\\` and a newline `\n`, so the script is read back whole
        note(
            "script",
            &step,
            &stdin.replace('\\', "\\\\").replace('\n', "\\n"),
        );
        return Ok(String::new());
    }
    if config().dry {
        return Err(format!("dry run: {reached} is not reached"));
    }
    let mut cmd = Command::new(&config().devlab);
    cmd.arg("--device").arg(&config().device).args(args);
    let o = host_call(cmd, stdin, config().call_limit, config().tail_limit)
        .map_err(|e| format!("{failed}: {e}"))?;
    let out = format!(
        "{}{}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    );
    if o.status.success() {
        note_out(&out);
        Ok(out)
    } else {
        Err(format!(
            "{failed} exited {}: {}",
            o.status
                .code()
                .map_or("by signal".into(), |c| c.to_string()),
            out.trim()
        ))
    }
}
