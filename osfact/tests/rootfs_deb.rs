// SPDX-License-Identifier: MIT OR Apache-2.0
//! The proof (first half) of item osfact-root-deb: a distro profile whose package format is deb becomes a rootless root
//! tree by mmdebstrap, run as the root of the build's user namespace, and the same rootfs steps follow (tidy, tar, ext4,
//! built twice and compared). The second half - a real build and its sha256 twice - needs mmdebstrap, apt, dpkg and
//! the network: `cargo test -p osfact --test rootfs_deb -- --ignored`.
//!
//! Where each expected value comes from (a check names its source):
//! mmdebstrap's arguments (`--mode=root`, `--variant`, `--architectures`, `--components`, `--include`, SUITE TARGET MIRROR):
//!   mmdebstrap(1), https://manpages.debian.org/trixie/mmdebstrap/mmdebstrap.1.en.html, read 2026-12-02 (docs source mmdebstrap-manual);
//!   `root` mode "requires CAP_SYS_ADMIN", which the build's user namespace gives its root (rootfs.rs enters it first);
//! the suite, mirror, components and packages: distributions/debian/distribution.toml;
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
    let cmd = common::install_command(&Deb, &p, &tools, "/t", "aarch64");
    // a root of another machine kind than the host's also skips mmdebstrap's arch-test (mmdebstrap(1))
    let skip = if std::env::consts::ARCH == "aarch64" {
        ""
    } else {
        "--skip=check/qemu "
    };
    assert_eq!(
        cmd.join(" "),
        format!(
            "mmdebstrap --mode=root --variant=minbase --keyring=/w/keys-pkg/etc/apt/trusted.gpg.d --architectures=arm64 {skip}\
             --components=main,non-free-firmware \
             --include=systemd-sysv,openssh-server,e2fsprogs trixie /t https://deb.debian.org/debian"
        )
    );
    assert_eq!(
        common::install_command(&Deb, &p, &tools, "/t", "x86_64")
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
        "SOURCE_DATE_EPOCH=1767225600 TZ=UTC LC_ALL=C mmdebstrap --mode=root --variant=minbase",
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

/// The real build: needs mmdebstrap, apt, dpkg and tar on the host, its keyring package (pinned, fetched),
/// the network, mke2fs and debugfs. Proof of item osfact-root-deb: the root says it is Debian, its dpkg status lists
/// the profile's packages, and the same sha256 comes out of two builds.
#[test]
#[ignore = "needs mmdebstrap, apt, dpkg and the network on the host"]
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
    ] {
        let said = Command::new("debugfs")
            .args(["-R", &format!("cat {file}")])
            .arg(out.join("rootfs.img"))
            .output()
            .expect("debugfs runs");
        assert!(
            String::from_utf8_lossy(&said.stdout).contains(want),
            "{file}"
        );
    }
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
        1,
        "only the keyring"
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
    assert_eq!(got.len(), 2, "the keyring and the emulator");
    let f = &got[1];
    assert_eq!(f.package, "qemu-user");
    assert_eq!(f.file, "qemu-user_10.0.13+ds-0+deb13u1_amd64.deb");
    assert_eq!(
        f.url,
        "https://deb.debian.org/debian/pool/main/q/qemu/qemu-user_10.0.13+ds-0+deb13u1_amd64.deb"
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
fn a_native_root_fetches_only_the_keyring_and_a_foreign_one_skips_the_hosts_qemu_check() {
    let p = profile();
    assert_eq!(
        Deb.fetches(&p, "x86_64", "x86_64").unwrap().len(),
        1,
        "a native root fetches the keyring only"
    );
    let tools = Deb.tools(Path::new("/w"));
    let foreign = common::install_command(&Deb, &p, &tools, "/t", "aarch64");
    assert!(
        foreign.contains(&"--skip=check/qemu".to_string()),
        "{foreign:?}"
    );
    let native = common::install_command(&Deb, &p, &tools, "/t", std::env::consts::ARCH);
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

/// The real foreign build (item osfact-root-deb, the walleye machine kind on any host): mmdebstrap's second stage runs
/// the arm64 packages' scripts under the pinned emulator registered in the build's namespace. Needs what the native
/// real build needs and a kernel whose namespaces mount binfmt_misc (Linux 6.7 or later); CI job osfact-deb.
#[test]
#[ignore = "needs mmdebstrap, apt, dpkg, the network and a kernel with binfmt_misc in namespaces"]
fn a_real_aarch64_build_runs_the_scripts_under_the_emulator_and_is_the_same_bytes_twice() {
    let out = scratch("rootfs-deb-real-aarch64");
    let _ = std::fs::remove_dir_all(&out);
    let run = Command::new(env!("CARGO_BIN_EXE_osfact"))
        .args(["rootfs", "now", "--distro"])
        .arg(common::distribution_file("debian"))
        .args(["--arch", "aarch64", "--out"])
        .arg(&out)
        .output()
        .expect("osfact runs");
    assert!(
        run.status.success(),
        "{}",
        String::from_utf8_lossy(&run.stderr)
    );
    assert!(String::from_utf8_lossy(&run.stdout).contains("built twice: equal"));
    let said = Command::new("debugfs")
        .args(["-R", "cat /var/lib/dpkg/status"])
        .arg(out.join("rootfs.img"))
        .output()
        .expect("debugfs runs");
    let status = String::from_utf8_lossy(&said.stdout);
    assert!(status.contains("Package: openssh-server"), "dpkg status");
    assert!(
        status.contains("Architecture: arm64"),
        "the packages are arm64"
    );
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
        line.trim_end().starts_with("systemctl --root ")
            && line.trim_end().ends_with("/work/tree-1"),
        "the root is the first build's tree: {line}"
    );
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
