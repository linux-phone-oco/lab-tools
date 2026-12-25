//! The one start from storage, judged: its health verdict, and its report held file against file to the report of
//! the candidate's start from memory, by the judge.

use crate::sum::Sha256;
use crate::Promote;
use lpoco_attended::record;
use serde::Deserialize;

/// Where the phone keeps the report of its latest run (lab-tools health/src/main.rs).
const LATEST: &str = "/var/lib/lpoco-health/latest.jsonl";

/// The judge's answer to `judge compare`.
#[derive(Debug, Deserialize)]
struct Compared {
    gone: Vec<String>,
    skipped: Vec<String>,
    worse: Vec<String>,
    differs: Vec<String>,
    expected: Vec<String>,
}

/// The programs the lab's lines run are on the root the phone started: found now, not at the mark.
pub fn the_root_has_its_programs(p: &Promote) -> Result<(), String> {
    for program in p.phone.d.root_programs()? {
        p.phone
            .root_sh(&format!("command -v {program}\n"))
            .map_err(|e| format!("the written root has no {program}: {e}"))?;
    }
    Ok(())
}

/// `lpoco-health verdict` until it says: 0 healthy, 3 unhealthy, 4 no report yet, anything else cannot tell.
pub fn verdict(p: &Promote) -> Result<(), String> {
    // a verdict against the start ends the wait at once: only "no report yet" is asked again
    let mut against = None;
    let waited = p.phone.wait(
        p.phone.d.table.verdict_wait,
        "a health report of this start",
        || {
            let said = p
                .phone
                .root_sh("lpoco-health verdict; echo \"verdict=$?\"\n")?;
            let why = match said.lines().rev().find_map(|l| l.strip_prefix("verdict=")) {
                Some("0") => return Ok(true),
                Some("4") => return Ok(false),
                Some("3") => "the start from storage is UNHEALTHY",
                _ => "the health of this start cannot be told",
            };
            against = Some(format!("{why}: {}", said.trim()));
            Ok(true)
        },
    );
    against.map_or(waited, Err)
}

/// The report of this start, kept beside the log, held to the memory start's by the judge.
pub fn as_from_memory(p: &Promote) -> Result<(), String> {
    let passed = p.passed()?;
    let boot = p.phone.root_sh("cat /proc/sys/kernel/random/boot_id\n")?;
    let boot = boot.trim();
    let report = p.phone.root_sh(&format!("cat {LATEST}\n"))?;
    let of_this_start = report.lines().all(|line| {
        serde_json::from_str::<serde_json::Value>(line)
            .is_ok_and(|v| v["boot"].as_str() == Some(boot))
    });
    if report.trim().is_empty() || !of_this_start {
        return Err(format!(
            "{LATEST} is not the report of the start the phone is in ({boot})"
        ));
    }
    let kept = p
        .beside_the_log(&format!(
            "storage-{}-{boot}.jsonl",
            p.phone.d.table.candidate
        ))
        .ok_or("the log has no folder")?;
    std::fs::write(&kept, &report).map_err(|e| format!("cannot write {}: {e}", kept.display()))?;
    // the report compared against is the one the gate summed and the readers read
    let (report, sum) = &passed.memory_report;
    let is = Sha256::of_file(report)?;
    if is != *sum {
        return Err(format!(
            "the judge's report {} has sha256 {is}, and the gate passed it with {sum}: it changed since it was read",
            report.display()
        ));
    }
    let memory = report.display().to_string();
    let after = kept.display().to_string();
    let expected = crate::declared::words(&p.phone.d.table.expected).join(" ");
    // a check that passes while what it counted fell is told only by its words: those the lab names stay the same
    let same = crate::declared::words(&p.phone.d.table.same).join(" ");
    let mut words = vec!["judge", "compare", memory.as_str(), after.as_str()];
    for (flag, ids) in [("--expected", &expected), ("--same", &same)] {
        if !ids.is_empty() {
            words.extend([flag, ids.as_str()]);
        }
    }
    let said = p.phone.lab_said(&words)?;
    let compared: Compared = serde_json::from_str(said.stdout.trim()).map_err(|e| {
        format!(
            "the judge did not compare the reports: {e}: {}",
            said.both().trim()
        )
    })?;
    for check in &compared.expected {
        let line = format!("expected to differ from storage: {check}");
        lpoco_attended::say!("  {line}");
        record("expected", "", &line);
    }
    let lost: Vec<String> = [
        ("gone", &compared.gone),
        ("not measured", &compared.skipped),
        ("worse", &compared.worse),
        ("says otherwise", &compared.differs),
    ]
    .into_iter()
    .filter(|(_, checks)| !checks.is_empty())
    .map(|(how, checks)| format!("{how}: {}", checks.join(", ")))
    .collect();
    if !lost.is_empty() || said.status != Some(0) {
        return Err(format!(
            "the start from storage lost what the start from memory had: {} (the report: {after})",
            lost.join("; ")
        ));
    }
    lpoco_attended::say!(
        "  the start from storage holds every check the start from memory passed ({after})"
    );
    let counted = if same.is_empty() {
        "what the checks counted was NOT judged: [procedures.promote] same names no check, and a count that fell in a passing check is not seen".to_string()
    } else {
        format!("what was counted was judged only for {same} ([procedures.promote] same): a count that fell in another passing check was NOT judged")
    };
    lpoco_attended::say!("  {counted}");
    record("not-judged", "", &counted);
    Ok(())
}
