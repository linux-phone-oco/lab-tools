//! The petter that holds this boot: lpoco-lease-petter as it runs, its line read from its argv by its own
//! declaration, and its guarding read from the kernel log by its own words (lease-petter/src/cli.rs and klog.rs).

use super::Refusal;
use crate::places::Places;
use crate::up::REACH_S;
use lpoco_lease_petter::{cli, klog};
use schemars::JsonSchema;
use serde::Serialize;
use std::io::{ErrorKind, Read};
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;

/// The line's bounds, its lease and what it guards with.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Petter {
    pub window_s: u64,
    pub lease_ahead_s: u64,
    /// The uptime no lease holds the boot past; absent where the line has none.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hard_limit_s: Option<u64>,
    pub lease: String,
    /// The last GUARDED line's words: the watchdog's path, its driver and its device.
    pub guarded: String,
}

/// The argv of every process that runs the petter, each once (the pair runs one line twice): /proc/PID/cmdline,
/// NUL between the words (proc(5)).
fn lines(places: &Places) -> Result<Vec<Vec<String>>, Refusal> {
    let said = |e: std::io::Error| Refusal::cannot_tell(format!("/proc: {e}"));
    let mut lines: Vec<Vec<String>> = Vec::new();
    for entry in std::fs::read_dir(places.root.join("proc")).map_err(said)? {
        let entry = entry.map_err(said)?;
        if !entry
            .file_name()
            .to_string_lossy()
            .bytes()
            .all(|b| b.is_ascii_digit())
        {
            continue;
        }
        // a process can end between the two reads: it holds nothing then
        let Ok(cmdline) = std::fs::read(entry.path().join("cmdline")) else {
            continue;
        };
        let words: Vec<String> = String::from_utf8_lossy(&cmdline)
            .split_terminator('\0')
            .map(str::to_string)
            .collect();
        let named = words.first().is_some_and(|program| {
            Path::new(program)
                .file_name()
                .is_some_and(|n| n == "lpoco-lease-petter")
        });
        if named && !lines.contains(&words) {
            lines.push(words);
        }
    }
    Ok(lines)
}

/// The window of the one petter line that runs; none where there is not one that can be read.
pub fn window(places: &Places) -> Option<u64> {
    match lines(places).ok()?.as_slice() {
        [words] => Some(cli::line(&words[1..]).ok()?.limits.window_s()),
        _ => None,
    }
}

/// The records the kernel log holds: /dev/kmsg gives one a read, `prio,seq,usec,flags;text` (the kernel's ABI,
/// Documentation/ABI/testing/dev-kmsg), and says EPIPE where records were overwritten before they were read.
fn kernel_log(places: &Places) -> Result<String, Refusal> {
    let said = |e: std::io::Error| Refusal::cannot_tell(format!("{}: {e}", klog::KERNEL_LOG));
    let mut log = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NONBLOCK)
        .open(places.root.join(klog::KERNEL_LOG.trim_start_matches('/')))
        .map_err(said)?;
    // the longest record the kernel gives whole (CONSOLE_EXT_LOG_MAX)
    let mut record = [0; 8192];
    let mut read = Vec::new();
    loop {
        match log.read(&mut record) {
            Ok(0) => break,
            Ok(taken) => read.extend_from_slice(&record[..taken]),
            Err(e) if e.kind() == ErrorKind::WouldBlock => break,
            Err(e) if e.raw_os_error() == Some(libc::EPIPE) => {}
            Err(e) => return Err(said(e)),
        }
    }
    Ok(String::from_utf8_lossy(&read).into_owned())
}

/// The last GUARDED or UNGUARDED line of the petter, which is the truth (klog.rs); the words after GUARDED.
fn guarded(places: &Places) -> Result<String, Refusal> {
    let program = klog::PREFIX.trim_start_matches(klog::PRIORITY);
    let log = kernel_log(places)?;
    let last = log
        .lines()
        .filter_map(|record| record.split_once(';')?.1.strip_prefix(program))
        .filter_map(|text| {
            let (word, rest) = text.split_once(": ")?;
            [klog::GUARDED, klog::UNGUARDED]
                .contains(&word)
                .then_some((word, rest))
        })
        .next_back();
    match last {
        Some((klog::GUARDED, held)) => Ok(held.to_string()),
        Some((word, why)) => Err(Refusal::not_well(format!("{word}: {why}"))),
        None => Err(Refusal::cannot_tell(
            "the kernel log holds no GUARDED or UNGUARDED line of the petter",
        )),
    }
}

/// The petter holds this boot by the root's own lease, under a watchdog, and the boot has run past the window it
/// is held for with no lease: from there on it is the lease that holds it.
pub fn held(places: &Places, uptime: Option<u64>, lease: Option<&Path>) -> Result<Petter, Refusal> {
    let lines = lines(places)?;
    let words = match lines.as_slice() {
        [one] => one,
        [] => return Err(Refusal::not_well("no lpoco-lease-petter runs")),
        more => {
            return Err(Refusal::cannot_tell(format!(
                "lpoco-lease-petter runs with {} different lines",
                more.len()
            )))
        }
    };
    let line = cli::line(&words[1..])
        .map_err(|e| Refusal::cannot_tell(format!("the petter's line: {e}")))?;
    let limits = line.limits;
    // surya's part, shown on the phone: the petter refuses a lease further ahead than --lease-ahead (up.rs)
    if limits.lease_ahead_s() <= REACH_S {
        return Err(Refusal::not_well(format!(
            "--lease-ahead {} is not past the {REACH_S} s a beat writes ahead: the petter refuses the lease",
            limits.lease_ahead_s()
        )));
    }
    // none: the fact `up` has refused already
    if let Some(lease) = lease {
        if Path::new(&line.lease) != lease {
            return Err(Refusal::not_well(format!(
                "the petter reads {}, and up.env has the root write {}",
                line.lease,
                lease.display()
            )));
        }
    }
    let guarded = guarded(places)?;
    let uptime = uptime.ok_or_else(|| Refusal::cannot_tell("the uptime is not known"))?;
    if uptime <= limits.window_s() {
        return Err(Refusal::not_yet(format!(
            "the uptime is {uptime} s, inside the petter's window of {} s, which holds a boot with no lease",
            limits.window_s()
        )));
    }
    Ok(Petter {
        window_s: limits.window_s(),
        lease_ahead_s: limits.lease_ahead_s(),
        hard_limit_s: limits.hard_s(),
        lease: line.lease,
        guarded,
    })
}
