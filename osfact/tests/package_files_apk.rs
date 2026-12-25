//! Item osfact-package-files-for-apk (docs decision 2026-12-23-a-package-file-of-the-lab-is-said-in-device-toml): an
//! Alpine root takes a lab's own package from its file, as a Debian root does (tests/package_files.rs). `device.toml`
//! says the file and its sha256; the root installs it from a repository made of the lab's files for this pack, after no
//! source of the root carries its name, and holds it at its version in the root's world.
//!
//! Where each expected value comes from (a check names its source):
//! the keys and rules: the decision and the item (a sha256 that differs, a name a source carries too and a missing file
//!   each refused by name; the root twice equal);
//! tests/fixtures/apk/lab-pkginfo: `tar -xzO .PKGINFO` of a package nfpm 2.49.0 packed (name lab-probe, version 1.0);
//! a file's name in a repository, NAME-VERSION.apk, the index's version: apk-tools 3.0.9 refused a file of another name
//!   ("package mentioned in index not found"), probed 2026-12-24;
//! a world entry NAME=VERSION holds that version against `apk upgrade` and `apk upgrade -a`, a newer one in a
//!   repository or a package providing the name; NAME><CHECKSUM does not against `-a`: probed with apk-tools 3.0.9 the
//!   same day;
//! tree, a package Alpine v3.24 main holds: `apk search -x tree` in alpine:3.24;
//! a service's script under SERVICE-openrc: src/initsys.rs, Openrc.

mod common;

use common::packing::{scratch, sha256};
use osfact::apk::Apk;
use osfact::pack::{self, RootRequest};
use osfact::package_file::PackageName;
use osfact::pkgformat::{InstallStep, PackageFormat, Source};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const PKGINFO: &str = include_str!("fixtures/apk/lab-pkginfo");
/// The sha256 a declaration gives in the checks that read no file.
const SUM: &str = "bf088bad1d54ffc86210d28f45ec50e85808ecb1baa322b3c906da9036922c45";

#[test]
fn an_apk_file_is_served_under_its_name_and_version_and_refused_by_name_when_it_is_another() {
    let (file, _) = Apk
        .file_stanza("lab-probe", PKGINFO, "x86_64", 4, SUM)
        .expect("a name");
    assert_eq!(file, "lab-probe-1.0.0-r0.apk");
    let any_machine = PKGINFO.replace("arch = x86_64", "arch = noarch");
    Apk.file_stanza("lab-probe", &any_machine, "aarch64", 4, SUM)
        .expect("noarch is every machine's");
    for (name, info, arch, word) in [
        ("another", PKGINFO.to_string(), "x86_64", "lab-probe"),
        ("lab-probe", PKGINFO.to_string(), "aarch64", "x86_64"),
        (
            "lab-probe",
            PKGINFO.replace("pkgver = 1.0.0-r0", "pkgver = 1.0/../x"),
            "x86_64",
            "version",
        ),
    ] {
        let e = Apk.file_stanza(name, &info, arch, 4, SUM).expect_err(word);
        assert!(e.contains(name) && e.contains(word), "{e}");
    }
}

#[test]
fn a_name_is_held_at_the_lab_s_version_only_where_the_root_holds_the_lab_s_package() {
    let stanza = |sum: &str, version: &str| format!("C:{sum}\nP:lab-probe\nV:{version}\n\n");
    let index = stanza("Q1aaaa=", "1.0.0-r0");
    let names = [PackageName::try_from("lab-probe".to_string()).expect("a name")];
    assert_eq!(
        Apk.held_names(&index, &index, &names).expect("the lab's"),
        ["lab-probe=1.0.0-r0"]
    );
    for root in [
        stanza("Q1bbbb=", "1.0.0-r0"),
        stanza("Q1aaaa=", "2.0.0-r0"),
        String::new(),
    ] {
        let e = Apk.held_names(&index, &root, &names).expect_err(&root);
        assert!(e.contains("lab-probe"), "{e}");
    }
    let e = Apk.held_names("", &index, &names).expect_err("no index");
    assert!(e.contains("lab-probe"), "{e}");
}

/// A lab of one device: its declaration, a part that names the packages and switches the services on, and the folder of
/// its files.
struct Lab {
    dir: PathBuf,
}

