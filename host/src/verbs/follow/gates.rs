//! When follow may act: inside `[follow] window`, with no phone's keeper holding the lab, and not too soon after a
//! failed try. Each says so and returns true when it holds follow back.

use super::kept::tried_file;
use crate::follow_success::epoch_now;
use crate::state::State;
use lpoco_host::{follow, timer};
use std::fs;
use std::process::Command as Proc;

/// `[follow] window` declared and the time of day outside it: says so; the next timer run looks again.
pub(super) fn outside_window(st: &State) -> Result<bool, String> {
    let Some(window) = st.lab.follow.as_ref().and_then(|f| f.window.as_deref()) else {
        return Ok(false);
    };
    let span = timer::parse_window("[follow]", window)?;
    let clock = clock_now(st)?;
    let minute = timer::parse_clock(&clock)
        .ok_or_else(|| format!("the time of day {clock:?} is not HH:MM"))?;
    if timer::in_window(span, minute) {
        return Ok(false);
    }
    println!("waits: it is {clock}, outside the window {window} a release is installed in; the next timer run looks again");
    Ok(true)
}

/// The time of day, HH:MM local: LPOCO_CLOCK, else the system's.
fn clock_now(st: &State) -> Result<String, String> {
    if let Some(c) = &st.clock {
        return Ok(c.trim().to_string());
    }
    let o = Proc::new("date")
        .arg("+%H:%M")
        .output()
        .map_err(|e| format!("cannot read the time of day (date): {e}"))?;
    if !o.status.success() {
        return Err("cannot read the time of day: date failed".into());
    }
    Ok(String::from_utf8_lossy(&o.stdout).trim().to_string())
}

/// Says so and returns true when a phone's keeper holds the lab now.
pub(super) fn waits_for_keeper(st: &State, what: &str) -> bool {
    let held = follow::held_leases(&st.home, &st.found, &lease_age);
    for (phone, who) in &held {
        println!("waits: {who} keeps {phone}; {what} is installed in a window with no keeper");
    }
    !held.is_empty()
}

/// A keeper lease's holder and the time since its last renewal.
pub(super) fn lease_age(holder_file: &str) -> Option<(String, std::time::Duration)> {
    let who = fs::read_to_string(holder_file).ok()?;
    let age = fs::metadata(holder_file)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| std::time::SystemTime::now().duration_since(t).ok())
        .unwrap_or_default();
    Some((who.trim().to_string(), age))
}

/// Says so and returns true when `release` failed a try that began less than `[follow] every` ago: a timer run is
/// never held (it comes `every` after the last began), a manual run or a restart is. Without `[follow]` there is
/// no `every`, so no limit.
pub(super) fn tried_too_lately(st: &State, release: &str, what: &str) -> Result<bool, String> {
    let Some(every) = st.lab.follow.as_ref().map(|f| f.every.as_str()) else {
        return Ok(false);
    };
    let Some(every_s) = timer::every_seconds(every) else {
        return Ok(false);
    };
    let tried = fs::read_to_string(tried_file(&st.home))
        .ok()
        .and_then(|t| follow::parse_tried(&t));
    let Some(wait) = follow::retry_wait(tried, release, every_s, epoch_now()?) else {
        return Ok(false);
    };
    println!(
        "waits: {what} failed its last try less than {every} ago; it is tried again in {} min",
        wait.div_ceil(60)
    );
    Ok(true)
}
