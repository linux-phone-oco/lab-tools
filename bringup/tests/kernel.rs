//! `lpoco-bringup kernel assemble` and `kernel publish` (proof: lab-tools bringup tests, backlog item
//! kernel-assemble-from-topics): a throwaway kernel repository, a topics.toml, a `tad` that prints the base's
//! carried items and a `rhizoid` that writes down how it was called. A topic with no upstream-item row or a
//! disagreeing FROMLIST subject is refused before rhizoid runs; a clean list calls rhizoid assemble; the int/ tag
//! is pushed, and rhizoid's worktree ended, once an image names it.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn tmp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!(
        "lpoco-bringup-kernel-{}-{name}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    d
}

fn git(dir: &Path, args: &[&str]) {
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
    origin: PathBuf,
    tad: String,
    rhizoid: String,
    lists: String,
    called: PathBuf,
}

/// A kernel repository whose topics carry the subjects given, a tad that says item `one` is FROMLIST and
/// item `two` OURS, and a rhizoid that appends its arguments to `called`.
fn lab(name: &str, subject_one: &str) -> Lab {
    let dir = tmp(name);
    let repo = dir.join("linux");
    let origin = dir.join("origin.git");
    fs::create_dir_all(&repo).unwrap();
    git(&repo, &["init", "-q", "-b", "main"]);
    fs::write(repo.join("f"), "base\n").unwrap();
    git(&repo, &["add", "f"]);
    git(&repo, &["commit", "-q", "-m", "base"]);
    git(&repo, &["tag", "v7.1"]);
    for (item, subject) in [("one", subject_one), ("two", "OURS(two): a try")] {
        git(
            &repo,
            &["checkout", "-q", "-b", &format!("topic/{item}"), "v7.1"],
        );
        fs::write(repo.join(item), "x\n").unwrap();
        git(&repo, &["add", item]);
        git(&repo, &["commit", "-q", "-m", subject]);
    }
    git(&repo, &["checkout", "-q", "main"]);
    fs::create_dir_all(&origin).unwrap();
    git(&origin, &["init", "-q", "--bare"]);
    git(
        &repo,
        &["remote", "add", "origin", origin.to_str().unwrap()],
    );
    let called = dir.join("rhizoid.called");
    let tad = script(
        &dir,
        "tad",
        "echo 'id,upstream,carried_in,state,tag,applied_upstream,last_update,fork_does,title'\n\
         echo 'one,lkml,linux/topic/one,sent,FROMLIST,NULL,2026-11-23,wait,\"[PATCH 1/1] one, a title\"'\n\
         echo 'two,lkml,linux/topic/two,withdrawn,OURS,NULL,2026-11-23,ask,two'",
    );
    let rhizoid = script(
        &dir,
        "rhizoid",
        &format!(
            "echo \"$@\" >> {}\n\
             case \"$1\" in assemble) case \"$2\" in --done) : ;; *) echo '{{\"tag\":\"int/surya/ufs-off/v7.1/1\"}}' ;; esac ;; esac",
            called.display()
        ),
    );
    let lists = dir.join("topics.toml");
    fs::write(
        &lists,
        "name = \"surya\"\n[lists.ufs-off]\nbase = \"v7.1\"\n\
         [[lists.ufs-off.entries]]\nbranch = \"topic/one\"\nfor = \"one\"\nstate = \"trying\"\n\
         [[lists.ufs-off.entries]]\nbranch = \"topic/two\"\nfor = \"two\"\nstate = \"trying\"\n",
    )
    .unwrap();
    Lab {
        dir,
        repo,
        origin,
        tad,
        rhizoid,
        lists: lists.to_str().unwrap().into(),
        called,
    }
}

fn records(l: &Lab) -> String {
    l.dir.to_str().unwrap().to_string()
}

fn bringup(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_lpoco-bringup"))
        .args(args)
        .output()
        .unwrap()
}

fn assemble(l: &Lab) -> Output {
    let (repo, rec) = (l.repo.to_str().unwrap().to_string(), records(l));
    bringup(&[
        "kernel",
        "assemble",
        "ufs-off",
        "--lists",
        &l.lists,
        "--repo",
        &repo,
        "--records",
        &rec,
        "--tad",
        &l.tad,
        "--rhizoid",
        &l.rhizoid,
    ])
}

fn text(o: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    )
}

