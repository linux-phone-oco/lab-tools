//! What a host's `check` answered, and whether an install made the host worse (decision
//! 2026-11-19-host-follows-releases): a release is refused for a failure the host did not have before it, never for
//! one it leaves as it was. Its fault stays in `check`'s own answer, and follow says each one it carried past.

use crate::gadgets::{says_declared, serial_called_undeclared};

/// What a host's `check` answered.
#[derive(Debug, PartialEq, Eq)]
pub enum Checked {
    /// it ran: its FAIL lines, none when it passes
    Ran(Vec<String>),
    /// nothing to compare with: an error, a signal, or a failing exit that names nothing
    NoAnswer(String),
}

/// A line of the check that says it failed: `LABEL: FAIL, why` or `FAIL why`, the two shapes it prints (an ok line
/// that has FAIL inside a path or a serial is not one).
fn is_fail_line(l: &str) -> bool {
    l.starts_with("FAIL ") || l.contains(": FAIL, ")
}

/// `said` as a line that is no failure carries it: without the `: FAIL` a failing line is told by.
pub fn not_failing(said: &str) -> String {
    said.replace(": FAIL", ": fail")
}

/// Only a `FAIL` line fails the lab (practice 12: what was not measured is not known yet, never failing). An exit of
/// 1 that has no FAIL line but does have `not measured` lines is such a passing check, as older hosts exited; any
/// other exit (an error, a signal) is no answer, whatever was printed.
pub fn read_check(exit: Option<i32>, stdout: &str) -> Checked {
    let fails: Vec<String> = stdout
        .lines()
        .filter(|l| is_fail_line(l))
        .map(String::from)
        .collect();
    let unmeasured = stdout.lines().any(|l| l.contains(": not measured, "));
    match exit {
        Some(0) => Checked::Ran(fails),
        Some(1) if unmeasured || !fails.is_empty() => Checked::Ran(fails),
        _ => {
            let said = if fails.is_empty() {
                let lines: Vec<&str> = stdout.lines().collect();
                lines[lines.len().saturating_sub(3)..].join(" | ")
            } else {
                fails.join(" | ")
            };
            let how = exit.map_or("ended by a signal".to_string(), |c| format!("exit {c}"));
            Checked::NoAnswer(format!("{how}: {said}"))
        }
    }
}

/// A failure the host already had under the same label before an install. Only a line that is there again word for
/// word is known to be the old fault; in other words it is not judged whose it is.
#[derive(Debug, PartialEq, Eq)]
pub enum Carried {
    Same(String),
    Reworded { before: String, now: String },
}

/// The FAIL lines of `after` that the host already had `before` an install, or why the install made it worse.
/// `installed` names the programs the run put in place: a line about one is its own fault, whatever stood before.
/// `excused` names the tools follow leaves off their pins on purpose.
pub fn no_worse(
    before: &[String],
    after: Checked,
    installed: &[&str],
    excused: &[String],
) -> Result<Vec<Carried>, String> {
    let mut lines = match after {
        Checked::Ran(lines) => lines,
        Checked::NoAnswer(why) => return Err(why),
    };
    lines.retain(|l| !is_excused(l, excused));
    // the unchanged lines claim their old one first, so what is left unclaimed is what is new
    lines.sort_by_key(|l| !before.contains(l));
    let mut unclaimed: Vec<&str> = before.iter().map(String::as_str).collect();
    let mut carried = Vec::new();
    let mut worse = Vec::new();
    for now in lines {
        match claim(&mut unclaimed, &now) {
            Some(old) if !is_about_tool(&now, installed) && !drops_a_declaration(&now, before) => {
                carried.push(if old == now {
                    Carried::Same(now)
                } else {
                    Carried::Reworded {
                        before: old.to_string(),
                        now,
                    }
                });
            }
            _ => worse.push(now),
        }
    }
    if worse.is_empty() {
        Ok(carried)
    } else {
        Err(worse.join(" | "))
    }
}

