//! The gate before a write (docs decision 2026-12-23-the-gate-to-the-first-write-is-quality): the candidate judged,
//! the evidence of this very write, the way back held, the programs the written root must hold, the evidence read by
//! both, and what the lab declares must be so of the phone. All of it is read off files of this machine and asked of
//! the judge, but the declared checks, which come last and only read the phone. What else it asks of the phone - which
//! phone, its battery, its kept slot - the steps ask just before they change anything.

use crate::declared::{words, Shape};
use crate::phone::Phone;
use crate::plan::{self, Plan};
use crate::records::{self, Kind, ThisWrite};
use crate::sum::Sha256;
use crate::{checks, way_back};
use serde::Deserialize;
use std::path::{Path, PathBuf};

/// What the gate found, kept for the steps that follow.
#[derive(Debug, Clone)]
pub struct Passed {
    pub plan: Plan,
    /// the report of the candidate's start from memory, which the start from storage is held to, and its sum
    pub memory_report: (PathBuf, Sha256),
    /// with slots: the pack that writes the previous composition back
    pub previous: Option<Plan>,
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
        .judge_accepted(name)
        .map_err(|e| format!("the judge did not accept {name}: {e}"))?;
    serde_json::from_str(said.trim()).map_err(|e| {
        format!("the judge's answer about {name} is not its declared shape: {e}: {said}")
    })
}

pub fn pass(p: &Phone) -> Result<Passed, String> {
    let plan = plan::read(&p.d)?;
    if plan.device != p.d.codename {
        return Err(format!(
            "the plan is for the device {:?}, and device.toml's codename is {:?}: it is another phone's plan",
            plan.device, p.d.codename
        ));
    }
    let mut said = vec![format!(
        "lane {}: the plan {} writes exactly {} (sha256 {})",
        p.d.table.lane,
        plan.file.display(),
        p.d.writes.join(", "),
        plan.sha256
    )];
    the_images_are_the_plans(&plan)?;
    let previous = the_previous(p, &plan)?;
    // a step that cannot be passed refuses here, before anything is changed
    let rows = crate::rows::rows(p.d.plan_kind(), &p.d.lab_says());
    crate::rows::passes(&rows).map_err(|e| {
        match (&p.d.shape, &previous) {
            (Shape::Slots(_), None) => format!("{e} (the write of a slot destroys the composition it holds: [procedures.promote] previous_plan names the pack that writes it back)"),
            _ => e,
        }
    })?;
    let needing = crate::rows::needing_hands(&rows);
    if !needing.is_empty() && !p.run.hands {
        return Err(format!(
            "nobody is said to be at the phone (no --hands), and only a person there can end these moments: {}. HANDS: {}. Give --hands where somebody is there for the whole run",
            needing.join(", "),
            p.d.table.hands
        ));
    }
    let report = the_candidate(p, &plan, &mut said)?;
    let memory_report = (report.clone(), Sha256::of_file(&report)?);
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
    let write = ThisWrite {
        lane: &p.d.table.lane,
        plan_sha256: &plan.sha256,
        boot_sha256: &plan.boot.sha256,
        rootfs_sha256: &plan.rootfs.sha256,
        tool: &tool,
    };
    // every file a reader reads, gathered as the gate comes to it; device.toml says what is checked and expected
    let mut evidence = vec![
        p.run.device.clone(),
        plan.file.clone(),
        plan.boot.file.clone(),
        plan.rootfs.file.clone(),
        memory_report.0.clone(),
    ];
    said.push(the_records(p, &write, &mut evidence)?);
    said.extend(the_way_back(p, &plan, &mut evidence)?);
    // with slots the way back also writes: the readers read what it would write
    if let Some(previous) = &previous {
        evidence
            .extend([&previous.file, &previous.boot.file, &previous.rootfs.file].map(Clone::clone));
    }
    said.push(the_root_holds_its_programs(p, &plan)?);
    said.extend(records::read_by_two(
        p.d.table.read_by.as_ref().map(|f| p.d.path(f)).as_deref(),
        &write,
        &evidence,
        |f| p.d.path(f),
    )?);
    for file in &evidence {
        said.push(format!(
            "the evidence read: {} sha256 {}",
            file.display(),
            Sha256::of_file(file)?
        ));
    }
    said.extend(checks::pass(p, &p.d.checks)?);
    // a place or a file's name in a record could hold it
    let said = said.iter().map(|line| p.mask(line)).collect();
    Ok(Passed {
        plan,
        memory_report,
        previous,
        said,
    })
}