/// The report names what gets pinned: one with a byte that is no UTF-8 (0x80) is refused, never read changed.
#[test]
fn an_assemble_report_that_is_not_text_is_refused_by_name() {
    let mut l = lab("bytes", "FROMLIST(one): a series");
    l.rhizoid = script(
        &l.dir,
        "rhizoid-bytes",
        "printf '{\"tag\":\"int/\\200\"}\\n'",
    );
    let o = assemble(&l);
    assert!(!o.status.success(), "{}", text(&o));
    assert!(text(&o).contains("report is not text"), "{}", text(&o));
}

#[test]
fn a_clean_list_calls_rhizoid_assemble() {
    let l = lab("clean", "FROMLIST(one): a series");
    let o = assemble(&l);
    assert_eq!(o.status.code(), Some(0), "{}", text(&o));
    let said = fs::read_to_string(&l.called).unwrap();
    assert!(said.starts_with("assemble ufs-off --lists "), "{said}");
    assert!(
        said.contains(&format!("--repo {}", l.repo.display())) && said.contains("--json"),
        "{said}"
    );
    assert!(
        text(&o).contains("int/surya/ufs-off/v7.1/1"),
        "the tag is said: {}",
        text(&o)
    );
}

#[test]
fn a_topic_with_no_upstream_item_row_is_refused_before_rhizoid_runs() {
    let l = lab("norow", "FROMLIST(one): a series");
    git(&l.repo, &["branch", "topic/ghost", "topic/one"]);
    let lists = fs::read_to_string(&l.lists).unwrap()
        + "[[lists.ufs-off.entries]]\nbranch = \"topic/ghost\"\nfor = \"g\"\nstate = \"trying\"\n";
    fs::write(&l.lists, lists).unwrap();
    let o = assemble(&l);
    assert_eq!(o.status.code(), Some(1), "{}", text(&o));
    assert!(
        text(&o).contains("topic/ghost") && text(&o).contains("no upstream-item row"),
        "{}",
        text(&o)
    );
    assert!(!l.called.exists(), "rhizoid ran");
}

#[test]
fn a_disagreeing_fromlist_subject_is_refused_before_rhizoid_runs() {
    let l = lab("wrongtag", "FROMGIT(one): a series");
    let o = assemble(&l);
    assert_eq!(o.status.code(), Some(1), "{}", text(&o));
    assert!(
        text(&o).contains("FROMGIT(one) but the item says FROMLIST"),
        "{}",
        text(&o)
    );
    assert!(!l.called.exists(), "rhizoid ran");
}

#[test]
fn an_untagged_subject_is_refused() {
    let l = lab("untagged", "a series with no tag");
    let o = assemble(&l);
    assert_eq!(o.status.code(), Some(1), "{}", text(&o));
    assert!(text(&o).contains("no tag"), "{}", text(&o));
}

fn device(l: &Lab, kernel_tag: &str) -> String {
    let p = l.dir.join("device.toml");
    fs::write(
        &p,
        format!(
            "[device]\ncodename = \"surya\"\n[connection]\nuser = \"u\"\naddresses = [\"a\"]\n\
             [images.ufs-off]\npath = \"images/a.img\"\nkernel_tag = \"{kernel_tag}\"\n"
        ),
    )
    .unwrap();
    p.to_str().unwrap().to_string()
}

fn publish(l: &Lab, dev: &str, tag: &str) -> Output {
    git(&l.repo, &["tag", "int/surya/ufs-off/v7.1/1"]);
    bringup(&[
        "kernel",
        "publish",
        tag,
        "--repo",
        l.repo.to_str().unwrap(),
        "--device",
        dev,
        "--rhizoid",
        &l.rhizoid,
    ])
}

#[test]
fn the_tag_is_pushed_and_its_worktree_ended_once_an_image_names_it() {
    let l = lab("publish", "FROMLIST(one): a series");
    let tag = "int/surya/ufs-off/v7.1/1";
    let o = publish(&l, &device(&l, tag), tag);
    assert_eq!(o.status.code(), Some(0), "{}", text(&o));
    let pushed = Command::new("git")
        .current_dir(&l.origin)
        .args(["tag", "-l", tag])
        .output()
        .unwrap();
    assert_eq!(String::from_utf8_lossy(&pushed.stdout).trim(), tag);
    let said = fs::read_to_string(&l.called).unwrap();
    assert!(
        said.contains(&format!(
            "assemble --done {tag} --repo {} --force",
            l.repo.display()
        )),
        "{said}"
    );
}

