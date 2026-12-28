//! Which system a health report was written on: what its rows say of it (health/README.md "What a report was
//! written on") against the lab's `[own_system]`. Only a report that shows every declared value, from storage, is
//! the phone's own; one that shows another is a candidate; one that does not say enough is not known. A kept report
//! is judged once, when it is first asked of, and the word is kept beside the reports' folder (DEVICE/judged/RUN): a
//! candidate promoted later, or a declaration changed, never renames a start that has been.

use anyhow::{Context, Result};
use lpoco_host::watch_status::System;
use lpoco_manifest::OwnSystem;
use serde::Deserialize;
use std::path::Path;

/// The system a report was judged to be of, and why.
#[derive(Debug, PartialEq)]
pub struct Judged {
    pub system: System,
    pub why: String,
}

/// The fields of a report's row this reads (health/schema/report.schema.json).
#[derive(Deserialize)]
struct Facts {
    #[serde(rename = "$schema")]
    schema: Option<String>,
    kernel: Option<String>,
    kernel_version: Option<String>,
    kernel_build_id: Option<String>,
    set_sums: Option<Sums>,
    root: Option<Root>,
}

#[derive(Deserialize)]
struct Sums {
    composition_sha256: String,
    packages_sha256: String,
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum Root {
    Storage {},
    Memory,
    NotKnown { why: String },
}

/// One thing `[own_system]` declares, set against what the report shows.
struct Compared<'a> {
    what: &'static str,
    declared: &'a str,
    shown: Option<&'a str>,
}

/// The system the report was written on, by its first row.
pub fn judge(report: &str, own: Option<&OwnSystem>) -> Judged {
    let judged = |system, why: String| Judged { system, why };
    let not_known = |why: String| judged(System::NotKnown, why);
    let facts: Facts = match serde_json::from_str(report.lines().next().unwrap_or_default()) {
        Ok(facts) => facts,
        Err(e) => return not_known(format!("its report cannot be read: {e}")),
    };
    let Some(root) = &facts.root else {
        return not_known(format!(
            "written by an lpoco-health that does not say what it was written on{}",
            writer(facts.schema.as_deref())
        ));
    };
    if let Root::Memory = root {
        return judged(System::Candidate, "its root is in memory".into());
    }
    let Some(own) = own else {
        return not_known("the lab declares no own system ([own_system])".into());
    };
    let Some(sums) = &facts.set_sums else {
        return not_known("its root has no set sums".into());
    };
    let compared = [
        Compared {
            what: "composition",
            declared: own.composition_sha256.as_str(),
            shown: Some(&sums.composition_sha256),
        },
        Compared {
            what: "packages",
            declared: own.packages_sha256.as_str(),
            shown: Some(&sums.packages_sha256),
        },
        Compared {
            what: "kernel release",
            declared: &own.kernel_release,
            shown: facts.kernel.as_deref(),
        },
        Compared {
            what: "kernel version",
            declared: &own.kernel_version,
            shown: facts.kernel_version.as_deref(),
        },
        Compared {
            what: "kernel build id",
            declared: &own.kernel_build_id,
            shown: facts.kernel_build_id.as_deref(),
        },
    ];
    let named = |wanted: fn(&Compared) -> bool| {
        compared
            .iter()
            .filter(|c| wanted(c))
            .map(|c| c.what)
            .collect::<Vec<_>>()
            .join(", ")
    };
    let differs = named(|c| c.shown.is_some_and(|shown| shown != c.declared));
    if !differs.is_empty() {
        return judged(System::Candidate, format!("another {differs}"));
    }
    let unsaid = named(|c| c.shown.is_none());
    if !unsaid.is_empty() {
        return not_known(format!("its report does not say its {unsaid}"));
    }
    match root {
        Root::NotKnown { why } => not_known(format!("where its root is could not be told: {why}")),
        _ => judged(
            System::Own,
            "the declared set and kernel, from storage".into(),
        ),
    }
}

