// SPDX-License-Identifier: MIT OR Apache-2.0
//! What a root keeps of the packages' install scripts and what it must not: the same bytes twice, and nothing that
//! names one machine. After the scripts ran, osfact removes the tools' backup files, empties the files the profile
//! calls per machine (emptied or removed, as the distribution says) and sets the last-change day of the shadow file to the build's fixed day. Unix file formats
//! only (passwd, group and shadow's colon-separated lines), no distribution named. Source: the research
//! osfact-install-scripts-under-qemu, "What makes a script-run root reproducible" (2026-11-30: two builds differed
//! only in /etc/machine-id, the build log and, across days, the last-change field of /etc/shadow).

use crate::distro::PerMachineForm;
use std::fs;
use std::path::{Component, Path, PathBuf};

/// The backup copies the account tools leave beside their files (`etc/passwd-`): a build's leftovers.
pub const BACKUPS: &[&str] = &["etc/passwd-", "etc/group-", "etc/shadow-", "etc/gshadow-"];

/// The account file whose third field is the day the password last changed.
const SHADOW: &str = "etc/shadow";

/// The day number (since 1970-01-01) of a time given in seconds: the build's fixed day.
pub fn day_of(epoch_seconds: u64) -> u64 {
    epoch_seconds / 86_400
}

/// TEXT with the last-change field (the third) of every line that has a number there set to DAY; a line with the field
/// empty (no ageing) or any other line is kept as it is.
pub fn with_last_change(text: &str, day: u64) -> String {
    let mut out = String::with_capacity(text.len());
    for line in text.split_inclusive('\n') {
        let (body, end) = match line.strip_suffix('\n') {
            Some(b) => (b, "\n"),
            None => (line, ""),
        };
        let mut fields: Vec<String> = body.split(':').map(String::from).collect();
        if fields.len() >= 3
            && !fields[2].is_empty()
            && fields[2].bytes().all(|b| b.is_ascii_digit())
        {
            fields[2] = day.to_string();
        }
        out.push_str(&fields.join(":"));
        out.push_str(end);
    }
    out
}

/// TREE/REL for a relative path of plain names, else the refusal naming it: a profile can never make the build touch
/// the machine it runs on.
fn inside(tree: &Path, rel: &str) -> Result<PathBuf, String> {
    let p = Path::new(rel);
    if p.components().count() == 0 || p.components().any(|c| !matches!(c, Component::Normal(_))) {
        return Err(format!(
            "{rel:?} is not a path of plain names relative to the root"
        ));
    }
    Ok(tree.join(p))
}

/// Whether PATH exists; only "not there" is no, any other error stops the run.
fn exists(at: &Path) -> Result<bool, String> {
    match fs::symlink_metadata(at) {
        Ok(_) => Ok(true),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(format!("{}: {e}", at.display())),
    }
}

/// Removes the build's records (relative paths) and the tools' backup files, if they are there.
pub fn remove_leftovers(tree: &Path, records: &[&str]) -> Result<(), String> {
    for rel in records.iter().chain(BACKUPS) {
        let at = inside(tree, rel)?;
        if exists(&at)? {
            fs::remove_file(&at).map_err(|e| format!("{}: {e}", at.display()))?;
        }
    }
    Ok(())
}

/// Leaves each per-machine file the scripts made in FORM - emptied or removed (a file that is not there is left absent);
/// returns the ones it changed.
pub fn settle_per_machine(
    tree: &Path,
    files: &[String],
    form: PerMachineForm,
) -> Result<Vec<String>, String> {
    let mut settled = Vec::new();
    for rel in files {
        let at = inside(tree, rel)?;
        match fs::symlink_metadata(&at) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                return Err(format!("{}: {e}", at.display()))
            }
            Ok(m) if m.is_file() => {
                match form {
                    PerMachineForm::Empty => fs::write(&at, b""),
                    PerMachineForm::Absent => fs::remove_file(&at),
                }
                .map_err(|e| format!("{}: {e}", at.display()))?;
                settled.push(rel.clone());
            }
            Ok(_) => {
                return Err(format!(
                    "{rel} is settled per machine and is not a plain file"
                ))
            }
            Err(_) => {}
        }
    }
    Ok(settled)
}

/// Sets the last-change day of the shadow file, if the root has one (the file's owner and mode stay); says whether it did.
pub fn fix_last_change(tree: &Path, day: u64) -> Result<bool, String> {
    let at = inside(tree, SHADOW)?;
    let text = match fs::read_to_string(&at) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(format!("{}: {e}", at.display())),
    };
    fs::write(&at, with_last_change(&text, day)).map_err(|e| format!("{}: {e}", at.display()))?;
    Ok(true)
}
