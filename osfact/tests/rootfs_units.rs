// SPDX-License-Identifier: MIT OR Apache-2.0
//! The profile reader and the apk adapter, on the fixture profiles (names live here, never in src/: tests/no_names_in_source.rs).
//! Sources: tests/fixtures/distros/{alpine,debian}.toml; the arguments are those of google-walleye-lab
//! tools/walleye-rootfs/src/main.rs install_packages (origin/main 2026-11-28).

use osfact::apk::Apk;
use osfact::distro;
use osfact::pkgformat::PackageFormat;
use std::path::Path;

const APK_PROFILE: &str = include_str!("fixtures/distros/alpine.toml");
const DEB_PROFILE: &str = include_str!("fixtures/distros/debian.toml");

#[test]
fn both_fixture_profiles_read() {
    let a = distro::read(APK_PROFILE).expect("apk profile");
    assert_eq!(a.distro.format, "apk");
    assert_eq!(a.pin.len(), 3);
    assert_eq!(
        a.emulator_for("aarch64").map(|e| e.package.as_str()),
        Some("qemu-aarch64")
    );
    assert!(distro::read(DEB_PROFILE)
        .expect("deb profile")
        .pin
        .is_empty());
}

#[test]
fn a_missing_pin_is_named() {
    let a = distro::read(APK_PROFILE).expect("profile");
    assert!(a.pinned("nothing").unwrap_err().contains("nothing"));
}

#[test]
fn the_install_runs_its_scripts_and_is_checked_against_the_keys() {
    let p = distro::read(APK_PROFILE).expect("profile");
    let tools = Apk.tools(Path::new("/w"));
    let cmd = Apk
        .root_tree(&p, &tools, Path::new("/w/tree-1"), "aarch64")
        .join(" ");
    assert!(cmd.starts_with("/w/tools/sbin/apk.static --root /w/tree-1 --keys-dir /w/keys-pkg/usr/share/apk/keys --initdb --no-cache"));
    assert!(
        !cmd.contains("--usermode") && !cmd.contains("--no-scripts"),
        "the scripts must run: {cmd}"
    );
    assert!(cmd.ends_with(&format!(" add {}", p.distro.packages.join(" "))));
    assert!(cmd.contains(" add alpine-base openssh e2fsprogs eudev "));
}

#[test]
fn the_downloads_are_the_pinned_packages_of_the_host_machine() {
    let p = distro::read(APK_PROFILE).expect("profile");
    let f = Apk.fetches(&p, "x86_64", "aarch64").expect("fetches");
    assert_eq!(
        f[0].url,
        "https://dl-cdn.alpinelinux.org/alpine/v3.24/main/x86_64/apk-tools-static-3.0.9-r0.apk"
    );
    assert_eq!(f[1].package, "alpine-keys");
    // the emulator of the root's machine kind, from the repository the profile names, for the host
    assert_eq!(
        f[2].url,
        "https://dl-cdn.alpinelinux.org/alpine/v3.24/community/x86_64/qemu-aarch64-11.0.3-r0.apk"
    );
    assert_eq!(f[2].into, "emulator");
}

#[test]
fn a_root_of_the_hosts_own_machine_kind_downloads_no_emulator() {
    let p = distro::read(APK_PROFILE).expect("profile");
    assert_eq!(
        Apk.fetches(&p, "x86_64", "x86_64").expect("fetches").len(),
        2
    );
}

#[test]
fn another_machine_kind_without_an_emulator_in_the_profile_is_refused_naming_it() {
    let p = distro::read(APK_PROFILE).expect("profile");
    let e = Apk.fetches(&p, "x86_64", "riscv64").err().expect("refused");
    assert!(e.contains("riscv64") && e.contains("[[emulator]]"), "{e}");
}

