//! `lpoco-health mark-when-well`: the booted slot marked successful, only on the judge's `well` (came_up.rs), only
//! where the running image is the one the slot's boot partition holds (mark/image.rs), only by the slot's letter:
//! `qbootctl -m` alone takes the slot marked active for the current one where the command line names none. Each beat
//! of lpoco-mark.timer runs it once (part boot/mark-when-well).
//!
//! What it writes: qbootctl sets the successful bit of the slot in the GPT entries of every partition of that slot,
//! primary and backup (qbootctl 0.2.2: bootctrl_impl.c `update_slot_attribute` over gpt-utils.h `g_all_ptns`).
//!
//! A slot left unmarked with no verdict restarts the phone once at a deadline, and only where the root declares one
//! (etc/lpoco-health/mark.env, `DEADLINE_S=N`, seconds of uptime): a restart is what lets the bootloader count another
//! try of an unmarked slot; what it does when the tries are spent is not known on walleye (health/README.md). Without
//! the deadline nothing restarts.
//!
//! `mark-when-well check` is the health check's line. It passes on an unmarked slot: the mark waits for a healthy
//! report.

mod image;

use crate::came_up::{self, CameUp, Letter};
use crate::places::Places;
use crate::up;
use schemars::JsonSchema;
use serde::Serialize;
use std::process::{Command, Stdio};

/// The answer's schema, at the release that prints it (health/schema/mark-when-well.schema.json, held by a test).
const SCHEMA: &str = concat!(
    "https://raw.githubusercontent.com/linux-phone-oco/lab-tools/lpoco-health-v",
    env!("CARGO_PKG_VERSION"),
    "/health/schema/mark-when-well.schema.json"
);
const DECLARATION: &str = "etc/lpoco-health/mark.env";
/// Written once a restart is asked for: the timer beats again before the phone is down.
const ASKED: &str = "run/lpoco-health/restart-asked";
const TIMER: &str = "lpoco-mark.timer";
const TEST: &str = "boot-slot-mark";
const QBOOTCTL: &str = "usr/bin/qbootctl";
const SYSTEMCTL: &str = "usr/bin/systemctl";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    /// The slot is marked now.
    Marked,
    AlreadySuccessful,
    NoSlots,
    /// No verdict of `well` yet, or the slot cannot be told.
    Unmarked,
    /// The start is well and the slot is not marked: the running image is not the slot's, or the slot is unbootable.
    Refused,
    /// The declared deadline passed with no verdict: a restart is asked for.
    Restarting,
    /// qbootctl or the restart was asked and did not do it.
    Failed,
}

impl Outcome {
    /// The exit status: 0 the slot is marked, or there is none; 4 not marked; 2 a write that did not take.
    fn code(self) -> i32 {
        match self {
            Outcome::Marked | Outcome::AlreadySuccessful | Outcome::NoSlots => 0,
            Outcome::Unmarked | Outcome::Refused | Outcome::Restarting => 4,
            Outcome::Failed => 2,
        }
    }
}

/// The one line printed.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Answer {
    #[serde(rename = "$schema")]
    pub schema: &'static str,
    pub outcome: Outcome,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub slot: Option<Letter>,
    /// Why the slot is not marked.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub why: Option<String>,
    /// The deadline the root declares, where it was asked about.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub deadline_s: Option<u64>,
    /// The judge's answer, where the start was judged.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub came_up: Option<came_up::Answer>,
}

impl Answer {
    fn of(outcome: Outcome, slot: Option<Letter>, why: Option<String>) -> Answer {
        Answer {
            schema: SCHEMA,
            outcome,
            slot,
            why,
            deadline_s: None,
            came_up: None,
        }
    }
}

