//! `lpoco-health verdict`: the latest report of this start, answered by the exit code alone, so that a plan's
//! check reads no words written for people. An answer's code is [`Answer::code`]; 1 (a refused argument) and
//! 2 (nothing can be told, main's exit for an error) are no answer, so that 3 is only ever a report that says
//! unhealthy.
//!
//! The verdict is not kept in the report: it is found again from its lines and the declaration's known gaps,
//! by the same function the run used.

use crate::places::Places;
use crate::Finding;
use std::io::ErrorKind;
use std::path::Path;

/// What `verdict` answers, each with its words for a person.
pub enum Answer {
    Healthy(String),
    Unhealthy(String),
    /// No report of this start yet: asking again later can answer.
    NoReport(String),
}

impl Answer {
    pub fn code(&self) -> i32 {
        match self {
            Answer::Healthy(_) => 0,
            Answer::Unhealthy(_) => 3,
            Answer::NoReport(_) => 4,
        }
    }

    pub fn words(&self) -> &str {
        match self {
            Answer::Healthy(w) | Answer::Unhealthy(w) | Answer::NoReport(w) => w,
        }
    }
}

/// A report's line, as far as a verdict needs it.
#[derive(serde::Deserialize)]
struct Row {
    run: String,
    boot: String,
    #[serde(flatten)]
    finding: Finding,
}

/// A file's text, empty where there is no such file; one that is there and cannot be read is an error.
fn text_of(file: &Path) -> Result<String, String> {
    match std::fs::read_to_string(file) {
        Ok(text) => Ok(text),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(String::new()),
        Err(e) => Err(format!("cannot read {}: {e}", file.display())),
    }
}

/// The report's lines, each with an outcome a run writes.
fn rows_of(file: &Path) -> Result<Vec<Row>, String> {
    text_of(file)?
        .lines()
        .map(|line| {
            let row: Row = serde_json::from_str(line).map_err(|e| e.to_string())?;
            match row.finding.outcome.as_str() {
                "pass" | "fail" | "skip" => Ok(row),
                other => Err(format!("no run writes the outcome {other:?}")),
            }
        })
        .collect::<Result<_, _>>()
        .map_err(|e| format!("{} is no report: {e}", file.display()))
}

/// Reads the latest report; an error is a report, a declaration or a start that cannot be told.
pub fn answer(places: &Places) -> Result<Answer, String> {
    answer_of(places, |_| true)
}

/// As [`answer`], by those lines of the report alone that `judged` takes.
pub fn answer_of(places: &Places, judged: fn(&Finding) -> bool) -> Result<Answer, String> {
    let rows = rows_of(&places.out.join("latest.jsonl"))?;
    let boot = crate::read(&places.boot_id);
    if boot.is_empty() {
        return Err(format!(
            "cannot tell which start this is: {} says nothing",
            places.boot_id.display()
        ));
    }
    let Some(first) = rows.first() else {
        return Ok(Answer::NoReport("no report of this start yet".into()));
    };
    // a root that keeps its storage still has the last start's report until this start's run is done
    if first.boot != boot {
        return Ok(Answer::NoReport(format!(
            "no report of this start yet (the latest, {}, is of an earlier one)",
            first.run
        )));
    }
    let evidence = places.out.join(format!("{}.evidence", first.run));
    let env = crate::read_env(&text_of(&places.env)?);
    let findings: Vec<Finding> = rows.into_iter().map(|r| r.finding).filter(judged).collect();
    let (said, well) = crate::verdict(
        &findings,
        &crate::gaps(&env),
        &evidence.display().to_string(),
    );
    Ok(if well {
        Answer::Healthy(said)
    } else {
        Answer::Unhealthy(said)
    })
}
