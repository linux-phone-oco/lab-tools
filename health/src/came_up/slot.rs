//! The booted slot and its flags, on a phone that has slots.
//!
//! The slot is told from what the bootloader handed this kernel, never from qbootctl's `Current slot`: walleye's
//! bootloader cuts the command line it hands slot a before `androidboot.slot_suffix` (google-walleye-lab research,
//! walleye-cmdline-cut-c1-slot-a-cuts; tests/fixtures/came-up/walleye-slot-a-cmdline), and qbootctl, finding no
//! suffix, takes the slot marked active for the current one - which after a fall back or a set_active need not be
//! the one that runs. The three sources and their rule are google-walleye-lab's, procedures/steps/src/flash_boot.rs,
//! `booted_slot`: every source that answers must say the same.

use super::storage::{Partition, Root};
use super::Refusal;
use crate::places::Places;
use schemars::JsonSchema;
use serde::Serialize;
use std::process::{Command, Stdio};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Letter {
    A,
    B,
}

impl Letter {
    pub fn word(self) -> &'static str {
        match self {
            Letter::A => "a",
            Letter::B => "b",
        }
    }

    /// `_a` or `_b`, as Android's `androidboot.slot_suffix` and the device tree write a slot.
    fn suffix(value: &str) -> Option<Letter> {
        match value {
            "_a" => Some(Letter::A),
            "_b" => Some(Letter::B),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    CmdlineSlotSuffix,
    RootPartuuid,
    DeviceTree,
}

/// The booted slot, and its flags as qbootctl reads them.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Slot {
    pub letter: Letter,
    /// The sources that told the letter; they agree.
    pub sources: Vec<Source>,
    pub active: bool,
    pub successful: bool,
    pub bootable: bool,
}

/// A phone has slots where its partition tables name both `boot_a` and `boot_b` (surya has one `boot`).
pub fn has_slots(partitions: &[Partition]) -> bool {
    ["boot_a", "boot_b"]
        .iter()
        .all(|name| partitions.iter().any(|p| p.name == *name))
}

/// Source 1: every `androidboot.slot_suffix=` word of the command line, all of one slot.
fn of_suffix_words(cmdline: &str) -> Result<Option<Letter>, Refusal> {
    let mut found = None;
    for value in cmdline
        .split_whitespace()
        .filter_map(|w| w.strip_prefix("androidboot.slot_suffix="))
    {
        let letter = Letter::suffix(value).ok_or_else(|| {
            Refusal::cannot_tell(format!("androidboot.slot_suffix={value} is not _a or _b"))
        })?;
        if found.replace(letter).is_some_and(|other| other != letter) {
            return Err(Refusal::cannot_tell(
                "the command line has androidboot.slot_suffix for both slots",
            ));
        }
    }
    Ok(found)
}

/// Source 2: the last `root=PARTUUID=0000NNNN-...` word, by which the bootloader names the booted slot's system
/// partition: NNNN (hex) is its entry in the table of the root's disk, named `system_a` or `system_b`.
fn of_root_partuuid(
    cmdline: &str,
    partitions: &[Partition],
    root: Option<&Root>,
) -> Result<Option<Letter>, Refusal> {
    let Some(partuuid) = cmdline
        .split_whitespace()
        .filter_map(|w| w.strip_prefix("root=PARTUUID="))
        .next_back()
    else {
        return Ok(None);
    };
    let number = partuuid
        .split_once("-0000-0000-0000-000000000000")
        .filter(|(group, rest)| {
            rest.is_empty() && group.len() == 8 && group.bytes().all(|b| b.is_ascii_hexdigit())
        })
        .and_then(|(group, _)| u32::from_str_radix(group, 16).ok())
        .ok_or_else(|| {
            // the value is not quoted: a partition's own GUID can tell one phone from another
            Refusal::cannot_tell(
                "root=PARTUUID is not of the bootloader's form 0000NNNN-0000-0000-0000-000000000000",
            )
        })?;
    let disk = root
        .and_then(|root| partitions.iter().find(|p| p.node == root.node))
        .map(|p| p.disk.as_str())
        .ok_or_else(|| {
            Refusal::cannot_tell(
                "root=PARTUUID numbers a partition of the root's disk, which is not known",
            )
        })?;
    let name = partitions
        .iter()
        .find(|p| p.disk == disk && p.number == number)
        .map(|p| p.name.as_str());
    match name {
        Some("system_a") => Ok(Some(Letter::A)),
        Some("system_b") => Ok(Some(Letter::B)),
        other => Err(Refusal::cannot_tell(format!(
            "root=PARTUUID names partition {number} of the root's disk, {}, not system_a or system_b",
            other.map_or("which it does not have".to_string(), |n| format!("called {n:?}"))
        ))),
    }
}

