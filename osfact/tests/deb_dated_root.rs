//! A deb root made by a small system of osfact's own, from the archive as it stood at one date (docs decisions
//! 2026-12-23-the-deb-adapter-brings-its-own-debian; item osfact-deb-pack-installs-pinned-versions).
//!
//! Where each expected value comes from (a check names its source):
//! the tool folder's base (its address and sha256) and its packages (their pool paths and sha256): the files of the
//!   trial of 2026-12-23, held by its SHA256SUMS; the list is the one that trial's `dpkg -i` unpacked;
//! the commands in the tool folder and the apt preferences: that trial's recipe, run twice to equal roots;
//! tests/fixtures/deb/apt-print-uris.txt: captured from apt 3.0.4 in the tool folder, `apt-get --yes --print-uris
//!   -o Acquire::ForceHash=sha256 install` of the essential and required sets, systemd-sysv and three testing
//!   packages, against the signed indexes of snapshot 20261218T000000Z, the archive at /mnt/repo; 97 files, the same
//!   97 packages the trial's root held;
//! the security archive's addresses: the sources.list of Debian's own trixie images (deb.debian.org/debian and
//!   security.debian.org/debian-security) and snapshot.debian.org's archive names (debian, debian-security);
//! `Pin: release a=`/`n=` and the priorities: apt_preferences(5); `signed-by=`: sources.list(5);
//! forky is the codename the signed InRelease of testing said at 20261218T000000Z (`Codename: forky`).

mod common;

use osfact::deb::Deb;
use osfact::distro::{self, Profile};
use osfact::pack;
use osfact::pinned::{self, PackageVersion};
use osfact::pkgformat::{Archive, Get, InstallStep, PackageFormat, Source, Tools};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

const DATE: &str = "20261218T000000Z";
const AT_DATE: &str = "https://snapshot.debian.org/archive/debian/20261218T000000Z";
const SECURITY_AT_DATE: &str =
    "https://snapshot.debian.org/archive/debian-security/20261218T000000Z";
const LIST: &str = include_str!("fixtures/deb/apt-print-uris.txt");
const NAMED: [&str; 3] = ["tqftpserv", "iio-sensor-proxy", "libssc2"];
const FORKY: &str = "\n[[from_suite]]\nsuite = \"forky\"\ncomponents = [\"main\"]\nonly = [\"tqftpserv\", \"iio-sensor-proxy\", \"libssc2\"]\n";

fn text() -> String {
    fs::read_to_string(common::distribution_file("debian")).expect("distribution")
}

fn shipped() -> Profile {
    distro::read(&text()).expect("reads")
}

/// The shipped file with three packages of another suite of the same archive.
fn with_forky() -> Profile {
    distro::read(&format!("{}{FORKY}", text())).expect("reads")
}

fn tools() -> Tools {
    Deb.tools(Path::new("/w"))
}

fn steps(profile: &Profile, from: Source) -> Vec<InstallStep> {
    Deb.root_tree(profile, &tools(), Path::new("/t"), "aarch64", from)
        .expect("steps")
}

fn commands(steps: &[InstallStep]) -> Vec<String> {
    steps
        .iter()
        .filter_map(|s| match s {
            InstallStep::Run(c) | InstallStep::Needed { command: c, .. } => Some(c.join(" ")),
            _ => None,
        })
        .collect()
}

fn gets(steps: &[InstallStep]) -> Vec<&Get> {
    steps
        .iter()
        .filter_map(|s| match s {
            InstallStep::Get(get) => Some(get),
            _ => None,
        })
        .collect()
}

