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
//! the units' contents: health/suite/lpoco-health.service and .timer, lpoco-awake.service, lpoco-up.service and
//!   .timer, lpoco-mark.service and .timer, lpoco-day.service and .timer (in the apk too);
//!   console-scale's oneshot after the panel is up: packaging/console-scale/lpoco-console-scale.initd (`need localmount`,
//!   `after udev-settle`) in systemd's words, systemd.service(5) `Type=oneshot` `RemainAfterExit=`;
//!   neard's `-n` and D-Bus name: packaging/neard/neard.initd and neard 0.20 src/main.c (`--nodaemon`), `Type=dbus`
//!   with `BusName=org.neard`, systemd.service(5);
//! the packages' names, their licences and neard's: the APKBUILDs beside them (packaging/alpine, console-scale, neard);
//! Debian's package names for the dependencies (`kbd`, `dbus`, `libdrm-tests`): Debian trixie's Packages index,
//!   packages.debian.org, read 2026-12-02;
//! a .deb's version: the crate's as `cargo pkgid` says it (`cargo help pkgid`), neard's the APKBUILD's `pkgver`.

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
            "lpoco-up.service",
            "lpoco-up.timer",
            "lpoco-mark.service",
            "lpoco-mark.timer",
            "lpoco-day.service",
            "lpoco-day.timer",
        ],
    ),
    ("lpoco-console-scale", &["lpoco-console-scale.service"]),
    // restart2 is run when a restart by a word is wanted: no unit
    ("lpoco-restart2", &[]),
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

/// A machine kind the debs are packed and installed for: nfpm's ARCH, the container platform, and the target the two
/// binaries are built for (none: the host's).
struct Arch {
    nfpm: &'static str,
    /// ELF e_machine, little-endian bytes as hex: x86-64 is 0x3e, AArch64 is 0xb7 (elf(5), EM_X86_64, EM_AARCH64)
    elf_machine: &'static str,
    platform: &'static str,
    target: Option<&'static str>,
}

const AMD64: Arch = Arch {
    nfpm: "amd64",
    elf_machine: "3e00",
    platform: "linux/amd64",
    target: None,
};

/// The phone's kind: static musl binaries, the aarch64 GCC links them (as health/build.sh and ci.yml do), and the
/// containers run under qemu-user.
const ARM64: Arch = Arch {
    nfpm: "arm64",
    elf_machine: "b700",
    platform: "linux/arm64",
    target: Some("aarch64-unknown-linux-musl"),
};

/// The two real tests stage into the same target/deb-* directories, so they run one after the other.
static ONE_AT_A_TIME: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[test]
#[ignore = "needs nfpm, docker and the network"]
fn each_deb_installs_in_a_clean_trixie_and_lists_its_unit() {
    pack_and_install(&AMD64);
}

#[test]
#[ignore = "needs nfpm, docker with qemu-user registered (docker/setup-qemu-action), the aarch64 GCC and the network"]
fn each_deb_installs_in_an_arm64_trixie_under_qemu() {
    pack_and_install(&ARM64);
}

