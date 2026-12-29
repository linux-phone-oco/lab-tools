//! The proof (first half) of item osfact-root-deb: a distro profile whose package format is deb becomes a rootless root
//! tree by mmdebstrap, run in a tool folder of its own as the root of the build's user namespace, and the same rootfs
//! steps follow (tidy, tar, ext4, built twice and compared). The second half - a real build and its sha256 twice -
//! needs the network: `cargo test -p osfact --test rootfs_deb -- --ignored`. The dated archive and the tool folder are
//! tests/deb_dated_root.rs's.
//!
//! Where each expected value comes from (a check names its source):
//! mmdebstrap's arguments (`--mode=root`, `--variant`, `--architectures`, `--include`, SUITE TARGET SOURCES):
//!   mmdebstrap(1), https://manpages.debian.org/trixie/mmdebstrap/mmdebstrap.1.en.html, read 2026-12-02 (docs source mmdebstrap-manual);
//!   `root` mode "requires CAP_SYS_ADMIN", which the build's user namespace gives its root (rootfs.rs enters it first);
//! the suite, mirror, components, packages and date: distributions/debian/distribution.toml;
//! deb's names for machine kinds (arm64, amd64): Debian policy 5.6.8 (Architecture) and dpkg-architecture(1).

mod common;

use osfact::deb::Deb;
use osfact::distro;
use osfact::pkgformat::PackageFormat;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn profile() -> distro::Profile {
    let text = std::fs::read_to_string(common::distribution_file("debian")).expect("distribution");
    distro::read(&text).expect("profile")
}

#[test]
fn the_deb_install_is_one_mmdebstrap_run_as_root_of_the_namespace() {
    let p = profile();
    let tools = Deb.tools(Path::new("/w"));
    let cmd = common::installer_command(&Deb, &p, &tools, "/t", "aarch64");
    // a root of another machine kind than the host's also skips mmdebstrap's arch-test (mmdebstrap(1))
    let skip = if std::env::consts::ARCH == "aarch64" {
        ""
    } else {
        "--skip=check/qemu "
    };
    assert_eq!(
        cmd.join(" "),
        format!(
            "mmdebstrap --mode=root --variant=minbase --keyring=/srv/keys --architectures=arm64 {skip}\
             --include=systemd-sysv,udev,kmod,openssh-server,e2fsprogs trixie /srv/tree \
             deb [check-valid-until=no] copy:///srv/mirror/0 trixie main non-free-firmware \
             deb [check-valid-until=no] copy:///srv/mirror/1 trixie-updates main non-free-firmware \
             deb [check-valid-until=no] copy:///srv/mirror/2 trixie-security main non-free-firmware"
        )
    );
    assert_eq!(
        common::installer_command(&Deb, &p, &tools, "/t", "x86_64")
            .iter()
            .find(|a| a.starts_with("--architectures")),
        Some(&"--architectures=amd64".to_string())
    );
}

#[test]
fn a_machine_kind_deb_has_no_name_for_is_refused_by_its_name() {
    let e = osfact::deb::architecture("sparc9").unwrap_err();
    assert!(e.contains("sparc9"), "{e}");
}

#[test]
fn the_build_records_deb_leaves_are_removed() {
    // source: the files dpkg and apt write into a fresh root (dpkg(1) --log, apt.conf(5) Dir::Log; ldconfig's aux-cache)
    for want in [
        "var/log/dpkg.log",
        "var/log/alternatives.log",
        "var/log/apt/history.log",
        "var/log/apt/term.log",
        "var/cache/ldconfig/aux-cache",
    ] {
        assert!(Deb.build_records().contains(&want), "{want}");
    }
}

fn scratch(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!("osfact-{name}-{}", std::process::id()))
}

fn dry_run(out: &Path) -> Output {
    Command::new(env!("CARGO_BIN_EXE_osfact"))
        .args(["rootfs", "now", "--dry-run", "--distro"])
        .arg(common::distribution_file("debian"))
        .args(["--arch", std::env::consts::ARCH, "--out"])
        .arg(out)
        .output()
        .expect("osfact runs")
}

