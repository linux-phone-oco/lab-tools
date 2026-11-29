// SPDX-License-Identifier: MIT OR Apache-2.0
//! `lpoco-bringup kernel propose` (proof: backlog item kernel-proven-list-gate, decision
//! 2026-11-29-walleye-kernel-work-in-topics-one-proven-list, point 2): a topic change enters a device's proven
//! list only when the list assembles, builds and the keeper's health results pass; else the list stays at N and
//! the refusal names the topics and the check. The throwaway kernel repository is real git; `rhizoid` is a script
//! that prints rhizoid's own reports (tests/fixtures/rhizoid, captured from rhizoid 0.3.13); the build is a script
//! run in the worktree rhizoid names; the health results are the file a keeper's run leaves.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const TAG: &str = "int/walleye/proven/v7.3/2";

fn git(dir: &Path, args: &[&str]) -> String {
    let o = Command::new("git")
        .current_dir(dir)
        .args([
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@example.org",
            "-c",
            "commit.gpgsign=false",
        ])
        .args(args)
        .output()
        .unwrap();
    assert!(
        o.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&o.stderr)
    );
    String::from_utf8_lossy(&o.stdout).into_owned()
}

fn script(dir: &Path, name: &str, body: &str) -> String {
    let p = dir.join(name);
    fs::write(&p, format!("#!/bin/sh\n{body}\n")).unwrap();
    fs::set_permissions(&p, fs::Permissions::from_mode(0o755)).unwrap();
    p.to_str().unwrap().to_string()
}

struct Lab {
    dir: PathBuf,
    repo: PathBuf,
    lists: PathBuf,
    device: PathBuf,
    worktree: PathBuf,
    topic: String,
    lists_text: String,
    tad: String,
    rhizoid: String,
    build: String,
}

/// The lab's lists file: the board topic known-good as rhizoid wants it (test_run and tested_commit).
fn lists_text(board_sha: &str) -> String {
    format!(
        "name = \"walleye\"\ntag = \"int/{{name}}/{{list}}/{{base}}/{{n}}\"\n\
         branches = [\"topic/ITEM\"]\n[lists.proven]\nbase = \"v7.3\"\n\
         [[lists.proven.entries]]\nbranch = \"topic/board\"\nfor = \"the board\"\nstate = \"known-good\"\n\
         test_run = \"run-1\"\ntested_commit = \"{board_sha}\"\n"
    )
}

