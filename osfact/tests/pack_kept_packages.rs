//! The proof of item osfact-keeps-a-root-s-pinned-apks: a pack keeps the package files its root was installed from,
//! as the archive served them, with their SHA256SUMS (OUT/kept), and a later pack given them (`--pins FILE --kept
//! DIR`) installs from that folder and nowhere else, so a root is packed again once its archive dropped a version.
//!
//! Where each expected value comes from (a check names its source):
//! the need: docs backlog osfact-keeps-a-root-s-pinned-apks and research osfact/2026-12-23/interworkable-tools.md,
//!   "A proven root made again";
//! the pins: tests/fixtures/apk/installed, a root's database as apk wrote it;
//! how the files are had, measured 2026-12-23 with apk.static 3.0.9-r0 on signed packages served over HTTP: an
//!   install downloads no package of installed size 0, and neither `--cache-packages` nor `apk cache download` keeps
//!   one; `apk fetch NAME` downloads it, and takes the newest; `apk fetch --recursive NAME=VERSION...` downloads those
//!   versions and no other while newer ones are served, and ends with status 0 when it cannot select one, saying so;
//! the steps of apk, measured 2026-12-23 with apk.static 3.0.9-r0: an index made by `apk index --rewrite-arch ARCH`
//!   (what abuild makes Alpine's APKINDEX with, abuild.in update_abuildrepo_index) and signed as abuild-sign signs it
//!   installs from a folder the same bytes as the repository; files named on apk's command line do not (install_if
//!   packages in another order, and a noarch package said `noarch`, not the root's architecture); `apk index` refuses
//!   a file no trusted key signed, and `--rewrite-arch` renames every architecture, noarch or not.
//! The content of a file in a kept folder is not looked at by the tests that run anywhere: each is a copy of a file of
//! tests/fixtures under a package's name, and its SHA256SUMS is sha256sum's own.
//! The last test builds for real (network, user namespaces, mke2fs, gzip, openssl, sha256sum):
//!     cargo test -p osfact --test pack_kept_packages -- --ignored

mod common;

use common::packing::{device, fixtures, pack_folder, pack_now, scratch, sha256};
use osfact::apk::Apk;
use osfact::kept::{self, NotPassedOn};
use osfact::pinned;
use osfact::pkgformat::{FetchKept, InstallStep, PackageFormat, Source, Tools};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const INSTALLED: &str = include_str!("fixtures/apk/installed");

/// The packages file a root with the captured database would carry, and the files a kept folder of it holds.
fn pins_of_the_captured_root(dir: &Path) -> (PathBuf, Vec<String>) {
    let versions = Apk
        .installed_versions(INSTALLED)
        .expect("the captured database");
    let file = dir.join("packages");
    fs::write(&file, pinned::text(&versions)).expect("packages");
    let names = versions
        .iter()
        .map(|(name, version)| format!("{name}-{version}.apk"))
        .collect();
    (file, names)
}

/// SHA256SUMS of the files NAMES in DIR, as sha256sum writes it.
fn sums(dir: &Path, names: &[String]) {
    let out = Command::new("sha256sum")
        .current_dir(dir)
        .args(names)
        .output()
        .expect("sha256sum runs");
    assert!(out.status.success());
    fs::write(dir.join(kept::SUMS), out.stdout).expect("SHA256SUMS");
}

/// A kept folder of the captured root's packages.
fn kept_folder(dir: &Path, names: &[String]) -> PathBuf {
    let folder = dir.join("kept-given");
    fs::create_dir_all(&folder).expect("folder");
    for name in names {
        fs::copy(fixtures().join("boot/ramdisk"), folder.join(name)).expect("a file");
    }
    sums(&folder, names);
    folder
}

/// `pack now --dry-run --pins PINS --kept FOLDER` of walleye's declaration and the shared Alpine.
fn dry_run(dir: &Path, pins: &Path, folder: &Path) -> Output {
    pack_now(
        &dir.join("out"),
        dir,
        &common::alpine_file(),
        &[
            "--dry-run",
            "--pins",
            pins.to_str().expect("utf-8"),
            "--kept",
            folder.to_str().expect("utf-8"),
        ],
    )
}

fn refusal(run: &Output) -> String {
    assert!(
        !run.status.success(),
        "accepted: {}",
        String::from_utf8_lossy(&run.stdout)
    );
    String::from_utf8_lossy(&run.stderr).into_owned()
}

#[test]
fn a_kept_folder_without_pins_is_refused() {
    let dir = scratch("kept-no-pins");
    let (_, names) = pins_of_the_captured_root(&dir);
    let folder = kept_folder(&dir, &names);
    let run = pack_now(
        &dir.join("out"),
        &dir,
        &common::alpine_file(),
        &["--dry-run", "--kept", folder.to_str().expect("utf-8")],
    );
    let said = refusal(&run);
    assert!(said.contains("--pins"), "{said}");
}

