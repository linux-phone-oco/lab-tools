//! `lpoco-health day`: does the phone hold a day by itself (docs item a-phones-day-by-itself; part health/day).
//!
//! A run says `day start`, leaves the phone alone and fetches once at the end. lpoco-day.timer runs `day sample`
//! every 60 s; inside the asked length each appends one line of what the kernel says (sample.rs). `day check`
//! prints the six lines the health check puts in the report (judge.rs); `day end` ends the run.
//!
//! Two files under the reports' folder, in day/ (where pruning, which takes every other .jsonl for a report, does
//! not look): mark.json, the run's start and asked length, and samples.jsonl. Both are lost with the phone's
//! memory where the root is in memory.

mod judge;
mod sample;

use crate::places::Places;
use crate::up;
pub use judge::judges;
use judge::{Limits, Run};
use sample::Sample;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::io::{ErrorKind, Write};
use std::path::PathBuf;

/// The longest silence between two samples of a day still held: two beats of lpoco-day.timer and a half.
const GAP_S: u64 = 150;

/// What samples a marked day (part health/day).
const TIMER: &str = "lpoco-day.timer";

const MARK_SCHEMA: &str = concat!(
    "https://raw.githubusercontent.com/linux-phone-oco/lab-tools/lpoco-health-v",
    env!("CARGO_PKG_VERSION"),
    "/health/schema/day-mark.schema.json"
);

/// The run under way.
#[derive(Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct Mark {
    #[serde(rename = "$schema")]
    schema: String,
    /// The boot the run began on.
    boot: String,
    /// The uptime it began at, seconds.
    up_s: u64,
    /// The length asked, seconds.
    day_s: u64,
}

/// `lpoco-health day VERB`: the exit status, 0 done and 2 not.
pub fn run(places: &Places, verb: Option<&str>, asked: Option<u64>) -> i32 {
    let done = match verb {
        Some("start") => start(places, asked),
        Some("sample") => beat(places),
        Some("check") => {
            check(places);
            Ok(())
        }
        Some("end") => end(places),
        other => Err(format!(
            "day {}? day start [--for SECONDS], sample, check or end",
            other.unwrap_or_default()
        )),
    };
    match done {
        Ok(()) => 0,
        Err(e) => {
            // the level before the words (sd-daemon(3)): the unit's `LogLevelMax=notice` drops a line without one
            eprintln!("<3>lpoco-health day: {e}");
            2
        }
    }
}

/// A new run from now: the old one's samples are dropped, the start is marked and sampled.
fn start(places: &Places, asked: Option<u64>) -> Result<(), String> {
    let day_s = length(places, asked)?;
    sampled_here(places)?;
    let (boot, up_s) = moment(places)?;
    let first = sample::take(places, boot.clone(), up_s);
    forget(places)?;
    keep(places, &first)?;
    let mark = Mark {
        schema: MARK_SCHEMA.into(),
        boot,
        up_s,
        day_s,
    };
    set(places, &mark)?;
    println!("a day of {day_s} s began at {up_s} s of uptime");
    Ok(())
}

/// The timer's beat: a sample, while a run is inside its length on the boot it began on.
fn beat(places: &Places) -> Result<(), String> {
    let Some(mark) = marked(places)? else {
        return Ok(());
    };
    let (boot, up_s) = moment(places)?;
    // past the end by a silence's length there is a sample that reaches the end, or the run has failed
    let last = mark.up_s.saturating_add(mark.day_s).saturating_add(GAP_S);
    if boot == mark.boot && up_s <= last {
        keep(places, &sample::take(places, boot, up_s))?;
    }
    Ok(())
}

fn check(places: &Places) {
    for line in judge::lines(&standing(places), &limits(places)) {
        println!("{line}");
    }
}

/// What health.env says of the day.
fn limits(places: &Places) -> Limits {
    let text = std::fs::read_to_string(&places.env).unwrap_or_default();
    Limits::declared(&crate::read_env(&text))
}

/// The run is over: no more samples and no more verdict. The samples stay until the next start.
fn end(places: &Places) -> Result<(), String> {
    remove(mark_path(places))
}