impl Lab {
    fn new(name: &str, packages: &[&str], services: &[&str]) -> Lab {
        let dir = scratch(name);
        fs::create_dir_all(dir.join("parts/lab")).expect("parts");
        fs::create_dir_all(dir.join("packages")).expect("packages");
        let words = |of: &[&str]| {
            of.iter()
                .map(|w| format!("\"{w}\""))
                .collect::<Vec<_>>()
                .join(", ")
        };
        fs::write(
            dir.join("parts/lab/online.toml"),
            format!(
                "for = \"the lab's own programs\"\npackages = [{}]\nservices = [{}]\n",
                words(packages),
                words(services)
            ),
        )
        .expect("the part");
        Lab { dir }
    }

    /// device.toml with `[package_files.alpine.NAME]` for each of FILES, the sum of the file in packages/ or the one
    /// said.
    fn declare(&self, files: &[(&str, &str, Option<&str>)]) {
        let mut text = "[device]\ncodename = \"lab-phone\"\narch = \"aarch64\"\n\n[[composition]]\ndistribution = \"alpine\"\n[[composition.part]]\nname = \"lab/online\"\n\n[package_files]\ndir = \"packages\"\n".to_string();
        for (name, file, sum) in files {
            let sum = sum.map_or_else(|| sha256(&self.dir.join("packages").join(file)), Into::into);
            text.push_str(&format!(
                "\n[package_files.alpine.{name}]\nfile = \"{file}\"\nsha256 = \"{sum}\"\n"
            ));
        }
        fs::write(self.dir.join("device.toml"), text).expect("device.toml");
    }

    fn request(&self) -> RootRequest {
        RootRequest {
            device_file: self.dir.join("device.toml"),
            distro_file: common::alpine_file(),
            commons: None,
            with: Vec::new(),
            pins: None,
            kept: None,
            kept_tools: false,
            image: None,
            out: self.dir.join("out"),
            size_mib: 2048,
            dry_run: true,
        }
    }
}

#[test]
fn an_apk_build_installs_the_file_from_a_repository_of_its_own_once_no_source_carries_its_name() {
    let lab = Lab::new("apk-files-steps", &["walleye-modem-online"], &[]);
    fs::write(lab.dir.join("packages/online.apk"), "the file\n").expect("the file");
    lab.declare(&[("walleye-modem-online", "online.apk", None)]);
    let profile = pack::distribution_of(&lab.request())
        .expect("composes")
        .profile;
    let steps = Apk
        .root_tree(
            &profile,
            &Apk.tools(Path::new("/w")),
            Path::new("/t"),
            "aarch64",
            Source::Archive,
        )
        .expect("steps");
    let at = |what: &str, is: &dyn Fn(&InstallStep) -> bool| {
        steps
            .iter()
            .position(is)
            .unwrap_or_else(|| panic!("no {what} in {steps:#?}"))
    };
    let made = at(
        "source of the lab's files",
        &|s| matches!(s, InstallStep::GivenSource(g) if g.files == profile.package_file),
    );
    let asked = at("question whether a source carries the name", &|s| {
        matches!(s, InstallStep::NotCarried { command, name }
            if name.as_str() == "walleye-modem-online"
            && command.ends_with(&["search".to_string(), "-x".to_string()])
            && !command.join(" ").contains("/w/lab/repo"))
    });
    let installed = at("install", &|s| {
        matches!(s, InstallStep::Run(c) if c.contains(&"add".to_string())
            && c.join(" ").contains("--keys-dir /w/lab/keys")
            && c.join(" ").contains("-X /w/lab/repo")
            && c.contains(&"walleye-modem-online".to_string()))
    });
    let held = at("hold of the version", &|s| {
        matches!(s, InstallStep::HoldGiven { names, .. }
            if names.iter().map(|n| n.as_str()).eq(["walleye-modem-online"]))
    });
    assert!(
        made < asked && asked < installed && installed < held,
        "{steps:#?}"
    );
}

