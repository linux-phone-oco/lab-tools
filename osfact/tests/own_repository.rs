// SPDX-License-Identifier: MIT OR Apache-2.0
//! The proof of item osfact-own-apk-repository: a profile names one more apk repository of ours with its public key;
//! the build gives apk the repository (`-X`) and the key (in the keys dir it trusts), and the test root installs neard
//! from it and enables it in `default`.
//!
//! Where each expected value comes from (a check names its source):
//! the repository's URL: the conveyor's front page https://linux-phone-oco.github.io/lab-tools/ ("echo URL >>
//!   /etc/apk/repositories", read 2026-11-30), and `curl -I URL/aarch64/APKINDEX.tar.gz` answering 200 the same day;
//! the key's name and text: packaging/alpine/linux-phone-oco-lab-tools-20261117.rsa.pub (the file the page serves);
//! apk's `-X` and `--keys-dir`: the arguments of tests/rootfs_apk.rs (their source is named there);
//! neard's packages (neard, neard-openrc) and the init script's path etc/init.d/neard: tests/fixtures/apk/init-scripts,
//!   the tail of the published neard-openrc-0.20-r0.apk, 2026-11-30.

use osfact::distro;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const PROFILE: &str = include_str!("fixtures/distros/alpine.toml");
const URL: &str = "https://linux-phone-oco.github.io/lab-tools/alpine/v3.24/lab-tools";
const KEY_NAME: &str = "linux-phone-oco-lab-tools-20261117.rsa.pub";

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("osfact-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("dir");
    dir
}

fn dry_run(profile: &Path, out: &Path) -> Output {
    Command::new(env!("CARGO_BIN_EXE_osfact"))
        .args(["rootfs", "now", "--dry-run", "--distro"])
        .arg(profile)
        .args(["--arch", "aarch64", "--out"])
        .arg(out)
        .output()
        .expect("osfact runs")
}

#[test]
fn the_profile_names_our_repository_with_the_key_the_page_serves() {
    let profile = distro::read(PROFILE).expect("profile");
    let [repo] = profile.repository.as_slice() else {
        panic!("one repository of ours: {:?}", profile.repository)
    };
    assert_eq!(repo.url, URL);
    assert_eq!(repo.key_name, KEY_NAME);
    let published = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../packaging/alpine")
            .join(KEY_NAME),
    )
    .expect("the public key of the repository");
    assert_eq!(repo.key.trim(), published.trim());
}

#[test]
fn the_dry_run_gives_apk_the_repository_and_puts_the_key_in_the_keys_dir() {
    let dir = scratch("own-dry");
    let run = dry_run(&fixtures().join("distros/alpine.toml"), &dir.join("out"));
    assert!(
        run.status.success(),
        "{}",
        String::from_utf8_lossy(&run.stderr)
    );
    let said = String::from_utf8_lossy(&run.stdout);
    for want in [
        // after the distribution's own repositories
        format!("-X https://dl-cdn.alpinelinux.org/alpine/v3.24/community -X {URL} add"),
        format!("write the key {KEY_NAME} into the keys dir"),
        "--keys-dir ".to_string(),
        " neard neard-openrc".to_string(),
    ] {
        assert!(said.contains(&want), "the dry run lacks `{want}`:\n{said}");
    }
    let keys = said
        .split("--keys-dir ")
        .nth(1)
        .and_then(|s| s.split_whitespace().next())
        .expect("a keys dir");
    assert!(
        keys.ends_with("/work/keys"),
        "apk trusts one dir: ours, with Alpine's keys copied in ({keys})"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_repository_without_its_key_is_refused_naming_it() {
    let dir = scratch("own-nokey");
    let key = distro::read(PROFILE).expect("profile").repository[0]
        .key
        .clone();
    let text = PROFILE.replace(key.trim(), "");
    assert_ne!(text, PROFILE, "the key was in the fixture");
    let profile = dir.join("nokey.toml");
    std::fs::write(&profile, text).expect("write");
    let run = dry_run(&profile, &dir.join("out"));
    assert!(
        !run.status.success(),
        "a repository with no key was accepted"
    );
    let said = String::from_utf8_lossy(&run.stderr);
    assert!(said.contains(URL) && said.contains("key"), "{said}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_repository_on_plain_http_or_with_a_key_name_that_is_a_path_is_refused() {
    for (from, to, names) in [
        (URL, "http://example.test/x", "http://example.test/x"),
        (KEY_NAME, "../escape.pub", "../escape.pub"),
    ] {
        let text = PROFILE.replace(&format!("\"{from}\""), &format!("\"{to}\""));
        assert_ne!(text, PROFILE);
        let said = distro::read(&text).expect_err("refused");
        assert!(said.contains(names), "{said}");
    }
}

#[test]
fn the_profile_installs_neard_from_it_and_enables_it_in_default() {
    let profile = distro::read(PROFILE).expect("profile");
    for p in ["neard", "neard-openrc"] {
        assert!(profile.distro.packages.iter().any(|x| x == p), "{p}");
    }
    let e = profile
        .enable
        .iter()
        .find(|e| e.path == "etc/runlevels/default/neard")
        .expect("neard is enabled in default");
    assert_eq!(e.target, "/etc/init.d/neard");
}

#[test]
fn every_other_malformed_repository_is_refused_naming_it() {
    for (from, to) in [
        (KEY_NAME, ""),
        (KEY_NAME, ".hidden"),
        (KEY_NAME, ".."),
        ("-----END PUBLIC KEY-----", ""),
    ] {
        let text = PROFILE.replace(from, to);
        assert_ne!(text, PROFILE);
        let said = distro::read(&text).expect_err("refused");
        assert!(said.contains(URL), "{said}");
    }
}

#[test]
fn a_key_never_replaces_a_key_apk_already_trusts_or_another_repositorys() {
    let dir = scratch("own-collide");
    let repo = distro::read(PROFILE).expect("profile").repository.remove(0);
    osfact::rootfs::add_key(&dir, &repo).expect("the first key is written");
    let said = osfact::rootfs::add_key(&dir, &repo).expect_err("the second is refused");
    assert!(said.contains(URL) && said.contains(KEY_NAME), "{said}");
    assert_eq!(
        std::fs::read_to_string(dir.join(KEY_NAME)).expect("key"),
        repo.key
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_profile_with_no_repository_of_ours_leaves_the_keys_dir_as_it_is() {
    let dir = scratch("own-none");
    let run = dry_run(
        &fixtures().join("distros/alpine-scripts.toml"),
        &dir.join("out"),
    );
    assert!(
        run.status.success(),
        "{}",
        String::from_utf8_lossy(&run.stderr)
    );
    let said = String::from_utf8_lossy(&run.stdout);
    assert!(
        said.contains("work/keys-pkg/usr/share/apk/keys") && !said.contains("into the keys dir"),
        "{said}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}
