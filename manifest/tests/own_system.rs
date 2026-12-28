//! `[own_system]` says what the phone's own system is, so that a health report can be told from one of a candidate.
//! The values are surya's: the two sums its device.toml declares in [procedures.surya-kept-base] for its written set
//! 24b0ede369cb; the release and version strings and the build id of that set's kernel
//! (health/tests/fixtures/system).

use lpoco_manifest::Manifest;

const DECLARED: &str = r##"
[device]
codename = "xiaomi-surya"
[own_system]
composition_sha256 = "fbb6430f6b310ed646f49041d035f08667dd537675b4def399ad924f79e4bfd5"
packages_sha256 = "1ab25d85251a7fc312b1fa9e0bd2ddf5d997963beb3556205b886bc986bb55d6"
kernel_release = "7.1.0-sm7150-proven-3"
kernel_version = "#1 SMP PREEMPT 2026-12-25 00:00:00 UTC"
kernel_build_id = "674cfcaff8d2d390c7c2a691c3c1101f54ab8fd8"
"##;

fn refused(from: &str, to: &str) -> String {
    Manifest::parse(&DECLARED.replace(from, to)).unwrap_err()
}

#[test]
fn a_declared_own_system_is_read_as_written() {
    let own = Manifest::parse(DECLARED).unwrap().own_system.unwrap();
    assert!(own.composition_sha256.as_str().starts_with("fbb6430f"));
    assert!(own.packages_sha256.as_str().starts_with("1ab25d85"));
    assert_eq!(own.kernel_release, "7.1.0-sm7150-proven-3");
    assert_eq!(own.kernel_version, "#1 SMP PREEMPT 2026-12-25 00:00:00 UTC");
    assert_eq!(
        own.kernel_build_id,
        "674cfcaff8d2d390c7c2a691c3c1101f54ab8fd8"
    );
}

/// Two builds of one release can carry one `uname -v` (a fixed build stamp): without the build id they would pass for
/// each other, so a table without it is refused. The table itself may be left out.
#[test]
fn the_build_id_is_part_of_a_declared_system_and_the_table_is_optional() {
    let e = refused("kernel_build_id", "# kernel_build_id");
    assert!(e.contains("kernel_build_id"), "{e}");
    let none = Manifest::parse("[device]\ncodename = \"google-walleye\"\n").unwrap();
    assert!(none.own_system.is_none());
}

#[test]
fn a_value_no_report_could_carry_is_refused_when_the_manifest_is_read() {
    let e = refused(
        "fbb6430f6b310ed646f49041d035f08667dd537675b4def399ad924f79e4bfd5",
        "fbb6430f",
    );
    assert!(e.contains("sha256"), "{e}");
    let e = refused("\"7.1.0-sm7150-proven-3\"", "\"\"");
    assert!(e.contains("own_system.kernel_release"), "{e}");
    let e = refused("\"#1 SMP PREEMPT 2026-12-25 00:00:00 UTC\"", "\" \"");
    assert!(e.contains("own_system.kernel_version"), "{e}");
    let e = refused("674cfcaf", "674CFCAF");
    assert!(e.contains("own_system.kernel_build_id"), "{e}");
    let e = refused("packages_sha256", "package_sha256");
    assert!(e.contains("package_sha256"), "{e}");
}
