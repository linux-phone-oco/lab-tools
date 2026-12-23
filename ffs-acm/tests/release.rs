//! What a device declares for its way into the bootloader: restart2 as a static aarch64 binary and its sha256, on
//! the lpoco-ffs-acm release (item reboot-to-a-word-shared). The assets workflow builds it with
//! packaging/build-static.sh and attaches both, the hash first.

use std::fs;
use std::path::PathBuf;

fn read(rel: &str) -> String {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .to_path_buf();
    fs::read_to_string(root.join(rel)).unwrap_or_else(|e| panic!("{rel}: {e}"))
}

#[test]
fn release_plz_gives_the_ffs_acm_tag_a_github_release_to_hold_the_binary() {
    let plz = read("release-plz.toml");
    let block = plz
        .split("[[package]]")
        .find(|b| b.contains("\nname = \"lpoco-ffs-acm\""))
        .expect("release-plz.toml has no lpoco-ffs-acm package");
    for line in [
        "git_tag_name = \"lpoco-ffs-acm-v{{ version }}\"",
        "git_release_enable = true",
        "version_group = \"lpoco\"",
    ] {
        assert!(block.lines().any(|l| l == line), "no {line}:\n{block}");
    }
}

#[test]
fn the_assets_workflow_attaches_the_static_restart2_and_its_sha256_hash_first() {
    let wf = read(".github/workflows/assets.yml");
    for needle in [
        "--list 'lpoco-ffs-acm-v*'",
        "packaging/build-static.sh lpoco-ffs-acm restart2 ",
        "f=\"restart2-aarch64-unknown-linux-gnu\"",
    ] {
        assert!(wf.contains(needle), "assets.yml does not say {needle}");
    }
    let up = |file: &str| {
        let line = format!("gh release upload \"lpoco-ffs-acm-v$V\" \"{file}\"\n");
        wf.find(&line).unwrap_or_else(|| panic!("no {line}"))
    };
    assert!(
        up("dist/$f.sha256") < up("dist/$f"),
        "the hash goes up first, then the binary"
    );
}

/// The job `name` of the workflow: the lines indented under its key.
fn job(wf: &str, name: &str) -> String {
    let (_, from) = wf
        .split_once(&format!("\n  {name}:\n"))
        .unwrap_or_else(|| panic!("assets.yml has no job {name}"));
    from.lines()
        .take_while(|l| l.is_empty() || l.starts_with("    "))
        .map(|l| format!("{l}\n"))
        .collect()
}

/// As the petter's job (lease-petter/tests/release.rs, its twin): the build's tests see no token, and an asset a
/// device pins by its sha256 is never replaced.
#[test]
fn the_token_reaches_only_the_attach_step_and_no_asset_is_replaced() {
    let job = job(&read(".github/workflows/assets.yml"), "restart2");
    let with_token: Vec<&str> = job
        .split("\n      - ")
        .filter(|part| part.contains("GH_TOKEN") || part.contains("secrets."))
        .collect();
    assert!(
        matches!(with_token[..], [step] if step.starts_with("name: attach\n")),
        "the token is given outside the attach step:\n{with_token:#?}"
    );
    assert!(job.contains("persist-credentials: false"), "{job}");
    assert!(!job.contains("--clobber"), "{job}");
}
