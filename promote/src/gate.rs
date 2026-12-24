//! The gate before a write (docs decision 2026-12-23-the-gate-to-the-first-write-is-quality): the candidate judged,
//! the evidence of this very write, the way back held, and the programs the written root must hold. It reads files
//! of this machine and asks the judge; it touches no phone. What it asks of the phone itself - which phone, its
//! battery, its kept slot - the steps ask just before they change anything.

use crate::declared::{words, Shape};
use crate::phone::Phone;
use crate::plan::{self, Plan};
use crate::records::{self, Kind};
use serde::Deserialize;
use std::path::{Path, PathBuf};

/// What the gate found, kept for the steps that follow.
#[derive(Debug, Clone)]
pub struct Passed {
    pub plan: Plan,
    /// the report of the candidate's start from memory, which the start from storage is held to
    pub memory_report: PathBuf,
    pub said: Vec<String>,
}

/// The judge's answer to `judge accepted NAME`.
#[derive(Debug, Deserialize)]
struct Accepted {
    kind: String,
    sha256: String,
    root_sha256: Option<String>,
    against: Option<String>,
    /// a word's: the seconds each of its starts was back in the bootloader within
    #[serde(default)]
    within: Option<u64>,
    report: Option<PathBuf>,
}

fn accepted(p: &Phone, name: &str) -> Result<Accepted, String> {
    let said = p
        .lab(&["judge", "accepted", name])
        .map_err(|e| format!("the judge did not accept {name}: {e}"))?;
    serde_json::from_str(said.trim()).map_err(|e| {
        format!("the judge's answer about {name} is not its declared shape: {e}: {said}")
    })
}

pub fn pass(p: &Phone) -> Result<Passed, String> {
    let plan = plan::read(&p.d)?;
    let mut said = vec![format!(
        "the plan {} writes exactly {} (sha256 {})",
        plan.file.display(),
        p.d.writes.join(", "),
        plan.sha256
    )];
    let memory_report = the_candidate(p, &plan, &mut said)?;
    // after a write by name the writer still holds the phone for its lease's reach: the start from storage follows
    for (key, wait) in [
        ("root_wait", p.d.table.root_wait),
        ("fastboot_wait", p.d.table.fastboot_wait),
    ] {
        if wait <= plan.writer_reach {
            return Err(format!(
                "[procedures.promote] {key} {wait} s is not past the writer's lease reach of {} s: the phone starts what was written only after it",
                plan.writer_reach
            ));
        }
    }
    let tool = p.write_tool()?;
    said.extend(the_records(p, &plan, &tool)?);
    said.extend(the_way_back(p, &plan)?);
    said.push(the_root_holds_its_programs(p, &plan)?);
    Ok(Passed {
        plan,
        memory_report,
        said,
    })
}

/// The judge accepted this candidate, held to the declared N, and the plan writes what it accepted.
fn the_candidate(p: &Phone, plan: &Plan, said: &mut Vec<String>) -> Result<PathBuf, String> {
    let t = &p.d.table;
    let name = &t.candidate;
    let judged = accepted(p, name)?;
    if judged.kind != "root" {
        return Err(format!(
            "{name} was accepted as a {}, and the candidate is a root judged by its starts",
            judged.kind
        ));
    }
    match (&t.default, &judged.against) {
        (None, None) => said.push(format!(
            "the judge accepted {name} as the FIRST N: no default is declared, so it was held to none"
        )),
        (Some(n), Some(held)) if n == held => {
            said.push(format!("the judge accepted {name}, no worse than {n}"))
        }
        (Some(n), None) => {
            return Err(format!(
                "{name} was judged as the first N, and [procedures.promote] default declares {n}: judge candidate {name} --against {n}"
            ))
        }
        (Some(n), Some(held)) => {
            return Err(format!(
                "{name} was judged against {held}, and [procedures.promote] default declares {n}: judge it against {n}"
            ))
        }
        (None, Some(held)) => {
            return Err(format!(
                "{name} was judged against {held}, and [procedures.promote] declares no default: declare default = {held:?}"
            ))
        }
    }
    let root = judged.root_sha256.ok_or(format!(
        "{name} was judged with no root's sum: nothing says which root was judged"
    ))?;
    if plan.rootfs.sha256 != root {
        return Err(format!(
            "the plan writes the root {}, and the judge accepted {name}'s {root}: not the root that was judged",
            plan.rootfs.sha256
        ));
    }
    match &t.word {
        None if plan.boot.sha256 == judged.sha256 => {}
        None => {
            return Err(format!(
                "the plan writes the boot image {}, and the judge accepted {name}'s {}: where the written image is not the judged one, [procedures.promote] word names its own judgement (judge word)",
                plan.boot.sha256, judged.sha256
            ))
        }
        Some(word) => said.push(the_written_image(p, plan, word, name, &judged.sha256)?),
    }
    judged
        .report
        .ok_or(format!("the judge kept no report of {name}'s start"))
}