#[test]
fn a_kept_folder_that_holds_each_pin_s_file_is_taken_and_said() {
    let dir = scratch("kept-fits");
    let (pins, names) = pins_of_the_captured_root(&dir);
    let folder = kept_folder(&dir, &names);
    let run = dry_run(&dir, &pins, &folder);
    assert!(
        run.status.success(),
        "{}",
        String::from_utf8_lossy(&run.stderr)
    );
    let said = String::from_utf8_lossy(&run.stdout);
    assert!(
        said.contains(&format!(
            "kept: {} package files from {}",
            names.len(),
            folder.display()
        )),
        "{said}"
    );
    assert!(!dir.join("out").exists(), "a dry run wrote");
}

#[test]
fn every_pin_without_its_file_is_named_at_once() {
    let dir = scratch("kept-missing");
    let (pins, names) = pins_of_the_captured_root(&dir);
    let folder = kept_folder(&dir, &names);
    let gone = [&names[0], &names[7]];
    for name in gone {
        fs::remove_file(folder.join(name)).expect("removed");
    }
    let said = refusal(&dry_run(&dir, &pins, &folder));
    for name in gone {
        assert!(said.contains(name.as_str()), "{name} is not named: {said}");
    }
    assert!(!said.contains(names[1].as_str()), "{said}");
}

#[test]
fn a_file_that_is_not_the_one_sha256sums_lists_is_refused() {
    let dir = scratch("kept-altered");
    let (pins, names) = pins_of_the_captured_root(&dir);
    let folder = kept_folder(&dir, &names);
    fs::copy(fixtures().join("boot/kernel"), folder.join(&names[3])).expect("altered");
    let said = refusal(&dry_run(&dir, &pins, &folder));
    assert!(
        said.contains(names[3].as_str()) && said.contains("sha256"),
        "{said}"
    );
}

#[test]
fn a_file_no_pin_names_and_a_file_sha256sums_does_not_list_are_refused() {
    let dir = scratch("kept-extra");
    let (pins, mut names) = pins_of_the_captured_root(&dir);
    let folder = kept_folder(&dir, &names);
    let unlisted = folder.join("unlisted-1-r0.apk");
    fs::copy(fixtures().join("boot/kernel"), &unlisted).expect("a file");
    let said = refusal(&dry_run(&dir, &pins, &folder));
    assert!(said.contains("unlisted-1-r0.apk"), "{said}");

    fs::rename(&unlisted, folder.join("extra-1-r0.apk")).expect("renamed");
    names.push("extra-1-r0.apk".into());
    sums(&folder, &names);
    let said = refusal(&dry_run(&dir, &pins, &folder));
    assert!(said.contains("extra-1-r0.apk"), "{said}");
}

#[test]
fn a_folder_without_sha256sums_is_refused() {
    let dir = scratch("kept-no-sums");
    let (pins, names) = pins_of_the_captured_root(&dir);
    let folder = kept_folder(&dir, &names);
    fs::remove_file(folder.join(kept::SUMS)).expect("removed");
    let said = refusal(&dry_run(&dir, &pins, &folder));
    assert!(said.contains(kept::SUMS), "{said}");
}

#[test]
fn what_a_pack_keeps_is_exactly_the_root_s_files_and_sha256sum_accepts_it() {
    let dir = scratch("kept-written");
    let found = |names: &[&str]| -> BTreeMap<String, PathBuf> {
        names
            .iter()
            .map(|n| (n.to_string(), fixtures().join("boot/ramdisk")))
            .collect()
    };
    let wanted: BTreeSet<String> = ["a-1-r0.apk", "b-2-r0.apk"].map(String::from).into();
    let folder = dir.join("kept");
    let both = found(&["a-1-r0.apk", "b-2-r0.apk"]);
    let tools = found(&["tool-1-r0.apk"]);
    let write = |found: &BTreeMap<String, PathBuf>| {
        kept::write(&folder, &wanted, found, &tools, &NotPassedOn::new())
    };

    let err = write(&found(&["a-1-r0.apk"])).expect_err("one missing");
    assert!(err.contains("b-2-r0.apk"), "{err}");
    let more = found(&["a-1-r0.apk", "b-2-r0.apk", "c-3-r0.apk"]);
    let err = write(&more).expect_err("one extra");
    assert!(err.contains("c-3-r0.apk"), "{err}");
    assert!(!folder.exists(), "a refused write left a folder");

    assert!(write(&both).expect("written"));
    for at in [folder.clone(), folder.join(kept::TOOLS)] {
        let check = Command::new("sha256sum")
            .current_dir(&at)
            .args(["-c", "--strict", kept::SUMS])
            .output()
            .expect("sha256sum runs");
        assert!(
            check.status.success(),
            "{}: {}",
            at.display(),
            String::from_utf8_lossy(&check.stderr)
        );
    }
    // the two packages, SHA256SUMS and the tools' folder; nothing of the folder it was written through is left
    assert_eq!(fs::read_dir(&folder).expect("folder").count(), 4);
    assert_eq!(fs::read_dir(&dir).expect("dir").count(), 1);
    kept::check(&folder, &wanted).expect("what was written is taken back");
}