// The register line: the kernel's binfmt_misc documentation gives its shape `:name:type:offset:magic:mask:interpreter:flags`
// (type M, offset empty); the aarch64 magic and mask are those of qemu's scripts/qemu-binfmt-conf.sh (ELF64, little endian,
// machine 0xb7, with the type and padding bits masked).
#[test]
fn the_register_line_is_the_kernels_shape_with_flag_f_and_the_emulator_opened_at_registration() {
    let line =
        osfact::namespace::register_line("aarch64", Path::new("/w/emulator/usr/bin/qemu-aarch64"))
            .expect("known machine kind");
    assert_eq!(
        line,
        ":osfact-aarch64:M::\\x7f\\x45\\x4c\\x46\\x02\\x01\\x01\\x00\\x00\\x00\\x00\\x00\\x00\\x00\\x00\\x00\\x02\\x00\\xb7\\x00\
         :\\xff\\xff\\xff\\xff\\xff\\xff\\xff\\x00\\xff\\xff\\xff\\xff\\xff\\xff\\xff\\xff\\xfe\\xff\\xff\\xff\
         :/w/emulator/usr/bin/qemu-aarch64:F"
    );
}

#[test]
fn a_machine_kind_osfact_has_no_header_for_is_refused_naming_it() {
    let e = osfact::namespace::register_line("riscv64", Path::new("/e")).unwrap_err();
    assert!(e.contains("riscv64") && e.contains("aarch64"), "{e}");
}

#[test]
fn the_package_scripts_run_in_a_namespace_that_maps_the_users_own_ids() {
    let cmd = osfact::namespace::enter(&["id".to_string()]).join(" ");
    assert_eq!(
        cmd,
        "unshare --map-auto --map-root-user --mount --kill-child -- id"
    );
}

// Captured text: /etc/shadow of the root the scripts made on 2026-11-30 (research osfact-install-scripts-under-qemu):
// `root:*::0:::::` has no last-change day, `messagebus:!:20787:0:99999:7:::` has the day of the build.
const SHADOW: &str =
    "root:*::0:::::\nmessagebus:!:20787:0:99999:7:::\nklogd:!:20787:0:99999:7:::\n";

#[test]
fn the_shadow_files_last_change_day_is_the_fixed_day_where_there_is_one() {
    let day = osfact::after_scripts::day_of(1767225600);
    assert_eq!(day, 20454);
    assert_eq!(
        osfact::after_scripts::with_last_change(SHADOW, day),
        "root:*::0:::::\nmessagebus:!:20454:0:99999:7:::\nklogd:!:20454:0:99999:7:::\n"
    );
}

#[test]
fn a_last_line_without_a_newline_stays_without_one() {
    assert_eq!(
        osfact::after_scripts::with_last_change("a:!:5:0", 9),
        "a:!:9:0"
    );
}

#[test]
fn the_per_machine_files_are_emptied_and_backups_and_records_removed_inside_the_tree() {
    let tree = std::env::temp_dir().join(format!("osfact-tidy-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tree);
    std::fs::create_dir_all(tree.join("etc")).unwrap();
    std::fs::create_dir_all(tree.join("var/log")).unwrap();
    std::fs::write(tree.join("etc/machine-id"), "0123\n").unwrap();
    std::fs::write(tree.join("etc/passwd-"), "x").unwrap();
    std::fs::write(tree.join("var/log/apk.log"), "x").unwrap();
    osfact::after_scripts::remove_leftovers(&tree, &["var/log/apk.log"]).unwrap();
    let done = osfact::after_scripts::empty_per_machine(
        &tree,
        &["etc/machine-id".to_string(), "etc/not-there".to_string()],
    )
    .unwrap();
    assert_eq!(done, ["etc/machine-id"]);
    assert_eq!(
        std::fs::read_to_string(tree.join("etc/machine-id")).unwrap(),
        ""
    );
    assert!(!tree.join("etc/passwd-").exists() && !tree.join("var/log/apk.log").exists());
    let out = osfact::after_scripts::empty_per_machine(&tree, &["../outside".to_string()]);
    assert!(out.unwrap_err().contains("../outside"));
    let _ = std::fs::remove_dir_all(&tree);
}

#[test]
fn the_tree_command_refuses_to_run_as_the_host_own_user() {
    // a test process is not in the build's namespace: its uid map is the host's (research osfact-install-scripts-under-qemu)
    let e = osfact::namespace::require_own().unwrap_err();
    assert!(e.contains("user namespace"), "{e}");
}
