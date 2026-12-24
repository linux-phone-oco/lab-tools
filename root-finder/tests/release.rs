//! What a phone's image pins: the finder's static aarch64 binary and its sha256, on a release of its own tag, as the
//! petter's (lease-petter/tests/release.rs).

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
fn release_plz_releases_the_finder_on_its_own_tag_with_a_github_release() {
    let plz = read("release-plz.toml");
    let block = plz
        .split("[[package]]")
        .find(|b| b.contains("name = \"lpoco-root-finder\""))
        .expect("release-plz.toml has no lpoco-root-finder package");
    for line in [
        "git_tag_name = \"lpoco-root-finder-v{{ version }}\"",
        "git_release_enable = true",
        "changelog_include = []",
    ] {
        assert!(block.lines().any(|l| l == line), "no {line}:\n{block}");
    }
    assert!(
        !block.contains("version_group ="),
        "in the family:\n{block}"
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

/// The hash goes up first; the token reaches only the attach step; no asset is ever replaced.
#[test]
fn the_assets_workflow_attaches_the_static_binary_and_its_sha256_as_the_petters() {
    let job = job(&read(".github/workflows/assets.yml"), "root-finder");
    for needle in [
        "--list 'lpoco-root-finder-v*'",
        "components: rust-src",
        "gcc-aarch64-linux-gnu",
        "packaging/build-static.sh lpoco-root-finder lpoco-root-finder ",
        "f=\"lpoco-root-finder-aarch64-unknown-linux-gnu\"",
        "persist-credentials: false",
    ] {
        assert!(job.contains(needle), "the job does not say {needle}");
    }
    let up = |file: &str| {
        let line = format!("gh release upload \"lpoco-root-finder-v$V\" \"{file}\"\n");
        job.find(&line).unwrap_or_else(|| panic!("no {line}"))
    };
    assert!(up("dist/$f.sha256") < up("dist/$f"), "the hash goes first");
    let with_token: Vec<&str> = job
        .split("\n      - ")
        .filter(|part| part.contains("GH_TOKEN") || part.contains("secrets."))
        .collect();
    assert!(
        matches!(with_token[..], [step] if step.starts_with("name: attach\n")),
        "the token is given outside the attach step:\n{with_token:#?}"
    );
    assert!(!job.contains("--clobber"), "{job}");
}