/// Source 3: the device tree's `firmware/android/slot_suffix`, where the bootloader fills it.
fn of_device_tree(places: &Places) -> Result<Option<Letter>, Refusal> {
    let path = "proc/device-tree/firmware/android/slot_suffix";
    let value = match std::fs::read_to_string(places.root.join(path)) {
        Ok(value) => value,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(Refusal::cannot_tell(format!("/{path}: {e}"))),
    };
    let value = value.trim_matches(|c: char| c == '\0' || c.is_whitespace());
    if value.is_empty() {
        return Ok(None);
    }
    Letter::suffix(value)
        .map(Some)
        .ok_or_else(|| Refusal::cannot_tell(format!("/{path} says {value:?}, not _a or _b")))
}

/// The one slot every answering source names.
fn letter(
    places: &Places,
    partitions: &[Partition],
    root: Option<&Root>,
) -> Result<(Letter, Vec<Source>), Refusal> {
    let cmdline = std::fs::read_to_string(places.root.join("proc/cmdline"))
        .map_err(|e| Refusal::cannot_tell(format!("/proc/cmdline: {e}")))?;
    let answers: Vec<(Source, Letter)> = [
        (Source::CmdlineSlotSuffix, of_suffix_words(&cmdline)?),
        (
            Source::RootPartuuid,
            of_root_partuuid(&cmdline, partitions, root)?,
        ),
        (Source::DeviceTree, of_device_tree(places)?),
    ]
    .into_iter()
    .filter_map(|(source, letter)| letter.map(|l| (source, l)))
    .collect();
    let Some(&(_, letter)) = answers.first() else {
        return Err(Refusal::cannot_tell(
            "no source gives the booted slot: no androidboot.slot_suffix or root=PARTUUID on the command line, none in the device tree",
        ));
    };
    if answers.iter().any(|&(_, other)| other != letter) {
        let said: Vec<String> = answers
            .iter()
            .map(|(source, l)| format!("{source:?} says {}", l.word()))
            .collect();
        return Err(Refusal::cannot_tell(format!(
            "the sources of the booted slot disagree: {}",
            said.join(", ")
        )));
    }
    Ok((
        letter,
        answers.into_iter().map(|(source, _)| source).collect(),
    ))
}

/// The flag `name` of slot `letter` in what qbootctl prints (qbootctl 0.2.2, qbootctl.c, `dump_info`: a line
/// `SLOT _a:`, then tab-indented `Name : 0` or `1`).
fn flag(printed: &str, letter: Letter, name: &str) -> Option<bool> {
    let head = format!("SLOT _{}:", letter.word());
    printed
        .lines()
        .skip_while(|line| *line != head)
        .skip(1)
        .map_while(|line| line.strip_prefix('\t'))
        .find_map(|line| {
            let (key, value) = line.split_once(':')?;
            (key.trim() == name).then_some(value.trim())
        })
        .and_then(|value| match value {
            "0" => Some(false),
            "1" => Some(true),
            _ => None,
        })
}

/// What `qbootctl` prints: with no argument it reads and writes nothing.
fn printed(places: &Places) -> Result<String, Refusal> {
    let out = Command::new(places.root.join("usr/bin/qbootctl"))
        .stdin(Stdio::null())
        .output()
        .map_err(|e| Refusal::cannot_tell(format!("qbootctl cannot be run: {e}")))?;
    if !out.status.success() {
        return Err(Refusal::cannot_tell(format!(
            "qbootctl: {}: {}",
            out.status,
            String::from_utf8_lossy(&out.stderr).trim()
        )));
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// The booted slot, which the root's own name must not contradict, and its flags.
pub fn booted(
    places: &Places,
    partitions: &[Partition],
    root: Option<&Root>,
) -> Result<Slot, Refusal> {
    let (letter, sources) = letter(places, partitions, root)?;
    if let Some(root) = root {
        let other = match letter {
            Letter::A => "_b",
            Letter::B => "_a",
        };
        if root.partlabel.ends_with(other) {
            return Err(Refusal::not_well(format!(
                "slot {} booted, and the root is on {}",
                letter.word(),
                root.partlabel
            )));
        }
    }
    let printed = printed(places)?;
    let of = |name| {
        flag(&printed, letter, name).ok_or_else(|| {
            Refusal::cannot_tell(format!("qbootctl says no {name} of slot {}", letter.word()))
        })
    };
    Ok(Slot {
        letter,
        sources,
        active: of("Active")?,
        successful: of("Successful")?,
        bootable: of("Bootable")?,
    })
}
