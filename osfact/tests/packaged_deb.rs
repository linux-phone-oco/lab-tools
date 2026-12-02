// SPDX-License-Identifier: MIT OR Apache-2.0
//! The proof of item lpoco-health-and-ours-as-deb: lpoco-health, lpoco-console-scale and neard are packed as .deb by
//! nfpm, beside their apks, each with its systemd unit, and osfact composes the parts that name them for Debian.
//!
//! The declarations half runs everywhere (the nfpm configs under packaging/deb name each package, its unit and the
//! files it needs, and the unit files are the ones the configs ship); the real half packs with nfpm and installs each
//! .deb in a clean debian:trixie container, which needs nfpm, docker and the network:
//! `cargo test -p osfact --test packaged_deb -- --ignored`.
//!
//! Where each expected value comes from (a check names its source):
//! the .deb's fields and `contents` entries (src, dst, file_info.mode, type tree): nfpm's configuration reference,
//!   https://nfpm.goreleaser.com/docs/configuration/, read 2026-12-02 (nfpm 2.49.0 is the lab's, `nfpm --version`);
//! a unit under /usr/lib/systemd/system, and `dpkg -L` listing a package's files: systemd.unit(5) (unit load path) and
//!   dpkg-query(1), read 2026-12-02; Debian merged-/usr, policy 9.1.1 and the usrmerge default of trixie;
//! the units' contents: health/suite/lpoco-health.service and .timer, lpoco-awake.service (already in the apk);
//!   console-scale's oneshot after the panel is up: packaging/console-scale/lpoco-console-scale.initd (`need localmount`,
//!   `after udev-settle`) in systemd's words, systemd.service(5) `Type=oneshot` `RemainAfterExit=`;
//!   neard's `-n` and D-Bus name: packaging/neard/neard.initd and neard 0.20 src/main.c (`--nodaemon`), `Type=dbus`
//!   with `BusName=org.neard`, systemd.service(5);
//! the packages' names, their licences and neard's: the APKBUILDs beside them (packaging/alpine, console-scale, neard);
//! Debian's package names for the dependencies (`kbd`, `dbus`, `libdrm-tests`): Debian trixie's Packages index,
//!   packages.debian.org, read 2026-12-02.

mod common;

use osfact::{compose, distro, tree};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn lab_tools() -> PathBuf {
    common::manifest().join("..")
}