#[test]
fn an_older_kept_folder_is_never_changed() {
    let dir = scratch("kept-older");
    let folder = dir.join("kept");
    let files = |content: &str| -> BTreeMap<String, PathBuf> {
        [("a-1-r0.apk".to_string(), fixtures().join(content))].into()
    };
    let wanted: BTreeSet<String> = ["a-1-r0.apk".to_string()].into();
    let none = BTreeMap::new();
    type Files = BTreeMap<String, PathBuf>;
    let write = |wanted: &BTreeSet<String>, found: &Files, tools: &Files| {
        kept::write(&folder, wanted, found, tools, &NotPassedOn::new())
    };
    assert!(write(&wanted, &files("boot/ramdisk"), &none).expect("written"));
    let was = snapshot(&folder);

    // the same files again, tools or none: left as it is
    let tools = files("boot/kernel");
    assert!(!write(&wanted, &files("boot/ramdisk"), &tools).expect("the same"));
    assert_eq!(snapshot(&folder), was);
    // other bytes, or other names: refused naming the folder, and left as it is
    let other: BTreeSet<String> = ["b-1-r0.apk".to_string()].into();
    let renamed = [("b-1-r0.apk".to_string(), fixtures().join("boot/ramdisk"))].into();
    for err in [
        write(&wanted, &files("boot/kernel"), &none).expect_err("other bytes"),
        write(&other, &renamed, &none).expect_err("other names"),
    ] {
        assert!(err.contains(&folder.display().to_string()), "{err}");
    }
    assert_eq!(snapshot(&folder), was);
    assert_eq!(fs::read_dir(&dir).expect("dir").count(), 1);
}

/// Item osfact-kept-file-says-not-passed-on: the mark is a file beside the file, `sha256sum -c` misses it when a copy
/// lost it, and nothing is installed from it.
#[test]
fn a_file_that_may_not_be_passed_on_says_so_beside_itself_in_a_kept_folder() {
    let dir = scratch("kept-marked");
    let folder = dir.join("kept");
    let (own, other) = ("own_1_all.deb", "other_1_all.deb");
    let mark = folder.join(format!("{own}{}", kept::MARK));
    let found: BTreeMap<String, PathBuf> = [
        (own.to_string(), fixtures().join("boot/ramdisk")),
        (other.to_string(), fixtures().join("boot/kernel")),
    ]
    .into();
    let wanted: BTreeSet<String> = found.keys().cloned().collect();
    let may_not: NotPassedOn = [sha256(&found[own])].into();
    let tools = BTreeMap::new();
    let write = |may_not| kept::write(&folder, &wanted, &found, &tools, may_not);
    let stands = |may_not| kept::stands(&folder, Some(&wanted), None, may_not);

    assert!(write(&may_not).expect("written"));
    let said = fs::read_to_string(&mark).expect("its mark");
    assert!(
        said.starts_with(&format!("{own} may not be passed on")),
        "{said}"
    );
    // the two files, the one mark and SHA256SUMS
    assert_eq!(fs::read_dir(&folder).expect("folder").count(), 4);
    assert_eq!(kept::files(&folder).expect("its files"), wanted);
    let source = dir.join("source");
    kept::take(&folder, &wanted, &source).expect("a later pack takes it");
    assert_eq!(
        fs::read_dir(&source).expect("source").count(),
        2,
        "the files alone"
    );

    // the same pack again leaves it; one that marks other files is refused, since the folder is never changed
    assert!(!write(&may_not).expect("the same"));
    let was = snapshot(&folder);
    let err = stands(&NotPassedOn::new()).expect_err("it may be passed on now");
    assert!(err.contains("marked as if it may not"), "{err}");
    let both: NotPassedOn = found.values().map(|file| sha256(file)).collect();
    let err = write(&both).expect_err("the other may not either");
    assert!(
        err.contains("not marked so") && err.contains(other),
        "{err}"
    );
    assert_eq!(snapshot(&folder), was);

    // a copy that lost the mark is refused by sha256sum and by osfact, which names it
    fs::remove_file(&mark).expect("lost");
    let check = Command::new("sha256sum")
        .current_dir(&folder)
        .args(["-c", "--strict", kept::SUMS])
        .output()
        .expect("sha256sum runs");
    assert!(!check.status.success());
    let err = kept::check(&folder, &wanted).expect_err("no mark");
    assert!(err.contains(&format!("{own}{}", kept::MARK)), "{err}");
    // a mark of no file of the folder is refused too
    fs::write(folder.join(format!("gone_1_all.deb{}", kept::MARK)), "").expect("a stray mark");
    let err = kept::check(&folder, &wanted).expect_err("a stray mark");
    assert!(err.contains("marks of no pinned package's file"), "{err}");
}

