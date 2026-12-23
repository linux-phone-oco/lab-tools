//! Item osfact-takes-a-package-the-lab-keeps-to-itself (docs decision
//! 2026-12-23-a-package-file-of-the-lab-is-said-in-device-toml): a package that is only a file in the lab goes into a
//! root from that file. A part names it as any other; `device.toml` says which file it is (`[package_files]`); no
//! source of the root names it; whether it may be passed on is said per package, and nothing said counts as may not.
//!
//! Where each expected value comes from (a check names its source):
//! the keys and rules: the decision; `dir` as `[images] dir` (lpoco-manifest: relative, no `..`);
//! tests/fixtures/deb/lab-print-uris.txt and lab-control.txt: captured 2026-12-23 in osfact's Debian tool folder
//!   (the kept files of a root of snapshot 20261218T000000Z), apt 3.0.4: `apt-get update --error-on=any` with
//!   `deb [trusted=yes] copy:///srv/lab ./` and a `Packages` of `dpkg-deb --field` plus Filename, Size and SHA256,
//!   then `apt-get --yes --print-uris install osfact-lab-proof`; the package is a .deb made with `ar` and `tar`;
//! a deb file's name without the version's epoch: Debian policy 5.6.12;
//! a flat repository's source line (`deb URL ./`) and `trusted=yes`: sources.list(5).

mod common;

use common::packing::{scratch, sha256};
use osfact::composition;
use osfact::deb::Deb;
use osfact::declaration;
use osfact::distro;
use osfact::kept;
use osfact::pack::{self, ImageRequest, RootRequest};
use osfact::package_file::{self, PackageName};
use osfact::pinned;
use osfact::pkgformat::{InstallStep, PackageFormat, Source};
use osfact::relations;
use osfact::rootfs;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn named(name: &str) -> PackageName {
    PackageName::try_from(name.to_string()).expect("a name")
}

/// What the command says, and whether it ended well.
fn osfact(args: &[&str]) -> (bool, String) {
    let run = Command::new(env!("CARGO_BIN_EXE_osfact"))
        .args(args)
        .output()
        .expect("osfact runs");
    let said = [run.stdout, run.stderr].concat();
    (
        run.status.success(),
        String::from_utf8_lossy(&said).into_owned(),
    )
}

const NAME: &str = "osfact-lab-proof";
const CONTROL: &str = include_str!("fixtures/deb/lab-control.txt");
/// The sha256 of the file the fixtures were captured of.
const SUM: &str = "bf088bad1d54ffc86210d28f45ec50e85808ecb1baa322b3c906da9036922c45";

fn declaration_with(tables: &str) -> String {
    format!("[device]\ncodename = \"lab-phone\"\narch = \"aarch64\"\n{tables}")
}

fn files_table(dir: &str, name: &str, file: &str, sum: &str, more: &str) -> String {
    format!("[package_files]\ndir = \"{dir}\"\n\n[package_files.debian.{name}]\nfile = \"{file}\"\nsha256 = \"{sum}\"\n{more}")
}

#[test]
fn a_declaration_says_which_file_a_package_is() {
    let good = declaration_with(&files_table("packages", NAME, "a_1~lab_all.deb", SUM, ""));
    declaration::check(&good).expect("reads");
    let passed_on = files_table("packages", NAME, "a.deb", SUM, "may_be_passed_on = true\n");
    declaration::check(&declaration_with(&passed_on)).expect("reads");
    for (tables, word) in [
        (
            files_table("/srv/packages", NAME, "a.deb", SUM, ""),
            "/srv/packages",
        ),
        (
            files_table("~/packages", NAME, "a.deb", SUM, ""),
            "~/packages",
        ),
        (
            files_table("../packages", NAME, "a.deb", SUM, ""),
            "../packages",
        ),
        (
            files_table("packages", NAME, "old/a.deb", SUM, ""),
            "old/a.deb",
        ),
        (files_table("packages", NAME, "-a.deb", SUM, ""), "-a.deb"),
        (files_table("packages", NAME, "a.deb", "abc", ""), "abc"),
        (
            files_table("packages", "\"Two Words\"", "a.deb", SUM, ""),
            "Two Words",
        ),
        (
            files_table("packages", NAME, "a.deb", SUM, "shared = true\n"),
            "shared",
        ),
        ("[package_files]\n".to_string(), "dir"),
    ] {
        let e = declaration::check(&declaration_with(&tables)).expect_err(&tables);
        assert!(e.contains(word), "{tables}: {e}");
    }
}