/// The deadline the root declares; none where it declares none.
fn declaration(places: &Places) -> Result<Option<u64>, String> {
    let said = |e: String| format!("/{DECLARATION}: {e}");
    let text = match std::fs::read_to_string(places.root.join(DECLARATION)) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(said(e.to_string())),
    };
    let lines: Vec<&str> = text
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .collect();
    match lines.as_slice() {
        [one] => one
            .strip_prefix("DEADLINE_S=")
            .and_then(|seconds| seconds.parse().ok())
            .filter(|&seconds| seconds > 0)
            .map(Some)
            .ok_or_else(|| said(format!("not DEADLINE_S=SECONDS: {one}"))),
        more => Err(said(format!("{} lines, not one DEADLINE_S=", more.len()))),
    }
}

/// `qbootctl -m LETTER`, and the flag read back.
fn mark(places: &Places, proof: CameUp) -> Answer {
    let letter = proof.letter();
    let answer = |outcome, why: Option<String>| Answer::of(outcome, Some(letter), why);
    if let Err(why) = image::of_slot(places, letter) {
        return answer(Outcome::Refused, Some(why));
    }
    if !proof.bootable() {
        // qbootctl 0.2.2 clears the unbootable flag before it marks (bootctrl_impl.c, mark_boot_successful)
        return answer(
            Outcome::Refused,
            Some("the slot is unbootable, which qbootctl -m would undo".into()),
        );
    }
    let ran = Command::new(places.root.join(QBOOTCTL))
        .args(["-m", letter.word()])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .status();
    let ran = match ran {
        Ok(status) if status.success() => None,
        Ok(status) => Some(format!("qbootctl -m {}: {status}", letter.word())),
        Err(e) => Some(format!("qbootctl cannot be run: {e}")),
    };
    match came_up::booted_slot(places) {
        Ok(Some(slot)) if slot.successful => answer(Outcome::Marked, None),
        read => answer(
            Outcome::Failed,
            Some(ran.unwrap_or_else(|| match read {
                Err(e) => format!("the mark cannot be read back: {e}"),
                Ok(_) => "the slot does not read successful after the mark".into(),
            })),
        ),
    }
}

/// One plain restart, asked for once in a boot; a restart that could not be asked for is asked again.
fn restart(places: &Places, letter: Letter, why: String) -> Answer {
    let asked = places.root.join(ASKED);
    if asked.exists() {
        return Answer::of(Outcome::Restarting, Some(letter), Some(why));
    }
    let noted = asked
        .parent()
        .map_or(Ok(()), std::fs::create_dir_all)
        .and_then(|()| std::fs::write(&asked, ""));
    let restarted = noted
        .and_then(|()| {
            Command::new(places.root.join(SYSTEMCTL))
                .arg("reboot")
                .stdin(Stdio::null())
                .status()
        })
        .map_err(|e| e.to_string())
        .and_then(|status| match status.success() {
            true => Ok(()),
            false => Err(status.to_string()),
        });
    match restarted {
        Ok(()) => Answer::of(Outcome::Restarting, Some(letter), Some(why)),
        Err(e) => {
            let _ = std::fs::remove_file(&asked);
            Answer::of(
                Outcome::Failed,
                Some(letter),
                Some(format!("{why}; systemctl reboot: {e}")),
            )
        }
    }
}

/// No verdict of `well`: wait, or restart once the declared deadline has passed.
fn wait(places: &Places, letter: Letter) -> Answer {
    let unmarked = |why: String| Answer::of(Outcome::Unmarked, Some(letter), Some(why));
    let deadline = match declaration(places) {
        Err(e) => return unmarked(e),
        Ok(None) => return unmarked("unmarked, no deadline".into()),
        Ok(Some(deadline)) => deadline,
    };
    let declared = |mut answer: Answer| {
        answer.deadline_s = Some(deadline);
        answer
    };
    let now = match up::uptime(places) {
        Err(e) => return declared(unmarked(e)),
        Ok(now) => now,
    };
    if now < deadline {
        return declared(unmarked(format!(
            "unmarked, restarts at {deadline} s of uptime without the verdict"
        )));
    }
    if let Some(window) = came_up::petter_window(places).filter(|&window| window >= deadline) {
        return declared(unmarked(format!(
            "no restart: the deadline {deadline} s lies inside the petter's window of {window} s, where no start is judged"
        )));
    }
    // a start from another image counts no try of the slot
    if let Err(e) = image::of_slot(places, letter) {
        return declared(unmarked(format!("no restart: {e}")));
    }
    declared(restart(
        places,
        letter,
        format!("no verdict of well at {now} s of uptime, past the deadline of {deadline} s"),
    ))
}