/// A kernel repository with topic/board (in the proven list) and topic/a and topic/b (asking to enter); the proven list
/// is at tag N=1. `mode` is what rhizoid's script does: `ok` makes the tag, `conflict` prints the conflict.
fn lab(name: &str, mode: &str) -> Lab {
    let dir = std::env::temp_dir().join(format!(
        "lpoco-bringup-propose-{}-{name}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    let repo = dir.join("linux");
    fs::create_dir_all(&repo).unwrap();
    git(&repo, &["init", "-q", "-b", "main"]);
    fs::write(repo.join("f"), "base\n").unwrap();
    git(&repo, &["add", "f"]);
    git(&repo, &["commit", "-q", "-m", "base"]);
    git(&repo, &["tag", "v7.3"]);
    for item in ["board", "a", "b"] {
        git(
            &repo,
            &["checkout", "-q", "-b", &format!("topic/{item}"), "v7.3"],
        );
        fs::write(repo.join(item), "x\n").unwrap();
        git(&repo, &["add", item]);
        git(
            &repo,
            &["commit", "-q", "-m", &format!("OURS({item}): a series")],
        );
    }
    git(&repo, &["checkout", "-q", "main"]);
    git(&repo, &["tag", "int/walleye/proven/v7.3/1"]);
    let worktree = dir.join("worktree");
    git(
        &repo,
        &[
            "worktree",
            "add",
            "-q",
            "--detach",
            worktree.to_str().unwrap(),
            "main",
        ],
    );
    let board_sha = git(&repo, &["rev-parse", "topic/board"]).trim().to_string();
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/rhizoid");
    let rhizoid = script(
        &dir,
        "rhizoid",
        &format!(
            "echo \"$@\" >> {dir}/rhizoid.called\n\
             case \"$2\" in --done) ;; *) cp \"$4\" {dir}/lists.seen ;; esac\n\
             case \"$2\" in --repo|--done) echo done=$3; exit 0 ;; esac\n\
             if [ {mode} = conflict ]; then sed 's|WORKTREE|{wt}|' {fx}/assemble-conflict.json; exit 1; fi\n\
             git -C {repo} tag {TAG} main\n\
             sed -e 's|WORKTREE|{wt}|' -e 's|TAG|{TAG}|' {fx}/assemble-ok.json",
            dir = dir.display(),
            wt = worktree.display(),
            fx = fixtures.display(),
            repo = repo.display(),
        ),
    );
    let tad = script(
        &dir,
        "tad",
        "echo 'id,upstream,carried_in,state,tag,applied_upstream,last_update,fork_does,title'\n\
         echo 'board,none,linux/topic/board,sent,OURS,NULL,2026-11-29,ask,board'\n\
         echo 'a,none,linux/topic/a,sent,OURS,NULL,2026-11-29,ask,a'\n\
         echo 'b,none,linux/topic/b,sent,OURS,NULL,2026-11-29,ask,b'",
    );
    // the build: fails with its error when the merged tree has the file BROKEN (the test puts it there)
    let build = script(
        &dir,
        "build",
        &format!("echo built >> {}/build.called\ntest ! -e BROKEN || {{ echo 'error: implicit declaration of function foo' >&2; exit 2; }}", dir.display()),
    );
    let lists = dir.join("topics.toml");
    let lists_text = lists_text(&board_sha);
    fs::write(&lists, &lists_text).unwrap();
    let device = dir.join("device.toml");
    fs::write(
        &device,
        "[device]\ncodename = \"walleye\"\n[connection]\nuser = \"u\"\naddresses = [\"a\"]\n\
         [images.proven]\npath = \"images/a.img\"\nkernel_tag = \"int/walleye/proven/v7.3/1\"\n",
    )
    .unwrap();
    Lab {
        dir,
        repo,
        lists,
        device,
        worktree,
        topic: format!("topic/{}", if mode == "conflict" { "b" } else { "a" }),
        lists_text,
        tad,
        rhizoid,
        build,
    }
}

fn health(l: &Lab, text: &str) -> String {
    let p = l.dir.join("health.csv");
    fs::write(
        &p,
        format!(
            "check,result,run,tag\n{}",
            text.lines()
                .map(|r| format!("{r},{TAG}\n"))
                .collect::<String>()
        ),
    )
    .unwrap();
    p.to_str().unwrap().into()
}

fn propose(l: &Lab, health: Option<&str>) -> Output {
    let mut args = vec![
        "kernel",
        "propose",
        "proven",
        "--topic",
        &l.topic,
        "--lists",
        l.lists.to_str().unwrap(),
        "--repo",
        l.repo.to_str().unwrap(),
        "--records",
        l.dir.to_str().unwrap(),
        "--tad",
        &l.tad,
        "--rhizoid",
        &l.rhizoid,
        "--build",
        &l.build,
        "--device",
        l.device.to_str().unwrap(),
        "--image-name",
        "proven",
    ];
    if let Some(h) = health {
        args.extend(["--health", h]);
    }
    Command::new(env!("CARGO_BIN_EXE_lpoco-bringup"))
        .args(args)
        .output()
        .unwrap()
}

fn text(o: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    )
}

fn tags(l: &Lab) -> String {
    git(&l.repo, &["tag", "-l", "int/*"])
        .trim()
        .replace('\n', " ")
}

fn taken_back(l: &Lab) {
    let said = fs::read_to_string(l.dir.join("rhizoid.called")).unwrap();
    assert!(
        said.contains(&format!("assemble --done {TAG} ")),
        "the tag's worktree was not ended: {said}"
    );
}

fn stays_at_one(l: &Lab) {
    assert_eq!(
        fs::read_to_string(&l.lists).unwrap(),
        l.lists_text,
        "the list changed"
    );
    assert_eq!(tags(l), "int/walleye/proven/v7.3/1", "a tag was left");
    assert!(
        fs::read_to_string(&l.device)
            .unwrap()
            .contains("proven/v7.3/1\""),
        "device.toml moved"
    );
}

#[test]
fn two_topics_editing_one_line_are_refused_naming_both() {
    let l = lab("conflict", "conflict");
    let o = propose(&l, Some(&health(&l, "display,pass,run-2\n")));
    assert_eq!(o.status.code(), Some(1), "{}", text(&o));
    let t = text(&o);
    assert!(
        t.contains("topic/b") && t.contains("topic/a") && t.contains("conflict"),
        "{t}"
    );
    assert!(
        !l.dir.join("build.called").exists(),
        "built a list that did not assemble"
    );
    assert!(
        !l.worktree.exists(),
        "the conflicted merge was left in its worktree"
    );
    stays_at_one(&l);
}

#[test]
fn a_topic_that_breaks_the_build_is_refused_naming_the_error() {
    let l = lab("build", "ok");
    fs::write(l.worktree.join("BROKEN"), "").unwrap();
    let o = propose(&l, Some(&health(&l, "display,pass,run-2\n")));
    assert_eq!(o.status.code(), Some(1), "{}", text(&o));
    assert!(
        text(&o).contains("implicit declaration of function foo"),
        "{}",
        text(&o)
    );
    taken_back(&l);
    stays_at_one(&l);
}

#[test]
fn a_failing_health_result_keeps_the_list_at_n() {
    let l = lab("health", "ok");
    let o = propose(
        &l,
        Some(&health(&l, "display,pass,run-2\nmodem,fail,run-2\n")),
    );
    assert_eq!(o.status.code(), Some(1), "{}", text(&o));
    assert!(
        text(&o).contains("modem") && text(&o).contains("topic/a"),
        "{}",
        text(&o)
    );
    taken_back(&l);
    stays_at_one(&l);
}

#[test]
fn no_health_result_yet_proves_nothing() {
    let l = lab("nohealth", "ok");
    let o = propose(&l, None);
    assert_eq!(o.status.code(), Some(1), "{}", text(&o));
    assert!(text(&o).contains("no health result"), "{}", text(&o));
    taken_back(&l);
    stays_at_one(&l);
}

#[test]
fn a_good_topic_is_tagged_n_plus_1_known_good_with_the_run_id() {
    let l = lab("good", "ok");
    let o = propose(
        &l,
        Some(&health(&l, "display,pass,run-2\nmodem,pass,run-2\n")),
    );
    assert_eq!(o.status.code(), Some(0), "{}", text(&o));
    assert!(text(&o).contains(TAG), "{}", text(&o));
    assert_eq!(tags(&l), format!("int/walleye/proven/v7.3/1 {TAG}"));
    let lists: toml::Table = fs::read_to_string(&l.lists).unwrap().parse().unwrap();
    let entries = lists["lists"]["proven"]["entries"].as_array().unwrap();
    assert_eq!(entries.len(), 2);
    assert_eq!(entries[1]["branch"].as_str(), Some("topic/a"));
    assert_eq!(entries[1]["state"].as_str(), Some("known-good"));
    assert_eq!(entries[1]["test_run"].as_str(), Some("run-2"));
    // the commit rhizoid's report (tests/fixtures/rhizoid/assemble-ok.json) gives for the topic
    assert_eq!(
        entries[1]["tested_commit"].as_str(),
        Some("68f4a7cedab30a5f44210297274096670aec2b38")
    );
    assert_eq!(
        entries[0]["test_run"].as_str(),
        Some("run-1"),
        "the first entry kept its run"
    );
    assert!(fs::read_to_string(&l.device)
        .unwrap()
        .contains(&format!("kernel_tag = \"{TAG}\"")));
}

#[test]
fn a_boot_of_another_tag_proves_nothing() {
    let l = lab("stale", "ok");
    let p = l.dir.join("stale.csv");
    fs::write(
        &p,
        "check,result,run,tag\ndisplay,pass,run-1,int/walleye/proven/v7.3/1\n",
    )
    .unwrap();
    let o = propose(&l, Some(p.to_str().unwrap()));
    assert_eq!(o.status.code(), Some(1), "{}", text(&o));
    assert!(
        text(&o).contains("a boot of another kernel"),
        "{}",
        text(&o)
    );
    taken_back(&l);
    stays_at_one(&l);
}

#[test]
fn an_unreadable_health_file_stops_the_run_and_still_leaves_the_list_at_n() {
    let l = lab("missing", "ok");
    let o = propose(&l, Some("/nonexistent/health.csv"));
    assert_eq!(o.status.code(), Some(2), "{}", text(&o));
    taken_back(&l);
    stays_at_one(&l);
}

#[test]
fn rhizoid_is_given_the_list_with_the_topic_in_it_trying() {
    let l = lab("scratch", "ok");
    propose(&l, None);
    let seen = fs::read_to_string(l.dir.join("lists.seen")).unwrap();
    assert!(
        seen.contains("branch = \"topic/a\"") && seen.contains("state = \"trying\""),
        "{seen}"
    );
}