/// A folder kept before there were marks is still installed from: the one the pack writes has them.
#[test]
fn a_kept_folder_without_marks_is_taken_and_the_one_written_from_it_has_them() {
    let dir = scratch("kept-unmarked");
    let (old, new) = (dir.join("old"), dir.join("new"));
    let name = "own_1_all.deb".to_string();
    let found: BTreeMap<String, PathBuf> = [(name.clone(), fixtures().join("boot/ramdisk"))].into();
    let wanted: BTreeSet<String> = [name].into();
    let may_not: NotPassedOn = found.values().map(|file| sha256(file)).collect();
    let tools = BTreeMap::new();
    kept::write(&old, &wanted, &found, &tools, &NotPassedOn::new()).expect("as it was before");
    kept::check(&old, &wanted).expect("still taken");
    kept::write(&new, &wanted, &found, &tools, &may_not).expect("marked");
    // OUT/kept of a pack made from the old one: the same files, so it stands
    kept::stands(&new, Some(&wanted), Some(&old), &may_not).expect("stands");
    let err = kept::stands(&old, Some(&wanted), None, &may_not).expect_err("an OUT without marks");
    assert!(err.contains("not marked so"), "{err}");
}

/// Every file of a folder with its content.
fn snapshot(folder: &Path) -> BTreeMap<String, Vec<u8>> {
    fs::read_dir(folder)
        .expect("folder")
        .map(|e| e.expect("entry"))
        .map(|e| {
            let name = e.file_name().into_string().expect("utf-8");
            (name, fs::read(e.path()).expect("read"))
        })
        .collect()
}

/// A pack that would keep other files than OUT/kept holds is refused before anything is built: nothing is downloaded,
/// written or changed (these run without the network because of it).
/// The root alone is made into the one folder OUT (a pack gets a folder of its own, tests/pack_folder.rs).
#[test]
fn a_root_into_an_out_whose_kept_folder_it_would_not_write_is_refused_before_anything_is_built() {
    let dir = scratch("kept-reused");
    let (pins, names) = pins_of_the_captured_root(&dir);
    let out = dir.join("out");
    fs::create_dir_all(&out).expect("out");
    let older = out.join("kept");
    fs::rename(kept_folder(&dir, &names), &older).expect("an older pack's");
    let was = snapshot(&older);
    let root_now = |extra: &[&str]| -> Output {
        Command::new(env!("CARGO_BIN_EXE_osfact"))
            .args(["rootfs", "now", "--device"])
            .arg(device())
            .arg("--distro")
            .arg(common::alpine_file())
            .arg("--out")
            .arg(&out)
            .args(extra)
            .output()
            .expect("osfact runs")
    };
    let refused = |extra: &[&str]| -> String {
        let run = root_now(extra);
        let said = refusal(&run);
        assert!(said.contains(&older.display().to_string()), "{said}");
        assert!(
            !out.join("work").exists() && !out.join("distribution.toml").exists(),
            "something was built"
        );
        assert_eq!(snapshot(&older), was);
        said
    };
    // no pins: it may install newer versions
    let said = refused(&[]);
    assert!(said.contains("--pins"), "{said}");
    // pins of another set
    let fewer = dir.join("fewer");
    let text = fs::read_to_string(&pins).expect("pins");
    let last = text.lines().last().expect("a pin");
    fs::write(&fewer, text.replace(&format!("{last}\n"), "")).expect("pins");
    refused(&["--pins", fewer.to_str().expect("utf-8")]);
    // the same names, other files to install from
    let other = kept_folder(&dir, &names);
    fs::copy(fixtures().join("boot/kernel"), other.join(&names[2])).expect("other bytes");
    sums(&other, &names);
    let said = refused(&[
        "--pins",
        pins.to_str().expect("utf-8"),
        "--kept",
        other.to_str().expect("utf-8"),
    ]);
    assert!(said.contains(kept::SUMS), "{said}");

    // its own files: taken
    let run = root_now(&[
        "--dry-run",
        "--pins",
        pins.to_str().expect("utf-8"),
        "--kept",
        older.to_str().expect("utf-8"),
    ]);
    assert!(
        run.status.success(),
        "{}",
        String::from_utf8_lossy(&run.stderr)
    );
    assert_eq!(snapshot(&older), was);
}

