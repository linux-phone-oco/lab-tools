//! `lpoco host releases` (decision 2026-11-28-bump-prs-land-without-a-session): a release PR a repository's release-plz
//! (or release-please) opened is landed by a user timer with ideal-agent's `land --release`, so no session spends a
//! turn on it. The release's bump PRs in the labs are landed by rhizoid's own timer (`bump now --land`); this is the
//! step before them. Only a commons place whose checkout is clean and on main is touched, as `clones` does.

use crate::declaration::Releases;
use crate::timer::{every_seconds, under_home, valid_every, valid_span, Unit};
use std::path::Path;
use std::process::Command;

/// The user unit pair `[releases]` becomes. land waits for the PR's checks and behind other landings: a long start
/// time (`limit` declares another), and no second run on top of it.
pub const UNIT: Unit = Unit {
    name: "releases",
    timer_description: "lpoco host releases: land a waiting release PR",
    service_description: "lpoco host releases: land each declared repository's waiting release PR with land --release",
    boot: "4min",
    timeout: Some("30min"),
    environment: Some("AGENT_NAME=lpoco-host-releases"),
};

/// The units as declared: `limit` is the longest the service may take, in place of the unit's own.
pub fn unit(r: &Releases) -> Unit<'_> {
    Unit {
        timeout: r.limit.as_deref().or(UNIT.timeout),
        ..UNIT
    }
}

/// A declared limit: a time span, and not none of it - systemd reads `TimeoutStartSec=0` as no limit at all
/// (systemd, src/core/load-fragment.c, config_parse_service_timeout: parse_sec_fix_0).
fn valid_limit(limit: &str) -> Result<(), String> {
    valid_span("[releases]", "limit", limit)?;
    if every_seconds(limit) == Some(0) {
        return Err(format!(
            "[releases] limit = {limit:?} would be no limit at all to systemd"
        ));
    }
    Ok(())
}

/// A declaration that cannot reach a unit file or leave the lab user's home.
pub fn valid(r: &Releases) -> Result<(), String> {
    valid_every("[releases]", &r.every)?;
    if let Some(limit) = &r.limit {
        valid_limit(limit)?;
    }
    if r.repos.is_empty() {
        return Err("[releases] repos names no repository".into());
    }
    for p in &r.repos {
        if !under_home(p) {
            return Err(format!(
                "[releases] repo {p:?} must be a clone under the lab user's home, as ~/Projects/linux-phone-oco/lab-tools"
            ));
        }
    }
    Ok(())
}

/// The release PR waiting in `gh pr list --json number,headRefName` output: its number and branch. The branch is
/// release-plz-* or release-please-*, as `land` recognises it; the first in gh's own order when there are several, which is the one `land --release` takes.
pub fn waiting_release(list_json: &str) -> Result<Option<(u64, String)>, String> {
    let v: serde_json::Value = serde_json::from_str(list_json)
        .map_err(|e| format!("the pull request list is not JSON: {e}"))?;
    let items = v
        .as_array()
        .ok_or("the pull request list is not an array")?;
    Ok(items
        .iter()
        .filter_map(|p| Some((p.get("number")?.as_u64()?, p.get("headRefName")?.as_str()?)))
        .filter(|(_, b)| b.starts_with("release-plz-") || b.starts_with("release-please-"))
        .map(|(n, b)| (n, b.to_string()))
        .next())
}

/// What happened to one repository.
#[derive(Debug, PartialEq)]
pub enum Outcome {
    NotCommons,
    Left(String),
    NoRelease,
    Landed(u64, String),
    WouldLand(u64),
    /// the list could not be read, or land refused: the unit fails
    Failed(String),
}

fn last_line(b: &[u8]) -> String {
    String::from_utf8_lossy(b)
        .lines()
        .rev()
        .find(|l| !l.trim().is_empty())
        .unwrap_or("")
        .trim()
        .to_string()
}

/// Lands the repository's waiting release PR (`apply`), else says which it would.
pub fn land_waiting(dir: &Path, apply: bool, token: Option<&str>) -> Outcome {
    if !dir.join("AGENTS.md").is_file() {
        return Outcome::NotCommons;
    }
    if let Err(why) = crate::clones::ready(dir) {
        return Outcome::Left(why);
    }
    let mut gh = Command::new("gh");
    gh.current_dir(dir).args([
        "pr",
        "list",
        "--state",
        "open",
        "--json",
        "number,headRefName",
    ]);
    if let Some(t) = token {
        gh.env("GH_TOKEN", t);
    }
    let listed = match gh.output() {
        Ok(o) if o.status.success() => String::from_utf8_lossy(&o.stdout).into_owned(),
        Ok(o) => return Outcome::Failed(format!("gh pr list failed: {}", last_line(&o.stderr))),
        Err(e) => return Outcome::Failed(format!("cannot run gh: {e}")),
    };
    let (n, branch) = match waiting_release(&listed) {
        Ok(Some(w)) => w,
        Ok(None) => return Outcome::NoRelease,
        Err(e) => return Outcome::Failed(e),
    };
    if !apply {
        return Outcome::WouldLand(n);
    }
    // the checks take minutes: the checkout must still be clean on main when land moves it
    if let Err(why) = crate::clones::ready(dir) {
        return Outcome::Left(format!("{why} (changed while the release was looked up)"));
    }
    let mut land = Command::new("land");
    land.current_dir(dir).arg("--release");
    if let Some(t) = token {
        land.env("GH_TOKEN", t);
    }
    match land.output() {
        Ok(o)
            if o.status.success()
                && String::from_utf8_lossy(&o.stdout).contains("land: released") =>
        {
            Outcome::Landed(n, branch)
        }
        Ok(o) if o.status.success() => Outcome::Failed(format!(
            "land ran but released nothing: {}",
            last_line(&o.stdout)
        )),
        Ok(o) => Outcome::Failed(format!(
            "land refused (exit {}): {}",
            o.status.code().map_or("signal".into(), |c| c.to_string()),
            last_line(&o.stderr)
        )),
        Err(e) => Outcome::Failed(format!("cannot run land: {e}")),
    }
}

pub fn line(name: &str, o: &Outcome) -> String {
    match o {
        Outcome::NotCommons => format!("{name}: not a commons place, left"),
        Outcome::Left(why) => format!("{name}: left alone ({why})"),
        Outcome::NoRelease => format!("{name}: no release PR"),
        Outcome::Landed(n, b) => format!("{name}: release PR #{n} ({b}) landed"),
        Outcome::WouldLand(n) => format!("{name}: would land release PR #{n}"),
        Outcome::Failed(why) => format!("{name}: {why}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_waiting_release_pr_is_found_by_its_branch_among_others() {
        let captured = include_str!("../tests/fixtures/gh-pr-list-open.json");
        assert_eq!(
            waiting_release(captured).unwrap(),
            Some((530, "release-plz-2026-11-28T19-19-31Z".into()))
        );
        let several = r#"[{"number":9,"headRefName":"builder/x"},{"number":8,"headRefName":"release-please-a"},{"number":7,"headRefName":"release-plz-b"}]"#;
        assert_eq!(waiting_release(several).unwrap().map(|w| w.0), Some(8));
        assert_eq!(waiting_release("[]").unwrap(), None);
        assert!(waiting_release("{}").is_err());
    }
}