#[test]
fn a_dry_run_lists_the_mmdebstrap_install_and_the_deb_checks_and_runs_none() {
    let out = scratch("rootfs-deb-dry");
    let run = dry_run(&out);
    assert!(
        run.status.success(),
        "{}",
        String::from_utf8_lossy(&run.stderr)
    );
    let said = String::from_utf8_lossy(&run.stdout);
    for want in [
        "unshare --map-auto --map-root-user --mount",
        "LC_ALL=C TZ=UTC SOURCE_DATE_EPOCH=1767225600 mmdebstrap --mode=root --variant=minbase",
        "trixie",
        "empty the files that name one machine: etc/machine-id",
        // source: CI run 46806743674, diff of the two kept trees - the six ssh_host_* files were the only differing files; sshd-keygen.service (in the wants links of the same trees) makes them at first boot
        "remove the files each machine makes at its first boot: etc/ssh/ssh_host_ecdsa_key",
        "check: the root has etc/os-release, var/lib/dpkg/status",
        "check: the two builds are the same bytes",
    ] {
        assert!(said.contains(want), "the dry run lacks `{want}`:\n{said}");
    }
    assert!(!out.exists(), "a dry run made {}", out.display());
}

/// The real build: needs the network, user namespaces, ar, tar, xz, curl, mke2fs and debugfs on the host, and no apt,
/// dpkg or mmdebstrap. Proof of items osfact-root-deb and osfact-deb-pack-installs-pinned-versions: the root says it is
/// Debian, the date it was taken at and the profile's packages, its own sources name no build folder, and the same
/// sha256 comes out of two builds.
#[test]
#[ignore = "builds for real: needs the network and user namespaces"]
fn a_real_build_leaves_a_debian_root_the_same_bytes_twice() {
    let out = scratch("rootfs-deb-real");
    let _ = std::fs::remove_dir_all(&out);
    let run = Command::new(env!("CARGO_BIN_EXE_osfact"))
        .args(["rootfs", "now", "--distro"])
        .arg(common::distribution_file("debian"))
        .args(["--arch", std::env::consts::ARCH, "--out"])
        .arg(&out)
        .output()
        .expect("osfact runs");
    assert!(
        run.status.success(),
        "{}",
        String::from_utf8_lossy(&run.stderr)
    );
    assert!(String::from_utf8_lossy(&run.stdout).contains("built twice: equal"));
    for (file, want) in [
        // debugfs cat does not follow links: /etc/os-release is a link to ../usr/lib/os-release (os-release(5); CI run 46807935667, which failed on the link)
        ("/usr/lib/os-release", "ID=debian"),
        ("/var/lib/dpkg/status", "Package: openssh-server"),
        ("/usr/share/osfact/packages", "date 20261218T000000Z\n"),
        (
            "/etc/apt/sources.list",
            "deb http://deb.debian.org/debian trixie main non-free-firmware\n",
        ),
    ] {
        assert!(in_image(&out, file).contains(want), "{file}");
    }
    assert!(!in_image(&out, "/etc/apt/sources.list").contains("copy:"));
    starts_devices(&out);
    names_no_machine(&out);
    carries_its_date_as_the_clocks_floor(&out);
}

/// `/usr/lib/clock-epoch`, which systemd starts the clock no earlier than (tests/clock_floor.rs), has the root's
/// `[snapshot] date` as its mtime: `date -u -d 2026-12-18T00:00:00Z +%s` is 1797552000, 0x6b247780, as debugfs(8)
/// `stat` of e2fsprogs 1.47 writes an mtime (run on an image mke2fs made from a tar, 2026-12-24).
fn carries_its_date_as_the_clocks_floor(out: &Path) {
    let said = debugfs(out, "stat /usr/lib/clock-epoch");
    assert!(
        said.lines()
            .any(|l| l.trim_start().starts_with("mtime: 0x6b247780")),
        "{said}"
    );
}

