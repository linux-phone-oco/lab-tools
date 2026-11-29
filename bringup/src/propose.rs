// SPDX-License-Identifier: MIT OR Apache-2.0
//! `kernel propose` (decision 2026-11-29-walleye-kernel-work-in-topics-one-proven-list, point 2): a topic change
//! enters a device's proven list only when the list with it assembles, builds and every health result of the
//! keeper's boot passes. Each gate refuses before the next runs, and a refusal leaves the list at N: the tag
//! rhizoid made is deleted and its worktree ended, the lists file and device.toml untouched. Assembling is
//! rhizoid's (kernel::assemble); the build and the boot are the caller's programs and the keeper's results.

use crate::kernel;
use std::path::{Path, PathBuf};
use std::process::Command;
use toml_edit::{value, ArrayOfTables, DocumentMut, Item, Table};

/// What `propose` was given: the places and programs; every one a place a caller named.
pub struct Plan<'a> {
    pub list: &'a str,
    pub topic: &'a str,
    pub lists: &'a Path,
    pub repo: &'a Path,
    pub rhizoid: &'a str,
    pub build: &'a str,
    pub health: Option<&'a Path>,
    pub device: Option<(&'a Path, &'a str)>,
}

/// How it ended: the new tag, or the refusal's lines (the topics and the check).
pub enum Outcome {
    Proven(String),
    Refused(Vec<String>),
}

/// One row of the keeper's results: the proven part's check, its result, the run that made it and the tag it booted.
#[derive(Debug, PartialEq)]
pub struct Row {
    pub check: String,
    pub pass: bool,
    pub run: String,
    pub tag: String,
}

/// The keeper's results from csv text with the header `check,result,run,tag`; no field is empty.
pub fn results(csv: &str) -> Result<Vec<Row>, String> {
    let mut lines = csv.lines();
    if lines.next().map(str::trim) != Some("check,result,run,tag") {
        return Err("the health results' first line is not the header check,result,run,tag".into());
    }
    lines
        .filter(|l| !l.trim().is_empty())
        .map(|l| {
            let f: Vec<&str> = l.split(',').map(str::trim).collect();
            let bad =
                || format!("a health result is check,pass|fail,run,tag with no empty field: {l:?}");
            match f.as_slice() {
                [check, result @ ("pass" | "fail"), run, tag]
                    if !check.is_empty() && !run.is_empty() && !tag.is_empty() =>
                {
                    Ok(Row {
                        check: check.to_string(),
                        pass: *result == "pass",
                        run: run.to_string(),
                        tag: tag.to_string(),
                    })
                }
                _ => Err(bad()),
            }
        })
        .collect()
}

/// The refusals the results give: none at all, results of another tag (a stale boot), a failed check named, or
/// results of more than one run. Else the one run id.
pub fn judge(rows: &[Row], topic: &str, tag: &str) -> Result<String, Vec<String>> {
    if rows.is_empty() {
        return Err(vec![format!("{topic}: no health result (the keeper has not booted this list yet), so nothing is proven")]);
    }
    if let Some(r) = rows.iter().find(|r| r.tag != tag) {
        return Err(vec![format!(
            "{topic}: the health result for {} is of {}, not of {tag}: a boot of another kernel proves nothing",
            r.check, r.tag
        )]);
    }
    let failed: Vec<String> = rows
        .iter()
        .filter(|r| !r.pass)
        .map(|r| {
            format!(
                "{topic}: the health check {} failed in {}: the list stays",
                r.check, r.run
            )
        })
        .collect();
    if !failed.is_empty() {
        return Err(failed);
    }
    let run = &rows[0].run;
    if rows.iter().any(|r| &r.run != run) {
        return Err(vec![format!(
            "{topic}: the results are from more than one run, not one boot of the list"
        )]);
    }
    Ok(run.clone())
}

fn parse(text: &str, what: &str) -> Result<DocumentMut, String> {
    text.parse().map_err(|e| format!("{what} is not TOML: {e}"))
}

