//! `lpoco-health up`: the root writes the petter's lease itself, while it is well (part health/up).
//!
//! A phone's default boot has no lab machine beside it, so nobody else renews the lease lpoco-lease-petter reads
//! (lease-petter/README.md: one line, the deadline in seconds of uptime). Each beat of lpoco-up.timer runs `up`
//! once: it runs the phone's one well test and, when that passes, writes `uptime + REACH_S`. In every other case
//! nothing is written, the lease lapses and the petter falls back.
//!
//! The phone's words are in etc/lpoco-health/up.env, two lines: `LEASE=` the petter's `--lease` file and `WELL=` the
//! well test, a program by its full path and its arguments, run without a shell; exit status 0 is well.
//!
//! `up check` is the health check: the timer runs, its last beat wrote, and the lease lies ahead of the uptime.

use crate::places::Places;
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

/// How far ahead of the uptime a beat writes, in seconds. The petter's `--lease-ahead` must be longer, or the petter
/// refuses each lease. Surya's own part, shown on the phone on 2026-12-26 (research surya-default-on-phone).
pub const REACH_S: u64 = 600;

/// The exit status of a beat that found the root not well: nothing written, and no failure of the unit
/// (lpoco-up.service, `SuccessExitStatus=`).
pub const UNWELL: i32 = 3;

/// How often the check asks about a beat still running, and how long between: a beat takes well under a second.
const ASKS: u32 = 5;
const BETWEEN_ASKS: Duration = Duration::from_secs(1);

const DECLARATION: &str = "etc/lpoco-health/up.env";
const SYSTEMCTL: &str = "usr/bin/systemctl";
const TIMER: &str = "lpoco-up.timer";
const SERVICE: &str = "lpoco-up.service";
const TEST: &str = "root-says-up";

/// What the phone declares: the lease's file and the well test's words.
pub struct Declared {
    pub lease: PathBuf,
    well: Vec<String>,
}

/// An absolute path of plain names: no `.`, no `..`, not `/` itself.
fn absolute(word: &str) -> Option<&Path> {
    let path = Path::new(word);
    let plain = path
        .components()
        .skip(1)
        .all(|c| matches!(c, Component::Normal(_)));
    (path.is_absolute() && path.file_name().is_some() && plain).then_some(path)
}

/// The declaration's text, taken whole or not at all.
fn declared(text: &str) -> Result<Declared, String> {
    let (mut lease, mut well) = (None, None);
    for line in text.lines().map(str::trim) {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let (key, value) = line
            .split_once('=')
            .ok_or_else(|| format!("not KEY=VALUE: {line}"))?;
        let place = match key {
            "LEASE" => &mut lease,
            "WELL" => &mut well,
            _ => return Err(format!("{key} is not a key here (LEASE, WELL)")),
        };
        if place.replace(value).is_some() {
            return Err(format!("{key} is said twice"));
        }
    }
    let lease = lease.ok_or("no LEASE=")?;
    let lease =
        absolute(lease).ok_or_else(|| format!("LEASE is no full path of a file: {lease}"))?;
    let well: Vec<String> = well
        .ok_or("no WELL=")?
        .split_whitespace()
        .map(str::to_string)
        .collect();
    if well.first().and_then(|program| absolute(program)).is_none() {
        return Err("WELL names no program by its full path".into());
    }
    // a quoted word would reach the program with its quotes: a test of another name, which may pass for ever
    if well.iter().any(|word| word.contains(['"', '\''])) {
        return Err("WELL takes no quotes: no shell reads it".into());
    }
    Ok(Declared {
        lease: lease.to_path_buf(),
        well,
    })
}

/// A path of the phone under its root.
fn at(places: &Places, path: impl AsRef<Path>) -> PathBuf {
    let path = path.as_ref();
    places.root.join(path.strip_prefix("/").unwrap_or(path))
}

