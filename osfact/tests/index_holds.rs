//! The package half of item osfact-check-sees-a-distribution-gap (docs; point 1c of decision
//! 2026-12-02-system-relations-are-osfact-s-typed-model): `osfact check --index FILES` refuses a package the
//! composition installs that no given index holds, before any build. An index is given, never fetched (decision
//! 2026-12-03-check-reads-the-indexes-it-is-given): the unpacked index of every repository the distribution takes
//! packages from, ours included.
//!
//! Where each expected value comes from (a check names its source):
//! tests/fixtures/indexes/debian-trixie-non-free-firmware-arm64.Packages: the whole of
//!   https://deb.debian.org/debian/dists/trixie/non-free-firmware/binary-arm64/Packages.xz, `xz -dc`, read 2026-12-03
//!   (sha256 of the .xz dcd3daed...9873a2, the one trixie's InRelease of 2026-11-21, Debian 13.8, names): 42 packages,
//!   firmware-qcom-soc among them, firmware-ralink only as a `Provides:` of firmware-misc-nonfree, no neard. It is a
//!   whole index of one component, small enough to keep; main's is 56 MB, so the claim about the whole of trixie is the
//!   ignored test below, which reads the archive itself.
//! tests/fixtures/indexes/debian-trixie-main-arm64-modem.Packages: the stanzas of libqmi-utils, modemmanager,
//!   qrtr-tools, rmtfs and tqftpserv, cut with awk (whole stanzas) from
//!   https://deb.debian.org/debian/dists/trixie/main/binary-arm64/Packages.xz, `xz -dc`, read 2026-12-25 (sha256 of
//!   the unpacked index 0acef039...55ec0b). That trixie's libqmi-utils is where qmicli is:
//!   https://packages.debian.org/trixie/arm64/libqmi-utils/filelist, read the same day (/usr/bin/qmicli);
//! tests/fixtures/indexes/lab-tools-alpine-v3.24-aarch64.APKINDEX: the APKINDEX of
//!   https://linux-phone-oco.github.io/lab-tools/alpine/v3.24/lab-tools/aarch64/APKINDEX.tar.gz, `tar -xzf`, read
//!   2026-12-03 (sha256 of the .tar.gz 3b3e2621...80c26d): our own repository, neard and neard-openrc in it,
//!   `cmd:console-scale` a `p:` of lpoco-console-scale, kbd only a dependency.
//! The index formats: deb-control(5) and Debian policy 7.5 (`Provides:`, a comma-separated list, a version in
//!   brackets); the APKINDEX fields `P:` and `p:` (Alpine wiki, "Apk spec", index format v2).
//! neard is in no trixie component: packaged_neard.rs (item osfact-neard-packaged) and the ignored test here.

mod common;

use osfact::pkgformat::{self, Index};
use osfact::{compose, distro, tree};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const NON_FREE_FIRMWARE: &str = "debian-trixie-non-free-firmware-arm64.Packages";
const MODEM_STANZAS: &str = "debian-trixie-main-arm64-modem.Packages";
const OUR_APK: &str = "lab-tools-alpine-v3.24-aarch64.APKINDEX";

fn fixture(name: &str) -> PathBuf {
    common::manifest().join("tests/fixtures/indexes").join(name)
}

/// A folder holding a copy of a shipped distribution and one part beside it, `lab/wanted`, that wants PACKAGES.
fn distribution_with_part(test: &str, distribution: &str, packages: &[&str]) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("osfact-index-{test}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("parts/lab")).expect("parts/lab");
    fs::copy(
        common::distribution_file(distribution),
        dir.join("distribution.toml"),
    )
    .expect("the distribution");
    let list: Vec<String> = packages.iter().map(|p| format!("{p:?}")).collect();
    fs::write(
        dir.join("parts/lab/wanted.toml"),
        format!(
            "for = \"a part that wants packages\"\npackages = [{}]\n",
            list.join(", ")
        ),
    )
    .expect("the part");
    dir
}

fn index_of(format: &str, files: &[PathBuf]) -> Index {
    Index::read(pkgformat::for_format(format).unwrap().as_ref(), files).expect("the index reads")
}

/// What check says of the tree's packages against the index.
fn not_held(dir: &Path, index: &Index) -> Vec<String> {
    let profile = distro::read(&fs::read_to_string(dir.join("distribution.toml")).unwrap())
        .expect("the distribution reads");
    let roots = tree::Roots {
        device: None,
        distro: Some(dir.to_path_buf()),
        commons: None,
    };
    compose::not_in_index(
        &profile,
        &tree::load(&roots).expect("the part reads"),
        index,
    )
}