fn entries<'d>(doc: &'d mut DocumentMut, list: &str) -> Result<&'d mut ArrayOfTables, String> {
    doc.get_mut("lists")
        .and_then(|l| l.get_mut(list))
        .and_then(|l| l.get_mut("entries"))
        .and_then(Item::as_array_of_tables_mut)
        .ok_or_else(|| format!("the lists file has no list {list:?} with entries"))
}

/// The lists text with the topic in the list: a new last entry still `trying` when it is not there; when it is,
/// set back to `trying` with its pin (test_run, tested_commit) dropped, so rhizoid takes the topic's new tip.
pub fn with_topic(text: &str, list: &str, topic: &str) -> Result<String, String> {
    let mut doc = parse(text, "the lists file")?;
    let mut found = false;
    for e in entries(&mut doc, list)?.iter_mut() {
        if e.get("branch").and_then(Item::as_str) == Some(topic) {
            found = true;
            e["state"] = value("trying");
            e.remove("test_run");
            e.remove("tested_commit");
        }
    }
    if !found {
        let mut e = Table::new();
        e["branch"] = value(topic);
        e["for"] = value("asks to enter the proven list");
        e["state"] = value("trying");
        entries(&mut doc, list)?.push(e);
    }
    Ok(doc.to_string())
}

/// The lists text with the topic known-good, pinned to the commit the boot tested and naming the run (rhizoid
/// takes known-good only with both); an entry the list lacked is added, the others keep their own pins.
pub fn proven(
    text: &str,
    list: &str,
    topic: &str,
    run: &str,
    commit: &str,
) -> Result<String, String> {
    let mut doc = parse(&with_topic(text, list, topic)?, "the lists file")?;
    for e in entries(&mut doc, list)?.iter_mut() {
        if e.get("branch").and_then(Item::as_str) == Some(topic) {
            e["state"] = value("known-good");
            e["test_run"] = value(run);
            e["tested_commit"] = value(commit);
        }
    }
    Ok(doc.to_string())
}

/// device.toml with `[images.NAME] kernel_tag` the new tag.
pub fn image_tag(text: &str, name: &str, tag: &str) -> Result<String, String> {
    let mut doc = parse(text, "device.toml")?;
    let image = doc
        .get_mut("images")
        .and_then(|i| i.get_mut(name))
        .and_then(Item::as_table_like_mut)
        .ok_or_else(|| format!("device.toml has no [images.{name}] to name {tag}"))?;
    image.insert("kernel_tag", value(tag));
    Ok(doc.to_string())
}

/// What rhizoid's report says of the assembling: the conflict's lines, or the tag and the worktree.
enum Assembled {
    Conflict {
        lines: Vec<String>,
        worktree: Option<PathBuf>,
    },
    Unchanged(String),
    Made {
        tag: String,
        worktree: PathBuf,
        commits: Vec<(String, String)>,
    },
}

fn assembled(code: i32, report: &str) -> Result<Assembled, String> {
    let v: serde_json::Value = serde_json::from_str(report)
        .map_err(|e| format!("rhizoid's report is not JSON it can be read from: {e}"))?;
    if let Some(c) = v.get("conflict") {
        let entry = c.get("entry").and_then(|e| e.as_str()).unwrap_or("?");
        let with: Vec<&str> = match c.get("with") {
            Some(serde_json::Value::Array(a)) => a.iter().filter_map(|w| w.as_str()).collect(),
            Some(serde_json::Value::String(s)) => vec![s.as_str()],
            _ => vec![],
        };
        let paths: Vec<&str> = c
            .get("paths")
            .and_then(|p| p.as_array())
            .into_iter()
            .flatten()
            .filter_map(|p| p.as_str())
            .collect();
        return Ok(Assembled::Conflict {
            lines: vec![format!(
                "{entry} conflicts with {} in {}",
                with.join(", "),
                paths.join(", ")
            )],
            worktree: v
                .get("worktree")
                .and_then(|w| w.as_str())
                .map(PathBuf::from),
        });
    }
    if v.get("unchanged").and_then(|u| u.as_bool()) == Some(true) {
        if let Some(tag) = v.get("tag").and_then(|t| t.as_str()) {
            return Ok(Assembled::Unchanged(tag.to_string()));
        }
    }
    let key = |k: &str| v.get(k).and_then(|x| x.as_str()).map(String::from);
    match (code, key("tag"), key("worktree")) {
        (0, Some(tag), Some(wt)) => Ok(Assembled::Made {
            tag,
            worktree: PathBuf::from(wt),
            commits: v
                .get("entries")
                .and_then(|e| e.as_array())
                .into_iter()
                .flatten()
                .filter_map(|e| {
                    let s = |k: &str| e.get(k).and_then(|x| x.as_str()).map(String::from);
                    Some((s("branch")?, s("sha")?))
                })
                .collect(),
        }),
        _ => Err(format!(
            "rhizoid assemble ended {code} with a report that names no tag and worktree: {report}"
        )),
    }
}