/// The distribution alone, with no part beside it, holds what makes a machine's devices known to its init and loads
/// their modules: udev is a package of its own that a minbase root lacks, and it asks for libkmod2, not for kmod's
/// `modprobe` (docs item osfact-debian-root-has-udev). Not shown here: a start.
fn starts_devices(out: &Path) {
    // the links udev's own package places (its data.tar at 257.13-1~deb13u1): no preset switches them on
    let started = debugfs(out, "ls -p /usr/lib/systemd/system/sysinit.target.wants");
    for unit in ["systemd-udevd.service", "systemd-udev-trigger.service"] {
        assert!(started.contains(&format!("/{unit}/")), "{unit}: {started}");
    }
    // modprobe is a link to kmod
    for (folder, program) in [("/usr/sbin", "modprobe"), ("/usr/bin", "kmod")] {
        let held = debugfs(out, &format!("ls -p {folder}"));
        assert!(
            held.contains(&format!("/{program}/")),
            "{folder}/{program}: {held}"
        );
    }
}

/// openssh-server's postinst makes host keys for the machine it runs on, and the install a machine id: the root holds
/// neither, so each device makes its own at its first boot (`made_at_first_boot`, `per_machine`).
fn names_no_machine(out: &Path) {
    let ssh = debugfs(out, "ls -p /etc/ssh");
    assert!(
        ssh.contains("/sshd_config/") && !ssh.contains("ssh_host_"),
        "{ssh}"
    );
    // the inode's own size, on the line that says its owner; a file that is not there has none
    let id = debugfs(out, "stat /etc/machine-id");
    assert!(
        id.lines()
            .any(|l| l.starts_with("User:") && l.trim_end().ends_with("Size: 0")),
        "{id}"
    );
}

fn in_image(out: &Path, file: &str) -> String {
    debugfs(out, &format!("cat {file}"))
}

fn debugfs(out: &Path, request: &str) -> String {
    let said = Command::new("debugfs")
        .args(["-R", request])
        .arg(out.join("rootfs.img"))
        .output()
        .expect("debugfs runs");
    String::from_utf8_lossy(&said.stdout).into_owned()
}

#[test]
fn what_the_deb_adapter_cannot_do_is_refused_by_name() {
    // source: the adapter's own refusals (src/deb.rs); the profile is the shipped distribution file
    let host = std::env::consts::ARCH;
    let other = if host == "aarch64" {
        "x86_64"
    } else {
        "aarch64"
    };
    let p = profile();
    assert_eq!(
        Deb.fetches(&p, host, host).unwrap().len(),
        22,
        "the keyring and the tool folder"
    );
    // a profile with no emulator for the other machine kind: refused naming both
    let mut bare = profile();
    bare.emulator.clear();
    let e = Deb
        .fetches(&bare, host, other)
        .err()
        .expect("foreign refused");
    assert!(e.contains(other) && e.contains("emulator"), "{e}");
    let e = Deb
        .fetches(&p, host, "sparc9")
        .err()
        .expect("unknown refused");
    assert!(e.contains("sparc9"), "{e}");
}

// The foreign machine kind (walleye is aarch64, the lab host x86_64): the emulator of the scripts is a .deb.
// Where each expected value comes from: the package, its pool path, its version and sha256 are the stanza of
//   https://deb.debian.org/debian/dists/trixie/main/binary-amd64/Packages.xz for `qemu-user`, read 2026-12-02
//   (Filename: pool/main/q/qemu/qemu-user_10.0.13+ds-0+deb13u1_amd64.deb; Version: 1:10.0.13+ds-0+deb13u1, whose
//   epoch the file name leaves out - Debian policy 5.6.12; SHA256 ca6ede73...e336); that the package is the static
//   emulator and holds usr/bin/qemu-aarch64: `ar x` and `tar -t` of that file, 2026-12-02;
// the unpack: a .deb is an ar archive whose data.tar.* holds the files (deb(5));
// --skip=check/qemu: mmdebstrap(1), "whether the requested architecture can be executed (requires arch-test) using
//   qemu binfmt_misc support ... can be disabled using --skip=check/qemu" - the namespace's own registration (flag F)
//   is what runs the foreign programs, and it is made after the host's check could look.