#[test]
fn whatever_in_a_kept_folder_is_no_regular_file_is_refused_by_name() {
    let dir = scratch("kept-irregular");
    let (pins, names) = pins_of_the_captured_root(&dir);
    let folder = kept_folder(&dir, &names);
    // a link in a pinned file's place, to the very bytes SHA256SUMS lists
    fs::remove_file(folder.join(&names[0])).expect("removed");
    std::os::unix::fs::symlink(fixtures().join("boot/ramdisk"), folder.join(&names[0]))
        .expect("a link");
    fs::create_dir(folder.join("a-folder")).expect("a folder");
    let said = refusal(&dry_run(&dir, &pins, &folder));
    for name in [names[0].as_str(), "a-folder"] {
        assert!(
            said.contains(&format!("{name} is not a regular file")),
            "{name}: {said}"
        );
    }
}

#[test]
fn a_missing_file_and_an_altered_one_are_named_together() {
    let dir = scratch("kept-together");
    let (pins, names) = pins_of_the_captured_root(&dir);
    let folder = kept_folder(&dir, &names);
    fs::remove_file(folder.join(&names[0])).expect("removed");
    fs::copy(fixtures().join("boot/kernel"), folder.join(&names[3])).expect("altered");
    let said = refusal(&dry_run(&dir, &pins, &folder));
    assert!(
        said.contains(names[0].as_str()) && said.contains(names[3].as_str()),
        "{said}"
    );
}

/// The build tools' folder of a kept folder: the files the shared Alpine's pins of the host's tools name.
fn with_tools(folder: &Path) -> PathBuf {
    let p = walleye_s_alpine();
    let tools = folder.join(kept::TOOLS);
    fs::create_dir_all(&tools).expect("tools");
    let names: Vec<String> = Apk
        .fetches(&p, std::env::consts::ARCH, "aarch64")
        .expect("fetches")
        .into_iter()
        .map(|f| f.file)
        .collect();
    for name in &names {
        fs::copy(fixtures().join("boot/ramdisk"), tools.join(name)).expect("a tool");
    }
    sums(&tools, &names);
    tools
}

#[test]
fn a_dry_run_with_a_kept_folder_lists_what_the_real_run_does() {
    let dir = scratch("kept-listed");
    let (pins, names) = pins_of_the_captured_root(&dir);
    let folder = kept_folder(&dir, &names);
    let listed = |folder: &Path| -> String {
        let run = dry_run(&dir, &pins, folder);
        assert!(
            run.status.success(),
            "{}",
            String::from_utf8_lossy(&run.stderr)
        );
        String::from_utf8_lossy(&run.stdout).into_owned()
    };
    let said = common::packing::as_in_out(&listed(&folder));
    let source = dir.join("out/work/source");
    for want in [
        format!("apk.static --keys-dir {}", dir.join("out/work/").display()),
        format!("-X {}", source.join("repo").display()),
        "--no-network".into(),
        "add --virtual zz-osfact-pins".into(),
    ] {
        assert!(said.contains(&want), "`{want}` is not listed:\n{said}");
    }
    // no repository is listed, and the install is not said to be the unpinned one
    assert!(!said.contains("-X https://"), "{said}");
    assert!(!said.contains("unpinned"), "{said}");
    // what a root was installed from is kept once every image is made and held: a refused pack keeps nothing
    let at = |line: &str| said.find(line).expect(line);
    assert!(
        at("keep the package files") > at("root image: gzip"),
        "{said}"
    );
    // a folder without the build tools: they are fetched as before, and that is said
    assert!(
        said.contains("curl ") && said.contains("is not in"),
        "{said}"
    );

    let tools = with_tools(&folder);
    let said = listed(&folder);
    assert!(
        said.contains(&format!("from {}", tools.display())),
        "{said}"
    );
    assert!(!said.contains("curl "), "{said}");

    // the tools' folder is held to its own SHA256SUMS
    let altered = fs::read_dir(&tools)
        .expect("tools")
        .map(|e| e.expect("entry").path())
        .find(|p| !p.ends_with(kept::SUMS))
        .expect("a tool");
    fs::copy(fixtures().join("boot/kernel"), &altered).expect("altered");
    let err = refusal(&dry_run(&dir, &pins, &folder));
    assert!(err.contains(&altered.display().to_string()), "{err}");
}