/// A lab of one device: its declaration, a part of its own that names the package, and the folder of the files.
struct Lab {
    dir: PathBuf,
}

impl Lab {
    fn new(name: &str, packages: &str, more: &str) -> Lab {
        let dir = scratch(name);
        fs::create_dir_all(dir.join("parts/lab")).expect("parts");
        fs::create_dir_all(dir.join("packages")).expect("packages");
        fs::write(dir.join("packages/proof.deb"), "the file\n").expect("the file");
        fs::write(
            dir.join("parts/lab/proof.toml"),
            format!("for = \"the proof of a package file\"\npackages = [{packages}]\n"),
        )
        .expect("the part");
        let lab = Lab { dir };
        let sum = sha256(&lab.dir.join("packages/proof.deb"));
        let composition = "\n[[composition]]\ndistribution = \"debian\"\n[[composition.part]]\nname = \"lab/proof\"\n\n";
        let files = files_table("packages", NAME, "proof.deb", &sum, more);
        lab.declare(&format!("{composition}{files}"));
        lab
    }

    fn declare(&self, tables: &str) {
        fs::write(self.dir.join("device.toml"), declaration_with(tables)).expect("device.toml");
    }

    fn request(&self, kept: Option<&Path>) -> RootRequest {
        RootRequest {
            device_file: self.dir.join("device.toml"),
            distro_file: common::distribution_file("debian"),
            commons: None,
            with: Vec::new(),
            pins: None,
            kept: kept.map(Path::to_path_buf),
            kept_tools: false,
            image: None,
            out: self.dir.join("out"),
            size_mib: 2048,
            dry_run: true,
        }
    }

    fn composed(&self) -> Result<distro::Profile, String> {
        pack::distribution_of(&self.request(None)).map(|image| image.profile)
    }
}

#[test]
fn a_part_s_package_given_as_a_file_is_the_file_the_root_is_built_from() {
    let lab = Lab::new("files-taken", "\"osfact-lab-proof\"", "");
    let profile = lab.composed().expect("composes");
    let [given] = &profile.package_file[..] else {
        panic!("one package file: {:?}", profile.package_file);
    };
    assert_eq!(given.name.as_str(), NAME);
    assert!(!given.may_be_passed_on, "nothing said counts as may not");
    let file = given.file.as_deref().expect("the lab's file");
    assert_eq!(
        file,
        fs::canonicalize(lab.dir.join("packages/proof.deb")).expect("there")
    );
    assert!(profile.distro.packages.contains(&NAME.to_string()));
    // the composed distribution carries it to the root build
    let text = distro::write(&profile).expect("written");
    assert_eq!(
        distro::read(&text).expect("reads").package_file,
        profile.package_file
    );
}

#[test]
fn a_file_that_is_not_there_or_is_another_stops_the_pack_by_the_package_s_name() {
    let lab = Lab::new("files-gone", "\"osfact-lab-proof\"", "");
    fs::write(lab.dir.join("packages/proof.deb"), "another file\n").expect("changed");
    let e = lab.composed().expect_err("another file");
    assert!(e.contains(NAME) && e.contains("sha256"), "{e}");
    fs::remove_file(lab.dir.join("packages/proof.deb")).expect("removed");
    let e = lab.composed().expect_err("no file");
    assert!(e.contains(NAME) && e.contains("packages/proof.deb"), "{e}");
    // from a kept folder the files are the kept ones: the lab's are not asked for
    let kept = lab.dir.join("kept");
    let image = pack::distribution_of(&lab.request(Some(&kept))).expect("composes");
    let [given] = &image.profile.package_file[..] else {
        panic!("one package file");
    };
    assert_eq!(given.file, None);
}