fn urls(steps: &[InstallStep]) -> Vec<&str> {
    gets(steps)
        .iter()
        .filter_map(|g| g.url.as_deref())
        .collect()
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

fn mmdebstrap(steps: &[InstallStep]) -> String {
    commands(steps)
        .into_iter()
        .find(|c| c.contains(" mmdebstrap --mode=root"))
        .expect("mmdebstrap runs")
}

#[test]
fn the_tool_folder_is_the_pinned_base_and_packages_of_its_own_date() {
    let p = shipped();
    let got = Deb.fetches(&p, "x86_64", "aarch64").expect("fetches");
    // the keyring, the emulator, the base and the twenty packages added to it
    assert_eq!(got.len(), 23);
    let base = &got[2];
    assert_eq!(base.file, "tool-base.tar.gz");
    assert_eq!(base.into, "tool-base");
    assert_eq!(base.archive, Archive::Copy);
    assert_eq!(
        base.sha256,
        "95e67d9a68c49a4851abf3fb57c4ce47e2062edebb16dd0a4bd711b40f37a13b"
    );
    assert!(
        base.url.ends_with("/trixie/slim/oci/blobs/rootfs.tar.gz"),
        "{}",
        base.url
    );
    let tool = got
        .iter()
        .find(|f| f.package == "mmdebstrap")
        .expect("mmdebstrap is a tool");
    assert_eq!(tool.file, "mmdebstrap_1.5.7-1+deb13u1_all.deb");
    assert_eq!(
        tool.url,
        format!("{AT_DATE}/pool/main/m/mmdebstrap/mmdebstrap_1.5.7-1+deb13u1_all.deb")
    );
    assert_eq!(tool.into, "tool-debs");
    assert_eq!(
        tool.sha256,
        "df731ee92b0ad40f9618b8b1c98c2e90635224f6b21c0905dab65ca099c8fe14"
    );
    // a native root needs no emulator, and the same tool folder
    assert_eq!(Deb.fetches(&p, "x86_64", "x86_64").unwrap().len(), 22);
    // a tool folder is for one machine kind
    let err = Deb
        .fetches(&p, "aarch64", "aarch64")
        .err()
        .expect("refused");
    assert!(err.contains("x86_64") && err.contains("aarch64"), "{err}");
}

#[test]
fn a_deb_distribution_without_its_date_or_tool_folder_is_told_what_to_declare() {
    for (without, say) in [("snapshot", "[snapshot]"), ("tools", "[tools]")] {
        let mut p = shipped();
        match without {
            "snapshot" => p.snapshot = None,
            _ => p.tools = None,
        }
        let err = Deb.fetches(&p, "x86_64", "x86_64").err().expect("refused");
        assert!(err.contains(say), "{err}");
    }
}

#[test]
fn the_root_is_built_by_the_tool_folders_own_programs_from_the_archive_at_its_date() {
    let p = shipped();
    let steps = steps(&p, common::archive());
    let ran = commands(&steps);
    for want in [
        "tar -xzf /w/tool-base/tool-base.tar.gz -C /w/tool-root",
        "dpkg -i --force-depends -R /srv/debs",
        "apt-get check",
    ] {
        assert!(ran.iter().any(|c| c.contains(want)), "no {want}: {ran:#?}");
    }
    // nothing of the host's makes the root: apt, dpkg and mmdebstrap run only inside the tool folder
    for command in &ran {
        let program = command.split(' ').next().unwrap();
        assert!(
            !["apt-get", "dpkg", "mmdebstrap"].contains(&program),
            "{command}"
        );
    }
    let urls = urls(&steps);
    for index in [
        "dists/trixie/InRelease",
        "dists/trixie/main/binary-arm64/Packages.xz",
        "dists/trixie/non-free-firmware/binary-arm64/Packages.xz",
        "dists/trixie-updates/InRelease",
    ] {
        assert!(
            urls.contains(&format!("{AT_DATE}/{index}").as_str()),
            "{urls:?}"
        );
    }
    let security =
        format!("{SECURITY_AT_DATE}/dists/trixie-security/main/binary-arm64/Packages.xz");
    assert!(urls.contains(&security.as_str()), "{urls:?}");
    let (resolve, names) = steps
        .iter()
        .find_map(|s| match s {
            InstallStep::Needed { command, names, .. } => Some((command.join(" "), names)),
            _ => None,
        })
        .expect("resolved before the build");
    for want in [
        "--print-uris",
        "Acquire::ForceHash=sha256",
        "APT::Architecture=arm64",
        "?essential",
        "?priority(required)",
    ] {
        assert!(resolve.contains(want), "no {want}: {resolve}");
    }
    assert_eq!(
        names,
        &[
            "apt",
            "systemd-sysv",
            "udev",
            "kmod",
            "openssh-server",
            "e2fsprogs"
        ]
    );
    let build = mmdebstrap(&steps);
    assert!(
        build.starts_with("chroot /w/tool-root /usr/bin/env -i ")
            && build.contains("SOURCE_DATE_EPOCH=1767225600")
            && build.contains("--variant=minbase")
            && build.contains("--keyring=/srv/keys")
            && build.contains("--include=systemd-sysv,udev,kmod,openssh-server,e2fsprogs")
            && build.ends_with(
                "trixie /srv/tree \
                 deb [check-valid-until=no] copy:///srv/mirror/0 trixie main non-free-firmware \
                 deb [check-valid-until=no] copy:///srv/mirror/1 trixie-updates main non-free-firmware \
                 deb [check-valid-until=no] copy:///srv/mirror/2 trixie-security main non-free-firmware"
            ),
        "{build}"
    );
    // the build comes after everything it needs is resolved
    let at = |needle: &str| ran.iter().position(|c| c.contains(needle)).unwrap();
    assert!(at("--print-uris") < at("mmdebstrap --mode=root"));
    // no suite takes named packages only, so no preferences are written into the root
    assert!(!build.contains("--setup-hook"), "{build}");
}

#[test]
fn the_roots_own_sources_name_the_real_servers_never_the_archive_it_was_built_from() {
    let steps = steps(&shipped(), common::archive());
    assert_eq!(
        written(&steps, "t/etc/apt/sources.list"),
        "deb http://deb.debian.org/debian trixie main non-free-firmware\n\
         deb http://deb.debian.org/debian trixie-updates main non-free-firmware\n\
         deb http://security.debian.org/debian-security trixie-security main non-free-firmware\n"
    );
}

#[test]
fn a_distribution_with_no_security_suite_is_said_so() {
    assert_eq!(Deb.warnings(&shipped()), Vec::<String>::new());
    let mut without = shipped();
    without.release_suite.retain(|s| s.suffix != "security");
    let said = Deb.warnings(&without);
    assert!(
        matches!(said.as_slice(), [one] if one.contains("trixie-security")),
        "{said:?}"
    );
}

#[test]
fn a_suite_with_named_packages_is_forbidden_but_for_them_at_the_build_and_on_the_device() {
    let p = with_forky();
    let steps = steps(&p, common::archive());
    let mut preferences = String::new();
    for by in ["a", "n"] {
        preferences.push_str(&format!(
            "Package: *\nPin: release {by}=forky\nPin-Priority: -1\n\n\
             Package: tqftpserv iio-sensor-proxy libssc2\nPin: release {by}=forky\nPin-Priority: 990\n\n"
        ));
    }
    assert_eq!(written(&steps, "srv/preferences"), preferences);
    assert!(mmdebstrap(&steps)
        .contains("--setup-hook=upload /srv/preferences /etc/apt/preferences.d/osfact-suites"));
    // what each source gives is asked of its index: forky the three names alone
    let only: Vec<(String, Option<Vec<String>>)> = steps
        .iter()
        .find_map(|s| match s {
            InstallStep::Needed { indexes, .. } => Some(
                indexes
                    .iter()
                    .map(|i| (i.suite.clone(), i.only.clone()))
                    .collect(),
            ),
            _ => None,
        })
        .expect("resolved");
    assert_eq!(
        only.last(),
        Some(&("forky".to_string(), Some(NAMED.map(String::from).to_vec())))
    );
    assert!(only[..only.len() - 1]
        .iter()
        .all(|(_, only)| only.is_none()));
    assert!(urls(&steps).contains(&format!("{AT_DATE}/dists/forky/InRelease").as_str()));
    assert!(written(&steps, "t/etc/apt/sources.list")
        .ends_with("deb http://deb.debian.org/debian forky main\n"));
    // and the composed distribution reads back as it was
    let back = distro::read(&distro::write(&p).expect("written")).expect("reads back");
    assert_eq!(back.from_suite[0].only.names(), NAMED);
}

#[test]
fn another_suite_is_never_taken_whole() {
    let refused = |table: &str| distro::read(&format!("{}\n{table}", text())).expect_err("refused");
    let suite = |name: &str, rest: &str| {
        format!("[[from_suite]]\nsuite = \"{name}\"\ncomponents = [\"main\"]\n{rest}")
    };
    // no `only`, or an empty one: there is no such thing to hold
    for without in ["", "only = []\n"] {
        let err = refused(&suite("forky", without));
        assert!(err.contains("only"), "{err}");
    }
    // the release's own suites are [[release_suite]]
    for own in ["trixie", "trixie-backports"] {
        let err = refused(&suite(own, "only = [\"a\"]\n"));
        assert!(err.contains(own) && err.contains("another suite"), "{err}");
    }
    // and no repository with a key may stand for a suite of the archive, under another address of it, or of its dated
    // copy (AT_DATE, the security archive's at any date), either
    for url in [
        "https://deb.debian.org/debian",
        "https://security.debian.org/debian-security/",
        AT_DATE,
        "https://snapshot.debian.org/archive/debian-security/20261101T000000Z",
    ] {
        let err = refused(&format!(
            "[[repository]]\nurl = \"{url}\"\nsuite = \"forky\"\ncomponents = [\"main\"]\nkey_name = \"x.asc\"\nkey = \"-----BEGIN PGP PUBLIC KEY BLOCK-----\\n-----END PGP PUBLIC KEY BLOCK-----\"\n",
        ));
        assert!(err.contains(url) && err.contains("[[from_suite]]"), "{err}");
    }
    // a release suite names a suffix alone, so it can name no other release
    let err = refused("[[release_suite]]\nsuffix = \"security\"\nsuite = \"forky\"\n");
    assert!(err.contains("suite"), "{err}");
}

/// An index has no sum until apt has read it: a bad one that an earlier run fetched would fail every later run into the
/// same folder. A package file is held to its sum whenever it is taken, so it stays.
#[test]
fn a_run_fetches_its_indexes_anew_and_its_builds_share_them() {
    let steps = steps(&shipped(), common::archive());
    let indexes = Deb.indexes(Path::new("/w")).expect("deb keeps one");
    let dated = gets(&steps);
    assert!(!dated.is_empty());
    for get in dated {
        assert_eq!(get.sha256, None, "{get:?}");
        let stays = get.once.as_ref().expect("a dated index is shared");
        assert!(stays.starts_with(&indexes), "{get:?}");
    }
    let dir = common::packing::scratch("deb-indexes");
    let run = std::process::Command::new(env!("CARGO_BIN_EXE_osfact"))
        .args(["rootfs", "now", "--dry-run", "--arch", "aarch64"])
        .arg("--distro")
        .arg(common::distribution_file("debian"))
        .arg("--out")
        .arg(dir.join("out"))
        .output()
        .expect("osfact runs");
    let said = String::from_utf8_lossy(&run.stdout);
    let anew = format!("rm -rf {}", dir.join("out/work/indexes").display());
    assert_eq!(said.matches(&anew).count(), 1, "{said}");
    assert!(said.find(&anew) < said.find("InRelease"), "{said}");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn an_index_is_past_its_date_only_where_it_is_dated_or_kept() {
    let ours = "\n[[repository]]\nurl = \"https://our.test/debian\"\nsuite = \"trixie\"\ncomponents = [\"main\"]\nkey_name = \"x.asc\"\nkey = \"-----BEGIN PGP PUBLIC KEY BLOCK-----\\n-----END PGP PUBLIC KEY BLOCK-----\"\n";
    let p = distro::read(&format!("{}{ours}", text())).expect("reads");
    let lines = |from: Source| written(&steps(&p, from), "srv/sources.list").to_string();
    let live = lines(common::archive());
    assert!(
        live.ends_with("\ndeb copy:///srv/mirror/3 trixie main\n"),
        "{live}"
    );
    assert_eq!(live.matches("check-valid-until=no").count(), 3, "{live}");
    let kept = lines(Source::Kept(Path::new("/w/source")));
    assert_eq!(kept.matches("check-valid-until=no").count(), 4, "{kept}");
}

#[test]
fn apts_list_gives_each_file_of_the_root_with_its_version_and_sha256() {
    let prefixes = ["copy:/mnt/repo/".to_string()];
    let listed = Deb.listed(LIST, &prefixes).expect("apt's list");
    assert_eq!(listed.len(), 97);
    let libcap = listed
        .iter()
        .find(|f| f.package.name == "libcap2")
        .expect("libcap2");
    assert_eq!(libcap.place, 0);
    // the epoch is in apt's name of the file and not in the pool's
    assert_eq!(libcap.package.version, "1:2.75-10+deb13u1+b3");
    assert_eq!(
        libcap.path,
        "pool/main/libc/libcap2/libcap2_2.75-10+deb13u1+b3_arm64.deb"
    );
    assert_eq!(
        libcap.sha256,
        "863aa5b9cdf6f80010b48982d4639126b09a89eeef2c0c5c7be226297c811581"
    );
    // a line without a sha256, or of no source the build gave apt, is refused
    for bad in [
        "'copy:/mnt/repo/pool/a_1_all.deb' a_1_all.deb 3 MD5Sum:0\n",
        "'http://elsewhere/pool/a_1_all.deb' a_1_all.deb 3 SHA256:0\n",
    ] {
        assert!(Deb.listed(bad, &prefixes).is_err(), "{bad}");
    }
    assert!(Deb.listed("Reading package lists...\n", &prefixes).is_err());
}

#[test]
fn a_packages_file_says_its_date_and_a_pack_given_it_takes_the_archive_of_that_date() {
    let versions = BTreeMap::from([("base-files".to_string(), "13.8+deb13u8".to_string())]);
    let said = pinned::root_text(Some(DATE), &[], &versions);
    assert_eq!(
        said,
        format!("date {DATE}\npackage base-files 13.8+deb13u8\n")
    );
    assert_eq!(pinned::date(&said).expect("reads").as_deref(), Some(DATE));
    assert_eq!(pinned::read(&said).expect("reads back").len(), 1);
    assert!(pinned::read("date yesterday\n").is_err());
    assert!(pinned::read(&format!("date {DATE}\ndate {DATE}\n")).is_err());

    let dir = common::packing::scratch("deb-date");
    let pins = dir.join("packages");
    let earlier = "20261101T000000Z";
    fs::write(&pins, pinned::root_text(Some(earlier), &[], &versions)).expect("pins");
    let image = pack::distribution_of(&pack::RootRequest {
        device_file: common::packing::device(),
        distro_file: common::distribution_file("debian"),
        commons: None,
        with: Vec::new(),
        pins: Some(pins),
        kept: None,
        kept_tools: false,
        image: None,
        out: dir.clone(),
        size_mib: 1,
        dry_run: true,
    })
    .expect("composes");
    let _ = fs::remove_dir_all(&dir);
    assert_eq!(
        image.profile.snapshot.as_ref().expect("a date").date,
        earlier
    );
    let steps = steps(&image.profile, common::archive());
    let urls = urls(&steps);
    assert!(
        urls.iter()
            .all(|u| u.contains(&format!("/{earlier}/dists/"))),
        "{urls:?}"
    );
    // the tool folder keeps its own date
    let tool = Deb.fetches(&image.profile, "x86_64", "x86_64").unwrap();
    assert!(tool.iter().all(|f| !f.url.contains(earlier)));
    // and the versions are asked of apt's list before anything is built
    assert!(steps.iter().any(|s| matches!(
        s,
        InstallStep::Needed { pins, .. } if pins.len() == 1
    )));
}

#[test]
fn a_date_that_is_not_the_archives_form_is_refused_when_read() {
    let err = distro::read(&text().replace(DATE, "2026-12-18")).expect_err("refused");
    assert!(err.contains("2026-12-18"), "{err}");
    // and a distribution of another format has no dated archive
    let apk = fs::read_to_string(common::alpine_file()).expect("distribution");
    let err = distro::read(&format!(
        "{apk}\n[snapshot]\nurl = \"https://archive.test\"\ndate = \"{DATE}\"\n"
    ))
    .expect_err("refused");
    assert!(err.contains("deb distribution's"), "{err}");
}

fn pin(name: &str, version: &str) -> PackageVersion {
    PackageVersion {
        name: name.into(),
        version: version.into(),
    }
}

#[test]
fn a_kept_folder_of_a_deb_root_holds_the_signed_indexes_and_each_package_file() {
    let keeps = Deb.kept().expect("deb keeps");
    let pins = [pin("libcap2", "1:2.75-10"), pin("debconf", "1.5.91")];
    let present = BTreeSet::from(["debconf_1.5.91_all.deb".to_string()]);
    assert_eq!(
        keeps.files(&with_forky(), "aarch64", &pins, &present),
        BTreeSet::from(
            [
                "0.trixie.InRelease",
                "0.trixie.main.arm64.Packages.xz",
                "0.trixie.non-free-firmware.arm64.Packages.xz",
                "1.trixie-updates.InRelease",
                "1.trixie-updates.main.arm64.Packages.xz",
                "1.trixie-updates.non-free-firmware.arm64.Packages.xz",
                "2.trixie-security.InRelease",
                "2.trixie-security.main.arm64.Packages.xz",
                "2.trixie-security.non-free-firmware.arm64.Packages.xz",
                "3.forky.InRelease",
                "3.forky.main.arm64.Packages.xz",
                // an `all` package keeps the name it is served under; one not there is asked by the machine kind's
                "debconf_1.5.91_all.deb",
                "libcap2_2.75-10_arm64.deb",
            ]
            .map(String::from)
        )
    );
}

#[test]
fn from_a_kept_folder_no_file_has_an_address() {
    let steps = steps(&shipped(), Source::Kept(Path::new("/w/source")));
    let gets = gets(&steps);
    assert!(!gets.is_empty());
    for get in gets {
        assert_eq!(get.url, None, "{get:?}");
        assert!(get.held.starts_with("/w/source"), "{get:?}");
    }
    assert!(steps.iter().all(|s| match s {
        InstallStep::Needed { places, .. } => places.iter().all(|p| p.url.is_none()),
        _ => true,
    }));
}

#[test]
fn a_kept_tool_list_is_held_to_the_distributions_pins_and_each_file_that_differs_is_named() {
    let keeps = Deb.kept().expect("deb keeps");
    let list = keeps
        .tool_list(&shipped())
        .expect("a tool folder")
        .expect("as text");
    assert_eq!(
        keeps.tool_differences(&shipped(), &list).expect("reads"),
        Vec::<String>::new()
    );
    // the base pinned anew, and a package no longer pinned
    let mut renewed = shipped();
    let tools = renewed.tools.as_mut().expect("tools");
    tools.base.sha256 = "0".repeat(64);
    tools.packages.retain(|f| !f.file.contains("/netbase_"));
    let differ = keeps.tool_differences(&renewed, &list).expect("reads");
    assert!(
        matches!(differ.as_slice(), [netbase, base]
            if netbase == "netbase_6.5_all.deb (kept, not pinned)"
                && base.starts_with("tool-base.tar.gz (kept sha256 95e67d9a")),
        "{differ:?}"
    );
    // asked for on purpose, the kept list is the tool folder
    keeps
        .use_tool_list(&mut renewed, &list)
        .expect("reads back");
    assert_eq!(
        keeps.tool_differences(&shipped(), &list).expect("reads"),
        keeps.tool_differences(&renewed, &list).expect("reads")
    );
}
