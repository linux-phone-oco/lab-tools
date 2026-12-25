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
    /// Run a script on the phone as the user; its output (standard output and error) when it exits 0. Standard
    /// output that is not text (UTF-8) fails the call: fetch a file with `lpoco lab phone root`, byte for byte.
    pub fn sh(&self, script: &str) -> Result<String, String> {
        self.via("sh", script, Reading::Words)
    }

    /// Run a script on the phone as root.
    pub fn root(&self, script: &str) -> Result<String, String> {
        self.via("root", script, Reading::Words)
    }

    /// The kernel log, to be searched for a text: over ssh and adb a driver's stray byte in it does not fail the
    /// step (over telnet devlab itself refuses such output).
    pub(crate) fn kernel_log(&self) -> Result<String, String> {
        self.via("root", "dmesg", Reading::Searched)
    }

    pub(crate) fn via(&self, who: &str, script: &str, reading: Reading) -> Result<String, String> {
        match &self.0 {
            None => call_devlab(
                &["phone", who],
                script,
                "the phone",
                "the phone's script",
                reading,
            ),
            Some(name) => call_devlab(
                &["phone", who, "--connection", name],
                script,
                "the phone",
                &format!("the phone's script on connection {name}"),
                reading,
            ),
        }
    }
}

/// Run devlab itself on this computer (`devlab ARGS`, e.g. `kernel try NAME`): its output when it exits 0, its
/// output named when it does not. A dry run reaches nothing.
pub(crate) fn devlab(args: &[&str]) -> Result<String, String> {
    let failed = format!("devlab {}", args.join(" "));
    call_devlab(args, "", "devlab", &failed, Reading::Words)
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
            crate::say_err!("{err}");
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

/// How a call's standard output is read.
#[derive(Clone, Copy)]
pub(crate) enum Reading {
    /// As words the procedure keeps or compares: text, or the call fails.
    Words,
    /// Only searched for a text of ours (the kernel log): a byte that is no text is nothing it looks for.
    Searched,
}

/// What a call said, standard output then standard error (which is for a person, and shown as it can be). None
/// when the output is to be read as words and is not text.
fn said_by(stdout: Vec<u8>, stderr: &[u8], reading: Reading) -> Option<String> {
    let out = match reading {
        Reading::Words => String::from_utf8(stdout).ok()?,
        Reading::Searched => String::from_utf8_lossy(&stdout).into_owned(),
    };
    Some(out + &String::from_utf8_lossy(stderr))
}

/// One call to devlab for the device of this run, its input on standard input; what it said (standard output and
/// error) when it exits 0. `reached` names what a dry run does not reach, `failed` how a failure is worded. A
/// call past the call limit is cut and fails.
fn call_devlab(
    args: &[&str],
    stdin: &str,
    reached: &str,
    failed: &str,
    reading: Reading,
) -> Result<String, String> {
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
    if o.status.success() {
        let out = said_by(o.stdout, &o.stderr, reading).ok_or_else(|| {
            let line = stdin.trim_start().lines().next().unwrap_or_default();
            format!("{failed} {line:?}: it succeeded, but its output is not text (UTF-8)")
        })?;
        note_out(&out);
        Ok(out)
    } else {
        // a failure's words are for a person
        let out = said_by(o.stdout, &o.stderr, Reading::Searched).unwrap_or_default();
        Err(format!(
            "{failed} exited {}: {}",
            o.status
                .code()
                .map_or("by signal".into(), |c| c.to_string()),
            out.trim()
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn output_read_as_words_is_text_or_nothing_and_a_searched_log_is_shown_as_it_can_be() {
        let said = |out: &[u8], reading| said_by(out.to_vec(), b"err \x80", reading);
        assert_eq!(
            said(b"ok\n", Reading::Words),
            Some("ok\nerr \u{fffd}".to_string()),
            "standard error is for a person"
        );
        assert_eq!(said(b"a\x80\n", Reading::Words), None);
        assert_eq!(
            said(b"a\x80 Oops\n", Reading::Searched),
            Some("a\u{fffd} Oops\nerr \u{fffd}".to_string())
        );
    }
}