#[test]
fn a_missing_file_and_a_file_of_another_sum_are_refused_by_the_package_s_name() {
    let lab = Lab::new("apk-files-sums", &["walleye-modem-online"], &[]);
    lab.declare(&[("walleye-modem-online", "online.apk", Some(SUM))]);
    let e = pack::distribution_of(&lab.request()).expect_err("no file");
    assert!(
        e.contains("walleye-modem-online") && e.contains("online.apk"),
        "{e}"
    );
    fs::write(lab.dir.join("packages/online.apk"), "another file\n").expect("the file");
    let e = pack::distribution_of(&lab.request()).expect_err("another file");
    assert!(
        e.contains("walleye-modem-online") && e.contains("sha256"),
        "{e}"
    );
}

/// A package of the lab packed by nfpm, as the lab packs its own: FILES (where, what, mode) and what it needs.
fn nfpm(dir: &Path, name: &str, version: &str, files: &[(&str, &str, u32)], depends: &[&str]) {
    let stage = dir.join("stage").join(format!("{name}-{version}"));
    fs::create_dir_all(&stage).expect("stage");
    let mut config = format!(
        "name: {name}\narch: arm64\nversion: {version}\nrelease: \"0\"\ndescription: the lab's {name}\nmaintainer: lab\nlicense: 0BSD\ndepends: [{}]\ncontents:\n",
        depends.join(", ")
    );
    for (n, (to, text, mode)) in files.iter().enumerate() {
        let from = stage.join(n.to_string());
        fs::write(&from, text).expect("a file");
        config.push_str(&format!(
            "  - src: {}\n    dst: {to}\n    file_info:\n      mode: 0{mode:o}\n",
            from.display()
        ));
    }
    let yaml = stage.join("nfpm.yaml");
    fs::write(&yaml, config).expect("nfpm.yaml");
    let run = Command::new("nfpm")
        .args(["package", "--packager", "apk", "--config"])
        .arg(&yaml)
        .arg("--target")
        .arg(dir.join(format!("{name}-{version}-r0.apk")))
        .env("SOURCE_DATE_EPOCH", "1767225600")
        .output()
        .expect("nfpm runs");
    assert!(
        run.status.success(),
        "nfpm: {}",
        String::from_utf8_lossy(&run.stderr)
    );
}

const PROGRAM: &str = "#!/bin/sh\necho the lab's program\n";
const IPA: &str = "#!/sbin/openrc-run\nstart() {\n\t/usr/bin/walleye-modem-online bind-ipa\n}\n";
const ONLINE: &str = "#!/sbin/openrc-run\nstart() {\n\t/usr/bin/walleye-modem-online online\n}\n";

/// The three packages a lab makes of one program and its two services, and their declaration.
fn modem_online(lab: &Lab) {
    let folder = lab.dir.join("packages");
    let script = |name: &str| format!("/etc/init.d/{name}");
    nfpm(
        &folder,
        "walleye-modem-online",
        "1.0.0",
        &[("/usr/bin/walleye-modem-online", PROGRAM, 0o755)],
        &[],
    );
    for (service, text) in [("walleye-modem-ipa", IPA), ("walleye-modem-online", ONLINE)] {
        nfpm(
            &folder,
            &format!("{service}-openrc"),
            "1.0.0",
            &[(&script(service), text, 0o755)],
            &["walleye-modem-online"],
        );
    }
    lab.declare(&[
        (
            "walleye-modem-online",
            "walleye-modem-online-1.0.0-r0.apk",
            None,
        ),
        (
            "walleye-modem-online-openrc",
            "walleye-modem-online-openrc-1.0.0-r0.apk",
            None,
        ),
        (
            "walleye-modem-ipa-openrc",
            "walleye-modem-ipa-openrc-1.0.0-r0.apk",
            None,
        ),
    ]);
}

fn osfact(lab: &Lab, verb: &[&str], more: &[&Path]) -> (bool, String) {
    let mut command = Command::new(env!("CARGO_BIN_EXE_osfact"));
    command
        .args(verb)
        .arg("--device")
        .arg(lab.dir.join("device.toml"))
        .arg("--distro")
        .arg(common::alpine_file());
    for word in more {
        command.arg(word);
    }
    let run = command.output().expect("osfact runs");
    let said = [run.stdout, run.stderr].concat();
    (
        run.status.success(),
        String::from_utf8_lossy(&said).into_owned(),
    )
}