#[test]
fn a_tag_no_image_names_is_not_pushed() {
    let l = lab("unnamed", "FROMLIST(one): a series");
    let tag = "int/surya/ufs-off/v7.1/1";
    let o = publish(&l, &device(&l, "int/surya/ufs-on/v7.1/1"), tag);
    assert_eq!(o.status.code(), Some(1), "{}", text(&o));
    let pushed = Command::new("git")
        .current_dir(&l.origin)
        .args(["tag", "-l"])
        .output()
        .unwrap();
    assert!(pushed.stdout.is_empty(), "pushed");
    assert!(!l.called.exists(), "rhizoid ran");
}

#[test]
fn a_conflict_report_is_printed_and_ends_1() {
    let l = lab("conflict", "FROMLIST(one): a series");
    let rh = script(
        &l.dir,
        "rhizoid-conflict",
        "echo '{\"conflict\":{\"entry\":\"topic/two\",\"with\":\"topic/one\"}}'; exit 1",
    );
    let (repo, rec) = (l.repo.to_str().unwrap().to_string(), records(&l));
    let o = bringup(&[
        "kernel",
        "assemble",
        "ufs-off",
        "--lists",
        &l.lists,
        "--repo",
        &repo,
        "--records",
        &rec,
        "--tad",
        &l.tad,
        "--rhizoid",
        &rh,
    ]);
    assert_eq!(o.status.code(), Some(1), "{}", text(&o));
    assert!(
        text(&o).contains("topic/two") && text(&o).contains("topic/one"),
        "{}",
        text(&o)
    );
}

/// The lab's kernel with a frozen list: `archive/frozen` carries the commit of item `two` as an image was built on.
fn frozen(l: &Lab, subject: &str) {
    git(
        &l.repo,
        &["checkout", "-q", "-b", "archive/frozen-e123", "v7.1"],
    );
    fs::write(l.repo.join("fz"), "x\n").unwrap();
    git(&l.repo, &["add", "fz"]);
    git(&l.repo, &["commit", "-q", "-m", subject]);
    git(&l.repo, &["checkout", "-q", "main"]);
    let lists = fs::read_to_string(&l.lists).unwrap()
        + "[lists.ufs-off-e123]\nbase = \"v7.1\"\n\
           [[lists.ufs-off-e123.entries]]\nbranch = \"archive/frozen-e123\"\nfor = \"f\"\nstate = \"trying\"\n";
    fs::write(&l.lists, lists).unwrap();
}

fn assemble_with(l: &Lab, list: &str, more: &[&str]) -> Output {
    let (repo, rec) = (l.repo.to_str().unwrap().to_string(), records(l));
    let mut args = vec![
        "kernel",
        "assemble",
        list,
        "--lists",
        &l.lists,
        "--repo",
        &repo,
        "--records",
        &rec,
        "--tad",
        &l.tad,
        "--rhizoid",
        &l.rhizoid,
    ];
    args.extend_from_slice(more);
    bringup(&args)
}

#[test]
fn a_frozen_list_naming_an_archive_branch_is_assembled_when_its_commits_name_carried_items() {
    let l = lab("archive", "FROMLIST(one): a series");
    frozen(&l, "OURS(two): the series as the image was built");
    let o = assemble_with(&l, "ufs-off-e123", &[]);
    assert_eq!(o.status.code(), Some(0), "{}", text(&o));
    let said = fs::read_to_string(&l.called).unwrap();
    assert!(said.starts_with("assemble ufs-off-e123 --lists "), "{said}");
}

#[test]
fn an_archive_branch_whose_commit_names_no_carried_item_is_refused_before_rhizoid_runs() {
    let l = lab("archive-ghost", "FROMLIST(one): a series");
    frozen(&l, "OURS(ghost): the series as the image was built");
    let o = assemble_with(&l, "ufs-off-e123", &[]);
    assert_eq!(o.status.code(), Some(1), "{}", text(&o));
    assert!(
        text(&o).contains("archive/frozen-e123") && text(&o).contains("OURS(ghost)"),
        "{}",
        text(&o)
    );
    assert!(!l.called.exists(), "rhizoid ran");
}

#[test]
fn a_branch_of_no_known_kind_is_still_refused() {
    let l = lab("kind", "FROMLIST(one): a series");
    git(&l.repo, &["branch", "wip/surya/x", "topic/one"]);
    let lists = fs::read_to_string(&l.lists)
        .unwrap()
        .replace("topic/two", "wip/surya/x");
    fs::write(&l.lists, lists).unwrap();
    let o = assemble(&l);
    assert_eq!(o.status.code(), Some(1), "{}", text(&o));
    assert!(text(&o).contains("not a topic/ITEM"), "{}", text(&o));
}