#[test]
fn a_deb_index_holds_its_packages_and_what_they_provide() {
    let index = index_of("deb", &[fixture(NON_FREE_FIRMWARE)]);
    assert!(index.holds("firmware-qcom-soc"));
    assert!(
        index.holds("firmware-ralink"),
        "a Provides: of firmware-misc-nonfree"
    );
    assert!(
        index.holds("firmware-nvidia-gsp-550.163.01") && index.holds("firmware-nvidia-gsp"),
        "a provided name with and without its version in brackets"
    );
    assert!(!index.holds("neard"));
    assert!(
        !index.holds("firmware-nvidia-gsp (= 550.163.01)") && !index.holds(""),
        "a name, never a field's rest"
    );
}

#[test]
fn an_apk_index_holds_its_packages_and_what_they_provide() {
    let index = index_of("apk", &[fixture(OUR_APK)]);
    assert!(index.holds("neard") && index.holds("neard-openrc"));
    assert!(
        index.holds("cmd:console-scale"),
        "a p: of lpoco-console-scale"
    );
    assert!(!index.holds("kbd"), "a dependency (D:) is wanted, not held");
}

#[test]
fn a_name_no_given_index_holds_is_refused_naming_part_name_and_distribution() {
    let dir = distribution_with_part("deb", "debian", &["neard", "firmware-qcom-soc"]);
    let refused = not_held(&dir, &index_of("deb", &[fixture(NON_FREE_FIRMWARE)])).join("\n");
    let neard = refused
        .lines()
        .find(|l| l.contains("neard"))
        .unwrap_or_else(|| panic!("neard is refused: {refused}"));
    assert!(
        neard.contains("lab/wanted")
            && neard.contains("debian")
            && neard.contains(NON_FREE_FIRMWARE),
        "the refusal names the part, the distribution and the index read: {neard}"
    );
    assert!(
        !refused.contains("firmware-qcom-soc"),
        "a package the index holds is not refused: {refused}"
    );
    // the distribution's own packages are in main, whose index was not given: said of the distribution, not of the part
    let own = refused
        .lines()
        .find(|l| l.contains("systemd-sysv"))
        .unwrap_or_else(|| panic!("the distribution's own package is refused: {refused}"));
    assert!(
        own.contains("[distro] packages") && !own.contains("lab/wanted"),
        "{own}"
    );
}

#[test]
fn a_file_that_is_no_index_is_refused_naming_it() {
    let format = pkgformat::for_format("deb").unwrap();
    let no_index = common::distribution_file("debian");
    let e = Index::read(format.as_ref(), std::slice::from_ref(&no_index))
        .expect_err("a distribution file is no index");
    assert!(e.contains(&no_index.display().to_string()), "{e}");
    let e = Index::read(format.as_ref(), &[fixture("absent")]).expect_err("no such file");
    assert!(e.contains("absent"), "{e}");
}