/// One member of a tar, as text.
fn member(tar: &Path, path: &str) -> String {
    let run = Command::new("tar")
        .arg("-xOf")
        .arg(tar)
        .arg(format!("./{path}"))
        .output()
        .expect("tar runs");
    assert!(run.status.success(), "the root has {path}");
    String::from_utf8(run.stdout).expect("text")
}

/// Every member of a tar by its name.
fn listed(tar: &Path) -> Vec<String> {
    let run = Command::new("tar")
        .arg("-tf")
        .arg(tar)
        .output()
        .expect("tar runs");
    assert!(run.status.success(), "tar -t {}", tar.display());
    String::from_utf8_lossy(&run.stdout)
        .lines()
        .map(str::to_string)
        .collect()
}

/// What `apk upgrade` and then `apk upgrade -a` leave of the lab's package in the root TAR, a newer one of it in a
/// repository beside the root's own, and what the same upgrade makes of the root with the hold taken off: apk in
/// alpine:3.24 over the aarch64 root, no script run.
fn upgraded(lab: &Lab, tar: &Path) -> String {
    let newer = lab.dir.join("newer/aarch64");
    fs::create_dir_all(&newer).expect("newer");
    nfpm(
        &newer,
        "walleye-modem-online",
        "9.9.0",
        &[(
            "/usr/bin/walleye-modem-online",
            "#!/bin/sh\necho another\n",
            0o755,
        )],
        &[],
    );
    let script = r#"
        apk add -q --no-cache abuild
        abuild-keygen -a -n -q 2>/dev/null
        . /root/.abuild/abuild.conf
        cp "$PACKAGER_PRIVKEY.pub" /etc/apk/keys/
        mkdir /r && tar -xf /root.tar -C /r
        cp "$PACKAGER_PRIVKEY.pub" /r/etc/apk/keys/
        mkdir -p /newer && cp -R /given/aarch64 /newer/
        cd /newer/aarch64
        apk --allow-untrusted index -q -o APKINDEX.tar.gz ./*.apk
        abuild-sign -q -k "$PACKAGER_PRIVKEY" APKINDEX.tar.gz
        cd /
        # the control: the same root with the hold taken off takes the newer one, so the repository is seen
        cp -a /r /unheld
        sed -i 's/^walleye-modem-online=.*/walleye-modem-online/' /unheld/etc/apk/world
        apk --root /unheld --arch aarch64 --no-scripts --no-cache -X /newer upgrade > /dev/null
        echo "unheld: $(sed -n '/^P:walleye-modem-online$/,/^$/s/^V://p' /unheld/lib/apk/db/installed)"
        for how in "upgrade" "upgrade -a"; do
            apk --root /r --arch aarch64 --no-scripts --no-cache -X /newer $how > /dev/null
            echo "$how: $(sed -n '/^P:walleye-modem-online$/,/^$/s/^V://p' /r/lib/apk/db/installed)"
        done
        grep ^walleye /r/etc/apk/world
    "#;
    let name = format!("lpoco-pfa-upgrade-{}", std::process::id());
    let run = Command::new("docker")
        .args(["run", "--rm", "--init", "--name", &name, "-v"])
        .arg(format!("{}:/root.tar:ro", tar.display()))
        .arg("-v")
        .arg(format!("{}:/given:ro", lab.dir.join("newer").display()))
        .args(["alpine:3.24", "sh", "-euc", script])
        .output()
        .expect("docker runs");
    let said = String::from_utf8_lossy(&run.stdout).into_owned();
    assert!(
        run.status.success(),
        "apk in the root: {said}\n{}",
        String::from_utf8_lossy(&run.stderr)
    );
    said
}

