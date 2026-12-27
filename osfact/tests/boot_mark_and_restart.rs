//! Item slot-mark-and-restart-by-word-packaged: the commons part `boot/mark-and-restart` brings the slot-marking tool
//! (qbootctl, the distribution's own) and the restart by a word (restart2, ours) into a Debian and an Alpine root,
//! keeps off the service that would mark a slot at every boot, and `osfact verify` says whether a root holds them.
//!
//! Where each expected value comes from (a check names its source):
//! the package `qbootctl`: Debian trixie 0.2.2-1 with arm64 (api.ftp-master.debian.org/madison, read 2026-12-27) and
//!   Alpine 3.24 community 0.2.2-r1 with aarch64 (its APKINDEX, read 2026-12-27);
//! Debian's unit: `qbootctl -m`, `WantedBy=multi-user.target`, pulled in with boot-complete.target, and a `debian/rules`
//!   of a plain `dh $@`, so the package's own postinst switches it on (sources.debian.org, qbootctl 0.2.2-1,
//!   debian/qbootctl.service and debian/rules, read 2026-12-27);
//! Alpine's script: `/etc/init.d/qbootctl`, which the recipe's `qbootctl-openrc` subpackage takes (aports 3.24-stable,
//!   community/qbootctl/APKBUILD, read 2026-12-27);
//! `lpoco-restart2` and `/usr/bin/restart2`: our two recipes (packaging/restart2/APKBUILD,
//!   packaging/deb/lpoco-restart2.nfpm.yaml) and ffs-acm/Cargo.toml `[[bin]] restart2`;
//! the roots: tests/fixtures/roots, captured (tests/verify_root.rs says how); the lines added to their databases are the
//!   ones verify reads there, `P:NAME`, `V:` (apk) and `Package:`, `Status: install ok installed`, `Version:`
//!   (dpkg(1)); each version is qbootctl's in that distribution and stands for any.

mod common;

use osfact::composition::{self, Composed};
use osfact::initsys::for_init;
use osfact::root_tree::RootTree;
use osfact::verify::{self, Outcome, TEST_PACKAGE, TEST_SERVICE_OFF};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const PART: &str = "boot/mark-and-restart";

fn lab_tools() -> PathBuf {
    common::manifest().join("..")
}

fn read(rel: &str) -> String {
    fs::read_to_string(lab_tools().join(rel)).unwrap_or_else(|e| panic!("{rel}: {e}"))
}

/// A scratch folder of this test's own.
fn scratch(test: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("boot-mark-{test}"));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("the test's folder");
    dir
}

/// What a lab that names the part gets: `osfact compose` of a device with no other part, into a shipped distribution,
/// with lab-tools as its commons.
fn composed(distribution: &str, test: &str) -> Composed {
    let dir = scratch(&format!("{test}-{distribution}-device"));
    let device = dir.join("device.toml");
    fs::write(
        &device,
        "[device]\ncodename = \"lab-phone\"\narch = \"aarch64\"\n",
    )
    .expect("device.toml");
    let out = Command::new(env!("CARGO_BIN_EXE_osfact"))
        .args(["compose", "--format", "json", "--with", PART])
        .arg("--device")
        .arg(&device)
        .arg("--distro")
        .arg(common::distribution_file(distribution))
        .arg("--commons")
        .arg(lab_tools())
        .output()
        .expect("osfact runs");
    assert!(
        out.status.success(),
        "osfact compose for {distribution}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    composition::read(&String::from_utf8(out.stdout).expect("JSON is UTF-8")).expect("reads")
}

/// The packages the part adds in a distribution, by that distribution's names.
fn brought(distribution: &str) -> &'static [&'static str] {
    match distribution {
        "debian" => &["qbootctl", "lpoco-restart2"],
        "alpine" => &["qbootctl", "qbootctl-openrc", "lpoco-restart2"],
        other => panic!("no expectation for {other}"),
    }
}

#[test]
fn the_part_brings_both_programs_and_switches_no_mark_on() {
    for distribution in ["debian", "alpine"] {
        let composed = composed(distribution, "composes");
        for package in brought(distribution) {
            assert!(
                composed.packages.iter().any(|p| p == package),
                "{distribution} lacks {package}: {:?}",
                composed.packages
            );
        }
        assert_eq!(composed.services_off, ["qbootctl"], "{distribution}");
        assert!(
            composed.services.iter().all(|s| s.name != "qbootctl"),
            "{distribution}: {:?}",
            composed.services
        );
    }
}

/// A captured root of the distribution, unpacked.
fn captured_root(distribution: &str, test: &str) -> PathBuf {
    let tar = match distribution {
        "debian" => "roots/debian-trixie-modem.tar.gz",
        _ => "roots/alpine-walleye-proven-2.tar.gz",
    };
    let dir = scratch(&format!("{test}-{distribution}-root"));
    let done = Command::new("tar")
        .arg("-xzf")
        .arg(common::manifest().join("tests/fixtures").join(tar))
        .arg("-C")
        .arg(&dir)
        .status()
        .expect("tar runs");
    assert!(done.success(), "{tar} unpacks");
    dir
}