fn osfact_check(args: &[&str]) -> (bool, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_osfact"))
        .arg("check")
        .args(args)
        .output()
        .expect("osfact runs");
    (
        out.status.success(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

/// The apk side and a service's own package: with only our repository's index given, neard and its init's package
/// (neard-openrc, tests/fixtures/apk/init-scripts) are held; kbd, which two parts want, is refused once; dnsmasq's
/// init package is refused naming the service.
#[test]
fn a_service_s_init_package_is_asked_too_and_a_name_two_parts_want_is_refused_once() {
    let dir = distribution_with_part("apk", "alpine", &["neard", "kbd"]);
    fs::write(
        dir.join("parts/lab/served.toml"),
        "for = \"a part with services\"\npackages = [\"kbd\"]\nservices = [\"neard\", \"dnsmasq\"]\n",
    )
    .expect("the second part");
    let refused = not_held(&dir, &index_of("apk", &[fixture(OUR_APK)]));
    let naming = |word: &str| -> Vec<&String> {
        refused
            .iter()
            .filter(|l| l.ends_with(&format!("holds no package {word}")))
            .collect()
    };
    assert!(
        naming("neard").is_empty() && naming("neard-openrc").is_empty(),
        "{refused:#?}"
    );
    assert_eq!(naming("kbd").len(), 1, "once: {refused:#?}");
    let of_service = naming("dnsmasq-openrc");
    assert_eq!(of_service.len(), 1, "{refused:#?}");
    assert!(
        of_service[0].contains("lab/served") && of_service[0].contains("service dnsmasq"),
        "{refused:#?}"
    );
}

#[test]
fn an_index_that_does_not_read_is_refused_beside_what_composing_found() {
    let dir = distribution_with_part("unread", "debian", &["neard"]);
    fs::write(
        dir.join("parts/lab/unit.toml"),
        "for = \"a part only openrc reads\"\n\n[[file]]\npath = \"etc/conf.d/x\"\ncontent = \"\"\n",
    )
    .expect("the part");
    let distro = dir.join("distribution.toml");
    let (ok, said) = osfact_check(&["--distro", distro.to_str().unwrap(), "--index", "absent"]);
    assert!(
        !ok && said.contains("absent") && said.contains("etc/conf.d/x"),
        "{said}"
    );
    let (ok, said) = osfact_check(&["--distro", distro.to_str().unwrap(), "--index", ","]);
    assert!(!ok && said.contains("names no file"), "{said}");
}

#[test]
fn check_with_an_index_refuses_the_gap_and_without_one_says_ok() {
    let dir = distribution_with_part("check", "debian", &["neard"]);
    let distro = dir.join("distribution.toml");
    let distro = distro.to_str().unwrap();
    let (ok, said) = osfact_check(&["--distro", distro]);
    assert!(ok, "without an index check cannot know: {said}");
    let index = fixture(NON_FREE_FIRMWARE);
    let (ok, said) = osfact_check(&["--distro", distro, "--index", index.to_str().unwrap()]);
    assert!(
        !ok && said.contains("neard") && said.contains("lab/wanted"),
        "{said}"
    );
}

#[test]
fn check_with_an_index_needs_the_distribution_it_is_of() {
    let index = fixture(NON_FREE_FIRMWARE);
    let device = common::manifest().join("tests/fixtures/google-walleye/device.toml");
    let (ok, said) = osfact_check(&[
        "--device",
        device.to_str().unwrap(),
        "--index",
        index.to_str().unwrap(),
    ]);
    assert!(
        !ok && said.contains("--index") && said.contains("--distro"),
        "{said}"
    );
}

/// A component's unpacked index for arm64, read from Debian's archive now.
fn trixie_index(work: &Path, component: &str) -> PathBuf {
    let url =
        format!("https://deb.debian.org/debian/dists/trixie/{component}/binary-arm64/Packages.xz");
    let packed = work.join(format!("{component}.Packages.xz"));
    let fetched = Command::new("curl")
        .args(["-fsSL", "-o"])
        .arg(&packed)
        .arg(&url)
        .status()
        .expect("curl runs");
    assert!(fetched.success(), "{url} is read");
    let unpacked = Command::new("xz")
        .args(["-d", "-f"])
        .arg(&packed)
        .status()
        .expect("xz runs");
    assert!(unpacked.success(), "{component}'s index unpacks");
    work.join(format!("{component}.Packages"))
}

/// The packages a phone's modem part asks for of its own, beside the shared part it needs: walleye's parts/modem.toml
/// (google-walleye-lab, main at b6070f5d, read 2026-12-25).
const MODEM_PART: [&str; 2] = ["modemmanager", "qmi-utils"];

/// Of those and of the shared parts/qcom/modem-userland.toml, the names `index` does not hold on the shipped Debian.
fn modem_names_not_held(test: &str, files: impl FnOnce(&Path) -> Vec<PathBuf>) -> Vec<String> {
    let dir = distribution_with_part(test, "debian", &MODEM_PART);
    fs::create_dir_all(dir.join("parts/qcom")).expect("parts/qcom");
    fs::copy(
        common::manifest().join("../parts/qcom/modem-userland.toml"),
        dir.join("parts/qcom/modem-userland.toml"),
    )
    .expect("the shared part");
    let files = files(&dir);
    not_held(&dir, &index_of("deb", &files))
        .into_iter()
        // what the distribution installs of its own is neither part's
        .filter(|line| !line.contains("[distro] packages"))
        .collect()
}

/// The same on the captured stanzas, without the network.
#[test]
fn every_package_of_the_modem_parts_has_a_debian_name() {
    let refused = modem_names_not_held("modem", |_| vec![fixture(MODEM_STANZAS)]);
    assert!(refused.is_empty(), "{refused:#?}");
}

/// Every package the modem parts ask for has a name Debian trixie holds: on the archive itself.
#[test]
#[ignore = "needs the network, curl and xz: reads trixie's indexes (main's is 56 MB unpacked)"]
fn trixie_holds_every_package_of_the_modem_parts() {
    let refused = modem_names_not_held("modem-trixie", |dir| {
        ["main", "non-free-firmware"]
            .iter()
            .map(|component| trixie_index(dir, component))
            .collect()
    });
    assert!(refused.is_empty(), "{refused:#?}");
}

/// The item's proof on the archive itself: with the index of each component the shipped Debian names, a part that wants
/// neard (in no trixie component) and qrtr (Debian's qrtr-tools, in main) is refused for neard alone, and the
/// distribution's own packages are held.
#[test]
#[ignore = "needs the network, curl and xz: reads trixie's indexes (main's is 56 MB unpacked)"]
fn neard_is_refused_in_trixie_when_its_indexes_are_given() {
    let dir = distribution_with_part("trixie", "debian", &["neard", "qrtr"]);
    let profile =
        distro::read(&fs::read_to_string(dir.join("distribution.toml")).unwrap()).unwrap();
    let files: Vec<PathBuf> = profile
        .distro
        .repositories
        .iter()
        .map(|component| trixie_index(&dir, component))
        .collect();
    let refused = not_held(&dir, &index_of("deb", &files));
    assert_eq!(refused.len(), 1, "neard alone: {refused:#?}");
    assert!(
        refused[0].contains("lab/wanted")
            && refused[0].contains("neard")
            && refused[0].contains("debian"),
        "{refused:#?}"
    );
}