/// Never held against an install: follow's own staleness (only a follow that runs can clear it), a watcher that
/// cannot file (the lab's records refuse it, whatever is installed) and a tool left off its pin on purpose - one
/// found off it: one not found at all is prepare's to bring in.
fn is_excused(line: &str, tools: &[String]) -> bool {
    line.starts_with("follow: FAIL, ")
        || (line.starts_with("watch ") && line.contains(": FAIL, cannot file since "))
        || tools.iter().any(|t| {
            line.strip_prefix(&format!("tool {t}: FAIL, pinned "))
                .and_then(|rest| rest.split_once(" found "))
                .is_some_and(|(_, found)| found != "not found")
        })
}

fn is_about_tool(line: &str, tools: &[&str]) -> bool {
    tools
        .iter()
        .any(|t| line.starts_with(&format!("tool {t}: FAIL, ")))
}

/// What a FAIL line is about, apart from what changes from run to run: the label check names the thing by, before
/// `: FAIL`; for a `FAIL note`, its first word, the file it is about. The words after are not compared: a release may
/// word them anew, and an old fault must not hold it back for that.
fn subject(line: &str) -> &str {
    match line.split_once(": FAIL, ") {
        Some((label, _)) => label,
        None => line
            .match_indices(' ')
            .nth(1)
            .map_or(line, |(end, _)| &line[..end]),
    }
}

/// The old line among `unclaimed` that `line` answers to: itself when it is there word for word, else one under the
/// same subject. Each answers once, so a second failure under one label is not taken for the first; the kernel log's
/// lines count cables, not faults, and one answers any number.
fn claim<'a>(unclaimed: &mut Vec<&'a str>, line: &str) -> Option<&'a str> {
    let of = subject(line);
    let at = unclaimed
        .iter()
        .position(|old| *old == line)
        .or_else(|| unclaimed.iter().position(|old| subject(old) == of))?;
    let old = unclaimed[at];
    if of != "kernel log" {
        unclaimed.remove(at);
    }
    Some(old)
}

/// The one change of cause under an unchanged label that the lines themselves prove: a gadget the host's check called
/// declared before is called undeclared now. A serial new to both is a cable's doing, not the release's.
fn drops_a_declaration(line: &str, before: &[String]) -> bool {
    serial_called_undeclared(line)
        .is_some_and(|serial| before.iter().any(|b| says_declared(b, serial)))
}

#[cfg(test)]
mod tests {
    use super::*;

    const UNMEASURED: &str = "tool x: not measured, its pin is not known yet\n";

