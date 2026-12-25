//! A run's own report: the log lpoco-attended writes as the run goes (`SECONDS WHAT STEP: DETAIL`, one line for
//! each event), which ends `end : all steps passed` only when every step did. A record names that log by its sum, and
//! the gate reads the result off it: no record says in words that a run passed.
//!
//! What the log was a run OF is said by the run itself, in the same log: a run of a virtual machine calls [`shown`],
//! a way back's program calls [`puts_back`].

use crate::records::Kind;
use crate::sum::Sha256;
use lpoco_attended::{record, run_info};
use std::path::Path;

const SHOWN: &str = "shown";
const PUTS_BACK: &str = "puts-back";
const TERMINAL: &str = "terminal";
const PASSED: &str = "all steps passed";
const WALKED: &str = "all steps walked (dry run: nothing was done)";

/// In a run that shows `kind` of the write of the plan at `plan`: the run's log says so. Call it after
/// `lpoco_attended::procedure(..)`; it says nothing about whether the run passes, which the log's own end does.
/// Refused in a run asked for one stage (`--stage`): its log would end as a whole run's does.
pub fn shown(kind: Kind, plan: &Path) -> Result<(), String> {
    if let Some(stage) = run_info().stage {
        return Err(format!(
            "a run asked for --stage {stage:?} shows nothing: a part of the run is no proof of the write"
        ));
    }
    record(SHOWN, kind.word(), Sha256::of_file(plan)?.as_str());
    Ok(())
}

/// In a way back's program: it writes the file at `file` back to `partition`. Call it for each partition it writes,
/// outside any step, so that its dry run says them too.
pub fn puts_back(partition: &str, file: &Path) -> Result<(), String> {
    record(PUTS_BACK, partition, Sha256::of_file(file)?.as_str());
    Ok(())
}

/// One line of a log.
struct Line<'a> {
    seconds: i64,
    what: &'a str,
    step: &'a str,
    detail: &'a str,
}

fn lines(text: &str) -> Result<Vec<Line<'_>>, String> {
    text.lines()
        .enumerate()
        .map(|(n, line)| {
            let said = || format!("line {} is no line of a run's log: {line:?}", n + 1);
            let (seconds, rest) = line.split_once(' ').ok_or_else(said)?;
            let (what, rest) = rest.split_once(' ').ok_or_else(said)?;
            let (step, detail) = rest.split_once(": ").ok_or_else(said)?;
            Ok(Line {
                seconds: seconds.parse().map_err(|_| said())?,
                what,
                step,
                detail,
            })
        })
        .collect()
}

/// The last run of a log: a log is appended to, and only what its last `start` began is the run it ends with.
fn last_run(text: &str) -> Result<&str, String> {
    let mut at = 0;
    let mut start = None;
    for line in text.split_inclusive('\n') {
        if line.split(' ').nth(1) == Some("start") {
            start = Some(at);
        }
        at += line.len();
    }
    start
        .map(|at| &text[at..])
        .ok_or("the run did not pass: its log has no `start` line".into())
}

/// The log of a run that went to its end with nothing failed or left out: `end` is how its last line says it did.
fn to_its_end<'a>(text: &'a str, end: &str) -> Result<Vec<Line<'a>>, String> {
    let mut lines = lines(last_run(text)?)?;
    // a terminal lost exactly at the run's last words is noted after its end (attended/src/out.rs): that one line
    if lines.last().is_some_and(|l| l.what == TERMINAL) {
        lines.pop();
    }
    if let Some(bad) = lines
        .iter()
        .find(|l| matches!(l.what, "FAIL" | "PANIC" | "skip"))
    {
        return Err(format!(
            "the run did not pass: its log says {} {}: {}",
            bad.what, bad.step, bad.detail
        ));
    }
    match lines.last() {
        Some(last) if last.what == "end" && last.detail == end => Ok(lines),
        Some(last) => Err(format!(
            "the run did not pass: its log ends `{} {}: {}`, not `end : {end}`",
            last.what, last.step, last.detail
        )),
        None => Err("the run did not pass: its log is empty".into()),
    }
}