#[test]
fn a_foreign_root_fetches_the_emulator_deb_from_the_pool_and_unpacks_it_as_a_deb() {
    let p = profile();
    let got = Deb.fetches(&p, "x86_64", "aarch64").expect("fetches");
    assert_eq!(
        got.len(),
        23,
        "the keyring, the emulator and the tool folder"
    );
    let f = &got[1];
    assert_eq!(f.package, "qemu-user");
    assert_eq!(f.file, "qemu-user_10.0.13+ds-0+deb13u1_amd64.deb");
    // from the tools' dated archive, where the pinned file stays
    assert_eq!(
        f.url,
        "https://snapshot.debian.org/archive/debian/20261218T000000Z/pool/main/q/qemu/qemu-user_10.0.13+ds-0+deb13u1_amd64.deb"
    );
    assert_eq!(f.into, "emulator");
    assert_eq!(f.archive, osfact::pkgformat::Archive::Deb);
    assert_eq!(
        f.only.as_deref(),
        Some("usr/bin/qemu-aarch64"),
        "only the emulator program is unpacked"
    );
    assert_eq!(
        p.pinned("qemu-user").expect("pinned").sha256,
        "ca6ede739327a20ae5a3498230c8a3a9a072c586e131bc6bcc1201eb1725e336"
    );
}

#[test]
fn a_native_root_fetches_no_emulator_and_a_foreign_one_skips_the_hosts_qemu_check() {
    let p = profile();
    assert!(
        Deb.fetches(&p, "x86_64", "x86_64")
            .unwrap()
            .iter()
            .all(|f| f.package != "qemu-user"),
        "a native root needs no emulator"
    );
    let tools = Deb.tools(Path::new("/w"));
    let foreign = common::installer_command(&Deb, &p, &tools, "/t", "aarch64");
    assert!(
        foreign.contains(&"--skip=check/qemu".to_string()),
        "{foreign:?}"
    );
    let native = common::installer_command(&Deb, &p, &tools, "/t", std::env::consts::ARCH);
    assert!(
        !native.iter().any(|a| a.starts_with("--skip")),
        "{native:?}"
    );
}

#[test]
fn a_dry_run_of_a_foreign_deb_root_downloads_unpacks_and_registers_the_emulator() {
    let out = scratch("rootfs-deb-foreign-dry");
    let run = Command::new(env!("CARGO_BIN_EXE_osfact"))
        .args(["rootfs", "now", "--dry-run", "--distro"])
        .arg(common::distribution_file("debian"))
        .args(["--arch", "aarch64", "--out"])
        .arg(&out)
        .output()
        .expect("osfact runs");
    let said = String::from_utf8_lossy(&run.stdout);
    assert!(
        run.status.success(),
        "{said}{}",
        String::from_utf8_lossy(&run.stderr)
    );
    for want in [
        "pool/main/q/qemu/qemu-user_10.0.13+ds-0+deb13u1_amd64.deb",
        "qemu-user_10.0.13+ds-0+deb13u1_amd64.deb sha256 is ca6ede739327a20ae5a3498230c8a3a9a072c586e131bc6bcc1201eb1725e336",
        "ar x ",
        "data.tar.xz",
        "./usr/bin/qemu-aarch64",
        "register",
        "--architectures=arm64",
        "--skip=check/qemu",
    ] {
        assert!(said.contains(want), "the dry run lacks `{want}`:\n{said}");
    }
}

/// The real foreign build (item osfact-root-deb, the walleye machine kind on any host), with named packages of another
/// suite: mmdebstrap's second stage runs the arm64 packages' scripts under the pinned emulator registered in the
/// build's namespace (Linux 6.7 or later); forky is forbidden but for the four names, at the same date, and the root
/// keeps the preferences that say so. The versions say where each came from: forky's four at the versions forky held
/// at 20261218T000000Z (its Packages of that date), libc6 the release's 2.41, not forky's 2.43. CI job osfact-deb.
#[test]
#[ignore = "builds for real: needs the network, user namespaces and binfmt_misc in them"]
fn a_real_aarch64_build_runs_the_scripts_under_the_emulator_and_is_the_same_bytes_twice() {
    let out = scratch("rootfs-deb-real-aarch64");
    let _ = std::fs::remove_dir_all(&out);
    let distro = scratch("rootfs-deb-forky.toml");
    std::fs::write(
        &distro,
        with_names(&["rmtfs", "tqftpserv", "iio-sensor-proxy"])
            + "\n[[from_suite]]\nsuite = \"forky\"\ncomponents = [\"main\"]\nonly = [\"rmtfs\", \"tqftpserv\", \"iio-sensor-proxy\", \"libssc2\"]\n",
    )
    .expect("the distribution with forky's packages");
    let run = rootfs_now(&distro, "aarch64", &out);
    let _ = std::fs::remove_file(&distro);
    assert!(
        run.status.success(),
        "{}",
        String::from_utf8_lossy(&run.stderr)
    );
    assert!(String::from_utf8_lossy(&run.stdout).contains("built twice: equal"));
    let held = in_image(&out, "/usr/share/osfact/packages");
    for version in [
        "package rmtfs 1.3-1\n",
        "package tqftpserv 1.3-1\n",
        "package iio-sensor-proxy 3.9-1\n",
        "package libssc2 0.4.4-2.1\n",
        "package libc6 2.41-",
        "package openssh-server ",
    ] {
        assert!(held.contains(version), "{version}: {held}");
    }
    assert!(
        in_image(&out, "/var/lib/dpkg/status").contains("Architecture: arm64"),
        "the packages are arm64"
    );
    assert!(in_image(&out, "/etc/apt/preferences.d/osfact-suites").contains("Pin-Priority: -1"));
    names_no_machine(&out);
}