/// A rhizoid that reports the comparison it was asked for: equal, or the paths that differ.
fn rhizoid_comparing(l: &Lab, equal: bool) -> String {
    let (code, paths) = if equal {
        (0, "[]")
    } else {
        (1, "[\"drivers/x.c\"]")
    };
    script(
        &l.dir,
        "rhizoid-reproduces",
        &format!(
            "echo \"$@\" >> {}\n\
             echo '{{\"tag\":\"int/surya/ufs-off/v7.1/1\",\"reproduces\":{{\"commit\":\"abc123\",\"equal\":{equal},\"paths\":{paths}}}}}'; exit {code}",
            l.called.display()
        ),
    )
}

#[test]
fn reproduces_is_passed_to_rhizoid_and_an_equal_verdict_is_printed() {
    let mut l = lab("equal", "FROMLIST(one): a series");
    l.rhizoid = rhizoid_comparing(&l, true);
    let o = assemble_with(&l, "ufs-off", &["--reproduces", "abc123"]);
    assert_eq!(o.status.code(), Some(0), "{}", text(&o));
    let said = fs::read_to_string(&l.called).unwrap();
    assert!(said.contains("--reproduces abc123"), "{said}");
    assert!(
        text(&o).contains("reproduces abc123: equal"),
        "{}",
        text(&o)
    );
}

#[test]
fn a_differing_reproduction_prints_the_paths_and_ends_1() {
    let mut l = lab("differs", "FROMLIST(one): a series");
    l.rhizoid = rhizoid_comparing(&l, false);
    let o = assemble_with(&l, "ufs-off", &["--reproduces", "abc123"]);
    assert_eq!(o.status.code(), Some(1), "{}", text(&o));
    assert!(
        text(&o).contains("reproduces abc123: differs") && text(&o).contains("drivers/x.c"),
        "{}",
        text(&o)
    );
}

#[test]
fn without_reproduces_rhizoid_is_not_asked_to_compare() {
    let l = lab("plain", "FROMLIST(one): a series");
    let o = assemble(&l);
    assert_eq!(o.status.code(), Some(0), "{}", text(&o));
    assert!(!fs::read_to_string(&l.called)
        .unwrap()
        .contains("--reproduces"));
}

#[test]
fn an_archive_branch_with_no_commit_over_the_base_is_refused_as_saying_nothing() {
    let l = lab("archive-empty", "FROMLIST(one): a series");
    git(&l.repo, &["branch", "archive/frozen-e123", "v7.1"]);
    let lists = fs::read_to_string(&l.lists).unwrap()
        + "[lists.ufs-off-e123]\nbase = \"v7.1\"\n\
           [[lists.ufs-off-e123.entries]]\nbranch = \"archive/frozen-e123\"\nfor = \"f\"\nstate = \"trying\"\n";
    fs::write(&l.lists, lists).unwrap();
    let o = assemble_with(&l, "ufs-off-e123", &[]);
    assert_eq!(o.status.code(), Some(1), "{}", text(&o));
    assert!(text(&o).contains("no commits over v7.1"), "{}", text(&o));
    assert!(!l.called.exists(), "rhizoid ran");
}

#[test]
fn a_reproduction_asked_for_and_not_reported_is_an_error_not_a_pass() {
    let l = lab("unanswered", "FROMLIST(one): a series");
    // the stand-in rhizoid of `lab` prints a tag and no comparison, as an old rhizoid that ignores the flag would
    let o = assemble_with(&l, "ufs-off", &["--reproduces", "abc123"]);
    assert_eq!(o.status.code(), Some(2), "{}", text(&o));
    assert!(text(&o).contains("no comparison"), "{}", text(&o));
}

#[test]
fn an_empty_reproduces_is_refused() {
    let l = lab("emptyrep", "FROMLIST(one): a series");
    let o = assemble_with(&l, "ufs-off", &["--reproduces", ""]);
    assert_ne!(o.status.code(), Some(0), "{}", text(&o));
    assert!(!l.called.exists(), "rhizoid ran");
}