/// The run of this log did every step and passed, and was a run that shows `kind` of the plan of sum `plan`.
pub fn passed(text: &str, kind: Kind, plan: &str) -> Result<(), String> {
    let lines = to_its_end(text, PASSED)?;
    if !lines.iter().any(|l| l.what == "ok") {
        return Err("the run did not pass a step: its log has no `ok`".into());
    }
    if !lines
        .iter()
        .any(|l| l.what == SHOWN && l.step == kind.word() && l.detail == plan)
    {
        return Err(format!(
            "the run's log does not say it showed {} of this plan (no line `{SHOWN} {}: {plan}`)",
            kind.word(),
            kind.word()
        ));
    }
    Ok(())
}

/// What a dry run of a way back's program says it writes: partition and the sum of the file, and when it ran.
pub struct DryRun {
    pub writes: Vec<(String, String)>,
    pub seconds: i64,
}

pub fn dry_run(text: &str) -> Result<DryRun, String> {
    let lines = to_its_end(text, WALKED)?;
    let seconds = lines.last().map_or(0, |l| l.seconds);
    let mut writes: Vec<(String, String)> = lines
        .iter()
        .filter(|l| l.what == PUTS_BACK)
        .map(|l| (l.step.to_string(), l.detail.to_string()))
        .collect();
    writes.sort();
    writes.dedup();
    Ok(DryRun { writes, seconds })
}

#[cfg(test)]
mod tests {
    use super::*;

    // the lines are those of lpoco-attended's log (attended/src/log.rs `note`); the tests of the procedure read logs
    // a real run wrote (tests/common)
    const START: &str = "0 start : run on google-walleye\n";
    const PASSED_RUN: &str =
        "1 begin a: step\n1 ok a: \n2 shown write: abc\n2 end : all steps passed\n";

    #[test]
    fn a_run_passed_only_where_its_log_ends_so_with_nothing_failed() {
        let log = |text: &str| format!("{START}{text}");
        assert_eq!(passed(&log(PASSED_RUN), Kind::Write, "abc"), Ok(()));
        for (text, said) in [
            ("", "ends `start : run"),
            ("1 ok a: \n2 shown write: abc\n", "ends `shown write: abc`"),
            (
                "1 ok a: \n1 FAIL b: no\n2 shown write: abc\n2 end : all steps passed\n",
                "FAIL b: no",
            ),
            (
                "1 skip a: before --from\n1 ok b: \n2 end : all steps passed\n",
                "skip a",
            ),
            ("2 shown write: abc\n2 end : all steps passed\n", "no `ok`"),
            (
                "1 ok a: \n2 end : all steps passed\n",
                "does not say it showed write",
            ),
            (
                "1 ok a: \n2 end : all steps walked (dry run: nothing was done)\n",
                "not `end : all steps passed`",
            ),
            ("it passed\n", "no line of a run's log"),
        ] {
            let refused = passed(&log(text), Kind::Write, "abc").unwrap_err();
            assert!(refused.contains(said), "{text:?}: {refused}");
        }
        // a terminal lost exactly at the run's last words is noted after its end: that one line, and nothing else
        let lost = "2 terminal : what the run says is not read any more (Broken pipe)\n";
        assert_eq!(
            passed(&log(&format!("{PASSED_RUN}{lost}")), Kind::Write, "abc"),
            Ok(())
        );
        for after in [
            format!("{lost}{lost}"),
            format!("{lost}3 ok b: \n"),
            "3 ok b: \n".to_string(),
        ] {
            let text = log(&format!("{PASSED_RUN}{after}"));
            assert!(passed(&text, Kind::Write, "abc").is_err(), "{after:?}");
        }
        let unended = log(&format!("1 ok a: \n2 shown write: abc\n{lost}"));
        assert!(passed(&unended, Kind::Write, "abc").is_err());
        let other = passed(&log(PASSED_RUN), Kind::GoodRoot, "abc").unwrap_err();
        assert!(other.contains("showed good-root"), "{other}");
        let none = passed(PASSED_RUN, Kind::Write, "abc").unwrap_err();
        assert!(none.contains("no `start` line"), "{none}");
        // a log holds every run that was appended to it: only the last one counts, whatever came before
        let earlier = format!("{START}1 FAIL a: once\n");
        let later = format!("{earlier}{}", log(PASSED_RUN));
        assert_eq!(passed(&later, Kind::Write, "abc"), Ok(()));
        let shown_before =
            format!("{START}1 shown write: abc\n{START}1 ok a: \n2 end : all steps passed\n");
        let refused = passed(&shown_before, Kind::Write, "abc").unwrap_err();
        assert!(
            refused.contains("does not say it showed write"),
            "{refused}"
        );
    }
}