/// The real build (item osfact-systemd-part-names-a-timer), on a service a timer carries that the archive itself has:
/// util-linux's fstrim.service has no `[Install]`, fstrim.timer is `WantedBy=timers.target`
/// (packages.debian.org/trixie/amd64/util-linux/filelist and systemd.unit(5)). A part's `fstrim` stops the build before
/// an image is written; the distribution naming the timer for it builds a root that `verify --root` passes. Not shown
/// here: that the build's own preset switched the timer on, where the package's script did too
/// (tests/systemd_timer_unit.rs shows it).
#[test]
#[ignore = "builds for real: needs the network and user namespaces"]
fn a_real_build_stops_on_a_unit_with_no_install_and_switches_on_the_timer_named_for_it() {
    let dir = scratch("rootfs-deb-timer");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("parts")).expect("the device's parts");
    std::fs::write(
        dir.join("parts/trim.toml"),
        "for = \"trimming the file system\"\npackages = [\"util-linux\"]\nservices = [\"fstrim\"]\n",
    )
    .expect("the part");
    let device = dir.join("device.toml");
    std::fs::write(
        &device,
        format!(
            "[device]\ncodename = \"lab-phone\"\narch = \"{}\"\n",
            std::env::consts::ARCH
        ),
    )
    .expect("the declaration");
    let device = device.to_str().expect("a UTF-8 path");
    let osfact = |verb: &[&str], distro: &Path, more: &[&str], at: &Path| {
        Command::new(env!("CARGO_BIN_EXE_osfact"))
            .args(verb)
            .args(["--device", device, "--with", "trim", "--distro"])
            .arg(distro)
            .args(more)
            .arg(at)
            .output()
            .expect("osfact runs")
    };
    let said = |out: &Output| {
        format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        )
    };

    let shipped = common::distribution_file("debian");
    let out = dir.join("refused");
    let run = osfact(&["rootfs", "now"], &shipped, &["--out"], &out);
    let all = said(&run);
    assert!(!run.status.success(), "{all}");
    for want in [
        "fstrim.service says 'static'",
        "[Install]",
        "[names.services]",
    ] {
        assert!(all.contains(want), "{want}: {all}");
    }
    assert!(!out.join("rootfs.img").exists(), "no image is written");

    let named = dir.join("distribution.toml");
    let text = std::fs::read_to_string(&shipped).expect("distribution");
    let with = text.replacen(
        "[names.services]\n",
        "[names.services]\nfstrim = \"fstrim.timer\"\n",
        1,
    );
    assert_ne!(with, text, "the table was found");
    std::fs::write(&named, with).expect("the distribution naming the timer");
    let out = dir.join("built");
    let run = osfact(&["rootfs", "now"], &named, &["--out"], &out);
    assert!(run.status.success(), "{}", said(&run));
    let run = osfact(
        &["verify"],
        &named,
        &["--root"],
        &osfact::rootfs::root_tar(&out),
    );
    let all = said(&run);
    assert!(run.status.success(), "{all}");
    assert!(all.contains("pass root-service fstrim.timer "), "{all}");
}