#[test]
#[ignore = "builds for real: nfpm, docker, the network, unshare with subordinate ids, Linux >= 6.7"]
fn a_phone_s_own_programs_reach_its_alpine_root_from_the_lab_and_stay() {
    let lab = Lab::new(
        "apk-files-root",
        &["walleye-modem-online"],
        &["walleye-modem-ipa", "walleye-modem-online"],
    );
    modem_online(&lab);
    let out = lab.dir.join("out");
    let (ok, said) = osfact(&lab, &["rootfs", "now"], &[Path::new("--out"), &out]);
    assert!(ok, "{said}");
    assert!(
        said.contains("package walleye-modem-online: installed from a file of the lab"),
        "{said}"
    );
    let tar = osfact::rootfs::root_tar(&out);
    assert_eq!(member(&tar, "usr/bin/walleye-modem-online"), PROGRAM);
    assert_eq!(member(&tar, "etc/init.d/walleye-modem-ipa"), IPA);
    let world = member(&tar, "etc/apk/world");
    let packages = member(&tar, "usr/share/osfact/packages");
    for name in [
        "walleye-modem-online",
        "walleye-modem-online-openrc",
        "walleye-modem-ipa-openrc",
    ] {
        assert!(
            world.lines().any(|l| l == format!("{name}=1.0.0-r0")),
            "{name} held at its version: {world}"
        );
        let sum = sha256(&lab.dir.join(format!("packages/{name}-1.0.0-r0.apk")));
        assert!(
            packages.contains(&format!("file {name} {sum} may-not-be-passed-on\n")),
            "{packages}"
        );
    }
    let (ok, said) = osfact(&lab, &["verify"], &[Path::new("--root"), &tar]);
    assert!(ok, "{said}");
    // no source of the root names the lab's, and the key made for the build stays out of it
    let listing = listed(&tar);
    assert!(listing.iter().any(|l| l == "./etc/apk/world"), "a listing");
    assert!(!listing.iter().any(|l| l.contains("osfact-lab")));
    if listing.iter().any(|l| l == "./etc/apk/repositories") {
        let repositories = member(&tar, "etc/apk/repositories");
        assert!(!repositories.contains("lab/repo"), "{repositories}");
    }

    // pinned and kept, the lab's files gone: the same bytes, from the files the first pack kept
    let kept = lab.dir.join("kept-of-the-first");
    fs::rename(out.join("kept"), &kept).expect("OUT/kept");
    fs::copy(out.join("packages"), lab.dir.join("packages.pins")).expect("OUT/packages");
    let first = sha256(&out.join("rootfs.img"));
    fs::rename(lab.dir.join("packages"), lab.dir.join("packages-gone")).expect("gone");
    let again = lab.dir.join("again");
    let (ok, said) = osfact(
        &lab,
        &["rootfs", "now"],
        &[
            Path::new("--pins"),
            &lab.dir.join("packages.pins"),
            Path::new("--kept"),
            &kept,
            Path::new("--out"),
            &again,
        ],
    );
    assert!(ok, "{said}");
    assert_eq!(sha256(&again.join("rootfs.img")), first);
    fs::rename(lab.dir.join("packages-gone"), lab.dir.join("packages")).expect("back");

    let after = upgraded(&lab, &tar);
    for line in [
        "unheld: 9.9.0-r0",
        "upgrade: 1.0.0-r0",
        "upgrade -a: 1.0.0-r0",
        "walleye-modem-online=1.0.0-r0",
    ] {
        assert!(after.lines().any(|l| l == line), "{line}: {after}");
    }

    // a name the root's own sources carry too: refused by it, before anything is installed
    let taken = Lab::new("apk-files-carried", &["tree"], &[]);
    nfpm(
        &taken.dir.join("packages"),
        "tree",
        "99.0",
        &[("/usr/bin/tree", PROGRAM, 0o755)],
        &[],
    );
    taken.declare(&[("tree", "tree-99.0-r0.apk", None)]);
    let (ok, said) = osfact(
        &taken,
        &["rootfs", "now"],
        &[Path::new("--out"), &taken.dir.join("out")],
    );
    assert!(
        !ok && said.contains("package tree: [package_files] gives it as a file, and a source of the root carries it too"),
        "{said}"
    );

    // a file for a package no part names, which the install takes from a repository all the same
    let unnamed = Lab::new("apk-files-unnamed", &[], &[]);
    unnamed.declare(&[("busybox", "busybox.apk", Some(SUM))]);
    let (ok, said) = osfact(
        &unnamed,
        &["rootfs", "now"],
        &[Path::new("--out"), &unnamed.dir.join("out")],
    );
    assert!(
        !ok && said
            .contains("package busybox: [package_files] gives a file for it and no part names it"),
        "{said}"
    );
}
