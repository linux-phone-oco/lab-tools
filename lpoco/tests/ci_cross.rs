//! The helpers that run on a phone are built for the phone's architecture in CI (backlog bringup-init-finish): a
//! change that breaks lpoco-ffs-acm for aarch64 musl (the bring-up init runs it in the ramdisk, static) fails the
//! pull request, not the next boot. Reads .github/workflows/ci.yml, as release_family.rs reads the release files.

use std::fs;
use std::path::PathBuf;

fn read(rel: &str) -> String {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .join(rel);
    fs::read_to_string(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display()))
}

/// `cargo install` builds a program without its dev-dependencies' features; every test build and clippy run of the
/// workspace has them on. The check holds the programs to the build a lab host makes.
#[test]
fn land_check_checks_the_programs_without_the_dev_dependencies_features() {
    let make = read("Makefile");
    let build = make
        .split("\nland-check-build:")
        .nth(1)
        .and_then(|t| t.split("\n\n").next())
        .expect("a land-check-build target");
    assert!(
        build.contains("\tcargo check --workspace --locked\n"),
        "{build}"
    );
}

#[test]
fn land_check_builds_lpoco_ffs_acm_for_aarch64_musl() {
    // the checks are declared once, in the Makefile (decision 2026-12-09-checks-declared-once)
    let make = read("Makefile");
    assert!(
        make.contains("rustup target add aarch64-unknown-linux-musl"),
        "the target's standard library is added on a runner"
    );
    // the same linker health/build.sh uses on the lab: the aarch64 GCC links the static musl binary
    assert!(
        make.contains("CARGO_TARGET_AARCH64_UNKNOWN_LINUX_MUSL_LINKER=aarch64-linux-gnu-gcc"),
        "{make}"
    );
    assert!(
        make.contains(
            "cargo build --release --locked -p lpoco-ffs-acm --target aarch64-unknown-linux-musl"
        ),
        "{make}"
    );
    let land_check = make
        .lines()
        .find(|l| l.starts_with("land-check-build:"))
        .expect("a land-check-build target");
    assert!(land_check.contains("cross-aarch64"), "{land_check}");
    // the pull-request job runs it, and every part a job names is a target
    let ci = read(".github/workflows/ci.yml");
    let first = ci.split("\n  osfact-scripts:").next().unwrap();
    assert!(first.contains("- run: make land-check"), "{first}");
    for part in ci
        .lines()
        .filter_map(|l| l.trim().strip_prefix("LAND_CHECK_PART: "))
    {
        assert!(
            make.contains(&format!("\nland-check-{part}:")),
            "ci.yml names a part with no target: {part}"
        );
    }
    assert!(
        make.contains("\t$(MAKE) --no-print-directory build-ffs-acm-aarch64\n"),
        "land-check-build does not run the cross build"
    );
}
