//! The e2fsprogs source the checks build mke2fs from has more than one place to come from. Seen 2026-12-20: three
//! runs in a row (lab-tools actions 50630781842 twice, 50632900331) failed because mirrors.edge.kernel.org did not
//! answer (`curl: (28) Failed to connect to mirrors.edge.kernel.org port 443`), the only source the Makefile
//! named. The Makefile's rule is run here for real, its sources and pin replaced by files of this test: no network.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn top() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .to_path_buf()
}

/// A folder of this test's own, empty.
fn work(tag: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("e2fsprogs-sources-{tag}"));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn sha256(file: &Path) -> String {
    let out = Command::new("sha256sum").arg(file).output().unwrap();
    assert!(out.status.success(), "sha256sum {}", file.display());
    String::from_utf8(out.stdout).unwrap()[..64].to_string()
}

/// The Makefile's own rule for the source, with the tools folder, the sources and the pin given.
fn fetch(tools: &Path, urls: &str, sha256: &str) -> (Output, PathBuf) {
    let wanted = tools.join("src/e2fsprogs-0.0.0.tar.xz");
    let out = Command::new("make")
        .current_dir(top())
        .arg("--no-print-directory")
        .arg(format!("TOOLS={}", tools.display()))
        .arg("E2FSPROGS=0.0.0")
        .arg(format!("E2FSPROGS_URLS={urls}"))
        .arg(format!("E2FSPROGS_SHA256={sha256}"))
        .arg(&wanted)
        .output()
        .unwrap();
    (out, wanted)
}

fn said(out: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

#[test]
fn a_source_that_does_not_answer_is_passed_over_for_the_next() {
    let dir = work("next");
    let pinned = dir.join("pinned.tar.xz");
    fs::write(&pinned, b"the pinned source").unwrap();
    let urls = format!(
        "file://{}/no-such-file file://{}",
        dir.display(),
        pinned.display()
    );
    let (out, wanted) = fetch(&dir.join("tools"), &urls, &sha256(&pinned));
    assert!(out.status.success(), "{}", said(&out));
    assert_eq!(fs::read(&wanted).unwrap(), b"the pinned source");
    assert!(
        said(&out).contains("no-such-file did not give the pinned file"),
        "the source passed over is named: {}",
        said(&out)
    );
}

#[test]
fn a_source_that_gives_other_bytes_is_passed_over_and_none_left_is_an_error() {
    let dir = work("other-bytes");
    let (pinned, other) = (dir.join("pinned.tar.xz"), dir.join("other.tar.xz"));
    fs::write(&pinned, b"the pinned source").unwrap();
    fs::write(&other, b"other bytes").unwrap();
    let pin = sha256(&pinned);

    let both = format!("file://{} file://{}", other.display(), pinned.display());
    let (out, wanted) = fetch(&dir.join("tools"), &both, &pin);
    assert!(out.status.success(), "{}", said(&out));
    assert_eq!(fs::read(&wanted).unwrap(), b"the pinned source");

    let only_other = format!("file://{}", other.display());
    let (out, wanted) = fetch(&dir.join("tools-none"), &only_other, &pin);
    assert!(!out.status.success(), "other bytes were taken as the pin");
    assert!(
        !wanted.exists(),
        "a file that is not the pinned one was left in place"
    );
    assert!(
        said(&out).contains("no source gave the pinned e2fsprogs"),
        "{}",
        said(&out)
    );
}

#[test]
fn the_checks_name_two_sources_on_different_hosts_and_build_from_the_file_fetched() {
    let make = fs::read_to_string(top().join("Makefile")).unwrap();
    let urls = make
        .lines()
        .find_map(|l| l.strip_prefix("E2FSPROGS_URLS := "))
        .expect("the sources are declared once, as E2FSPROGS_URLS");
    let hosts: Vec<&str> = urls
        .split_whitespace()
        .map(|u| {
            u.strip_prefix("https://")
                .and_then(|rest| rest.split('/').next())
                .unwrap_or_else(|| panic!("a source is an https URL: {u}"))
        })
        .collect();
    assert!(hosts.len() >= 2, "{hosts:?}");
    assert_ne!(hosts[0], hosts[1], "two sources on one host fail together");
    assert!(
        make.contains("\n$(TOOLS)/bin/mke2fs: $(TOOLS)/src/e2fsprogs-$(E2FSPROGS).tar.xz\n"),
        "mke2fs is built from the file the rule fetched"
    );
}
