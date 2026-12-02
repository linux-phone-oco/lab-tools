// SPDX-License-Identifier: MIT OR Apache-2.0
//! The proof (first half) of item osfact-root-deb: a distro profile whose package format is deb becomes a rootless root
//! tree by mmdebstrap, run as the root of the build's user namespace, and the same rootfs steps follow (tidy, tar, ext4,
//! built twice and compared). The second half - a real build and its sha256 twice - needs mmdebstrap, apt, dpkg and
//! the distribution's keyring on the host: `cargo test -p osfact --test rootfs_deb -- --ignored`.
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
    let cmd = Deb.root_tree(&p, &tools, Path::new("/t"), "aarch64");
    assert_eq!(
        cmd.join(" "),
        "mmdebstrap --mode=root --variant=minbase --architectures=arm64 \
         --components=main,non-free-firmware \
         --include=systemd-sysv,openssh-server,e2fsprogs trixie /t https://deb.debian.org/debian"
    );
    assert_eq!(
        Deb.root_tree(&p, &tools, Path::new("/t"), "x86_64")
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

/// The real build: needs mmdebstrap, apt, dpkg and tar on the host, the distribution's keyring in apt's trusted keys,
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
fn what_the_deb_adapter_cannot_do_yet_is_refused_by_name() {
    // source: the adapter's own refusals (src/deb.rs); the profile is the shipped distribution file
    let host = std::env::consts::ARCH;
    let other = if host == "aarch64" {
        "x86_64"
    } else {
        "aarch64"
    };
    let p = profile();
    assert!(Deb.fetches(&p, host, host).unwrap().is_empty());
    let e = Deb.fetches(&p, host, other).err().expect("foreign refused");
    assert!(e.contains(other) && e.contains("emulator"), "{e}");
    let e = Deb
        .fetches(&p, host, "sparc9")
        .err()
        .expect("unknown refused");
    assert!(e.contains("sparc9"), "{e}");
    let mut keyed = profile();
    keyed.distro.keys_package = Some("keyring".into());
    let e = Deb.fetches(&keyed, host, host).err().expect("keys refused");
    assert!(e.contains("keyring"), "{e}");
    let mut own = profile();
    own.repository = distro::read(include_str!("fixtures/distros/alpine.toml"))
        .unwrap()
        .repository;
    let e = Deb
        .fetches(&own, host, host)
        .err()
        .expect("repository refused");
    assert!(e.contains("repository"), "{e}");
}