/// A refused list leaves nothing: a tag this run made is deleted (so the next is N+1 again) and its worktree ended.
/// A tag that was there before is never touched.
fn leave_at_n(p: &Plan, tag: &str, before: &[String]) -> Result<(), String> {
    if before.iter().any(|t| t == tag) {
        return Ok(());
    }
    let repo = p.repo.to_string_lossy();
    kernel::run(
        p.rhizoid,
        p.repo,
        &["assemble", "--done", tag, "--repo", &repo, "--force"],
    )?;
    kernel::run("git", p.repo, &["tag", "-d", tag])?;
    Ok(())
}

/// The gates in order: record checks, assemble, build, the keeper's results; then the list, the tag and the image.
/// Whatever stops the run after the tag was made - a refusal or an error - leaves the list at N.
pub fn propose(
    p: &Plan,
    carried: &std::collections::BTreeMap<String, String>,
) -> Result<Outcome, String> {
    let text = std::fs::read_to_string(p.lists)
        .map_err(|e| format!("cannot read {}: {e}", p.lists.display()))?;
    let with = with_topic(&text, p.list, p.topic)?;
    let refused = kernel::check(&with, p.list, p.repo, carried)?;
    if !refused.is_empty() {
        return Ok(Outcome::Refused(refused));
    }
    let before: Vec<String> = kernel::run("git", p.repo, &["tag", "-l", "int/*"])?
        .lines()
        .map(String::from)
        .collect();
    let dir = std::env::temp_dir().join(format!("lpoco-bringup-propose-{}", std::process::id()));
    std::fs::create_dir(&dir).map_err(|e| format!("cannot make {}: {e}", dir.display()))?;
    let scratch = dir.join("topics.toml");
    let made = std::fs::write(&scratch, &with)
        .map_err(|e| format!("cannot write {}: {e}", scratch.display()))
        .and_then(|()| kernel::assemble(p.rhizoid, p.list, &scratch, p.repo, None));
    let _ = std::fs::remove_dir_all(&dir);
    let (code, said) = made?;
    let (tag, worktree, commits) = match assembled(code, &said)? {
        Assembled::Conflict { lines, worktree } => {
            if let Some(w) = worktree {
                // rhizoid leaves the merge in progress in a locked worktree and made no tag
                let w = w.to_string_lossy();
                kernel::run(
                    "git",
                    p.repo,
                    &["worktree", "remove", "--force", "--force", &w],
                )?;
            }
            return Ok(Outcome::Refused(
                lines
                    .into_iter()
                    .map(|l| format!("{}: {l}", p.topic))
                    .collect(),
            ));
        }
        Assembled::Unchanged(tag) => {
            return Ok(Outcome::Refused(vec![format!(
                "{}: nothing new to prove, {tag} already holds this list",
                p.topic
            )]))
        }
        Assembled::Made {
            tag,
            worktree,
            commits,
        } => (tag, worktree, commits),
    };
    match after_assemble(p, &text, &tag, &worktree, &commits) {
        Ok(Outcome::Proven(t)) => Ok(Outcome::Proven(t)),
        stopped => {
            let cleaned = leave_at_n(p, &tag, &before);
            match (stopped, cleaned) {
                (Ok(refused), Ok(())) => Ok(refused),
                (Ok(Outcome::Refused(mut lines)), Err(e)) => {
                    lines.push(format!("{tag} could not be taken back: {e}"));
                    Ok(Outcome::Refused(lines))
                }
                (Err(e), Ok(())) => Err(e),
                (Err(e), Err(c)) => Err(format!("{e}; and {tag} could not be taken back: {c}")),
                (Ok(Outcome::Proven(_)), _) => unreachable!("handled above"),
            }
        }
    }
}

