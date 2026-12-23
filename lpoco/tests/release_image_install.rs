//! image-install is released on its own, as osfact: release-plz tags `image-install-vX.Y.Z` with a GitHub release,
//! and the assets workflow attaches its x86_64 binary and the sha256, so a lab installs a pinned release the way it
//! installed osfact (item image-install-is-a-tool). image-set, which both read, has a tag of its own too.

use std::fs;
use std::path::PathBuf;

fn read(rel: &str) -> String {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .to_path_buf();
    fs::read_to_string(root.join(rel)).unwrap_or_else(|e| panic!("{rel}: {e}"))
}

fn block(name: &str) -> String {
    read("release-plz.toml")
        .split("[[package]]")
        .find(|b| b.contains(&format!("name = \"{name}\"")))
        .unwrap_or_else(|| panic!("release-plz.toml has no {name} package"))
        .to_string()
}

#[test]
fn release_plz_releases_each_on_its_own_tag() {
    for name in ["image-install", "image-set"] {
        let block = block(name);
        assert!(
            block.contains(&format!("git_tag_name = \"{name}-v{{{{ version }}}}\"")),
            "tag prefix:\n{block}"
        );
        assert!(
            block.contains("git_release_enable = true"),
            "no GitHub release:\n{block}"
        );
        assert!(
            !block.contains("version_group"),
            "{name} is not in the lpoco family:\n{block}"
        );
    }
}

#[test]
fn the_assets_workflow_attaches_image_install_and_its_sha256_to_its_release() {
    let wf = read(".github/workflows/assets.yml");
    for needle in ["image-install-v*", "-p image-install", "image_install_tag"] {
        assert!(wf.contains(needle), "assets.yml does not mention {needle}");
    }
    let up = |tail: &str| {
        wf.find(&format!(
            "gh release upload \"image-install-v$V\" dist/{tail}"
        ))
        .unwrap_or_else(|| panic!("no upload of {tail}"))
    };
    let (sha, bin) = (
        up("image-install-x86_64.sha256\n"),
        up("image-install-x86_64\n"),
    );
    assert!(sha < bin, "the hash goes up first, then the binary");
}

/// A keeper pins the binary that writes a phone by its sha256: the job never replaces an asset, and only its
/// attach step holds the token (as lease-petter's job, lease-petter/tests/release.rs).
#[test]
fn the_image_install_job_replaces_no_asset_and_builds_without_the_token() {
    let wf = read(".github/workflows/assets.yml");
    let job = wf
        .split("\n  image-install:\n")
        .nth(1)
        .expect("the image-install job")
        .split("\n  # ")
        .next()
        .unwrap();
    assert!(job.contains("persist-credentials: false"), "{job}");
    assert!(!job.contains("--clobber"), "{job}");
    assert_eq!(job.matches("GH_TOKEN").count(), 1, "{job}");
    let (build, token) = (
        job.find("cargo build").expect("the build step"),
        job.find("GH_TOKEN").unwrap(),
    );
    assert!(build < token, "the token comes after the build:\n{job}");
}

#[test]
fn image_install_says_how_to_install_the_release() {
    let doc = read("image-install/README.md");
    for needle in [
        "image-install-v",
        "image-install-x86_64",
        "sha256sum",
        "gh release download",
    ] {
        assert!(
            doc.contains(needle),
            "image-install/README.md does not say {needle}"
        );
    }
}
