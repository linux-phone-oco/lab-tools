// SPDX-License-Identifier: MIT OR Apache-2.0
//! Item lab-tools-apks-follow-releases: after a Release run whose commit carries a family tag, the Packages
//! workflow takes that commit's lpoco-ffs-acm-v tag too, so lpoco-console-scale's apk follows the release with no
//! hand run. The conveyor fills pkgver and the checksums from the tag (its alpine.yml sets pkgver and runs
//! `abuild checksum`), so the only step by hand was the choice of tag. The test runs packages.yml's own
//! `which release?` script in a git repository with tags, as the workflow does.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn read(rel: &str) -> String {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .to_path_buf();
    fs::read_to_string(root.join(rel)).unwrap_or_else(|e| panic!("{rel}: {e}"))
}

/// The `which release?` step's script, from its first git line to its last echo.
fn step_script() -> String {
    let wf = read(".github/workflows/packages.yml");
    let lines: Vec<&str> = wf.lines().collect();
    let from = lines
        .iter()
        .position(|l| l.trim() == "git fetch --tags --force")
        .expect("no tag step in packages.yml");
    let to = lines
        .iter()
        .position(|l| l.trim_start().starts_with("echo \"release tags:"))
        .expect("no end of the tag step");
    lines[from..=to].join("\n")
}

fn git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .current_dir(dir)
        .args([
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@t",
            "-c",
            "commit.gpgsign=false",
        ])
        .args(args)
        .output()
        .expect("git");
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap().trim().to_string()
}

/// Runs the step on a Release run of `sha`; returns the GITHUB_OUTPUT lines.
fn run_step(dir: &Path, sha: &str, event: &str) -> String {
    let out_file = dir.join("out.txt");
    fs::write(&out_file, "").unwrap();
    let script = dir.join("step.sh");
    fs::write(&script, step_script()).unwrap();
    let st = Command::new("bash")
        .current_dir(dir)
        .args(["-e"])
        .arg(&script)
        .env("EVENT", event)
        .env("HEAD_SHA", sha)
        .env("INPUT_TAG", "")
        .env("GITHUB_OUTPUT", &out_file)
        .status()
        .expect("bash");
    assert!(st.success(), "the step failed on {sha}");
    fs::read_to_string(out_file).unwrap()
}

fn repo() -> (tempdir_lite::Dir, String, String) {
    let d = tempdir_lite::Dir::new();
    let p = d.path();
    git(p, &["init", "-q", "-b", "main"]);
    git(p, &["remote", "add", "origin", p.to_str().unwrap()]);
    git(p, &["commit", "-q", "--allow-empty", "-m", "release"]);
    let released = git(p, &["rev-parse", "HEAD"]);
    git(p, &["tag", "lpoco-health-v1.0.0"]);
    git(p, &["tag", "lpoco-ffs-acm-v1.0.0"]);
    git(p, &["commit", "-q", "--allow-empty", "-m", "later"]);
    let later = git(p, &["rev-parse", "HEAD"]);
    (d, released, later)
}

#[test]
fn a_release_run_takes_the_console_scale_tag_on_its_commit() {
    let (d, released, _) = repo();
    let out = run_step(d.path(), &released, "workflow_run");
    assert!(out.contains("health=lpoco-health-v1.0.0"), "{out}");
    assert!(
        out.contains("console=lpoco-ffs-acm-v1.0.0"),
        "the apk lags: {out}"
    );
}

#[test]
fn a_run_on_an_untagged_commit_delivers_no_console_scale() {
    let (d, _, later) = repo();
    let out = run_step(d.path(), &later, "workflow_run");
    assert!(out.lines().any(|l| l == "console="), "{out}");
}

#[test]
fn the_packaging_readme_says_a_release_run_delivers_it() {
    let readme = read("packaging/README.md");
    assert!(
        readme.contains("Release run whose commit carries the tag `lpoco-ffs-acm-vVERSION`"),
        "packaging/README.md does not say the apk follows the release"
    );
}

/// A scratch directory removed on drop (std only).
mod tempdir_lite {
    use std::path::{Path, PathBuf};
    pub struct Dir(PathBuf);
    impl Dir {
        pub fn new() -> Dir {
            let base = std::env::var_os("CARGO_TARGET_TMPDIR")
                .map(PathBuf::from)
                .unwrap_or_else(std::env::temp_dir);
            let p = base.join(
                format!(
                    "pfr-{}-{:?}",
                    std::process::id(),
                    std::thread::current().id()
                )
                .replace(['(', ')'], ""),
            );
            std::fs::create_dir_all(&p).unwrap();
            Dir(p)
        }
        pub fn path(&self) -> &Path {
            &self.0
        }
    }
    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
}