/// Packs the .debs and installs each in a clean container of `arch`. With `OSFACT_DEBS_KEPT` set to an absolute
/// folder, every .deb is copied there after all of them installed (the assets workflow attaches from it); a run that
/// fails keeps none.
fn pack_and_install(arch: &Arch) {
    let kept = std::env::var_os("OSFACT_DEBS_KEPT").map(PathBuf::from);
    // said before the long build: a relative folder would be under the package's folder, not the caller's
    if let Some(folder) = &kept {
        assert!(
            folder.is_absolute(),
            "OSFACT_DEBS_KEPT is not an absolute folder: {}",
            folder.display()
        );
    }
    let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let out = std::env::temp_dir().join(format!("osfact-packaged-deb-{}", std::process::id()));
    let _ = fs::remove_dir_all(&out);
    fs::create_dir_all(&out).unwrap();
    let staged = lab_tools().join("target/deb-bin");
    let neard = lab_tools().join("target/deb-neard");
    remove_made_by_a_container(&neard);
    let _ = fs::remove_dir_all(&staged);
    fs::create_dir_all(&staged).unwrap();
    neard_tree(&out, &neard, arch);
    let mut built = vec!["target", "release"];
    for package in ["lpoco-health", "lpoco-ffs-acm"] {
        let mut cargo = Command::new("cargo");
        cargo
            .current_dir(lab_tools())
            .args(["build", "--release", "--locked", "-p", package]);
        if let Some(target) = arch.target {
            cargo.args(["--target", target]).env(
                "CARGO_TARGET_AARCH64_UNKNOWN_LINUX_MUSL_LINKER",
                "aarch64-linux-gnu-gcc",
            );
            built = vec!["target", target, "release"];
        }
        run(&mut cargo);
    }
    for bin in ["lpoco-health", "console-scale", "restart2"] {
        fs::copy(
            built
                .iter()
                .fold(lab_tools(), |dir, part| dir.join(part))
                .join(bin),
            staged.join(bin),
        )
        .unwrap();
    }
    for (name, _) in PACKAGES {
        let mut nfpm = Command::new("nfpm");
        nfpm.current_dir(lab_tools())
            .env("ARCH", arch.nfpm)
            .env("VERSION", version_of(name))
            .args(["package", "--packager", "deb", "--config"])
            .arg(format!("packaging/deb/{name}.nfpm.yaml"))
            .arg("--target")
            .arg(&out);
        run(&mut nfpm);
    }
    for (name, units) in PACKAGES {
        // dpkg's own architecture of the container is the arch the deb names: apt refuses a deb of another one
        let listed = run(Command::new("docker")
            .args(["run", "--rm", "--platform", arch.platform, "-v"])
            .arg(format!("{}:/debs:ro", out.display()))
            .args(["debian:trixie", "sh", "-ec"])
            .arg(format!(
                "test \"$(dpkg --print-architecture)\" = {} \
                 && apt-get update -q >/dev/null && apt-get install -y -q /debs/{name}_*.deb >/dev/null && dpkg -L {name} \
                 && test \"$(dpkg-query -W -f='${{Architecture}}' {name})\" = {} \
                 && for b in $(dpkg -L {name} | grep -E '^/usr/(bin|libexec/nfc)/'); do if test -f $b && ! test -L $b; then test \"$(od -An -tx1 -j18 -N2 $b | tr -d ' \n')\" = {} || {{ echo wrong-machine $b; exit 1; }}; fi; done \
                 && for u in $(dpkg -L {name} | grep '\\.service$'); do for e in $(sed -n 's/^ExecStart=\\([^ ]*\\).*/\\1/p' $u); do test -x $e || {{ echo ExecStart-missing $e; exit 1; }}; done; done \
                 && ! {{ test -x /usr/libexec/nfc/neard && ldd /usr/libexec/nfc/neard | grep 'not found'; }}",
                arch.nfpm, arch.nfpm, arch.elf_machine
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
    if let Some(folder) = &kept {
        keep(&out, folder);
    }
    remove_made_by_a_container(&out.join("src"));
    remove_made_by_a_container(&neard);
    let _ = fs::remove_dir_all(&out);
}

/// Copies every .deb of `made` into `folder`, made when absent.
fn keep(made: &Path, folder: &Path) {
    fs::create_dir_all(folder).unwrap();
    for entry in fs::read_dir(made).unwrap() {
        let file = entry.unwrap().path();
        if file.extension().is_some_and(|e| e == "deb") {
            fs::copy(&file, folder.join(file.file_name().unwrap())).unwrap();
        }
    }
}

/// The version a package's .deb is packed as: neard is upstream's (its APKBUILD's pkgver), the other two are that of
/// the crate each is built of, asked of cargo.
fn version_of(package: &str) -> String {
    let built_of = match package {
        "neard" => {
            return packaging("neard/APKBUILD")
                .lines()
                .find_map(|l| l.strip_prefix("pkgver="))
                .expect("the APKBUILD's pkgver")
                .to_string()
        }
        "lpoco-console-scale" | "lpoco-restart2" => "lpoco-ffs-acm",
        crate_of_its_name => crate_of_its_name,
    };
    let id = run(Command::new("cargo")
        .current_dir(lab_tools())
        .args(["pkgid", "-p", built_of]));
    // `...#NAME@VERSION`, or `...#VERSION` where the folder has the crate's name (`cargo help pkgid`)
    id.trim().rsplit(['#', '@']).next().unwrap().to_string()
}

/// neard's tree of `make install`, built in trixie for the machine kind from the tarball the APKBUILD names (its sha512 is
/// checked against the APKBUILD's) with the APKBUILD's configure arguments; its files are the container root's, so it is
/// removed by a container.
fn neard_tree(work: &Path, root: &Path, arch: &Arch) {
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
        .args(["run", "--rm", "--platform", arch.platform, "-v"])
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

/// The release's job attaches what is kept, so only .debs are kept and each as it was installed. The folder is made.
#[test]
fn the_debs_are_kept_in_the_folder_named_and_nothing_else_is() {
    let dir = std::env::temp_dir().join(format!("osfact-debs-kept-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    let (made, kept) = (dir.join("made"), dir.join("not/there/yet"));
    fs::create_dir_all(made.join("src")).unwrap();
    fs::write(made.join("a_1_arm64.deb"), "a").unwrap();
    fs::write(made.join("neard-0.20.tar.gz"), "a tarball").unwrap();
    keep(&made, &kept);
    let names: Vec<_> = fs::read_dir(&kept)
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert_eq!(names, ["a_1_arm64.deb"]);
    assert_eq!(fs::read_to_string(kept.join("a_1_arm64.deb")).unwrap(), "a");
    let _ = fs::remove_dir_all(&dir);
}

/// A released .deb says which release it is: dpkg, a root's pins and the file's name go by its version. The three of the
/// family carry the family's one version (release-plz.toml version_group), neard upstream's (its APKBUILD's pkgver).
#[test]
fn each_deb_carries_the_version_of_what_it_packs() {
    let health = version_of("lpoco-health");
    assert_eq!(version_of("lpoco-console-scale"), health);
    assert_eq!(version_of("lpoco-restart2"), health);
    assert!(
        health.split('.').count() == 3 && health != "0.0.1",
        "{health}"
    );
    assert_eq!(version_of("neard"), "0.20");
}

/// health/README.md gives a lab the `[package_files]` lines of the release's .debs: osfact reads them as written, a
/// sha256 and the version filled in.
#[test]
fn the_health_readmes_package_files_lines_are_a_declaration_osfact_reads() {
    let path = lab_tools().join("health/README.md");
    let readme = fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let lines = readme
        .split("\n```toml\n")
        .nth(1)
        .and_then(|rest| rest.split("\n```").next())
        .expect("a toml block in health/README.md");
    for name in ["lpoco-health", "lpoco-console-scale", "lpoco-restart2"] {
        assert!(
            lines.contains(&format!("[package_files.debian.{name}]")),
            "{name}:\n{lines}"
        );
    }
    let declared = format!(
        "[device]\ncodename = \"lab-phone\"\narch = \"aarch64\"\n{}\n",
        lines.replace("...", &"0".repeat(64))
    );
    osfact::declaration::check(&declared).unwrap_or_else(|e| panic!("{e}\n{declared}"));
}

fn ci() -> String {
    let path = lab_tools().join(".github/workflows/ci.yml");
    fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// The arm64 half is run by a CI job (item ours-as-deb-arm64): the ignored arm64 test under qemu-user, with what it needs.
/// Sources: docker/setup-qemu-action's README (registers qemu-user binfmt handlers so `--platform linux/arm64` runs),
///   https://github.com/docker/setup-qemu-action, read 2026-12-02; nfpm's release checksums.txt for v2.49.0
///   (the sha256 of nfpm_2.49.0_Linux_x86_64.tar.gz, fetched 2026-12-02); the cross-build lines are ci.yml's own
///   (lpoco/tests/ci_cross.rs).
#[test]
fn ci_packs_and_installs_the_arm64_debs_under_qemu() {
    let ci = ci();
    let job = ci
        .split("\n  osfact-deb-arm64:")
        .nth(1)
        .expect("a ci job named osfact-deb-arm64");
    for needed in [
        "docker/setup-qemu-action",
        "platforms: arm64",
        "LAND_CHECK_PART: osfact-deb-arm64",
        "make land-check",
    ] {
        assert!(job.contains(needed), "the arm64 job has {needed}");
    }
    // what the job runs is declared once, in the Makefile
    let make_path = lab_tools().join("Makefile");
    let make =
        fs::read_to_string(&make_path).unwrap_or_else(|e| panic!("{}: {e}", make_path.display()));
    let target = make
        .split("\nland-check-osfact-deb-arm64:")
        .nth(1)
        .expect("a Makefile target land-check-osfact-deb-arm64");
    let target = target.split("\n\n").next().unwrap();
    for needed in [
        "cross-aarch64",
        "--test packaged_deb",
        "each_deb_installs_in_an_arm64_trixie_under_qemu",
    ] {
        assert!(target.contains(needed), "the arm64 target has {needed}");
    }
    assert!(
        make.contains("2afaa5ffb5e3493402e31e7c67a5a1fb42133e3f66fc315ca0051934125561c7"),
        "nfpm's pinned sha256"
    );
}