fn append(file: &Path, more: &str) {
    let text = fs::read_to_string(file).unwrap_or_else(|e| panic!("{}: {e}", file.display()));
    fs::write(file, format!("{text}\n{more}")).expect("written back");
}

fn put(root: &Path, path: &str, text: &str) {
    let at = root.join(path);
    fs::create_dir_all(at.parent().expect("a file is in a folder")).expect("its folder");
    fs::write(at, text).expect("the file");
}

/// What installing the part's packages leaves in the root that verify and the build read.
fn install(distribution: &str, root: &Path) {
    let format = osfact::pkgformat::for_format(match distribution {
        "debian" => "deb",
        _ => "apk",
    })
    .expect("a format");
    let database = root.join(format.database());
    if distribution == "alpine" {
        for package in brought(distribution) {
            append(&database, &format!("P:{package}\nV:0.2.2-r1\n"));
        }
        put(root, "etc/init.d/qbootctl", "#!/sbin/openrc-run\n");
        return;
    }
    for package in brought(distribution) {
        append(
            &database,
            &format!("Package: {package}\nStatus: install ok installed\nVersion: 0.2.2-1\n"),
        );
    }
    put(
        root,
        "usr/lib/systemd/system/qbootctl.service",
        "[Service]\nExecStart=/usr/bin/qbootctl -m\n[Install]\nWantedBy=multi-user.target\n",
    );
    // the link the package's postinst makes for its [Install] section
    let wants = root.join("etc/systemd/system/multi-user.target.wants");
    fs::create_dir_all(&wants).expect("the wants folder");
    std::os::unix::fs::symlink(
        "/usr/lib/systemd/system/qbootctl.service",
        wants.join("qbootctl.service"),
    )
    .expect("the enable link");
}

/// Verify's answers about the two programs' packages and the service kept off: what was asked and whether it holds.
fn answers(composed: &Composed, root: &Path) -> Vec<(String, Outcome)> {
    let tree = RootTree::open(root).expect("the root opens");
    let ours = brought(&composed.distribution.name);
    verify::root(composed, &tree)
        .expect("verify answers")
        .into_iter()
        .filter(|l| {
            (l.test == TEST_PACKAGE && ours.contains(&l.component.as_str()))
                || l.test == TEST_SERVICE_OFF
        })
        .map(|l| (l.component, l.outcome))
        .collect()
}

#[test]
fn a_root_built_with_the_part_verifies_as_holding_both_programs() {
    for distribution in ["debian", "alpine"] {
        let composed = composed(distribution, "verifies");
        let root = captured_root(distribution, "verifies");
        let without = answers(&composed, &root);
        assert!(
            !without.is_empty() && without.iter().all(|(_, o)| *o == Outcome::Fail),
            "{distribution}, a root without them: {without:?}"
        );
        install(distribution, &root);
        // the build's own step for `services_off`
        let init = for_init(&composed.distribution.init).expect("an init");
        let tree = RootTree::open(&root).expect("the root opens");
        for service in &composed.services_off {
            init.keep_off(&tree, service).expect("kept off");
        }
        let with = answers(&composed, &root);
        assert_eq!(
            with.len(),
            brought(distribution).len() + 1,
            "{distribution}: {with:?}"
        );
        assert!(
            with.iter().all(|(_, o)| *o == Outcome::Pass),
            "{distribution}: {with:?}"
        );
    }
}

#[test]
fn restart2_is_packed_for_both_bases_under_the_name_the_part_asks_for() {
    let deb = read("packaging/deb/lpoco-restart2.nfpm.yaml");
    assert!(deb.lines().any(|l| l == "name: lpoco-restart2"), "{deb}");
    assert!(deb.contains("dst: /usr/bin/restart2"), "{deb}");

    let apkbuild = read("packaging/restart2/APKBUILD");
    for needed in [
        "pkgname=lpoco-restart2\n",
        "-p lpoco-ffs-acm --bin restart2",
        "\"$pkgdir\"/usr/bin/restart2",
        "# Origin: ",
    ] {
        assert!(apkbuild.contains(needed), "the APKBUILD lacks {needed:?}");
    }
    let ours: toml::Value =
        toml::from_str(&read("packaging/restart2/conveyor.toml")).expect("conveyor.toml");
    let health: toml::Value =
        toml::from_str(&read("packaging/conveyor.toml")).expect("conveyor.toml");
    assert_eq!(ours["package"]["name"].as_str(), Some("lpoco-restart2"));
    assert_eq!(
        ours["package"]["tag-prefix"].as_str(),
        Some("lpoco-ffs-acm-v")
    );
    assert_eq!(
        ours["alpine"]["apkbuild"].as_str(),
        Some("packaging/restart2/APKBUILD")
    );
    for key in ["key", "release", "repo", "archs"] {
        assert_eq!(ours["alpine"][key], health["alpine"][key], "alpine.{key}");
    }
    let workflow = read(".github/workflows/packages.yml");
    assert!(workflow.contains("declaration: packaging/restart2/conveyor.toml"));
}