/// apk downloads no package of installed size 0 while it installs (alpine-base and udev-init-scripts of a real root):
/// each file is fetched by name and version instead, after the install.
#[test]
fn apk_fetches_every_package_of_a_root_at_its_version_from_the_repositories_the_install_reads() {
    let p = walleye_s_alpine();
    let versions = pinned::read(&pinned::text(
        &Apk.installed_versions(INSTALLED).expect("the database"),
    ))
    .expect("pins");
    // the captured root holds a package with no files of its own
    let empty = INSTALLED
        .split("\n\n")
        .find(|stanza| stanza.lines().any(|l| l == "I:0"))
        .expect("a package of size 0");
    assert!(empty.lines().any(|l| l == "P:alpine-base"), "{empty}");
    let fetch = Apk
        .fetch(
            &p,
            &tools(),
            &versions,
            "aarch64",
            Path::new("/w/empty"),
            Path::new("/w/fetched"),
        )
        .join(" ");
    let repositories = |command: &str| -> Vec<String> {
        command
            .split(" -X ")
            .skip(1)
            .map(|rest| rest.split_whitespace().next().unwrap_or_default().into())
            .collect()
    };
    let install = common::install_command(&Apk, &p, &tools(), "/t", "aarch64").join(" ");
    assert_eq!(repositories(&fetch), repositories(&install), "{fetch}");
    for want in [
        "/w/apk.static --root /w/empty --keys-dir /w/keys --arch aarch64 --no-cache --no-interactive ",
        " fetch --recursive --output /w/fetched ",
        " alpine-base=3.24.4-r0",
    ] {
        assert!(fetch.contains(want), "`{want}` is not in: {fetch}");
    }
    for v in &versions {
        assert!(
            fetch.contains(&format!(" {}={}", v.name, v.version)),
            "{} is not fetched: {fetch}",
            v.name
        );
    }
    assert!(!fetch.contains("--allow-untrusted"), "{fetch}");
}

#[test]
fn apk_reads_the_checksum_a_root_records_for_each_package_s_file() {
    let sums = Apk.checksums(INSTALLED).expect("the database");
    assert_eq!(
        sums.len(),
        Apk.installed_versions(INSTALLED).expect("read").len()
    );
    let base = INSTALLED
        .split("\n\n")
        .find(|stanza| stanza.lines().any(|l| l == "P:alpine-base"))
        .expect("alpine-base");
    let line = base.lines().find_map(|l| l.strip_prefix("C:")).expect("C:");
    assert_eq!(sums.get("alpine-base").map(String::as_str), Some(line));
    let err = Apk
        .checksums("P:musl\nV:1\n")
        .expect_err("a package without its checksum");
    assert!(err.contains("musl"), "{err}");
}

fn tools() -> Tools {
    Tools {
        installer: "/w/apk.static".into(),
        keys: "/w/keys".into(),
        work: "/w".into(),
    }
}

fn walleye_s_alpine() -> osfact::distro::Profile {
    osfact::distro::read(&fs::read_to_string(common::alpine_file()).expect("alpine"))
        .expect("alpine reads")
}

fn commands(steps: &[InstallStep]) -> Vec<String> {
    steps
        .iter()
        .filter_map(|step| match step {
            InstallStep::Run(command) | InstallStep::Only { command, .. } => {
                Some(command.join(" "))
            }
            InstallStep::Write { .. } | InstallStep::Join { .. } => None,
            other => panic!("apk asks for no such step: {other:?}"),
        })
        .collect()
}

#[test]
fn apk_installs_from_a_kept_source_and_from_nowhere_else() {
    let mut p = walleye_s_alpine();
    p.pinned = pinned::read("package musl 1.2.6-r3\n").expect("a pin");
    let steps = Apk
        .root_tree(
            &p,
            &tools(),
            Path::new("/t"),
            "aarch64",
            Source::Kept(Path::new("/w/source")),
        )
        .expect("installs");
    let said = commands(&steps);
    assert_eq!(said.len(), 3, "{said:?}");
    for command in &said {
        for want in [
            " --keys-dir /w/source/keys ",
            " --no-network ",
            " -X /w/source/repo ",
        ] {
            assert!(command.contains(want), "`{want}` is not in: {command}");
        }
        assert_eq!(command.matches(" -X ").count(), 1, "{command}");
        assert!(!command.contains("https://"), "{command}");
        assert!(!command.contains("--allow-untrusted"), "{command}");
    }
}