/// The shipped distribution file with NAMES among its packages.
fn with_names(names: &[&str]) -> String {
    let shipped =
        std::fs::read_to_string(common::distribution_file("debian")).expect("distribution");
    let names: String = names.iter().map(|n| format!(", \"{n}\"")).collect();
    let with = shipped.replacen("\"e2fsprogs\"]", &format!("\"e2fsprogs\"{names}]"), 1);
    assert_ne!(with, shipped, "the package list was found");
    with
}

fn rootfs_now(distro: &Path, arch: &str, out: &Path) -> Output {
    Command::new(env!("CARGO_BIN_EXE_osfact"))
        .args(["rootfs", "now", "--distro"])
        .arg(distro)
        .args(["--arch", arch, "--out"])
        .arg(out)
        .output()
        .expect("osfact runs")
}

/// The host's programs without its systemctl, and with SYSTEMCTL (a script) in its place where one is given: what the
/// PATH of a packing machine with another systemd, or with none, holds.
fn host_programs(dir: &Path, systemctl: Option<&str>) -> PathBuf {
    use std::os::unix::fs::{symlink, PermissionsExt};
    let programs = dir.join("bin");
    std::fs::create_dir_all(&programs).expect("the folder");
    let path = std::env::var_os("PATH").expect("a PATH");
    for folder in std::env::split_paths(&path).filter(|folder| folder.is_dir()) {
        for program in std::fs::read_dir(&folder).expect("a folder of programs") {
            let name = program.expect("a program").file_name();
            // the first of a name is the one PATH finds
            if name != "systemctl" && std::fs::symlink_metadata(programs.join(&name)).is_err() {
                symlink(folder.join(&name), programs.join(&name)).expect("a link to it");
            }
        }
    }
    if let Some(text) = systemctl {
        let at = programs.join("systemctl");
        std::fs::write(&at, text).expect("the host's systemctl");
        std::fs::set_permissions(&at, PermissionsExt::from_mode(0o755)).expect("its mode");
    }
    programs
}