/// One beat: the slot, then the judge, then the mark or the wait.
fn beat(places: &Places) -> Answer {
    let slot = match came_up::booted_slot(places) {
        Err(why) => return Answer::of(Outcome::Unmarked, None, Some(why)),
        Ok(None) => return Answer::of(Outcome::NoSlots, None, None),
        Ok(Some(slot)) => slot,
    };
    if slot.successful {
        return Answer::of(Outcome::AlreadySuccessful, Some(slot.letter), None);
    }
    let (judged, proof) = came_up::proven(places);
    let mut answer = match proof {
        Some(proof) => mark(places, proof),
        None => wait(places, slot.letter),
    };
    answer.came_up = Some(judged);
    answer
}

/// `lpoco-health mark-when-well`: the answer on one line, and its exit status.
pub fn run(places: &Places) -> Result<i32, String> {
    let answer = beat(places);
    println!(
        "{}",
        serde_json::to_string(&answer).map_err(|e| format!("mark-when-well: {e}"))?
    );
    // the unit's LogLevelMax=notice drops the line above from the journal: what was done is said at its own level
    let done = match answer.outcome {
        Outcome::Marked => Some(("<5>", "marked the booted slot successful")),
        Outcome::Restarting => Some(("<5>", "restarting: no verdict by the deadline")),
        Outcome::Failed => Some(("<3>", "failed")),
        _ => None,
    };
    if let Some((level, words)) = done {
        let why = answer.why.as_deref().unwrap_or_default();
        eprintln!("{level}lpoco-health mark-when-well: {words} {why}");
    }
    Ok(answer.outcome.code())
}

/// The check's verdict and detail.
fn judge(places: &Places) -> (&'static str, String) {
    if up::systemctl(places, &["is-active", TIMER]) != "active" {
        return (
            "skip",
            format!("this root marks no slot of its own ({TIMER} is not active)"),
        );
    }
    let slot = match came_up::booted_slot(places) {
        Err(why) => return ("fail", why),
        Ok(None) => return ("skip", "no boot slots".into()),
        Ok(Some(slot)) => slot,
    };
    let letter = slot.letter.word();
    if slot.successful {
        return ("pass", format!("slot {letter}: successful"));
    }
    match declaration(places) {
        Err(e) => ("fail", e),
        Ok(None) => ("pass", format!("slot {letter}: unmarked, no deadline")),
        Ok(Some(deadline)) => (
            "pass",
            format!(
                "slot {letter}: unmarked, restarts at {deadline} s of uptime without the verdict"
            ),
        ),
    }
}

/// `lpoco-health mark-when-well check`: the health check's one line.
pub fn check(places: &Places) {
    let (outcome, detail) = judge(places);
    println!("{outcome} {TEST} power {detail}");
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_answer_has_the_committed_schema() {
        schema_from_types::hold::<super::Answer>("schema/mark-when-well.schema.json");
    }

    #[test]
    fn the_answer_names_its_schema_at_this_release() {
        assert_eq!(
            super::SCHEMA,
            schema_from_types::raw_url(
                "linux-phone-oco/lab-tools",
                &format!("lpoco-health-v{}", env!("CARGO_PKG_VERSION")),
                "health/schema/mark-when-well.schema.json",
            )
        );
    }
}
