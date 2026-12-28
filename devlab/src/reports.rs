//! The phone's health reports as the lab machine keeps them: in devlab's state, ~/.local/state/devlab/DEVICE/reports,
//! never in a lab's repository (docs design one-flow-and-lab-layout.md section 8); `lpoco host check` reads them there.
//! The phone names a report by its run, made from its clock, and a phone with no clock stamps two starts alike: a
//! start is told by the boot id its rows carry, and another start's report of a name already held is kept as
//! RUN-BOOT.jsonl.

use crate::device::Device;
use crate::phone::Phone;
use crate::which_system;
use anyhow::{Context, Result};
use lpoco_host::watch_status::System;
use lpoco_manifest::OwnSystem;
use std::path::{Path, PathBuf};

const ON_PHONE: &str = "/var/lib/lpoco-health";

/// Where this device's reports are kept.
pub fn dir(device: &Device) -> PathBuf {
    device.state_dir().join("reports")
}

/// The run a kept report is named after: RUN.jsonl, RUN being YYYYMMDD-HHMMSS as the phone writes it, or
/// RUN-BOOT.jsonl for another start of the same name; none for a file that is no report.
pub fn run_of(name: &str) -> Option<&str> {
    let (run, rest) = name.strip_suffix(".jsonl")?.split_at_checked(15)?;
    let b = run.as_bytes();
    let stamp = b[8] == b'-'
        && b.iter()
            .enumerate()
            .all(|(i, c)| i == 8 || c.is_ascii_digit());
    let boot = rest.strip_prefix('-').map_or(rest.is_empty(), |boot| {
        !boot.is_empty() && boot.chars().all(|c| c.is_ascii_alphanumeric())
    });
    (stamp && boot).then_some(run)
}

/// The boot a report's row was made in.
fn boot_of(row: &str) -> Option<String> {
    serde_json::from_str::<serde_json::Value>(row).ok()?["boot"]
        .as_str()
        .map(str::to_string)
}

/// A report this machine holds: its file name and the boot of its first row.
struct Held {
    name: String,
    boot: Option<String>,
}

fn held_in(dir: &Path) -> Vec<Held> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().into_string().ok()?;
            run_of(&name)?;
            let bytes = std::fs::read(e.path()).ok()?;
            let boot = String::from_utf8_lossy(&bytes)
                .lines()
                .next()
                .and_then(boot_of);
            Some(Held { name, boot })
        })
        .collect()
}

/// The word kept of the start `boot`: that of the first of its reports here that has one.
pub fn kept_system(into: &Path, boot: &str) -> Option<System> {
    let mut held = held_in(into);
    held.sort_by(|a, b| a.name.cmp(&b.name));
    held.iter()
        .filter(|h| h.boot.as_deref() == Some(boot))
        .find_map(|h| which_system::word_of(&into.join(&h.name)))
}

/// The name a phone's report of `run`, made in `boot`, is kept under; none where the machine keeps it already.
/// `in_git` holds what a lab that has not moved its reports still keeps: their names are taken too.
fn keep_as(run: &str, boot: Option<&str>, kept: &[Held], in_git: &[Held]) -> Option<String> {
    let same_boot = |h: &Held| h.boot.as_deref() == boot;
    if kept
        .iter()
        .any(|h| run_of(&h.name) == Some(run) && same_boot(h))
    {
        return None;
    }
    // any report of the run made in another boot takes the plain name: the first may be gone from here while its
    // rows stay filed under it
    let another_start = kept
        .iter()
        .chain(in_git)
        .any(|h| run_of(&h.name) == Some(run) && !same_boot(h));
    if !another_start {
        return Some(format!("{run}.jsonl"));
    }
    let short: String = boot?
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .take(8)
        .collect();
    (!short.is_empty()).then(|| format!("{run}-{short}.jsonl"))
}