#[test]
fn apk_takes_a_kept_file_only_when_a_trusted_key_signed_it_and_it_is_of_the_root_s_architecture() {
    let apk = Apk.kept().expect("apk keeps");
    let source = Path::new("/w/source");
    assert_eq!(
        apk.files_dir(source, "aarch64"),
        Path::new("/w/source/repo/aarch64")
    );
    let files = [PathBuf::from("/w/source/repo/aarch64/musl-1.2.6-r3.apk")];
    let steps = apk.source(&files, &tools(), source, "aarch64");
    let said = commands(&steps);
    // each file is read whole and held to its signature before any index is made of it
    let apk_said: Vec<&String> = said
        .iter()
        .filter(|c| c.starts_with("/w/apk.static "))
        .collect();
    assert_eq!(
        apk_said.first().map(|c| c.as_str()),
        Some("/w/apk.static --keys-dir /w/keys verify /w/source/repo/aarch64/musl-1.2.6-r3.apk")
    );
    let indexes: Vec<&String> = said.iter().filter(|c| c.contains(" index ")).collect();
    assert_eq!(indexes.len(), 2, "{said:?}");
    for index in &indexes {
        // the distribution's keys (and our repositories', written into that folder), never the source's own key
        assert!(index.contains(" --keys-dir /w/keys "), "{index}");
        assert!(index.ends_with("musl-1.2.6-r3.apk"), "{index}");
    }
    // as the files say it, then as Alpine's own index says it
    assert!(!indexes[0].contains("--rewrite-arch"), "{}", indexes[0]);
    assert!(
        indexes[1].contains("--rewrite-arch aarch64"),
        "{}",
        indexes[1]
    );
    assert!(steps.iter().any(|step| matches!(
        step,
        InstallStep::Only { field: "A:", allowed, .. } if allowed == &["aarch64", "noarch"]
    )));
    assert!(!said.iter().any(|c| c.contains("--allow-untrusted")));
    // the key the folder's index is signed with lives for the one pack
    assert!(
        said.last()
            .is_some_and(|c| c.starts_with("rm ") && c.ends_with("/w/source/sign.key")),
        "{said:?}"
    );
}

/// OUT's image set lists FILES in order, each with its format, and the length and sum the file has (item
/// osfact-writes-its-image-set).
fn set_lists(out: &Path, files: &[(&str, &str)]) {
    let text = fs::read_to_string(out.join(image_set::FILE)).expect("an image set");
    let set = image_set::ImageSet::read(&text).expect("it reads");
    assert_eq!(set.compatible, "google-walleye");
    let listed: Vec<_> = set
        .files
        .iter()
        .map(|f| (f.filename.as_str(), f.format.as_str()))
        .collect();
    assert_eq!(listed, files);
    for file in &set.files {
        let at = out.join(file.filename.as_str());
        assert_eq!(file.size, fs::metadata(&at).expect("a file").len());
        assert_eq!(file.sha256.as_str(), sha256(&at));
    }
}

