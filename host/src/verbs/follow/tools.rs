//! `follow` for tools of other projects: each declared tool whose pin moved is installed from its release at the pin,
//! at once (decision 2026-11-23: a tool outside the family never drives a phone, so no keeper's lease holds it back and
//! none is taken; only the family keeps the lease window), judged by the host's own `check` and
//! stepped back (binary and stamp) when the install fails or the check fails where it did not before. No pin is
//! landed: the pin is what moved.
//! Kept in memory only: a run killed after the install and before its check leaves the new tool, unchecked.

use super::gates::{outside_window, tried_too_lately};
use super::judged::{host_program, say_carried, Baseline, Judged};
use super::kept::{remember_failed_try, tried_file};
use crate::follow_success::keep_success;
use crate::host_files::replace_file;
use crate::measure::tool_plans;
use crate::release_install::install_tools;
use crate::state::State;
use lpoco_host::{check_answer::no_worse, stamp_path, ToolPlan, FAMILY, OLD_NAMES};
use std::fs;

/// `follow` for tools of other projects, as the module says.
pub(super) fn follow_tools(
    st: &State,
    now: bool,
    began: u64,
    moved: Vec<ToolPlan>,
) -> Result<i32, String> {
    let words = moved_words(&moved);
    if !now {
        println!("{words}: `lpoco host follow now` installs it at once (inside the follow window) and checks it");
        return Ok(0);
    }
    if outside_window(st)? {
        return Ok(0);
    }
    let key = format!("tools:{words}").replace(' ', "_");
    if tried_too_lately(st, &key, &words)? {
        return Ok(0);
    }
    let names: Vec<String> = moved.iter().map(|t| t.name.clone()).collect();
    let installed: Vec<&str> = names.iter().map(String::as_str).collect();
    let Some(before) = Baseline::take(&host_program(st), &st.lab_path, "a tool")? else {
        return Ok(1);
    };
    let previous = save_tools(st, &moved)?;
    println!("following: {words}");
    let stepped_back = |why: String| {
        restore_tools(&previous)
            .map_err(|e| format!("{why}; and the tools could not be put back ({e})"))?;
        remember_failed_try(&st.home, &key, began);
        Err(format!("{why}; {words} is back as it was"))
    };
    if let Err(why) = install_tools(st, moved) {
        return stepped_back(why);
    }
    let after = match Judged::of(&host_program(st), &st.lab_path) {
        Ok(a) => a,
        Err(why) => return stepped_back(why),
    };
    let carried = match no_worse(&before.failed, after.check, &installed, &[]) {
        Ok(carried) => carried,
        Err(why) => {
            return stepped_back(format!(
                "the host's check failed with the new tool, worse than before: {why}"
            ))
        }
    };
    let _ = fs::remove_file(tried_file(&st.home));
    keep_success(&st.home);
    say_carried(&words, &carried);
    println!("followed: {words} is installed and checked");
    Ok(0)
}

/// The declared tools of other projects whose installed copy is not the one lab.toml pins: installed already (a tool
/// that was never installed is prepare's to bring in) and not a program of the family (follow's other path).
pub(super) fn moved_tools(st: &State) -> Vec<ToolPlan> {
    tool_plans(st)
        .into_iter()
        .filter(|t| {
            !t.ok()
                && !t.steps.is_empty()
                && t.installed_by.is_none()
                && !FAMILY.contains(&t.name.as_str())
                && !OLD_NAMES.iter().any(|(old, _)| *old == t.name)
                && (t.found.is_some() || t.on_path)
        })
        .collect()
}

/// The moved tools in words: `rhizoid v0.3.6 -> v0.3.8`.
fn moved_words(tools: &[ToolPlan]) -> String {
    tools
        .iter()
        .map(|t| {
            format!(
                "{} {} -> {}",
                t.name,
                t.found.as_deref().unwrap_or("?"),
                t.pinned
            )
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// What each moved tool's binary and stamp held, to step back to (None: not there).
type SavedTools = Vec<(String, Option<Vec<u8>>)>;

fn save_tools(st: &State, tools: &[ToolPlan]) -> Result<SavedTools, String> {
    tools
        .iter()
        .flat_map(|t| {
            [
                format!("{}/.local/bin/{}", st.home, t.name),
                stamp_path(&st.home, &t.name),
            ]
        })
        .map(|p| match fs::read(&p) {
            Ok(b) => Ok((p, Some(b))),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok((p, None)),
            Err(e) => Err(format!("cannot keep {p} to step back to: {e}")),
        })
        .collect()
}

/// Puts each tool and its stamp back; every one is tried, and what could not be put back is named.
fn restore_tools(previous: &SavedTools) -> Result<(), String> {
    let failed: Vec<String> = previous
        .iter()
        .filter_map(|(to, bytes)| match bytes {
            Some(b) => {
                let mode = if to.contains("/.local/share/") {
                    0o644
                } else {
                    0o755
                };
                replace_file(to, b, mode)
                    .err()
                    .map(|e| format!("{to}: {e}"))
            }
            None => match fs::remove_file(to) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => Some(format!("{to}: {e}")),
                _ => None,
            },
        })
        .collect();
    if failed.is_empty() {
        Ok(())
    } else {
        Err(failed.join("; "))
    }
}