// Item osfact-enables-units-with-the-roots-own-systemctl: grig's systemd went from 262 to 263 on 2026-12-29 and
// walleye's root lost etc/systemd/system/multi-user.target.wants/rmtfs.service, a unit its package also wants by a link
// under usr/lib: 263 leaves such a unit as it is, trixie's 257 links it. Which links a root has is its own systemctl's
// word (Debian 13: systemd 257), so the packing machine's, whichever it is or none, is never asked. The unit is this
// test's own, wanted from usr/lib as rmtfs is; no package's script switches it on.
#[test]
#[ignore = "builds for real, three times: needs the network and user namespaces"]
fn a_real_build_has_the_same_unit_links_whatever_systemctl_the_host_has() {
    let dir = scratch("rootfs-deb-hosts");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("the test's folder");
    let shipped =
        std::fs::read_to_string(common::distribution_file("debian")).expect("distribution");
    let distro = dir.join("distribution.toml");
    std::fs::write(
        &distro,
        format!(
            "{shipped}\n[[enable]]\npath = \"usr/lib/systemd/system/multi-user.target.wants/wanted.service\"\ntarget = \"/usr/lib/systemd/system/wanted.service\"\n\n[[file]]\npath = \"usr/lib/systemd/system/wanted.service\"\ncontent = \"[Service]\\nExecStart=/bin/true\\n\\n[Install]\\nWantedBy=multi-user.target\\n\"\n\n[[file]]\npath = \"{}\"\ncontent = \"enable wanted.service\\n\"\n",
            osfact::initsys::PRESET_FILE
        ),
    )
    .expect("the distribution with the unit");
    let called = dir.join("called");
    // says a unit is on and makes no link
    let lying = format!(
        "#!/bin/sh\necho \"$*\" >> '{}'\necho enabled\n",
        called.display()
    );
    let packed_on = |host: &str, systemctl: Option<&str>, distro: &Path| {
        let out = dir.join(host).join("out");
        let run = Command::new(env!("CARGO_BIN_EXE_osfact"))
            .args(["rootfs", "now", "--distro"])
            .arg(distro)
            .args(["--arch", std::env::consts::ARCH, "--out"])
            .arg(&out)
            .env("PATH", host_programs(&dir.join(host), systemctl))
            .output()
            .expect("osfact runs");
        (out, run)
    };
    let links = [("lying", Some(lying.as_str())), ("none", None)].map(|(host, systemctl)| {
        let (out, run) = packed_on(host, systemctl, &distro);
        assert!(
            run.status.success(),
            "{host}: {}",
            String::from_utf8_lossy(&run.stderr)
        );
        let listed = Command::new("tar")
            .arg("-tvf")
            .arg(osfact::rootfs::root_tar(&out))
            .output()
            .expect("tar runs");
        assert!(listed.status.success(), "{listed:?}");
        String::from_utf8_lossy(&listed.stdout)
            .lines()
            .filter(|line| line.contains("systemd/system") && line.contains(" -> "))
            .map(|line| format!("{line}\n"))
            .collect::<String>()
    });
    let made = "etc/systemd/system/multi-user.target.wants/wanted.service -> /usr/lib/systemd/system/wanted.service\n";
    assert!(links[0].contains(made), "{}", links[0]);
    assert_eq!(links[0], links[1], "a host with one and a host with none");

    // where the root's own fails, the build does: the host's is no way out
    let broken = dir.join("broken.toml");
    let text = std::fs::read_to_string(&distro).expect("the distribution");
    std::fs::write(
        &broken,
        format!("{text}\n[[file]]\npath = \"usr/bin/systemctl\"\nmode = 0o755\ncontent = \"#!/bin/sh\\necho broken here >&2\\nexit 1\\n\"\n"),
    )
    .expect("the distribution with a broken systemctl");
    let (out, run) = packed_on("broken", Some(&lying), &broken);
    let said = String::from_utf8_lossy(&run.stderr);
    assert!(!run.status.success(), "{said}");
    assert!(
        said.contains("systemctl --root=/ preset") && said.contains("broken here"),
        "{said}"
    );
    assert!(!out.join("rootfs.img").exists(), "no image is written");
    assert!(
        !called.exists(),
        "the host's was run: {}",
        std::fs::read_to_string(&called).unwrap_or_default()
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// A build that fails says why and leaves no folder of the namespace's ids: the caller removes its OUT.
#[test]
#[ignore = "builds the tool folder for real: needs the network and user namespaces"]
fn a_real_build_that_fails_leaves_nothing_its_caller_cannot_remove() {
    let out = scratch("rootfs-deb-real-failed");
    let _ = std::fs::remove_dir_all(&out);
    let distro = scratch("rootfs-deb-failed.toml");
    std::fs::write(&distro, with_names(&["no-such-package-of-osfact"])).expect("written");
    let run = rootfs_now(&distro, std::env::consts::ARCH, &out);
    let _ = std::fs::remove_file(&distro);
    let said = String::from_utf8_lossy(&run.stderr);
    assert!(
        !run.status.success() && said.contains("no source gives no-such-package-of-osfact"),
        "{said}"
    );
    for left in ["work/tool-root", "work/tree-1"] {
        assert!(!out.join(left).exists(), "{left} is left");
    }
    std::fs::remove_dir_all(&out).expect("the caller removes its OUT");
}

/// A deb pack made again from its own packages file and kept folder, every address refused: the same root. The device
/// is google-walleye's declaration with no parts beside it.
#[test]
#[ignore = "builds for real: the first pack needs the network; user namespaces, binfmt_misc, mke2fs, gzip"]
fn a_real_pack_from_a_kept_folder_is_the_same_bytes_with_no_network() {
    let dir = common::packing::scratch("deb-kept-real");
    let device = dir.join("device.toml");
    std::fs::copy(common::packing::device(), &device).expect("the declaration alone");
    let built = common::packing::built(&dir);
    let pack = |out: &str, extra: &[&std::ffi::OsStr], proxy: Option<&str>| {
        let mut command = Command::new(env!("CARGO_BIN_EXE_osfact"));
        command
            .args(["pack", "now", "--device"])
            .arg(&device)
            .arg("--distro")
            .arg(common::distribution_file("debian"))
            .arg("--built")
            .arg(&built)
            .arg("--out")
            .arg(dir.join(out))
            .args(extra);
        if let Some(proxy) = proxy {
            command.env("https_proxy", proxy).env("http_proxy", proxy);
        }
        let run = command.output().expect("osfact runs");
        assert!(
            run.status.success(),
            "{}",
            String::from_utf8_lossy(&run.stderr)
        );
        common::packing::pack_folder(&run)
    };
    let first = pack("one", &[], None);
    let (packages, folder) = (first.join("packages"), first.join("kept"));
    let second = pack(
        "two",
        &[
            "--pins".as_ref(),
            packages.as_os_str(),
            "--kept".as_ref(),
            folder.as_os_str(),
        ],
        // a proxy that answers nothing: whatever asked for a file would fail
        Some("http://127.0.0.1:9"),
    );
    // the folders are named by the content: the same images, the same name
    assert_eq!(second.file_name(), first.file_name());
    for image in ["rootfs.img", "root.tar.gz", "packages"] {
        assert_eq!(
            common::packing::sha256(&first.join(image)),
            common::packing::sha256(&second.join(image)),
            "{image}"
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
}

// Item osfact-systemd-root-first-boot-applies-presets: after the profile's files are written, the build applies the
// image's own preset to the units it names (systemctl(1): `--root`, `preset`, `--preset-mode=enable-only`), since the
// root's empty machine id makes its boot no first boot (machine-id(5)). The preset file is the one composing writes
// (src/compose.rs, `preset_file`); a profile without it - the shipped distribution alone - gets no such step.
#[test]
fn a_dry_run_applies_the_images_preset_to_its_units_after_writing_it() {
    let out = scratch("rootfs-deb-preset");
    let said = String::from_utf8(dry_run(&out).stdout).expect("UTF-8");
    assert!(!said.contains("systemctl"), "no preset, no step:\n{said}");

    let composed = scratch("rootfs-deb-preset.toml");
    let shipped =
        std::fs::read_to_string(common::distribution_file("debian")).expect("distribution");
    std::fs::write(
        &composed,
        format!(
            "{shipped}\n[[file]]\npath = \"{}\"\ncontent = \"enable ModemManager.service\\nenable rmtfs.service\\n\"\n",
            osfact::initsys::PRESET_FILE
        ),
    )
    .expect("the composed profile");
    let run = Command::new(env!("CARGO_BIN_EXE_osfact"))
        .args(["rootfs", "now", "--dry-run", "--distro"])
        .arg(&composed)
        .args(["--arch", std::env::consts::ARCH, "--out"])
        .arg(&out)
        .output()
        .expect("osfact runs");
    std::fs::remove_file(&composed).expect("the composed profile goes");
    assert!(
        run.status.success(),
        "{}",
        String::from_utf8_lossy(&run.stderr)
    );
    let said = String::from_utf8(run.stdout).expect("UTF-8");
    let written = said
        .find(&format!("write {}", osfact::initsys::PRESET_FILE))
        .expect("the preset file is written");
    let applied = said
        .find("preset --preset-mode=enable-only ModemManager.service rmtfs.service")
        .unwrap_or_else(|| panic!("the preset is not applied:\n{said}"));
    assert!(written < applied, "applied before it is written:\n{said}");
    assert!(
        said[applied..].contains("check: the root has"),
        "the checks follow:\n{said}"
    );
    let line = said[..applied].lines().last().expect("the command's start");
    assert!(
        line.starts_with("chroot ")
            && line.contains("/work/tree-1 /usr/bin/env -i ")
            && line.trim_end().ends_with(" systemctl --root=/"),
        "the first build's tree's own systemctl: {line}"
    );
    let hosts = said.lines().find(|line| line.starts_with("systemctl"));
    assert_eq!(hosts, None, "the host's is never run");
}

// An init osfact has no adapter for is refused when the profile is read, before any install (the root build asks the
// init's adapter what to run). Source: src/initsys.rs, `INITS` and `for_init`.
#[test]
fn a_profile_whose_init_osfact_does_not_know_is_refused_when_read() {
    let shipped =
        std::fs::read_to_string(common::distribution_file("debian")).expect("distribution");
    let other = shipped.replace("init = \"systemd\"", "init = \"runit\"");
    assert_ne!(other, shipped);
    let Err(e) = distro::read(&other) else {
        panic!("a profile with an unknown init was read")
    };
    assert!(
        e.contains("osfact refuses this distro profile")
            && e.contains("'runit'")
            && e.contains("openrc, systemd"),
        "{e}"
    );
}