#[test]
fn a_file_of_a_package_the_image_does_not_name_is_not_taken() {
    let lab = Lab::new("files-unnamed", "\"rmtfs\"", "");
    fs::remove_file(lab.dir.join("packages/proof.deb")).expect("not asked for");
    let profile = lab.composed().expect("composes");
    assert!(
        profile.package_file.is_empty(),
        "{:?}",
        profile.package_file
    );
}

#[test]
fn a_distribution_s_own_file_names_no_package_file() {
    let text = fs::read_to_string(common::distribution_file("debian")).expect("distribution");
    let own = format!(
        "{text}\n[[package_file]]\nname = \"a\"\nsha256 = \"{SUM}\"\nmay_be_passed_on = true\n"
    );
    let refused = distro::only_the_distro(&distro::read(&own).expect("reads"));
    assert!(
        refused.iter().any(|r| r.contains("package_file")),
        "{refused:?}"
    );
}

/// The steps of a deb install of the lab's composed profile.
fn steps(lab: &Lab) -> Vec<InstallStep> {
    let profile = lab.composed().expect("composes");
    Deb.root_tree(
        &profile,
        &Deb.tools(Path::new("/w")),
        Path::new("/t"),
        "aarch64",
        Source::Archive,
    )
    .expect("steps")
}

fn written<'a>(steps: &'a [InstallStep], file: &str) -> &'a str {
    steps
        .iter()
        .find_map(|s| match s {
            InstallStep::Write { path, text } if path.ends_with(file) => Some(text.as_str()),
            _ => None,
        })
        .unwrap_or_else(|| panic!("nothing writes {file}"))
}

const LAB_SOURCE: &str = "deb [trusted=yes] copy:///srv/lab ./";

#[test]
fn a_deb_build_installs_the_file_from_a_source_of_its_own_and_no_source_of_the_root_names_it() {
    let lab = Lab::new("files-deb", "\"osfact-lab-proof\"", "");
    let steps = steps(&lab);
    // apt lists from it, mmdebstrap installs from it
    assert!(written(&steps, "srv/sources.list").contains(LAB_SOURCE));
    let commands: Vec<String> = steps
        .iter()
        .filter_map(|s| match s {
            InstallStep::Run(c) => Some(c.join(" ")),
            _ => None,
        })
        .collect();
    let install = commands
        .iter()
        .find(|c| c.contains(" mmdebstrap --mode=root"))
        .expect("mmdebstrap runs");
    assert!(install.ends_with(LAB_SOURCE), "{install}");
    // what apt lists is read from the source too, and held to what the declaration says
    let (indexes, places, files) = steps
        .iter()
        .find_map(|s| match s {
            InstallStep::Needed {
                indexes,
                places,
                files,
                ..
            } => Some((indexes, places, files)),
            _ => None,
        })
        .expect("asked");
    let profile = lab.composed().expect("composes");
    assert_eq!(files.given, profile.package_file);
    assert!(indexes.iter().any(|i| i
        .print
        .last()
        .is_some_and(|p| p.ends_with("srv/lab/Packages"))));
    assert!(places
        .iter()
        .any(|p| p.prefix == "copy:/srv/lab/" && p.url.is_none()));
    // the source is made before apt reads the sources
    let made = steps
        .iter()
        .position(|s| matches!(s, InstallStep::GivenSource { .. }))
        .expect("the source is made");
    let read = steps
        .iter()
        .position(
            |s| matches!(s, InstallStep::Run(c) if c.last().is_some_and(|w| w == "--error-on=any")),
        )
        .expect("apt update");
    assert!(made < read);
    // no source of the finished root names it, this machine or a folder
    let own = written(&steps, "etc/apt/sources.list");
    for word in ["srv/lab", "file:", "copy:", "127.0.0.1", "trusted"] {
        assert!(!own.contains(word), "{word}: {own}");
    }
    assert!(own.starts_with("deb http"), "{own}");
}