/// The declaration of this root; none when the root declares no writer.
pub fn declaration(places: &Places) -> Result<Option<Declared>, String> {
    match std::fs::read_to_string(at(places, DECLARATION)) {
        Ok(text) => declared(&text)
            .map(Some)
            .map_err(|e| format!("/{DECLARATION}: {e}")),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("/{DECLARATION}: {e}")),
    }
}

/// Whether the well test passes; an error when it gives no answer (not started, or ended by a signal).
fn well(places: &Places, words: &[String]) -> Result<bool, String> {
    let status = Command::new(at(places, &words[0]))
        .args(&words[1..])
        .stdin(Stdio::null())
        .status()
        .map_err(|e| format!("the well test {} cannot be run: {e}", words[0]))?;
    match status.code() {
        Some(code) => Ok(code == 0),
        None => Err(format!(
            "the well test {} gave no answer: {status}",
            words[0]
        )),
    }
}

/// The whole seconds of /proc/uptime: the clock the petter reads the lease by.
pub fn uptime(places: &Places) -> Result<u64, String> {
    let text = std::fs::read_to_string(at(places, "proc/uptime"))
        .map_err(|e| format!("/proc/uptime: {e}"))?;
    text.split_whitespace()
        .next()
        .and_then(|word| word.split('.').next())
        .and_then(|seconds| seconds.parse().ok())
        .ok_or_else(|| format!("/proc/uptime says no uptime: {}", text.trim()))
}

/// Writes the lease, where nothing or a plain file stands: all the petter reads there.
fn write(lease: &Path, deadline: u64) -> Result<(), String> {
    let said = |e: std::io::Error| format!("{}: {e}", lease.display());
    match std::fs::symlink_metadata(lease) {
        Ok(m) if !m.is_file() => return Err(format!("{}: no plain file", lease.display())),
        Ok(_) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(said(e)),
    }
    if let Some(folder) = lease.parent() {
        std::fs::create_dir_all(folder).map_err(said)?;
    }
    std::fs::write(lease, format!("{deadline}\n")).map_err(said)
}

/// One beat: `true` when the lease was written, `false` when the root is not well.
fn beat(places: &Places) -> Result<bool, String> {
    let phone = declaration(places)?.ok_or_else(|| format!("no /{DECLARATION}"))?;
    if !well(places, &phone.well)? {
        return Ok(false);
    }
    let deadline = uptime(places)?
        .checked_add(REACH_S)
        .ok_or("the uptime is past counting")?;
    write(&at(places, &phone.lease), deadline)?;
    Ok(true)
}

/// `lpoco-health up`: one beat, and its exit status.
pub fn once(places: &Places) -> i32 {
    match beat(places) {
        Ok(true) => 0,
        Ok(false) => {
            println!("lpoco-health up: the root is not well; nothing is written");
            UNWELL
        }
        Err(e) => {
            // the level before the words (sd-daemon(3)): the unit's `LogLevelMax=notice` drops a line without one
            eprintln!("<3>lpoco-health up: nothing is written: {e}");
            1
        }
    }
}

/// What systemctl says, trimmed; empty when it cannot be asked.
pub fn systemctl(places: &Places, args: &[&str]) -> String {
    Command::new(at(places, SYSTEMCTL))
        .args(args)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_default()
}

/// How the writer's last beat ended.
pub enum Beat {
    Wrote,
    /// it found the root not well
    Unwell,
    NoneYet,
    /// still running after every ask
    Running,
    Failed {
        result: String,
        status: String,
    },
    /// systemctl cannot say
    Unsaid,
}

impl std::fmt::Display for Beat {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Beat::Wrote => f.write_str("wrote"),
            Beat::Unwell => f.write_str("found the root not well"),
            Beat::NoneYet => f.write_str("none yet"),
            Beat::Running => f.write_str("still running"),
            Beat::Failed { result, status } => {
                write!(f, "failed (Result {result}, status {status})")
            }
            Beat::Unsaid => f.write_str("systemctl cannot say how it ended"),
        }
    }
}

