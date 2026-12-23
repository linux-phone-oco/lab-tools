//! What a phone's image pins: the petter's static aarch64 binary and its sha256, on a release of its own tag
//! (item lease-petter-shared). release-plz releases it apart from the lpoco family, so the hash moves only when the
//! petter does; the assets workflow builds it with packaging/build-static.sh and attaches both, the hash first.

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
fn release_plz_releases_the_petter_on_its_own_tag_with_a_github_release() {
    let plz = read("release-plz.toml");
    let block = plz
        .split("[[package]]")
        .find(|b| b.contains("name = \"lpoco-lease-petter\""))
        .expect("release-plz.toml has no lpoco-lease-petter package");
    for line in [
        "git_tag_name = \"lpoco-lease-petter-v{{ version }}\"",
        "git_release_enable = true",
        "changelog_include = []",
    ] {
        assert!(block.lines().any(|l| l == line), "no {line}:\n{block}");
    }
    assert!(
        !block.contains("version_group ="),
        "in the family:\n{block}"
    );
    assert!(read("lease-petter/CHANGELOG.md").contains("\n## [0.1.0]"));
}

#[test]
fn the_assets_workflow_attaches_the_static_binary_and_its_sha256_hash_first() {
    let wf = read(".github/workflows/assets.yml");
    for needle in [
        "--list 'lpoco-lease-petter-v*'",
        "components: rust-src",
        "gcc-aarch64-linux-gnu",
        "packaging/build-static.sh lpoco-lease-petter lpoco-lease-petter ",
        "f=\"lpoco-lease-petter-aarch64-unknown-linux-gnu\"",
    ] {
        assert!(wf.contains(needle), "assets.yml does not say {needle}");
    }
    let up = |file: &str| {
        let line = format!("gh release upload \"lpoco-lease-petter-v$V\" \"{file}\"\n");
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

/// The build runs the package's tests and build scripts: they see no token. And a device pins an asset by its
/// sha256, so a run by hand may add what a release lacks and never replace what it has.
#[test]
fn the_token_reaches_only_the_attach_step_and_no_asset_is_replaced() {
    let job = job(&read(".github/workflows/assets.yml"), "lease-petter");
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