/// The first test of the need: the archive no longer serves what a proven root holds, and the root is packed again to
/// the same bytes from what the first pack kept.
#[test]
#[ignore = "builds for real: needs the network, user namespaces, mke2fs, gzip, openssl, sha256sum"]
fn a_pack_from_a_kept_folder_is_the_same_bytes_while_no_repository_answers() {
    let dir = scratch("kept-real");
    let ok = |run: &Output| {
        assert!(
            run.status.success(),
            "osfact pack now failed: {}\n{}",
            String::from_utf8_lossy(&run.stderr),
            String::from_utf8_lossy(&run.stdout)
        )
    };
    let packed = |run: &Output| {
        ok(run);
        pack_folder(run)
    };
    let first = packed(&pack_now(
        &dir.join("one"),
        &dir,
        &common::alpine_file(),
        &[],
    ));
    let packages = first.join("packages");
    let held = fs::read_to_string(&packages)
        .expect("OUT/packages")
        .lines()
        .count();
    let folder = first.join("kept");
    let check = Command::new("sha256sum")
        .current_dir(&folder)
        .args(["-c", "--strict", "--quiet", kept::SUMS])
        .status()
        .expect("sha256sum runs");
    assert!(check.success(), "OUT/kept fails its SHA256SUMS");
    assert_eq!(
        fs::read_dir(&folder).expect("OUT/kept").count(),
        held + 2,
        "one file per package of the root (alpine-base and others of installed size 0, which the install downloads \
         none of), SHA256SUMS and the tools' folder"
    );
    // apk.static, the keys package and the emulator of a foreign root, and their SHA256SUMS
    assert_eq!(
        fs::read_dir(folder.join(kept::TOOLS))
            .expect("OUT/kept/tools")
            .count(),
        4
    );

    // a distribution whose every repository is gone: the mirror's and ours answer nowhere
    let gone = dir.join("gone.toml");
    let text = fs::read_to_string(common::alpine_file()).expect("alpine");
    let mut profile = osfact::distro::read(&text).expect("alpine reads");
    profile.distro.mirror = "https://mirror.invalid/alpine".into();
    for repo in &mut profile.repository {
        repo.url = "https://repository.invalid/alpine".into();
    }
    fs::write(&gone, osfact::distro::write(&profile).expect("written")).expect("gone.toml");
    // a new OUT: the build tools come from the kept folder too, as the mirror answers nothing
    let again = |out: &Path, folder: &Path| {
        pack_now(
            out,
            &dir,
            &gone,
            &[
                "--pins",
                packages.to_str().expect("utf-8"),
                "--kept",
                folder.to_str().expect("utf-8"),
            ],
        )
    };
    let second = packed(&again(&dir.join("two"), &folder));
    assert_eq!(
        second.file_name(),
        first.file_name(),
        "the same images, the same name"
    );
    for file in ["rootfs.img", "root.tar.gz", "packages", "kept/SHA256SUMS"] {
        assert_eq!(
            sha256(&first.join(file)),
            sha256(&second.join(file)),
            "{file} of the pack from the kept folder is not the first pack's"
        );
    }
    set_lists(
        &second,
        &[
            ("rootfs.img", "ext4"),
            ("boot.img", "android-bootimg"),
            ("root.tar.gz", "tar+gzip"),
        ],
    );

    // the root alone, from the same folder: a pack's root, and a set that lists nothing else
    let alone = dir.join("alone");
    let run = Command::new(env!("CARGO_BIN_EXE_osfact"))
        .args(["rootfs", "now", "--device"])
        .arg(device())
        .arg("--distro")
        .arg(&gone)
        .arg("--pins")
        .arg(&packages)
        .arg("--kept")
        .arg(&folder)
        .arg("--out")
        .arg(&alone)
        .output()
        .expect("osfact runs");
    ok(&run);
    for file in ["rootfs.img", "packages", "kept/SHA256SUMS"] {
        assert_eq!(
            sha256(&first.join(file)),
            sha256(&alone.join(file)),
            "{file} of the root made alone is not a pack's"
        );
    }
    set_lists(&alone, &[("rootfs.img", "ext4")]);

    // altered data, a file no key signed and a file of another architecture are each refused for apk's own reason,
    // whatever SHA256SUMS says of them
    let files = |folder: &Path| -> Vec<String> {
        fs::read_dir(folder)
            .expect("folder")
            .map(|e| e.expect("entry"))
            .filter(|e| e.path().is_file())
            .map(|e| e.file_name().into_string().expect("utf-8"))
            .filter(|name| name != kept::SUMS)
            .collect()
    };
    let musl = files(&folder)
        .into_iter()
        .find(|name| name.starts_with("musl-1"))
        .expect("musl is in every Alpine root");
    // one bit of the signed package's data, the middle of the file
    let mut altered = fs::read(folder.join(&musl)).expect("musl");
    let middle = altered.len() / 2;
    altered[middle] ^= 1;
    let altered_file = dir.join("altered.apk");
    fs::write(&altered_file, altered).expect("altered");
    // a package apk makes and no key signs
    let content = dir.join("unsigned-content");
    fs::create_dir_all(&content).expect("content");
    fs::copy(fixtures().join("boot/ramdisk"), content.join("file")).expect("a file");
    let unsigned = dir.join("unsigned.apk");
    let made = Command::new("unshare")
        .args(["--map-auto", "--map-root-user", "--"])
        .arg(first.join("work/tools/sbin/apk.static"))
        .args(["mkpkg", "-I", "name:musl", "-I", "version:1-r0"])
        .args(["-I", "arch:aarch64", "--files"])
        .arg(&content)
        .arg("--output")
        .arg(&unsigned)
        .status()
        .expect("apk mkpkg runs");
    assert!(made.success(), "apk mkpkg made no package");
    // a package of the host's architecture, signed by the distribution
    let foreign = fs::read_dir(folder.join(kept::TOOLS))
        .expect("OUT/kept/tools")
        .map(|e| e.expect("entry").path())
        .find(|p| p.to_string_lossy().contains("apk-tools-static"))
        .expect("the host's apk tools");
    for (case, stand_in, reason) in [
        (
            "altered",
            &altered_file,
            "file format is invalid or inconsistent",
        ),
        ("unsigned", &unsigned, "UNTRUSTED signature"),
        ("foreign", &foreign, "A:x86_64"),
    ] {
        let changed = dir.join(format!("kept-{case}"));
        copy_folder(&folder, &changed);
        fs::copy(stand_in, changed.join(&musl)).expect("another file");
        sums(&changed, &files(&changed));
        let out = dir.join(case);
        let err = refusal(&again(&out, &changed));
        assert!(err.contains(reason), "{case}: {err}");
        // refused before anything of it is unpacked into a root, and the one-pack key does not stay; what was made is
        // left in the folder the pack was building in, which the refusal names
        let left = fs::read_dir(&out)
            .expect("the root of packs")
            .next()
            .expect("the folder of the refused pack")
            .expect("entry")
            .path();
        assert!(err.contains(&left.display().to_string()), "{case}: {err}");
        assert!(
            !left.join("work/tree-1").exists(),
            "{case}: a root was made"
        );
        assert!(
            !left.join("work/source").exists(),
            "{case}: the source stays"
        );
    }
}

fn copy_folder(from: &Path, to: &Path) {
    fs::create_dir_all(to).expect("folder");
    for entry in fs::read_dir(from).expect("folder") {
        let entry = entry.expect("entry");
        let at = to.join(entry.file_name());
        if entry.path().is_dir() {
            copy_folder(&entry.path(), &at);
        } else {
            fs::copy(entry.path(), at).expect("copied");
        }
    }
}