#[test]
fn a_deb_index_line_of_a_file_is_its_control_with_its_name_size_and_sum() {
    let (file, stanza) = Deb
        .file_stanza(NAME, CONTROL, "arm64", 756, SUM)
        .expect("a stanza");
    // the name the archive would serve it under: no epoch (policy 5.6.12)
    assert_eq!(file, "osfact-lab-proof_1.0-1_all.deb");
    assert_eq!(
        stanza,
        format!(
            "{}\nFilename: {file}\nSize: 756\nSHA256: {SUM}\n",
            CONTROL.trim_end()
        )
    );
    let e = Deb
        .file_stanza("another", CONTROL, "arm64", 756, SUM)
        .expect_err("another package");
    assert!(e.contains("another") && e.contains(NAME), "{e}");
    let for_amd64 = CONTROL.replace("Architecture: all", "Architecture: amd64");
    let e = Deb
        .file_stanza(NAME, &for_amd64, "arm64", 756, SUM)
        .expect_err("another machine kind");
    assert!(e.contains("amd64") && e.contains("arm64"), "{e}");
    let two = format!("{CONTROL}\nPackage: libc6\n");
    let e = Deb
        .file_stanza(NAME, &two, "arm64", 756, SUM)
        .expect_err("a second entry of the index");
    assert!(e.contains("empty line"), "{e}");
}

#[test]
fn an_apk_root_takes_no_package_file_yet_and_says_so() {
    let lab = Lab::new("files-apk", "\"osfact-lab-proof\"", "");
    let mut profile =
        distro::read(&fs::read_to_string(common::alpine_file()).expect("alpine")).expect("reads");
    profile.package_file = lab.composed().expect("composes").package_file;
    let apk = osfact::apk::Apk;
    let e = apk
        .root_tree(
            &profile,
            &apk.tools(Path::new("/w")),
            Path::new("/t"),
            "aarch64",
            Source::Archive,
        )
        .expect_err("refused");
    assert!(e.contains(NAME) && e.contains("deb"), "{e}");
}

#[test]
fn a_root_says_each_package_it_took_from_a_file_and_whether_it_may_be_passed_on() {
    let files = [
        pinned::FromFile {
            name: named("a"),
            sha256: osfact::declaration::Sha256Word::new(SUM).expect("a sum"),
            may_be_passed_on: false,
        },
        pinned::FromFile {
            name: named("b"),
            sha256: osfact::declaration::Sha256Word::new(SUM).expect("a sum"),
            may_be_passed_on: true,
        },
    ];
    let versions = [("a".to_string(), "1".to_string())].into();
    let text = pinned::root_text(Some("20261218T000000Z"), &files, &versions);
    assert_eq!(
        text,
        format!("date 20261218T000000Z\nfile a {SUM} may-not-be-passed-on\nfile b {SUM} may-be-passed-on\npackage a 1\n")
    );
    // the same file is the pins of a later pack
    let pins = pinned::read(&text).expect("pins");
    assert_eq!(pins.len(), 1);
    assert_eq!(pinned::from_files(&text).expect("the files"), files);
    let e = pinned::read("file a abc may-be-passed-on\n").expect_err("no sum");
    assert!(e.contains("abc"), "{e}");
    let e = pinned::from_files(&format!("file a {SUM} perhaps\n")).expect_err("no word");
    assert!(e.contains("perhaps"), "{e}");
}

#[test]
fn pins_of_another_file_than_the_declaration_gives_are_refused() {
    let lab = Lab::new("files-pins", "\"osfact-lab-proof\"", "");
    let pins = lab.dir.join("packages.pins");
    fs::write(
        &pins,
        format!("file {NAME} {SUM} may-not-be-passed-on\npackage {NAME} 1:1.0-1\n"),
    )
    .expect("pins");
    let mut request = lab.request(None);
    request.pins = Some(pins);
    let e = pack::distribution_of(&request).expect_err("another file");
    assert!(e.contains(NAME) && e.contains(SUM), "{e}");
    // pins of a root that took the package from a repository: the file would make another root under them
    let pins = lab.dir.join("repository.pins");
    fs::write(&pins, format!("package {NAME} 1:1.0-1\n")).expect("pins");
    request.pins = Some(pins);
    let e = pack::distribution_of(&request).expect_err("a file where there was none");
    assert!(e.contains(NAME) && e.contains("repository"), "{e}");
}

