//! What the tree differs in from origin's default branch: in a branch's own worktree (committed, staged, not
//! staged and untracked files) and in the detached squash land checks in a fresh worktree. When that cannot be
//! told, it says why, and the whole workspace is run.

use std::collections::BTreeSet;
use std::path::Path;
use std::process::Command;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Changed {
    /// Paths from the workspace's root; never empty.
    Files(BTreeSet<String>),
    /// Why the change is not known.
    Unknown(String),
}

/// git's own answer, or what it said when it gave none.
fn git(root: &Path, args: &[&str]) -> Result<Vec<u8>, String> {
    let out = Command::new("git")
        .args(args)
        .current_dir(root)
        .output()
        .map_err(|e| format!("git did not start: {e}"))?;
    if out.status.success() {
        Ok(out.stdout)
    } else {
        Err(format!(
            "git {} failed: {}",
            args.join(" "),
            String::from_utf8_lossy(&out.stderr).trim()
        ))
    }
}

fn line(root: &Path, args: &[&str]) -> Option<String> {
    let out = git(root, args).ok()?;
    let said = String::from_utf8(out).ok()?.trim().to_string();
    (!said.is_empty()).then_some(said)
}

/// The names in a `-z` list. A name that is not UTF-8 is no path a rule or a crate's folder can be told for.
fn names(list: &[u8]) -> Result<Vec<String>, String> {
    list.split(|b| *b == 0)
        .filter(|n| !n.is_empty())
        .map(|n| {
            String::from_utf8(n.to_vec())
                .map_err(|_| "a changed file's name is not UTF-8".to_string())
        })
        .collect()
}

/// origin's default branch: what origin/HEAD names, else origin/main.
fn default_branch(root: &Path) -> Option<String> {
    line(
        root,
        &["symbolic-ref", "-q", "--short", "refs/remotes/origin/HEAD"],
    )
    .or_else(|| {
        line(
            root,
            &[
                "rev-parse",
                "-q",
                "--verify",
                "--abbrev-ref",
                "refs/remotes/origin/main",
            ],
        )
    })
}

fn files(root: &Path) -> Result<BTreeSet<String>, String> {
    let main = default_branch(root).ok_or("origin's default branch is not known here")?;
    let base = line(root, &["merge-base", &main, "HEAD"])
        .ok_or_else(|| format!("HEAD and {main} have no common commit here"))?;
    // the working tree against the base; --no-renames: a moved file is its old name and its new one
    let mut all = names(&git(
        root,
        &["diff", "--name-only", "--no-renames", "-z", &base, "--"],
    )?)?;
    all.extend(names(&git(
        root,
        &["ls-files", "--others", "--exclude-standard", "-z"],
    )?)?);
    if all.is_empty() {
        return Err(format!("nothing differs from {main}: the tree is main's"));
    }
    Ok(all.into_iter().collect())
}

/// What the tree at `root` differs in from origin's default branch.
pub fn since_default_branch(root: &Path) -> Changed {
    match files(root) {
        Ok(files) => Changed::Files(files),
        Err(why) => Changed::Unknown(why),
    }
}
