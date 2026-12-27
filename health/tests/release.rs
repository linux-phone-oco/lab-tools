//! What a Debian root names by file and sha256 (`[package_files]`, osfact/README.md): the arm64 .debs of lpoco-health,
//! lpoco-console-scale and lpoco-restart2 on the lpoco-health release (items lpoco-health-release-carries-arm64-debs and
//! slot-mark-and-restart-by-word-packaged). The assets
//! workflow packs and installs them by CI's own `osfact-deb-arm64` part of `make land-check` and attaches what that
//! run left, each with its .sha256, the hash first.

use std::fs;
use std::path::PathBuf;

fn read(rel: &str) -> String {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .to_path_buf();
    fs::read_to_string(root.join(rel)).unwrap_or_else(|e| panic!("{rel}: {e}"))
}

/// The job `name` of the workflow: the lines indented under its key.
fn job(wf: &str, name: &str) -> String {
    let (_, from) = wf
        .split_once(&format!("\n  {name}:\n"))
        .unwrap_or_else(|| panic!("the workflow has no job {name}"));
    from.lines()
        .take_while(|l| l.is_empty() || l.starts_with("    "))
        .map(|l| format!("{l}\n"))
        .collect()
}

#[test]
fn the_debs_attached_are_the_ones_cis_own_target_installed_in_that_run() {
    let debs = job(&read(".github/workflows/assets.yml"), "debs");
    let ci = job(&read(".github/workflows/ci.yml"), "osfact-deb-arm64");
    // what CI's job runs on and with, the release's job does too: one build path
    for needed in [
        "runs-on: ubuntu-24.04",
        "uses: docker/setup-qemu-action@v3",
        "platforms: arm64",
        "LAND_CHECK_PART: osfact-deb-arm64",
        "run: make land-check",
    ] {
        assert!(ci.contains(needed), "CI's job no longer says {needed}");
        assert!(debs.contains(needed), "the release's job lacks {needed}");
    }
    for needed in [
        "--list 'lpoco-health-v*'",
        "OSFACT_DEBS_KEPT: ${{ runner.temp }}/debs",
        "h=\"lpoco-health_${V}_arm64.deb\"",
        "c=\"lpoco-console-scale_${V}_arm64.deb\"",
        "r=\"lpoco-restart2_${V}_arm64.deb\"",
        "cp \"$RUNNER_TEMP/debs/$h\" \"$RUNNER_TEMP/debs/$c\" \"$RUNNER_TEMP/debs/$r\" dist/",
    ] {
        assert!(
            debs.contains(needed),
            "the release's job lacks {needed}:\n{debs}"
        );
    }
    for other in ["cargo build", "nfpm package"] {
        assert!(!debs.contains(other), "a second build path: {other}");
    }
}

#[test]
fn each_deb_goes_to_the_health_release_after_its_sha256() {
    let debs = job(&read(".github/workflows/assets.yml"), "debs");
    let at = |needle: &str| {
        debs.find(needle)
            .unwrap_or_else(|| panic!("no {needle}:\n{debs}"))
    };
    assert!(at("for f in \"$h\" \"$c\" \"$r\"; do") < at("gh release upload"));
    assert!(
        at("gh release upload \"lpoco-health-v$V\" \"dist/$f.sha256\"\n")
            < at("gh release upload \"lpoco-health-v$V\" \"dist/$f\"\n"),
        "the hash goes up first, then the .deb"
    );
    assert_eq!(debs.matches("gh release upload").count(), 2, "{debs}");
}

/// neard is upstream's, GPL-2.0-only: its binary is passed on only with its source beside it (GPL-2.0 section 3),
/// which this release does not carry.
#[test]
fn neard_is_not_attached() {
    let debs = job(&read(".github/workflows/assets.yml"), "debs");
    assert!(!debs.contains("neard_"), "{debs}");
}

/// As the petter's job (lease-petter/tests/release.rs): the build's tests see no token, and an asset a device pins by
/// its sha256 is never replaced.
#[test]
fn the_token_reaches_only_the_attach_step_and_no_asset_is_replaced() {
    let debs = job(&read(".github/workflows/assets.yml"), "debs");
    let with_token: Vec<&str> = debs
        .split("\n      - ")
        .filter(|part| part.contains("GH_TOKEN") || part.contains("secrets."))
        .collect();
    assert!(
        matches!(with_token[..], [step] if step.starts_with("name: attach\n")),
        "the token is given outside the attach step:\n{with_token:#?}"
    );
    assert!(debs.contains("persist-credentials: false"), "{debs}");
    assert!(!debs.contains("--clobber"), "{debs}");
}

#[test]
fn the_readme_says_the_asset_names_and_how_to_fetch_and_check_them() {
    let doc = read("health/README.md");
    for needle in [
        "lpoco-health_X.Y.Z_arm64.deb",
        "lpoco-console-scale_X.Y.Z_arm64.deb",
        "lpoco-restart2_X.Y.Z_arm64.deb",
        ".deb.sha256",
        "gh release download lpoco-health-vX.Y.Z",
        "sha256sum -c",
        "may_be_passed_on = true",
    ] {
        assert!(
            doc.contains(needle),
            "health/README.md does not say {needle}"
        );
    }
}