#[test]
fn a_file_of_a_package_no_part_names_is_kept_from_being_replaced_unsaid() {
    let lab = Lab::new("files-dependency", "\"rmtfs\"", "");
    let profile = lab.composed().expect("composes");
    // the root build refuses an install that lists one of these (src/rootfs.rs)
    assert_eq!(profile.package_file_not_named, [named(NAME)]);
    let text = distro::write(&profile).expect("written");
    let read = distro::read(&text).expect("reads");
    assert_eq!(read.package_file_not_named, [named(NAME)]);
}

#[test]
fn a_table_of_a_distribution_osfact_does_not_know_is_refused() {
    let lab = Lab::new("files-misspelled", "\"osfact-lab-proof\"", "");
    let text = fs::read_to_string(lab.dir.join("device.toml")).expect("device.toml");
    let text = text.replace("[package_files.debian.", "[package_files.debain.");
    fs::write(lab.dir.join("device.toml"), &text).expect("misspelled");
    let e = lab.composed().expect_err("a misspelled table");
    assert!(e.contains("debain"), "{e}");
    let e = relations::composed_distributions("device.toml", &text, None).expect_err("check too");
    assert!(e.contains("package_files") && e.contains("debain"), "{e}");
}

#[test]
fn the_composition_says_which_packages_are_files() {
    let lab = Lab::new("files-composition", "\"osfact-lab-proof\"", "");
    fs::remove_file(lab.dir.join("packages/proof.deb")).expect("not read");
    let composed = composition::of(&ImageRequest {
        device_file: lab.dir.join("device.toml"),
        distro_file: common::distribution_file("debian"),
        commons: None,
        with: Vec::new(),
    })
    .expect("composes");
    let [file] = &composed.package_files[..] else {
        panic!("one: {:?}", composed.package_files);
    };
    assert_eq!((file.name.as_str(), file.may_be_passed_on), (NAME, false));
}

#[test]
fn a_run_says_each_package_it_takes_from_a_file_and_each_file_it_does_not_take() {
    let dry = |lab: &Lab| {
        let device = lab.dir.join("device.toml");
        let out = lab.dir.join("out");
        let distro = common::distribution_file("debian");
        let word = |p: &Path| p.to_str().expect("a path in words").to_string();
        let args = [word(&device), word(&distro), word(&out)];
        osfact(&[
            "rootfs",
            "now",
            "--dry-run",
            "--device",
            &args[0],
            "--distro",
            &args[1],
            "--out",
            &args[2],
        ])
    };
    let (ok, said) = dry(&Lab::new("files-said", "\"osfact-lab-proof\"", ""));
    assert!(ok, "{said}");
    assert!(
        said.contains("package osfact-lab-proof: installed from a file of the lab")
            && said.contains("it may not be passed on"),
        "{said}"
    );
    assert!(!said.contains("[package_files."), "no other table: {said}");
    let (ok, said) = dry(&Lab::new("files-said-not", "\"rmtfs\"", ""));
    assert!(ok, "{said}");
    assert!(said.contains("does not name it: not taken"), "{said}");
    // item osfact-package-files-other-distribution-said: a table of another distribution osfact knows is named too
    let alpine =
        format!("\n[package_files.alpine.neard]\nfile = \"neard.apk\"\nsha256 = \"{SUM}\"\n");
    let (ok, said) = dry(&Lab::new(
        "files-said-other",
        "\"osfact-lab-proof\"",
        &alpine,
    ));
    assert!(ok, "{said}");
    assert!(
        said.contains(
            "[package_files.alpine]: not taken, this image is of debian (files for: neard)"
        ) && said.contains("package osfact-lab-proof: installed from a file of the lab"),
        "{said}"
    );
}