fn packaging(file: &str) -> String {
    let path = lab_tools().join("packaging").join(file);
    fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// The packages and, for each, the unit files its config ships.
const PACKAGES: &[(&str, &[&str])] = &[
    (
        "lpoco-health",
        &[
            "lpoco-health.service",
            "lpoco-health.timer",
            "lpoco-awake.service",
        ],
    ),
    ("lpoco-console-scale", &["lpoco-console-scale.service"]),
    ("neard", &["neard.service"]),
];

#[test]
fn each_package_has_an_nfpm_config_that_names_it_and_its_units() {
    for (name, units) in PACKAGES {
        let config = packaging(&format!("deb/{name}.nfpm.yaml"));
        assert!(
            config.lines().any(|l| l == format!("name: {name}")),
            "{name}: the config's name"
        );
        for unit in *units {
            assert!(
                config.contains(&format!("dst: /usr/lib/systemd/system/{unit}")),
                "{name}: ships {unit} under /usr/lib/systemd/system"
            );
        }
    }
}

#[test]
fn the_units_a_config_ships_are_files_of_this_repository() {
    for (name, _) in PACKAGES {
        let config = packaging(&format!("deb/{name}.nfpm.yaml"));
        for src in config
            .lines()
            .filter_map(|l| l.trim().strip_prefix("- src: "))
            .filter(|s| s.starts_with("health/") || s.starts_with("packaging/"))
        {
            assert!(
                lab_tools().join(src).exists(),
                "{name}: src {src} is a file of the repository"
            );
        }
    }
}

#[test]
fn console_scale_gains_a_oneshot_unit_after_the_panel() {
    let unit = packaging("console-scale/lpoco-console-scale.service");
    assert!(unit.contains("Type=oneshot"));
    assert!(unit.contains("RemainAfterExit=yes"));
    assert!(unit.contains("ExecStart=/usr/bin/console-scale"));
    assert!(unit.contains("WantedBy=multi-user.target"));
}

#[test]
fn neard_runs_in_the_foreground_on_the_bus() {
    let unit = packaging("neard/neard.service");
    assert!(unit.contains("Type=dbus") && unit.contains("BusName=org.neard"));
    assert!(unit.contains("ExecStart=/usr/libexec/nfc/neard -n"));
}

#[test]
fn the_parts_compose_for_debian_with_no_openrc_file() {
    let file = common::distribution_file("debian");
    let profile = distro::read(&fs::read_to_string(&file).unwrap()).unwrap();
    let roots = tree::Roots {
        device: None,
        distro: file.parent().map(Path::to_path_buf),
        commons: Some(lab_tools()),
    };
    let loaded = tree::load(&roots).expect("the commons tree loads");
    let composed = compose::each(Some(profile), &loaded);
    assert!(composed.is_ok(), "{composed:?}");
    for part in [
        "parts/health/suite.toml",
        "parts/health/awake.toml",
        "parts/console/readable.toml",
    ] {
        let text = fs::read_to_string(lab_tools().join(part)).unwrap();
        assert!(
            !text.contains("[[file]]"),
            "{part} holds no file of an init"
        );
    }
}

fn run(cmd: &mut Command) -> String {
    let out = cmd.output().unwrap_or_else(|e| panic!("{cmd:?}: {e}"));
    assert!(
        out.status.success(),
        "{cmd:?}\n{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).into_owned()
}

#[test]
#[ignore = "needs nfpm, docker and the network"]
fn each_deb_installs_in_a_clean_trixie_and_lists_its_unit() {
    let out = std::env::temp_dir().join(format!("osfact-packaged-deb-{}", std::process::id()));
    let _ = fs::remove_dir_all(&out);
    fs::create_dir_all(&out).unwrap();
    let staged = lab_tools().join("target/deb-bin");
    let neard = lab_tools().join("target/deb-neard");
    remove_made_by_a_container(&neard);
    let _ = fs::remove_dir_all(&staged);
    fs::create_dir_all(&staged).unwrap();
    neard_tree(&out, &neard);
    for package in ["lpoco-health", "lpoco-ffs-acm"] {
        run(Command::new("cargo").current_dir(lab_tools()).args([
            "build",
            "--release",
            "--locked",
            "-p",
            package,
        ]));
    }
    for bin in ["lpoco-health", "console-scale"] {
        fs::copy(
            lab_tools().join("target/release").join(bin),
            staged.join(bin),
        )
        .unwrap();
    }
    for (name, _) in PACKAGES {
        let mut nfpm = Command::new("nfpm");
        nfpm.current_dir(lab_tools())
            .env("ARCH", "amd64")
            .env("VERSION", "0.0.1")
            .args(["package", "--packager", "deb", "--config"])
            .arg(format!("packaging/deb/{name}.nfpm.yaml"))
            .arg("--target")
            .arg(&out);
        run(&mut nfpm);
    }
    for (name, units) in PACKAGES {
        let listed = run(Command::new("docker")
            .args(["run", "--rm", "-v"])
            .arg(format!("{}:/debs:ro", out.display()))
            .args(["debian:trixie", "sh", "-ec"])
            .arg(format!(
                "apt-get update -q >/dev/null && apt-get install -y -q /debs/{name}_*.deb >/dev/null && dpkg -L {name} \
                 && for u in $(dpkg -L {name} | grep '\\.service$'); do for e in $(sed -n 's/^ExecStart=\\([^ ]*\\).*/\\1/p' $u); do test -x $e || {{ echo ExecStart-missing $e; exit 1; }}; done; done \
                 && ! {{ test -x /usr/libexec/nfc/neard && ldd /usr/libexec/nfc/neard | grep 'not found'; }}"
            )));
        for unit in *units {
            assert!(
                listed
                    .lines()
                    .any(|l| l == format!("/usr/lib/systemd/system/{unit}")),
                "{name} lists {unit}:\n{listed}"
            );
        }
    }
    remove_made_by_a_container(&out.join("src"));
    remove_made_by_a_container(&neard);
    let _ = fs::remove_dir_all(&out);
}

/// neard's tree of `make install`, built in trixie from the tarball the APKBUILD names (its sha512 is checked against the
/// APKBUILD's) with the APKBUILD's configure arguments; its files are the container root's, so it is removed by a container.
fn neard_tree(work: &Path, root: &Path) {
    let apkbuild = packaging("neard/APKBUILD");
    let sums = apkbuild
        .lines()
        .find(|l| l.ends_with("  neard-0.20.tar.gz"))
        .expect("the APKBUILD's checksum of the tarball");
    let tarball = work.join("neard-0.20.tar.gz");
    run(Command::new("curl")
        .args(["-fsSL", "-o"])
        .arg(&tarball)
        .arg("https://github.com/linux-nfc/neard/archive/refs/tags/v0.20.tar.gz"));
    fs::write(work.join("sums"), format!("{sums}\n")).unwrap();
    run(Command::new("sha512sum")
        .current_dir(work)
        .args(["-c", "sums"]));
    let src = work.join("src");
    fs::create_dir_all(&src).unwrap();
    fs::create_dir_all(root).unwrap();
    run(Command::new("tar")
        .args(["-xzf"])
        .arg(&tarball)
        .arg("-C")
        .arg(&src)
        .arg("--strip-components=1"));
    let owner = run(Command::new("id").arg("-u")).trim().to_string()
        + ":"
        + run(Command::new("id").arg("-g")).trim();
    run(Command::new("docker")
        .args(["run", "--rm", "-v"])
        .arg(format!("{}:/src", src.display()))
        .arg("-e")
        .arg(format!("OWNER={owner}"))
        .arg("-v")
        .arg(format!("{}:/out", root.display()))
        .args(["debian:trixie", "sh", "-ec"])
        .arg(
            "apt-get update -q >/dev/null && apt-get install -y -q build-essential autoconf autoconf-archive automake libtool \
             pkg-config libglib2.0-dev libdbus-1-dev libnl-3-dev libnl-genl-3-dev >/dev/null && cd /src && ./bootstrap \
             && ./configure --prefix=/usr --sysconfdir=/etc --localstatedir=/var --disable-systemd --enable-tools \
             && make -j4 && make DESTDIR=/out install \
             && chown -R $OWNER /src /out",
        ));
}

/// A tree a container made as its root: a container removes it, the host user cannot.
fn remove_made_by_a_container(dir: &Path) {
    if let (Some(parent), Some(name)) = (dir.parent(), dir.file_name()) {
        if dir.exists() {
            run(Command::new("docker")
                .args(["run", "--rm", "-v"])
                .arg(format!("{}:/w", parent.display()))
                .args(["debian:trixie", "rm", "-rf"])
                .arg(format!("/w/{}", name.to_string_lossy())));
        }
    }
}