/// The written boot image enters its own root: judged by its own starts, and the same as the judged one in all but
/// where the root comes from.
fn the_written_image(
    p: &Phone,
    plan: &Plan,
    word: &str,
    candidate: &str,
    candidate_sha: &str,
) -> Result<String, String> {
    let judged = accepted(p, word)?;
    if judged.kind != "word" {
        return Err(format!(
            "{word} was accepted as a {}, not by ending in fastboot (judge word {word})",
            judged.kind
        ));
    }
    if judged.sha256 != plan.boot.sha256 {
        return Err(format!(
            "the plan writes the boot image {}, and the judge accepted {word}'s {}: not the bytes that were judged",
            plan.boot.sha256, judged.sha256
        ));
    }
    // the written image comes to the bootloader after the writer's lease lapses, then within what it was judged by
    let needed = judged
        .within
        .map(|within| within + u64::from(plan.writer_reach));
    if needed.is_none_or(|needed| needed > u64::from(p.d.table.fastboot_wait)) {
        return Err(format!(
            "{word} was judged to come back within {} s, after the writer's lease of {} s: the procedure waits {} s (fastboot_wait), and a good write would be taken for a failed one",
            judged.within.map_or("no said number of".into(), |w| w.to_string()),
            plan.writer_reach,
            p.d.table.fastboot_wait
        ));
    }
    let bytes = |file: &Path, sha256: &str| {
        let bytes =
            std::fs::read(file).map_err(|e| format!("cannot read {}: {e}", file.display()))?;
        if crate::sum::of_bytes(&bytes) != sha256 {
            return Err(format!(
                "{} is not the image judged: its sha256 is not {sha256}",
                file.display()
            ));
        }
        Ok(bytes)
    };
    let sibling = p.d.image(candidate)?;
    let joined = crate::join::join(
        &bytes(&plan.boot.file, &plan.boot.sha256)?,
        &bytes(&sibling.path, candidate_sha)?,
        &words(&p.d.table.join_differs),
    )?;
    Ok(format!("{word} ends in fastboot by itself; {joined}"))
}

fn the_records(p: &Phone, plan: &Plan, tool: &str) -> Result<Vec<String>, String> {
    let t = &p.d.table;
    let at = |path: &Option<String>| path.as_ref().map(|s| p.d.path(s));
    let mut wanted: Vec<(&str, Option<PathBuf>, Kind)> = vec![
        ("shown_write", at(&t.shown_write), Kind::Write),
        ("shown_good_root", at(&t.shown_good_root), Kind::GoodRoot),
        (
            "shown_failing_root",
            at(&t.shown_failing_root),
            Kind::FailingRoot,
        ),
        (
            "shown_hanging_root",
            at(&t.shown_hanging_root),
            Kind::HangingRoot,
        ),
    ];
    if t.word.is_some() {
        wanted.push(("shown_lapse", at(&t.shown_lapse), Kind::Lapse));
        wanted.push((
            "shown_killed_petter",
            at(&t.shown_killed_petter),
            Kind::KilledPetter,
        ));
    }
    for (what, file, kind) in &wanted {
        records::holds(what, file.as_deref(), *kind, plan, tool)?;
    }
    let read = records::read_by_two(at(&t.read_by).as_deref(), plan, tool)?;
    Ok(vec![
        format!(
            "{} runs shown, each of this plan, these images and {tool}",
            wanted.len()
        ),
        read,
    ])
}