fn the_images_are_the_plans(plan: &Plan) -> Result<(), String> {
    for image in [&plan.boot, &plan.rootfs] {
        let is = Sha256::of_file(&image.file)?;
        if is.as_str() != image.sha256 {
            return Err(format!(
                "{} has sha256 {is}, and the plan writes {}: it changed since the plan was made",
                image.file.display(),
                image.sha256
            ));
        }
    }
    Ok(())
}

/// With slots: the pack of the previous composition is there, writes the same partitions, and its images are the
/// ones it was made with, and not the candidate's own. Where it is declared and is not so, nothing is written.
fn the_previous(p: &Phone, candidate: &Plan) -> Result<Option<Plan>, String> {
    let Some(named) = &p.d.table.previous_plan else {
        return Ok(None);
    };
    plan::read_previous(&p.d, p.d.path(named))
        .and_then(|previous| {
            if previous.device != p.d.codename {
                return Err(format!(
                    "it is for the device {:?}, another phone's plan",
                    previous.device
                ));
            }
            if previous.boot.sha256 == candidate.boot.sha256
                && previous.rootfs.sha256 == candidate.rootfs.sha256
            {
                return Err("it writes the very images of this candidate: it brings nothing back".into());
            }
            the_images_are_the_plans(&previous)?;
            // asked of the program that will run it, which may be older than this library and may find its
            // declaration changed: said before the first write, not when the phone is half written
            lpoco_attended::say!("  gate: the write tool is asked whether it would run previous_plan (a dry run: nothing of the phone is touched)");
            p.image_install_dry_run(&previous, &[]).map(|()| Some(previous))
        })
        .map_err(|e| {
            format!("[procedures.promote] previous_plan, which writes the previous composition back where this write fails: {e}; nothing is written")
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

/// Every run the gate asks for, each shown by its own log, of this very write.
fn the_records(
    p: &Phone,
    write: &ThisWrite,
    evidence: &mut Vec<PathBuf>,
) -> Result<String, String> {
    let t = &p.d.table;
    let mut wanted = vec![
        ("shown_write", &t.shown_write, Kind::Write),
        ("shown_good_root", &t.shown_good_root, Kind::GoodRoot),
        (
            "shown_failing_root",
            &t.shown_failing_root,
            Kind::FailingRoot,
        ),
        (
            "shown_hanging_root",
            &t.shown_hanging_root,
            Kind::HangingRoot,
        ),
    ];
    if t.word.is_some() {
        wanted.push(("shown_lapse", &t.shown_lapse, Kind::Lapse));
        wanted.push((
            "shown_killed_petter",
            &t.shown_killed_petter,
            Kind::KilledPetter,
        ));
    }
    for (what, file, kind) in &wanted {
        let file = file.as_ref().map(|f| p.d.path(f));
        evidence.extend(records::holds(what, file.as_deref(), *kind, write, |f| {
            p.d.path(f)
        })?);
    }
    Ok(format!(
        "{} runs shown, each passed by its own log, of this plan, these images and {}",
        wanted.len(),
        write.tool
    ))
}

/// The way back of a phone without slots, checked today, and the command that puts it back. A phone with slots keeps
/// its way back on its kept slot, asked of the bootloader before the first change.
fn the_way_back(
    p: &Phone,
    plan: &Plan,
    evidence: &mut Vec<PathBuf>,
) -> Result<Vec<String>, String> {
    let Some(named) = &p.d.table.way_back else {
        return match p.d.shape {
            Shape::Partitions => Err("[procedures.promote] way_back names no file: a phone without slots is written only with its way back in two places".into()),
            Shape::Slots(_) => Ok(vec!["the way back is the kept slot, asked of the bootloader before the write".into()]),
        };
    };
    let needed: Vec<(String, String)> = plan
        .way_back
        .iter()
        .map(|f| (f.partition.clone(), f.sha256.clone()))
        .collect();
    let held = way_back::check(&p.d.path(named), &p.d.table.lane, &needed, |f| p.d.path(f))?;
    let mut said = held.said;
    evidence.extend(held.evidence);
    if let Some(put_back) = &p.d.table.put_back {
        let program = put_back.split_whitespace().next().unwrap_or("");
        if program.contains('/') && !p.d.path(program).is_file() {
            return Err(format!(
                "[procedures.promote] put_back runs {program}, and no such file is on this machine"
            ));
        }
        said.push(format!("the put back is `{put_back}`"));
    }
    Ok(said)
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
        let there =
            places
                .iter()
                .find_map(|place| match p.debugfs_stat(place, &plan.rootfs.file) {
                    Ok(said) if said.stdout.contains("Inode:") => Some(Ok(place.clone())),
                    Ok(_) => None,
                    Err(e) => Some(Err(e)),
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
