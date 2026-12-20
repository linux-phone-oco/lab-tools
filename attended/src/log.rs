//! The log a run files: one line for each event, and what the phone said filed under the step it was said to.

use crate::state::STATE;
use std::io::Write;
use std::time::{SystemTime, UNIX_EPOCH};

/// A step's name as it is logged: under the groups it is in, outermost first.
pub(crate) fn label(groups: &[String], name: &str) -> String {
    groups
        .iter()
        .map(String::as_str)
        .chain([name])
        .collect::<Vec<_>>()
        .join(" > ")
}

/// The longest output filed for one call, as it stands on the log line (newlines are written as ` | `); a longer
/// one keeps its last bytes (the end of a dmesg is the recent part) and says how much was cut.
const OUT_MAX: usize = 4000;

/// File what the phone said to the step being run, under that step's name; nothing outside a step. The log is a
/// plain file: a step that makes the phone print a secret files it, so a procedure never prints one.
pub(crate) fn note_out(out: &str) {
    let step = STATE.lock().unwrap_or_else(|e| e.into_inner()).step.clone();
    let flat = out.trim().replace('\r', "").replace('\n', " | ");
    if flat.is_empty() || step.is_empty() {
        return;
    }
    let mut start = flat.len().saturating_sub(OUT_MAX);
    while !flat.is_char_boundary(start) {
        start += 1;
    }
    let cut = if start > 0 {
        format!(
            "[cut: the last {} of {} bytes] ",
            flat.len() - start,
            flat.len()
        )
    } else {
        String::new()
    };
    note("out", &step, &format!("{cut}{}", &flat[start..]));
}

pub(crate) fn note(what: &str, step: &str, detail: &str) {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    if let Some(f) = STATE.lock().unwrap_or_else(|e| e.into_inner()).log.as_mut() {
        let _ = writeln!(f, "{secs} {what} {step}: {}", detail.replace('\n', " | "));
    }
}