/// The run as its files tell it now; none where no day is marked.
fn standing(places: &Places) -> Result<Option<Run>, String> {
    let Some(mark) = marked(places)? else {
        return Ok(None);
    };
    let (boot, now_s) = moment(places)?;
    let text = match std::fs::read_to_string(samples_path(places)) {
        Ok(text) => text,
        Err(e) if e.kind() == ErrorKind::NotFound => String::new(),
        Err(e) => return Err(format!("the samples cannot be read: {e}")),
    };
    let end = mark.up_s.saturating_add(mark.day_s);
    let mut samples = Vec::new();
    let mut unread_lines = 0;
    for line in text.lines() {
        match serde_json::from_str::<Sample>(line) {
            Ok(s) if s.boot == mark.boot && s.up_s >= mark.up_s => {
                let reaches = s.up_s >= end;
                samples.push(s);
                if reaches {
                    break;
                }
            }
            Ok(_) => {}
            Err(_) => unread_lines += 1,
        }
    }
    Ok(Some(Run {
        start_s: mark.up_s,
        asked_s: mark.day_s,
        restarted: boot != mark.boot,
        now_s,
        samples,
        unread_lines,
    }))
}

/// The asked length: the run's own words, else the lab's declared day_s.
fn length(places: &Places, asked: Option<u64>) -> Result<u64, String> {
    let day_s = match asked {
        Some(s) => Some(s),
        None => limits(places).day_s?,
    };
    match day_s {
        Some(0) => Err("a day of 0 s holds nothing".into()),
        Some(s) => Ok(s),
        None => Err("how long? --for SECONDS, or [health] day_s in the device's manifest".into()),
    }
}

/// A day nothing samples is found out at its end only: not started.
fn sampled_here(places: &Places) -> Result<(), String> {
    let state = up::systemctl(places, &["is-active", TIMER]);
    match state.as_str() {
        "active" => Ok(()),
        "" => Err(format!(
            "systemctl says nothing of {TIMER}: nothing would sample (part health/day)"
        )),
        _ => Err(format!(
            "{TIMER} is {state}: nothing would sample (part health/day)"
        )),
    }
}

/// This boot and its uptime.
fn moment(places: &Places) -> Result<(String, u64), String> {
    let boot = std::fs::read_to_string(&places.boot_id)
        .map_err(|e| format!("the boot's name cannot be read: {e}"))?;
    Ok((boot.trim().to_string(), up::uptime(places)?))
}

fn folder(places: &Places) -> PathBuf {
    places.out.join("day")
}

fn mark_path(places: &Places) -> PathBuf {
    folder(places).join("mark.json")
}

fn samples_path(places: &Places) -> PathBuf {
    folder(places).join("samples.jsonl")
}

fn marked(places: &Places) -> Result<Option<Mark>, String> {
    let said = |e: String| format!("the day's mark cannot be read: {e}");
    match std::fs::read_to_string(mark_path(places)) {
        Ok(text) => serde_json::from_str(&text)
            .map(Some)
            .map_err(|e| said(e.to_string())),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(e) => Err(said(e.to_string())),
    }
}

/// The mark, whole or not at all, and on storage before the run begins: a hang soon after must not lose it.
fn set(places: &Places, mark: &Mark) -> Result<(), String> {
    let path = mark_path(places);
    let said = |e: std::io::Error| format!("{}: {e}", path.display());
    let line = serde_json::to_string(mark).map_err(|e| e.to_string())?;
    let new = path.with_extension("new");
    let mut file = std::fs::File::create(&new).map_err(said)?;
    file.write_all(format!("{line}\n").as_bytes())
        .and_then(|()| file.sync_all())
        .map_err(said)?;
    std::fs::rename(&new, &path).map_err(said)?;
    std::fs::File::open(folder(places))
        .and_then(|folder| folder.sync_all())
        .map_err(said)
}

fn keep(places: &Places, sample: &Sample) -> Result<(), String> {
    let path = samples_path(places);
    let said = |e: std::io::Error| format!("{}: {e}", path.display());
    std::fs::create_dir_all(folder(places)).map_err(said)?;
    let line = serde_json::to_string(sample).map_err(|e| e.to_string())?;
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
        .map_err(said)?;
    file.write_all(format!("{line}\n").as_bytes()).map_err(said)
}

fn remove(path: PathBuf) -> Result<(), String> {
    match std::fs::remove_file(&path) {
        Err(e) if e.kind() != ErrorKind::NotFound => Err(format!("{}: {e}", path.display())),
        _ => Ok(()),
    }
}

/// The mark first: without it no beat writes into the samples being dropped.
fn forget(places: &Places) -> Result<(), String> {
    remove(mark_path(places))?;
    remove(samples_path(places))
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_mark_has_the_committed_schema() {
        schema_from_types::hold::<super::Mark>("schema/day-mark.schema.json");
    }

    #[test]
    fn a_mark_names_its_schema_at_this_release() {
        assert_eq!(
            super::MARK_SCHEMA,
            schema_from_types::raw_url(
                "linux-phone-oco/lab-tools",
                &format!("lpoco-health-v{}", env!("CARGO_PKG_VERSION")),
                "health/schema/day-mark.schema.json",
            )
        );
    }
}
