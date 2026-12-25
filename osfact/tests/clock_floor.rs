//! Item osfact-image-carries-its-date-as-the-clocks-floor: a root carries its own declared date as the clock's floor.
//! systemd 257 starts the clock no earlier than the newest of its built-in epoch, the mtime of `/usr/lib/clock-epoch`
//! and timesyncd's kept file (systemd v257, src/core/clock-warp.c `clock_apply_epoch`; the path is EPOCH_CLOCK_FILE,
//! src/basic/constants.h). OpenRC reads no file of the image for that on its own: its `swclock` service reads a file it
//! saved at shutdown (openrc 0.55, init.d/swclock.in), and the image switches no such service on. The date is the one
//! the distribution declares (`[snapshot] date`, distributions/debian/distribution.toml). The tar that carries the
//! mtime into the image is tested beside it (src/rootfs.rs); the real build reads it back (tests/rootfs_deb.rs).

mod common;

use std::process::Command;

fn dry_run(distro: &str) -> String {
    let out = std::env::temp_dir().join(format!(
        "osfact-clock-floor-{distro}-{}",
        std::process::id()
    ));
    let run = Command::new(env!("CARGO_BIN_EXE_osfact"))
        .args(["rootfs", "now", "--dry-run", "--distro"])
        .arg(common::distribution_file(distro))
        .args(["--arch", std::env::consts::ARCH, "--out"])
        .arg(&out)
        .output()
        .expect("osfact runs");
    assert!(
        run.status.success(),
        "{}",
        String::from_utf8_lossy(&run.stderr)
    );
    assert!(!out.exists(), "a dry run made {}", out.display());
    String::from_utf8(run.stdout).expect("UTF-8")
}

#[test]
fn a_systemd_root_s_clock_floor_is_dated_with_the_declared_date_after_every_other_time_is_fixed() {
    let said = dry_run("debian");
    let all = said
        .find("-exec touch -h -d @1767225600")
        .unwrap_or_else(|| panic!("every file's time is fixed:\n{said}"));
    let floor = said[all..]
        .lines()
        .find(|l| l.starts_with("touch -d 2026-12-18T00:00:00Z "))
        .unwrap_or_else(|| panic!("the floor is not dated after that:\n{said}"));
    assert!(
        floor.ends_with("/work/tree-1/usr/lib/clock-epoch"),
        "{floor}"
    );
    // the tar is told no time of its own, which would take the floor's date away
    assert!(!said.contains("--mtime"), "{said}");
    assert!(
        said.contains(
            "clock floor: usr/lib/clock-epoch, dated 20261218T000000Z: the clock never starts before it"
        ),
        "{said}"
    );
}

#[test]
fn an_init_that_reads_no_such_file_is_said_as_not_carrying_the_floor() {
    let said = dry_run("alpine");
    assert!(
        said.contains("clock floor: not carried: openrc reads no file of the image as its floor"),
        "{said}"
    );
    assert!(!said.contains("clock-epoch"), "{said}");
}