/// What follows the assembling: the commit to pin, the build, the results, then the files written.
fn after_assemble(
    p: &Plan,
    text: &str,
    tag: &str,
    worktree: &Path,
    commits: &[(String, String)],
) -> Result<Outcome, String> {
    let Some(commit) = commits
        .iter()
        .find(|(b, _)| b == p.topic)
        .map(|(_, sha)| sha.clone())
    else {
        return Ok(Outcome::Refused(vec![format!(
            "{}: rhizoid's report names no commit for it, so nothing can be pinned",
            p.topic
        )]));
    };
    let built = Command::new(p.build)
        .current_dir(worktree)
        .output()
        .map_err(|e| format!("cannot run {}: {e}", p.build))?;
    if !built.status.success() {
        let said = format!(
            "{}{}",
            String::from_utf8_lossy(&built.stdout),
            String::from_utf8_lossy(&built.stderr)
        );
        let lines = said.trim().lines().rev().take(20).collect::<Vec<_>>();
        let mut out = vec![format!(
            "{}: the build of {tag} failed ({}); the list stays",
            p.topic, built.status
        )];
        out.extend(lines.into_iter().rev().map(String::from));
        return Ok(Outcome::Refused(out));
    }
    let rows = match p.health {
        Some(f) => results(
            &std::fs::read_to_string(f).map_err(|e| format!("cannot read {}: {e}", f.display()))?,
        )?,
        None => vec![],
    };
    let run = match judge(&rows, p.topic, tag) {
        Ok(run) => run,
        Err(lines) => return Ok(Outcome::Refused(lines)),
    };
    let new_lists = proven(text, p.list, p.topic, &run, &commit)?;
    let new_device = match p.device {
        Some((device, name)) => {
            let dt = std::fs::read_to_string(device)
                .map_err(|e| format!("cannot read {}: {e}", device.display()))?;
            Some((device, image_tag(&dt, name, tag)?))
        }
        None => None,
    };
    // device.toml first: if the second write fails the list, which says what is proven, is still at N
    if let Some((device, dt)) = new_device {
        std::fs::write(device, dt)
            .map_err(|e| format!("cannot write {}: {e}", device.display()))?;
    }
    std::fs::write(p.lists, new_lists)
        .map_err(|e| format!("cannot write {}: {e}", p.lists.display()))?;
    Ok(Outcome::Proven(tag.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    const LISTS: &str = "[lists.proven]\nbase = \"v7.3\"\n# the board first\n[[lists.proven.entries]]\nbranch = \"topic/a\"\nfor = \"a\"\nstate = \"known-good\"\ntest_run = \"run-1\"\ntested_commit = \"abc\"\n";

    #[test]
    fn a_topic_already_in_the_list_is_proven_again_at_its_new_tip() {
        let t = with_topic(LISTS, "proven", "topic/a").unwrap();
        assert!(
            t.contains("state = \"trying\"")
                && !t.contains("tested_commit")
                && !t.contains("test_run"),
            "{t}"
        );
        assert!(t.contains("# the board first"), "a comment was lost: {t}");
    }

    #[test]
    fn results_of_two_runs_are_not_one_boot() {
        let rows = results("check,result,run,tag\ndisplay,pass,r1,T\nmodem,pass,r2,T\n").unwrap();
        assert!(judge(&rows, "topic/a", "T").unwrap_err()[0].contains("more than one run"));
    }
}
