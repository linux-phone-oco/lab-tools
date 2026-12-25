//! What changed is told from the tree the check is given: a branch's own worktree, and the detached squash on
//! origin's default branch that land's local route checks in a fresh worktree. Where it cannot be told, it says
//! so, and the whole is run.

use land_check::changed::{since_default_branch, Changed};
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .args([
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@example.org",
            "-c",
            "commit.gpgsign=false",
            "-c",
            "init.defaultBranch=main",
        ])
        .args(args)
        .current_dir(dir)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_SYSTEM", "/dev/null")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap().trim().to_string()
}

fn write(dir: &Path, file: &str, text: &str) {
    let at = dir.join(file);
    fs::create_dir_all(at.parent().unwrap()).unwrap();
    fs::write(at, text).unwrap();
}

/// An origin with main, and a clone of it.
fn clone(name: &str) -> PathBuf {
    let base = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("tree-{name}"));
    let _ = fs::remove_dir_all(&base);
    let origin = base.join("origin");
    fs::create_dir_all(&origin).unwrap();
    git(&origin, &["init", "-q"]);
    write(&origin, "a/src.rs", "one\n");
    write(&origin, "b/src.rs", "one\n");
    write(&origin, "b/old.rs", "moved\n");
    git(&origin, &["add", "."]);
    git(&origin, &["commit", "-qm", "base"]);
    git(&base, &["clone", "-q", "origin", "work"]);
    base.join("work")
}

fn files(names: &[&str]) -> Changed {
    Changed::Files(names.iter().map(|n| n.to_string()).collect::<BTreeSet<_>>())
}

#[test]
fn a_branch_s_worktree_counts_committed_staged_changed_and_untracked_files() {
    let work = clone("branch");
    git(&work, &["checkout", "-qb", "topic"]);
    write(&work, "a/src.rs", "two\n");
    git(&work, &["mv", "b/old.rs", "b/new.rs"]);
    git(&work, &["commit", "-qam", "change"]);
    write(&work, "a/staged.rs", "x\n");
    git(&work, &["add", "a/staged.rs"]);
    write(&work, "b/src.rs", "not staged\n");
    write(&work, "c d/untracked.rs", "x\n");
    assert_eq!(
        since_default_branch(&work),
        files(&[
            "a/src.rs",
            "a/staged.rs",
            "b/new.rs",
            "b/old.rs",
            "b/src.rs",
            "c d/untracked.rs",
        ])
    );
}

#[test]
fn land_s_squashed_tree_in_a_fresh_worktree_counts_the_squash() {
    let work = clone("squash");
    write(&work, "a/src.rs", "two\n");
    git(&work, &["add", "."]);
    let tree = git(&work, &["write-tree"]);
    git(&work, &["checkout", "-q", "--", "."]);
    let squash = git(
        &work,
        &["commit-tree", &tree, "-p", "origin/main", "-m", "squash"],
    );
    let fresh = work.parent().unwrap().join("check");
    git(
        &work,
        &[
            "worktree",
            "add",
            "-q",
            "--detach",
            fresh.to_str().unwrap(),
            &squash,
        ],
    );
    assert_eq!(since_default_branch(&fresh), files(&["a/src.rs"]));
}

#[test]
fn main_moved_on_since_the_branch_counts_only_what_the_branch_changed() {
    let work = clone("moved");
    let origin = work.parent().unwrap().join("origin");
    git(&work, &["checkout", "-qb", "topic"]);
    write(&work, "a/src.rs", "two\n");
    git(&work, &["commit", "-qam", "change"]);
    write(&origin, "b/src.rs", "main moved\n");
    git(&origin, &["commit", "-qam", "other"]);
    git(&work, &["fetch", "-q"]);
    assert_eq!(since_default_branch(&work), files(&["a/src.rs"]));
}

#[test]
fn main_itself_and_a_tree_with_no_origin_are_not_known() {
    let work = clone("unknown");
    let Changed::Unknown(why) = since_default_branch(&work) else {
        panic!("main differs from nothing")
    };
    assert!(why.contains("nothing differs"), "{why}");
    git(&work, &["remote", "remove", "origin"]);
    write(&work, "a/src.rs", "two\n");
    let Changed::Unknown(why) = since_default_branch(&work) else {
        panic!("there is no origin")
    };
    assert!(why.contains("default branch"), "{why}");
}