/// How the writer's last beat ended, by `systemctl show`; none while it runs, when the result and the status still
/// read as a success.
fn last_beat(shown: &str) -> Option<Beat> {
    let of = |key: &str| {
        shown
            .lines()
            .find_map(|l| l.strip_prefix(key)?.strip_prefix('='))
            .unwrap_or_default()
    };
    let (result, status) = (of("Result"), of("ExecMainStatus"));
    let times = (
        of("ExecMainStartTimestampMonotonic"),
        of("ExecMainExitTimestampMonotonic"),
    );
    Some(match times {
        ("", _) | (_, "") => Beat::Unsaid,
        ("0", _) => Beat::NoneYet,
        (_, "0") => return None,
        _ if result == "success" && status == "0" => Beat::Wrote,
        _ if result == "success" && status == UNWELL.to_string() => Beat::Unwell,
        _ => Beat::Failed {
            result: result.to_string(),
            status: status.to_string(),
        },
    })
}

/// The last beat once it has ended: a running one is asked about again, a few times.
fn ended_beat(places: &Places) -> Beat {
    for ask in 0..ASKS {
        if ask > 0 {
            std::thread::sleep(BETWEEN_ASKS);
        }
        let shown = systemctl(
            places,
            &[
                "show",
                "--property=Result,ExecMainStatus,ExecMainStartTimestampMonotonic,ExecMainExitTimestampMonotonic",
                SERVICE,
            ],
        );
        if let Some(said) = last_beat(&shown) {
            return said;
        }
    }
    Beat::Running
}

/// The writer as it stands: its timer, its last beat and the lease it keeps.
pub struct Writer {
    /// What `systemctl is-active` says of the timer; `not said` when it says nothing.
    pub timer: String,
    pub beat: Beat,
    /// The deadline in the lease; none when the file holds no number.
    pub deadline: Option<u64>,
}

impl Writer {
    /// Whether the timer runs.
    pub fn runs(&self) -> bool {
        self.timer == "active"
    }

    /// Whether the lease lies ahead of the uptime `now`.
    pub fn ahead(&self, now: u64) -> bool {
        self.deadline.is_some_and(|deadline| deadline > now)
    }
}

/// The writer of `phone`, asked now.
pub fn writer(places: &Places, phone: &Declared) -> Writer {
    let timer = systemctl(places, &["is-active", TIMER]);
    let timer = if timer.is_empty() {
        "not said".into()
    } else {
        timer
    };
    let beat = ended_beat(places);
    let deadline = deadline(places, phone).ok();
    Writer {
        timer,
        beat,
        deadline,
    }
}

/// The deadline the lease's file holds, seconds of uptime. The file's own words are not repeated in an error: its
/// number, or that it has none.
pub fn deadline(places: &Places, phone: &Declared) -> Result<u64, String> {
    let text = std::fs::read_to_string(at(places, &phone.lease))
        .map_err(|e| format!("the lease's file: {e}"))?;
    text.trim()
        .parse()
        .map_err(|_| "the lease's file holds no number".into())
}

/// The check's verdict and detail; none when this root declares no writer.
fn judge(places: &Places) -> Result<Option<(bool, String)>, String> {
    let Some(phone) = declaration(places)? else {
        return Ok(None);
    };
    let writer = writer(places, &phone);
    let now = uptime(places)?;
    let lease = writer
        .deadline
        .map_or("no deadline".to_string(), |d| d.to_string());
    let good = writer.runs() && matches!(writer.beat, Beat::Wrote) && writer.ahead(now);
    Ok(Some((
        good,
        format!(
            "{TIMER} {}; the last beat: {}; the lease says {lease}, the uptime is {now} s",
            writer.timer, writer.beat
        ),
    )))
}

/// `lpoco-health up check`: the health check's one line.
pub fn check(places: &Places) {
    let (outcome, detail) = match judge(places) {
        Ok(Some((good, detail))) => (if good { "pass" } else { "fail" }, detail),
        Ok(None) => (
            "skip",
            format!("this root writes no lease of its own (no /{DECLARATION})"),
        ),
        Err(e) => ("fail", e),
    };
    println!("{outcome} {TEST} power {detail}");
}
