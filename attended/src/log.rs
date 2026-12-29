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
    if let Some(f) = STATE.lock().unwrap_or_else(|e| e.into_inner()).log.as_mut() {
        let _ = line(f, what, step, detail);
    }
}

/// [`note`] from a place that may be called with the run's state held (a print, a panic): false where it was, or no
/// log is open yet, and nothing was written.
pub(crate) fn try_note(what: &str, step: &str, detail: &str) -> bool {
    let mut state = match STATE.try_lock() {
        Ok(state) => state,
        Err(std::sync::TryLockError::Poisoned(e)) => e.into_inner(),
        Err(std::sync::TryLockError::WouldBlock) => return false,
    };
    match state.log.as_mut() {
        Some(f) => line(f, what, step, detail).is_ok(),
        None => false,
    }
}

/// [`try_note`] filed under the step being run.
pub(crate) fn try_note_in_step(what: &str, detail: &str) -> bool {
    let step = match STATE.try_lock() {
        Ok(state) => state.step.clone(),
        Err(std::sync::TryLockError::Poisoned(e)) => e.into_inner().step.clone(),
        Err(std::sync::TryLockError::WouldBlock) => return false,
    };
    try_note(what, &step, detail)
}

fn line(to: &mut impl Write, what: &str, step: &str, detail: &str) -> std::io::Result<()> {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    writeln!(to, "{secs} {what} {step}: {}", detail.replace('\n', " | "))
}

/// Lines of the log that must outlive this process and the machine's power: written, and the file and its folder
/// synced, before the caller goes on. An error is that they may not be on the disk.
pub(crate) fn note_synced(what: &str, step: &str, details: &[String]) -> Result<(), String> {
    let path = &crate::config::config().log;
    let failed = |e: std::io::Error| format!("the log {} is not on the disk: {e}", path.display());
    let mut state = STATE.lock().unwrap_or_else(|e| e.into_inner());
    let f = state.log.as_mut().ok_or("no log is open")?;
    for detail in details {
        line(f, what, step, detail).map_err(failed)?;
    }
    f.sync_all().map_err(failed)?;
    let folder = match path.parent() {
        Some(folder) if !folder.as_os_str().is_empty() => folder,
        _ => std::path::Path::new("."),
    };
    std::fs::File::open(folder)
        .and_then(|d| d.sync_all())
        .map_err(failed)
}