/// What the phone holds: each report's name with the boot of its first row, and the name its latest.jsonl points at.
fn on_phone(phone: &Phone) -> Result<(Vec<Held>, String)> {
    // only names of our own shape are taken: another file's stray byte must not stop the reports. printf, not echo:
    // a row's backslashes stay as they are under every sh
    let (_, listing) = phone.root_shown(&format!(
        "for f in {ON_PHONE}/[0-9]*.jsonl; do [ -f \"$f\" ] && printf '%s %s\\n' \"${{f##*/}}\" \"$(head -n1 \"$f\")\"; done 2>/dev/null\n\
         printf 'latest %s\\n' \"$(readlink {ON_PHONE}/latest.jsonl)\"\n"
    ))?;
    let (mut reports, mut latest) = (Vec::new(), String::new());
    for line in listing.lines() {
        let (name, rest) = line.trim().split_once(' ').unwrap_or((line.trim(), ""));
        if name == "latest" {
            latest = rest.to_string();
        } else if run_of(name).is_some_and(|run| name == format!("{run}.jsonl")) {
            reports.push(Held {
                name: name.to_string(),
                boot: boot_of(rest),
            });
        }
    }
    Ok((reports, latest))
}

/// Written whole or not at all: a report held under its name is never brought again.
fn keep(into: &Path, name: &str, bytes: &[u8]) -> Result<()> {
    let part = into.join(format!("{name}.part"));
    std::fs::write(&part, bytes)?;
    std::fs::rename(&part, into.join(name))?;
    Ok(())
}

/// The phone's latest report, pointed at as the phone points at its own: `lpoco host check` reads this one.
fn point_at(into: &Path, name: &str) -> Result<()> {
    let link = into.join("latest.jsonl");
    match std::fs::remove_file(&link) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e.into()),
        _ => {}
    }
    std::os::unix::fs::symlink(name, &link)
        .with_context(|| format!("pointing {} at {name}", link.display()))
}

/// Brings every report the phone has and `into` lacks, each judged as it is brought against `own`, what the lab
/// declares now as the phone's own system (which_system.rs); the names they are kept under.
pub fn fetch(
    phone: &Phone,
    into: &Path,
    in_git: &Path,
    own: Option<&OwnSystem>,
) -> Result<Vec<String>> {
    std::fs::create_dir_all(into)?;
    let (reports, latest) = on_phone(phone)?;
    let (mut kept, in_git) = (held_in(into), held_in(in_git));
    let mut brought = Vec::new();
    for Held { name, boot } in &reports {
        let Some(here) = run_of(name).and_then(|run| keep_as(run, boot.as_deref(), &kept, &in_git))
        else {
            continue;
        };
        let bytes = phone
            .root_bytes(&format!("cat {ON_PHONE}/{name}\n"))
            .with_context(|| format!("bringing {name}"))?;
        // the runner writes whole lines: a report without its last line's end is still being written, or was cut
        if bytes.last() != Some(&b'\n') {
            continue;
        }
        keep(into, &here, &bytes)?;
        which_system::of_kept(&into.join(&here), own)?;
        brought.push(here.clone());
        kept.push(Held {
            name: here,
            boot: boot.clone(),
        });
    }
    let latest = reports.iter().find(|r| r.name == latest).and_then(|r| {
        kept.iter()
            .find(|h| run_of(&h.name) == run_of(&r.name) && h.boot == r.boot)
    });
    if let Some(held) = latest {
        point_at(into, &held.name)?;
    }
    Ok(brought)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_phones_run_reports_are_reports() {
        assert_eq!(run_of("20261116-232731.jsonl"), Some("20261116-232731"));
        assert_eq!(
            run_of("19700101-000218-4dde3f06.jsonl"),
            Some("19700101-000218")
        );
        for other in [
            "latest.jsonl",
            "20261116-232731.evidence",
            ".20261116-232731.jsonl.part",
            "20261116-232731-.jsonl",
            "20261116-232731x.jsonl",
        ] {
            assert_eq!(run_of(other), None, "{other}");
        }
    }

    #[test]
    fn a_report_with_no_boot_is_known_by_its_name_alone() {
        let held = [Held {
            name: "20261116-232731.jsonl".into(),
            boot: None,
        }];
        assert_eq!(keep_as("20261116-232731", None, &held, &[]), None);
        assert_eq!(
            keep_as("20261116-232732", None, &held, &[]).as_deref(),
            Some("20261116-232732.jsonl")
        );
    }
}