/// The system of the report kept at `report`: as it was judged before, else judged now against `own` and kept.
pub fn of_kept(report: &Path, own: Option<&OwnSystem>) -> Result<System> {
    let folder = report.parent().context("a kept report is in a folder")?;
    let judged = folder.with_file_name("judged");
    let word = judged.join(report.file_stem().context("a kept report has a name")?);
    match std::fs::read_to_string(&word) {
        Ok(kept) => {
            return serde_json::from_str(&kept).with_context(|| format!("{}", word.display()))
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(e).with_context(|| format!("reading {}", word.display())),
    }
    let bytes = std::fs::read(report).with_context(|| format!("reading {}", report.display()))?;
    let system = judge(&String::from_utf8_lossy(&bytes), own).system;
    std::fs::create_dir_all(&judged)?;
    std::fs::write(&word, serde_json::to_string(&system)?)
        .with_context(|| format!("writing {}", word.display()))?;
    Ok(system)
}

/// ` (lpoco-health X)` of the release a report's `$schema` names, where it names one.
fn writer(schema: Option<&str>) -> String {
    schema
        .and_then(|url| url.split_once("/lpoco-health-v"))
        .and_then(|(_, rest)| rest.split_once('/'))
        .map(|(version, _)| format!(" (lpoco-health {version})"))
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    // Captured report lines. written, memory, not-known: lpoco-health's own, run by health/tests/system.rs on its
    // made-up surya (see there for where each value comes from). surya: the first line of the phone's report
    // 20261228-094848, by lpoco-health 0.66.11, which says nothing of what it was written on.
    const WRITTEN: &str = include_str!("../tests/fixtures/which-system/written.jsonl");
    const MEMORY: &str = include_str!("../tests/fixtures/which-system/memory.jsonl");
    const NOT_KNOWN: &str = include_str!("../tests/fixtures/which-system/not-known.jsonl");
    const SURYA: &str = include_str!("../tests/fixtures/which-system/surya-20261228-094848.jsonl");

    /// The two sums are surya-lab's [procedures.surya-kept-base]; the kernel strings are its written kernel's.
    fn surya_own() -> OwnSystem {
        OwnSystem {
            composition_sha256: sha(
                "fbb6430f6b310ed646f49041d035f08667dd537675b4def399ad924f79e4bfd5",
            ),
            packages_sha256: sha(
                "1ab25d85251a7fc312b1fa9e0bd2ddf5d997963beb3556205b886bc986bb55d6",
            ),
            kernel_release: "7.1.0-sm7150-proven-3".into(),
            kernel_version: "#1 SMP PREEMPT 2026-12-25 00:00:00 UTC".into(),
            kernel_build_id: "674cfcaff8d2d390c7c2a691c3c1101f54ab8fd8".into(),
        }
    }

    fn sha(word: &str) -> image_set::digest::Sha256Word {
        image_set::digest::Sha256Word::new(word).unwrap()
    }

    fn system(report: &str, own: Option<&OwnSystem>) -> System {
        judge(report, own).system
    }

    #[test]
    fn the_declared_set_and_kernel_from_storage_is_the_phones_own() {
        assert_eq!(system(WRITTEN, Some(&surya_own())), System::Own);
    }

    #[test]
    fn a_root_in_memory_is_a_candidate_whatever_is_declared() {
        assert_eq!(system(MEMORY, Some(&surya_own())), System::Candidate);
        assert_eq!(system(MEMORY, None), System::Candidate);
    }

    #[test]
    fn a_lab_that_declares_no_own_system_has_none() {
        assert_eq!(system(WRITTEN, None), System::NotKnown);
    }

    #[test]
    fn another_value_than_a_declared_one_is_a_candidate() {
        let mut own = surya_own();
        own.kernel_version = "#2 SMP PREEMPT 2026-12-26 00:00:00 UTC".into();
        assert_eq!(
            judge(WRITTEN, Some(&own)),
            Judged {
                system: System::Candidate,
                why: "another kernel version".into()
            }
        );
        let mut own = surya_own();
        own.kernel_build_id = "00".into();
        assert_eq!(system(WRITTEN, Some(&own)), System::Candidate);
    }

    #[test]
    fn a_kept_report_keeps_the_system_it_was_first_judged_to_be_of() {
        let dir = std::env::temp_dir().join(format!("lpoco-judged-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let reports = dir.join("reports");
        std::fs::create_dir_all(&reports).unwrap();
        let report = reports.join("20261228-111009.jsonl");
        std::fs::write(&report, WRITTEN).unwrap();
        assert_eq!(of_kept(&report, None).unwrap(), System::NotKnown);
        // declared after the start it was of
        assert_eq!(
            of_kept(&report, Some(&surya_own())).unwrap(),
            System::NotKnown
        );
        let kept: Vec<_> = std::fs::read_dir(&reports)
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(
            kept,
            ["20261228-111009.jsonl"],
            "nothing added among the reports"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_report_that_does_not_say_enough_is_not_known_and_says_why() {
        let judged = judge(NOT_KNOWN, Some(&surya_own()));
        assert_eq!(judged.system, System::NotKnown, "{}", judged.why);
        assert_eq!(judged.why, "its root has no set sums");
        assert_eq!(
            judge(SURYA, Some(&surya_own())),
            Judged {
                system: System::NotKnown,
                why: "written by an lpoco-health that does not say what it was written on".into()
            }
        );
        assert_eq!(system("half a li", Some(&surya_own())), System::NotKnown);
    }

    #[test]
    fn a_writer_that_names_its_release_is_named() {
        assert_eq!(
            writer(Some(
                "https://raw.githubusercontent.com/linux-phone-oco/lab-tools/lpoco-health-v0.67.1/health/x.json"
            )),
            " (lpoco-health 0.67.1)"
        );
        assert_eq!(writer(None), "");
    }
}
