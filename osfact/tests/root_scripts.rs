// SPDX-License-Identifier: MIT OR Apache-2.0
//! The failing test of item osfact-scripts-in-user-namespace (decision
//! 2026-11-30-osfact-runs-package-scripts-under-qemu-user-in-a-user-namespace): a root built for another machine kind
//! gets what its packages' install scripts make - users, groups, owners, links - because the scripts run, under
//! qemu-user, in a user namespace of the build with its own binfmt_misc; and it is still the same bytes twice.
//! It failed until osfact ran the scripts (seen failing 2026-11-30: the profile's [[emulator]] was refused).
//!
//! Where each expected value comes from: the scripts of Alpine v3.24 read from lib/apk/db/scripts.tar.gz of a root
//! built that way by hand on the lab host, 2026-11-30 (docs research osfact-install-scripts-under-qemu, its material):
//! dbus-1.16.2-r2.pre-install `adduser -S ... messagebus`; dnsmasq-2.92_p2-r0.pre-install `adduser -S ... dnsmasq`;
//! busybox-1.37.0-r31.post-install `busybox --install -s` and `adduser -S ... klogd`;
//! alpine-baselayout-3.7.2-r1 pre-install `addgroup -S -g 42 shadow`, post-install `chown root:shadow etc/shadow`;
//! dbus post-install `dbus-uuidgen --ensure=/etc/machine-id` (a per-machine id: the distribution's per_machine removes it).
//! The setuid helper /usr/libexec/dbus-daemon-launch-helper is 4750 root:messagebus in that root (find -printf).
//! Needs the network, unshare with a subordinate id range (newuidmap), Linux 6.7 or later (binfmt_misc in a user
//! namespace), e2fsprogs' debugfs and sha256sum:
//!     cargo test -p osfact --test root_scripts -- --ignored

use std::path::{Path, PathBuf};
use std::process::Command;

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

/// What `debugfs` reads of one file inside an ext4 image, without mounting it.
fn file_in_image(img: &Path, file: &str) -> String {
    let out = Command::new("debugfs")
        .args(["-R", &format!("cat {file}")])
        .arg(img)
        .output()
        .expect("debugfs runs");
    assert!(out.status.success(), "debugfs on {}", img.display());
    String::from_utf8_lossy(&out.stdout).into_owned()
}

/// What `debugfs stat` says of one path inside an ext4 image.
fn stat_in_image(img: &Path, file: &str) -> String {
    let out = Command::new("debugfs")
        .args(["-R", &format!("stat {file}")])
        .arg(img)
        .output()
        .expect("debugfs runs");
    String::from_utf8_lossy(&out.stdout).into_owned()
}

/// The numeric id of NAME in a passwd or group file's text (its third field), naming the file when it lacks it.
fn id_of(text: &str, name: &str, file: &str) -> String {
    text.lines()
        .find(|l| l.split(':').next() == Some(name))
        .and_then(|l| l.split(':').nth(2))
        .unwrap_or_else(|| {
            panic!("{file} has no {name}: the install script that adds it did not run\n{text}")
        })
        .to_string()
}

#[test]
#[ignore = "builds for real: needs the network, unshare with subordinate ids, Linux >= 6.7, debugfs"]
fn a_foreign_root_gets_what_its_packages_scripts_make_and_is_the_same_twice() {
    let out = std::env::temp_dir().join(format!("osfact-root-scripts-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&out);
    let run = Command::new(env!("CARGO_BIN_EXE_osfact"))
        .args(["rootfs", "now", "--distro"])
        .arg(fixtures().join("distros/alpine-scripts.toml"))
        .args(["--arch", "aarch64", "--out"])
        .arg(&out)
        .output()
        .expect("osfact runs");
    let said = String::from_utf8_lossy(&run.stdout);
    assert!(
        run.status.success(),
        "osfact rootfs now failed: {}\n{said}",
        String::from_utf8_lossy(&run.stderr)
    );
    let img = out.join("rootfs.img");

    // users and groups the scripts add: dbus's messagebus (google-walleye-lab #1534), dnsmasq's, busybox's klogd
    let passwd = file_in_image(&img, "/etc/passwd");
    let group = file_in_image(&img, "/etc/group");
    for user in ["messagebus", "dnsmasq", "klogd"] {
        id_of(&passwd, user, "/etc/passwd");
        id_of(&group, user, "/etc/group");
    }
    assert_eq!(id_of(&group, "shadow", "/etc/group"), "42");

    // owners a script sets, which no package database records: kept into the image
    let shadow = stat_in_image(&img, "/etc/shadow");
    assert!(
        shadow.contains("Group:    42"),
        "/etc/shadow is not root:shadow: {shadow}"
    );
    let helper = stat_in_image(&img, "/usr/libexec/dbus-daemon-launch-helper");
    // debugfs prints the id right-aligned in five columns (captured 2026-11-30: `Group:   102`)
    let messagebus = id_of(&group, "messagebus", "/etc/group");
    assert!(
        helper.contains("Mode:  04750") && helper.contains(&format!("Group: {messagebus:>5}")),
        "the launch helper is not 4750 root:messagebus ({messagebus}): {helper}"
    );

    // busybox's links, made by its own script (no [[link_list]] in the profile)
    let init = stat_in_image(&img, "/sbin/init");
    assert!(
        init.contains("Type: symlink") && init.contains("/bin/busybox"),
        "/sbin/init: {init}"
    );

    // the machine's own id is made at its first boot, never baked into every image; absent, not empty (an empty file fails dbus)
    let id = stat_in_image(&img, "/etc/machine-id");
    // the measuring path is shown on a known file first: debugfs prints a missing path to stderr, so stdout is empty
    assert!(
        stat_in_image(&img, "/etc/passwd").contains("Type: regular"),
        "debugfs stat does not show a file that is there"
    );
    assert!(
        !id.contains("Type:"),
        "/etc/machine-id is in the image (absent, so dbus-uuidgen --ensure makes it): {id}"
    );

    assert!(
        said.lines().any(|l| l == "built twice: equal"),
        "the two builds are not said equal:\n{said}"
    );
    let _ = std::fs::remove_dir_all(&out);
}