/// Two bases under the lab's directory, and a tad that answers by the base it runs in: `docs` carries item `two`
/// (OURS), `lab` carries item `one` (FROMLIST) - the split of decision
/// 2026-12-03-a-carried-topic-s-upstream-item-row-lives-where (walleye's proven/3: seven docs rows, q6afe's in the lab).
/// The header and row shape are the lab fixture's above (`tad q carried --format csv`). The --records value naming both.
fn split_bases(l: &mut Lab, lab_rows: &str) -> String {
    let (docs, lab) = (l.dir.join("docs"), l.dir.join("lab"));
    fs::create_dir_all(&docs).unwrap();
    fs::create_dir_all(&lab).unwrap();
    l.tad = script(
        &l.dir,
        "tad-split",
        &format!(
            "echo 'id,upstream,carried_in,state,tag,applied_upstream,last_update,fork_does,title'\n\
             case \"$PWD\" in\n\
             */docs) echo 'two,lkml,linux/topic/two,withdrawn,OURS,NULL,2026-11-23,ask,two' ;;\n\
             */lab) {lab_rows} ;;\n\
             *) echo \"not a base: $PWD\" >&2; exit 2 ;;\n\
             esac"
        ),
    );
    format!("{}:{}", docs.display(), lab.display())
}

const LAB_ONE: &str =
    "echo 'one,lkml,linux/topic/one,sent,FROMLIST,NULL,2026-11-23,wait,\"[PATCH 1/1] one, a title\"'";

fn assemble_in(l: &Lab, records: &str) -> Output {
    let repo = l.repo.to_str().unwrap().to_string();
    bringup(&[
        "kernel",
        "assemble",
        "ufs-off",
        "--lists",
        &l.lists,
        "--repo",
        &repo,
        "--records",
        records,
        "--tad",
        &l.tad,
        "--rhizoid",
        &l.rhizoid,
    ])
}

#[test]
fn a_list_whose_rows_are_split_between_docs_and_the_lab_base_passes_the_record_check() {
    let mut l = lab("splitbases", "FROMLIST(one): a series");
    let records = split_bases(&mut l, LAB_ONE);
    let o = assemble_in(&l, &records);
    assert_eq!(o.status.code(), Some(0), "{}", text(&o));
    assert!(l.called.exists(), "rhizoid did not run: {}", text(&o));
}

#[test]
fn a_topic_with_a_row_in_neither_base_is_still_refused() {
    let mut l = lab("splitnorow", "FROMLIST(one): a series");
    let records = split_bases(&mut l, LAB_ONE);
    git(&l.repo, &["branch", "topic/ghost", "topic/one"]);
    let lists = fs::read_to_string(&l.lists).unwrap()
        + "[[lists.ufs-off.entries]]\nbranch = \"topic/ghost\"\nfor = \"g\"\nstate = \"trying\"\n";
    fs::write(&l.lists, lists).unwrap();
    let o = assemble_in(&l, &records);
    assert_eq!(o.status.code(), Some(1), "{}", text(&o));
    assert!(
        text(&o).contains("topic/ghost") && text(&o).contains("no upstream-item row"),
        "{}",
        text(&o)
    );
    assert!(!l.called.exists(), "rhizoid ran");
}

#[test]
fn an_item_two_bases_carry_is_refused_naming_both() {
    let mut l = lab("splittwice", "FROMLIST(one): a series");
    let lab_rows = format!(
        "{LAB_ONE}; echo 'two,lkml,linux/topic/two,sent,FROMLIST,NULL,2026-11-23,wait,two'"
    );
    let records = split_bases(&mut l, &lab_rows);
    let o = assemble_in(&l, &records);
    assert_eq!(o.status.code(), Some(2), "{}", text(&o));
    let said = text(&o);
    assert!(
        said.contains("item two ")
            && said
                .find("/docs")
                .zip(said.find("/lab"))
                .is_some_and(|(d, l)| d < l),
        "{said}"
    );
    assert!(!l.called.exists(), "rhizoid ran");
}

#[test]
fn a_base_named_twice_is_refused_as_the_argument_not_the_rows() {
    let mut l = lab("splitsame", "FROMLIST(one): a series");
    let records = split_bases(&mut l, LAB_ONE);
    let docs = records.split(':').next().unwrap();
    let o = assemble_in(&l, &format!("{docs}:{docs}/."));
    assert_eq!(o.status.code(), Some(2), "{}", text(&o));
    assert!(text(&o).contains("twice"), "{}", text(&o));
    assert!(!l.called.exists(), "rhizoid ran");
}