    fn lines(l: &[&str]) -> Vec<String> {
        l.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn exit_zero_with_only_not_measured_lines_passes() {
        assert_eq!(read_check(Some(0), UNMEASURED), Checked::Ran(vec![]));
    }

    #[test]
    fn exit_one_answers_only_when_it_names_a_failure_or_what_it_did_not_measure() {
        assert_eq!(read_check(Some(1), UNMEASURED), Checked::Ran(vec![]));
        assert_eq!(
            read_check(Some(1), "FAIL two\n"),
            Checked::Ran(lines(&["FAIL two"]))
        );
        assert!(matches!(read_check(Some(1), ""), Checked::NoAnswer(_)));
        assert!(matches!(
            read_check(Some(1), "tool x: ok, 1\n"),
            Checked::NoAnswer(_)
        ));
    }

    #[test]
    fn an_error_exit_or_a_signal_is_no_answer_whatever_was_printed() {
        assert_eq!(
            read_check(Some(2), "a\nb\nc\nd\n"),
            Checked::NoAnswer("exit 2: b | c | d".into())
        );
        assert_eq!(
            read_check(None, "tool a: FAIL, one\n"),
            Checked::NoAnswer("ended by a signal: tool a: FAIL, one".into())
        );
    }

    #[test]
    fn the_fail_lines_are_read_alone_and_in_order_even_at_exit_zero() {
        let out = format!(
            "tool a: FAIL, one\n{UNMEASURED}FAIL two\ncommand c: FAIL, missing from PATH\n"
        );
        assert_eq!(
            read_check(Some(0), &out),
            Checked::Ran(lines(&[
                "tool a: FAIL, one",
                "FAIL two",
                "command c: FAIL, missing from PATH"
            ]))
        );
    }

    #[test]
    fn an_ok_line_with_fail_inside_a_path_is_not_a_failure() {
        let out =
            "command c: ok, /opt/FAIL/bin/c (wanted by x)\nread: /srv/FAIL.toml from origin/main\n";
        assert_eq!(read_check(Some(0), out), Checked::Ran(vec![]));
    }

    fn judged(before: &[&str], after: &[&str]) -> Result<Vec<Carried>, String> {
        no_worse(&lines(before), Checked::Ran(lines(after)), &["lpoco"], &[])
    }

    fn same(line: &str) -> Carried {
        Carried::Same(line.into())
    }

    fn reworded(before: &str, now: &str) -> Carried {
        Carried::Reworded {
            before: before.into(),
            now: now.into(),
        }
    }

    #[test]
    fn a_label_that_failed_before_is_carried_and_one_that_passed_is_worse() {
        assert_eq!(
            judged(&["share: FAIL, one"], &["share: FAIL, two"]),
            Ok(vec![reworded("share: FAIL, one", "share: FAIL, two")])
        );
        assert_eq!(
            judged(
                &["share: FAIL, one", "share: FAIL, two"],
                &["share: FAIL, two"]
            ),
            Ok(vec![same("share: FAIL, two")])
        );
        assert_eq!(
            judged(
                &["share: FAIL, one"],
                &["share: FAIL, one", "command c: FAIL, missing"]
            ),
            Err("command c: FAIL, missing".into())
        );
        assert_eq!(judged(&["share: FAIL, one"], &[]), Ok(vec![]));
    }

    #[test]
    fn the_new_one_of_two_under_a_label_is_named_and_the_kernel_log_counts_no_cables() {
        assert_eq!(
            judged(&["share: FAIL, a"], &["share: FAIL, b", "share: FAIL, a"]),
            Err("share: FAIL, b".into())
        );
        let cables = ["kernel log: FAIL, one", "kernel log: FAIL, two"];
        assert_eq!(
            judged(&cables[..1], &cables),
            Ok(vec![same(cables[0]), reworded(cables[0], cables[1])])
        );
    }

    #[test]
    fn two_notes_are_two_faults() {
        assert!(judged(&["FAIL a says x"], &["FAIL b says x"]).is_err());
    }

    #[test]
    fn a_line_about_an_installed_program_is_worse_though_it_failed_before() {
        let line = "tool lpoco: FAIL, pinned 2 found 1";
        assert_eq!(judged(&[line], &[line]), Err(line.into()));
    }

    #[test]
    fn a_tool_off_its_pin_on_purpose_is_dropped_but_not_one_that_is_not_there_or_fails_otherwise() {
        // source: the lines host/src/verbs/check.rs prints: `tool {}: FAIL, pinned {} found {}` where found is the
        // installed version or ToolPlan::found_text's "not found" (host/src/plan.rs)
        let excused = ["rhizoid".to_string()];
        let after = |l: &str| no_worse(&[], Checked::Ran(lines(&[l])), &[], &excused);
        assert_eq!(after("tool rhizoid: FAIL, pinned v2 found v1"), Ok(vec![]));
        assert_eq!(
            after("tool rhizoid: FAIL, pinned v2 found on PATH, rev not known (no stamp)"),
            Ok(vec![])
        );
        assert!(after("tool rhizoid: FAIL, pinned v2 found not found").is_err());
        assert!(after("tool rhizoid: FAIL, anything else").is_err());
        assert!(after("tool lpoco: FAIL, pinned 2 found 1").is_err());
    }

    #[test]
    fn follows_own_staleness_is_never_held_against_an_install() {
        assert_eq!(
            judged(&[], &["follow: FAIL, its last success was 999 min ago"]),
            Ok(vec![])
        );
    }

    #[test]
    fn a_watcher_that_cannot_file_is_never_held_against_an_install() {
        // source: the line host/src/watch_status.rs check_lines says
        assert_eq!(
            judged(
                &[],
                &["watch xiaomi-surya: FAIL, cannot file since 2026-12-28T09:08:00Z (3 tries): x"]
            ),
            Ok(vec![])
        );
        assert!(judged(&[], &["watch xiaomi-surya: FAIL, another fault"]).is_err());
    }

    #[test]
    fn no_answer_after_an_install_is_worse() {
        let after = Checked::NoAnswer("exit 2: boom".into());
        assert_eq!(
            no_worse(&[], after, &[], &[]),
            Err("exit 2: boom".to_string())
        );
    }
}