#[test]
fn an_index_is_not_asked_for_a_package_that_is_a_file() {
    let lab = Lab::new("files-index", "\"osfact-lab-proof\"", "");
    let part = lab.dir.join("parts/lab/proof.toml");
    let device = lab.dir.join("device.toml");
    let distro = lab.dir.join("distribution.toml");
    fs::copy(common::distribution_file("debian"), &distro).expect("the distribution");
    let index = common::manifest()
        .join("tests/fixtures/indexes/debian-trixie-non-free-firmware-arm64.Packages");
    assert!(part.exists());
    let word = |p: &Path| p.to_str().expect("a path in words").to_string();
    let (ok, said) = osfact(&[
        "check",
        "--device",
        &word(&device),
        "--distro",
        &word(&distro),
        "--index",
        &word(&index),
    ]);
    // the distribution's own packages are in no component but main, so the index is asked; the lab's file is not
    assert!(
        !ok && said.contains("holds no package systemd-sysv"),
        "{said}"
    );
    assert!(
        !said.contains("holds no package osfact-lab-proof"),
        "{said}"
    );
}

#[test]
fn an_image_set_names_the_packages_that_may_not_be_passed_on() {
    let given = |name: &str, may: bool| package_file::GivenPackage {
        name: named(name),
        sha256: osfact::declaration::Sha256Word::new(SUM).expect("a sum"),
        may_be_passed_on: may,
        file: None,
    };
    let taken = [given("a", false), given("b", true), given("c", false)];
    assert_eq!(package_file::may_not_be_passed_on(&taken), ["a", "c"]);
}

/// The keeping step of a pack, on an OUT as the builds leave it: every download, index and package file is a stand-in of
/// its name, since only names and sums are looked at.
#[test]
fn a_pack_marks_the_lab_s_file_it_keeps_unless_it_may_be_passed_on() {
    for (test, more, marked) in [
        ("files-kept-marked", "", true),
        ("files-kept-unmarked", "may_be_passed_on = true\n", false),
    ] {
        let lab = Lab::new(test, "\"osfact-lab-proof\"", more);
        let profile = lab.composed().expect("composes");
        let out = lab.dir.join("out");
        let (downloads, held) = (out.join("work/dl"), out.join("work/held"));
        fs::create_dir_all(&downloads).expect("downloads");
        fs::create_dir_all(&held).expect("held");
        let composed = out.join("distribution.toml");
        fs::write(&composed, distro::write(&profile).expect("text")).expect("composed");
        fs::write(
            out.join("packages"),
            format!("package {NAME} 1\npackage other 2\n"),
        )
        .expect("packages");
        for fetch in Deb
            .fetches(&profile, std::env::consts::ARCH, "aarch64")
            .expect("fetches")
        {
            fs::write(downloads.join(&fetch.file), &fetch.file).expect("a download");
        }
        let indexes =
            Deb.kept()
                .expect("deb keeps")
                .files(&profile, "aarch64", &[], &Default::default());
        for index in indexes {
            fs::write(held.join(&index), &index).expect("an index");
        }
        let own = format!("{NAME}_1_all.deb");
        fs::copy(lab.dir.join("packages/proof.deb"), held.join(&own)).expect("the lab's file");
        fs::write(held.join("other_2_arm64.deb"), "the archive's\n").expect("another");

        rootfs::keep(&rootfs::Request {
            distro_file: composed,
            arch: "aarch64".into(),
            out: out.clone(),
            size_mib: 2048,
            dry_run: false,
            kept: None,
            kept_tools: false,
        })
        .expect("kept");
        let marks: Vec<String> = fs::read_dir(out.join("kept"))
            .expect("OUT/kept")
            .map(|e| e.expect("entry").file_name().into_string().expect("text"))
            .filter(|name| name.ends_with(kept::MARK))
            .collect();
        let expected: Vec<String> = marked
            .then(|| format!("{own}{}", kept::MARK))
            .into_iter()
            .collect();
        assert_eq!(marks, expected, "{test}");

        // the same pack again finds its own marks there; one whose declaration changed its word is refused, before a build
        let mut again = profile;
        let said = fs::read_to_string(out.join("packages")).expect("packages");
        again.pinned = pinned::read(&said).expect("pins");
        let stands = |p: &distro::Profile| rootfs::kept_stands(&Deb, p, "aarch64", &out, None);
        stands(&again).expect("it stands");
        again.package_file[0].may_be_passed_on = marked;
        let err = stands(&again).expect_err("other marks");
        assert!(
            err.contains("other marks than it would write") && err.contains("--kept"),
            "{err}"
        );
    }
}