/// Each file of the way back is on two devices with equal sums, and every file the plan would put back is among
/// them, itself or in an archive of them. A phone with slots keeps its way back on its kept slot, asked of the
/// bootloader before the first change.
fn the_way_back(p: &Phone, plan: &Plan) -> Result<Vec<String>, String> {
    let Some(named) = &p.d.table.way_back else {
        return match p.d.shape {
            Shape::Partitions => Err("[procedures.promote] way_back names no file: a phone without slots is written only with its way back on two devices".into()),
            Shape::Slots(_) => Ok(vec!["the way back is the kept slot, asked of the bootloader before the write".into()]),
        };
    };
    let kept = records::way_back(&p.d.path(named))?.file;
    if kept.is_empty() {
        return Err("way_back names no file of the way back".into());
    }
    if let Some(missing) = plan.way_back_sums.iter().find(|sum| {
        !kept
            .iter()
            .any(|f| &f.sha256 == *sum || f.holds.contains(sum))
    }) {
        return Err(format!(
            "the plan's way back file {missing} is in no file way_back names: it is kept on one device only"
        ));
    }
    let mut said = Vec::new();
    for file in &kept {
        let sum = &file.sha256;
        let apart = file
            .copy
            .iter()
            .enumerate()
            .filter(|(n, c)| !file.copy[..*n].contains(c))
            .count();
        if apart < 2 {
            return Err(format!(
                "the way back {sum} is read on {apart} device(s): it is kept on two"
            ));
        }
        for (n, copy) in file.copy.iter().enumerate() {
            the_copy(p, sum, copy)
                .map_err(|e| format!("the way back {sum}, copy {}: {e}", n + 1))?;
        }
        said.push(format!(
            "the way back {sum}: {} copies with equal sums",
            file.copy.len()
        ));
    }
    Ok(said)
}

fn the_copy(p: &Phone, sum: &str, read: &records::Copy) -> Result<(), String> {
    match (&read.command, &read.record) {
        (Some(command), None) => {
            let argv = p.d.argv(command);
            reaches_no_other_phone(p, &argv)?;
            let said = p.program(&argv, "", None)?;
            let printed = said.stdout.split_whitespace().next().unwrap_or("");
            if said.status != Some(0) || printed != sum {
                return Err(format!(
                    "`{}` does not print the sum: {}",
                    argv.join(" "),
                    said.both().trim()
                ));
            }
            Ok(())
        }
        (None, Some(record)) => {
            if read.at.as_deref().is_none_or(|a| a.trim().is_empty()) {
                return Err("a record of a copy says the day it was read (at)".into());
            }
            if read.sha256.as_deref() != Some(sum) {
                return Err(format!(
                    "the record says the copy read {}, not the way back's sum: the two copies differ",
                    read.sha256.as_deref().unwrap_or("no sum")
                ));
            }
            let file = p.d.path(record);
            let text = std::fs::read_to_string(&file)
                .map_err(|e| format!("no record at {}: {e}", file.display()))?;
            if !text.contains(sum) {
                return Err(format!("{} does not hold the sum", file.display()));
            }
            Ok(())
        }
        _ => Err("a copy is read by a command or by a record, one of the two".into()),
    }
}

/// A command that reaches a device by adb or fastboot names this phone's serial: another lab's phone is its own
/// keeper's.
fn reaches_no_other_phone(p: &Phone, argv: &[String]) -> Result<(), String> {
    let reaches = argv.iter().any(|w| {
        Path::new(w)
            .file_name()
            .is_some_and(|n| n == "adb" || n == "fastboot")
    });
    if reaches && !argv.windows(2).any(|w| w[0] == "-s" && w[1] == p.d.serial) {
        return Err(format!(
            "`{}` reaches a device that is not this phone's serial: that copy is its keeper's to read, so give its record instead",
            argv.join(" ")
        ));
    }
    Ok(())
}

/// The folders a command's name is looked for in on the written root.
const PATH: [&str; 6] = [
    "/usr/local/sbin",
    "/usr/local/bin",
    "/usr/sbin",
    "/usr/bin",
    "/sbin",
    "/bin",
];

/// The programs the procedure will run on the written root are in the very image it writes: a missing one is found
/// before the write, not at the mark.
fn the_root_holds_its_programs(p: &Phone, plan: &Plan) -> Result<String, String> {
    let mut found = Vec::new();
    for program in p.d.root_programs()? {
        let places: Vec<String> = if program.contains('/') {
            vec![program.clone()]
        } else {
            PATH.iter().map(|d| format!("{d}/{program}")).collect()
        };
        let there = places.iter().find_map(|place| {
            let argv = [
                "debugfs".to_string(),
                "-R".into(),
                format!("stat {place}"),
                plan.rootfs.file.display().to_string(),
            ];
            match p.program(&argv, "", None) {
                Ok(said) if said.stdout.contains("Inode:") => Some(Ok(place.clone())),
                Ok(_) => None,
                Err(e) => Some(Err(e)),
            }
        });
        match there {
            Some(place) => found.push(place?),
            None => {
                return Err(format!(
                    "the root image {} holds no {program}, which [procedures.promote] runs on the written root",
                    plan.rootfs.file.display()
                ))
            }
        }
    }
    Ok(format!("the root image holds {}", found.join(", ")))
}
