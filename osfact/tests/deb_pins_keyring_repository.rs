//! The proof of item osfact-deb-pins-keyring-repository, the three things osfact's deb roots lacked:
//! a pinned .deb the pool no longer holds comes from our kept copy (or the failure names the URLs it tried), the
//! keyring is the one its package ships, and a profile names one more deb repository of ours with its key, so a part
//! that names one of our packages composes into the root.
//!
//! Where each expected value comes from (a check names its source):
//! the keyring package, its version, file, pool path and sha256: the stanza of
//!   https://deb.debian.org/debian/dists/trixie/main/binary-amd64/Packages.xz for `debian-archive-keyring`, read
//!   2026-12-02 (Version 2025.1, Architecture: all, Filename pool/main/d/debian-archive-keyring/debian-archive-keyring_2025.1_all.deb,
//!   SHA256 9ea7778e...c7fac); the file's keys: `ar x` and `tar -t` of it, 2026-12-02 (etc/apt/trusted.gpg.d/*.asc, one per
//!   archive key: bookworm, bullseye and trixie, each automatic, security and stable);
//! mmdebstrap's `--keyring=directory` (what apt trusts while it runs, nothing stored in the chroot), and an extra
//!   source given as a whole `deb [...] URL SUITE COMPONENTS` line after the target: mmdebstrap(1),
//!   https://manpages.debian.org/trixie/mmdebstrap/mmdebstrap.1.en.html, read 2026-12-02;
//! apt reads `.asc` (armored) keys from its trusted parts folder: apt-secure(8), "trusted.gpg.d", the files the keyring
//!   package itself ships there;
//! our repository's test key: tests/fixtures/deb/lab-tools-test-repository.asc, made 2026-12-02 by
//!   `gpg --quick-gen-key ... ed25519 sign never` and `gpg --armor --export` (a test key that signs nothing).

mod common;

use osfact::deb::Deb;
use osfact::distro;
use osfact::pkgformat::{Archive, InstallStep, PackageFormat};
use osfact::rootfs::download_from;
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const KEYRING_FILE: &str = "debian-archive-keyring_2025.1_all.deb";
// from the tools' dated archive, where the pinned file stays
const KEYRING_URL: &str =
    "https://snapshot.debian.org/archive/debian/20261218T000000Z/pool/main/d/debian-archive-keyring/debian-archive-keyring_2025.1_all.deb";
const KEYRING_SHA: &str = "9ea7778e443144ca490668737a8ab22dd3e748bb99e805e22ec055abeb3c7fac";
const OWN_URL: &str = "https://linux-phone-oco.github.io/lab-tools/debian";

fn shipped() -> distro::Profile {
    let text = std::fs::read_to_string(common::distribution_file("debian")).expect("distribution");
    distro::read(&text).expect("profile")
}

fn own_text() -> String {
    let key = std::fs::read_to_string(
        common::manifest().join("tests/fixtures/deb/lab-tools-test-repository.asc"),
    )
    .expect("key");
    format!(
        "{}\n[[repository]]\nurl = \"{OWN_URL}\"\nsuite = \"trixie\"\ncomponents = [\"main\"]\nkey_name = \"linux-phone-oco-lab-tools-test.asc\"\nkey = \"\"\"\n{key}\"\"\"\n",
        std::fs::read_to_string(common::distribution_file("debian"))
            .expect("distribution")
            .replace(
                "packages = [\"systemd-sysv\", \"openssh-server\", \"e2fsprogs\"]",
                "packages = [\"systemd-sysv\", \"openssh-server\", \"e2fsprogs\", \"lab-tools-example\"]"
            )
    )
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("osfact-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("dir");
    dir
}

fn dry_run(profile: &Path, out: &Path) -> Output {
    Command::new(env!("CARGO_BIN_EXE_osfact"))
        .args(["rootfs", "now", "--dry-run", "--distro"])
        .arg(profile)
        .args(["--arch", std::env::consts::ARCH, "--out"])
        .arg(out)
        .output()
        .expect("osfact runs")
}

// ---- the keyring, by its package

#[test]
fn the_keyring_is_a_pinned_deb_of_the_pool_unpacked_whole() {
    let p = shipped();
    assert_eq!(
        p.distro.keys_package.as_deref(),
        Some("debian-archive-keyring")
    );
    assert_eq!(
        p.pinned("debian-archive-keyring").expect("pin").sha256,
        KEYRING_SHA
    );
    let got = Deb.fetches(&p, "x86_64", "x86_64").expect("fetches");
    let f = &got[0];
    assert_eq!(
        f.file, KEYRING_FILE,
        "an `all` package: the host's machine kind is not in its name"
    );
    assert_eq!(f.url, KEYRING_URL);
    assert_eq!(f.into, "keys-pkg");
    assert_eq!(f.archive, Archive::Deb);
    assert_eq!(f.only, None, "its keys are many files, all of them wanted");
}

#[test]
fn mmdebstrap_trusts_the_folder_the_package_unpacked_to_and_the_host_keys_are_not_used() {
    let p = shipped();
    let tools = Deb.tools(Path::new("/w"));
    assert_eq!(tools.keys, Path::new("/w/keys-pkg/etc/apt/trusted.gpg.d"));
    // that folder's keys are copied into the tool folder, and apt and mmdebstrap are given the copy alone
    let steps = steps(&p, &tools);
    assert!(steps.contains(&InstallStep::Run(
        [
            "cp",
            "-R",
            "/w/keys-pkg/etc/apt/trusted.gpg.d/.",
            "/w/tool-root/srv/keys"
        ]
        .map(String::from)
        .to_vec()
    )));
    let cmd = common::installer_command(&Deb, &p, &tools, "/t", std::env::consts::ARCH);
    assert!(cmd.contains(&"--keyring=/srv/keys".to_string()), "{cmd:?}");
}

fn steps(p: &distro::Profile, tools: &osfact::pkgformat::Tools) -> Vec<InstallStep> {
    Deb.root_tree(
        p,
        tools,
        Path::new("/t"),
        std::env::consts::ARCH,
        common::archive(),
    )
    .expect("steps")
}

#[test]
fn a_deb_profile_with_no_keyring_package_is_refused_not_left_to_the_hosts_keys() {
    let mut p = shipped();
    p.distro.keys_package = None;
    let e = Deb.fetches(&p, "x86_64", "x86_64").err().expect("refused");
    assert!(e.contains("keys_package"), "{e}");
}

// ---- a pinned download that moved

#[test]
fn a_download_that_the_mirror_no_longer_has_comes_from_the_kept_copy() {
    let asked = RefCell::new(Vec::new());
    let used = download_from(
        &["https://pool.test/a.deb", "https://kept.test/a.deb"],
        |url| {
            asked.borrow_mut().push(url.to_string());
            if url.starts_with("https://pool.test") {
                Err("404".into())
            } else {
                Ok(())
            }
        },
    )
    .expect("the kept copy answers");
    assert_eq!(used, "https://kept.test/a.deb");
    assert_eq!(
        *asked.borrow(),
        ["https://pool.test/a.deb", "https://kept.test/a.deb"]
    );
}

#[test]
fn a_download_that_answers_first_is_the_only_one_asked() {
    let asked = RefCell::new(0);
    let used = download_from(
        &["https://pool.test/a.deb", "https://kept.test/a.deb"],
        |_| {
            *asked.borrow_mut() += 1;
            Ok(())
        },
    )
    .expect("answers");
    assert_eq!(used, "https://pool.test/a.deb");
    assert_eq!(*asked.borrow(), 1);
}

#[test]
fn a_download_nobody_has_fails_naming_every_url_it_tried() {
    let e = download_from(
        &["https://pool.test/a.deb", "https://kept.test/a.deb"],
        |url| Err(format!("{url}: 404")),
    )
    .expect_err("nobody has it");
    assert!(
        e.contains("https://pool.test/a.deb") && e.contains("https://kept.test/a.deb"),
        "{e}"
    );
    let one = download_from(&["https://pool.test/a.deb"], |_| Err("404".into())).expect_err("none");
    assert!(
        one.contains("https://pool.test/a.deb") && one.contains("kept"),
        "with no kept copy the failure says to keep one: {one}"
    );
}

#[test]
fn a_pin_may_name_its_kept_copy_and_the_dry_run_says_it() {
    let dir = scratch("deb-kept");
    let text = std::fs::read_to_string(common::distribution_file("debian"))
        .expect("distribution")
        .replace(
            &format!("sha256 = \"{KEYRING_SHA}\""),
            &format!("sha256 = \"{KEYRING_SHA}\"\nkept = \"https://kept.test/{KEYRING_FILE}\""),
        );
    assert!(text.contains("kept = "), "the pin was in the profile");
    let profile = dir.join("kept.toml");
    std::fs::write(&profile, text).expect("write");
    let run = dry_run(&profile, &dir.join("out"));
    assert!(
        run.status.success(),
        "{}",
        String::from_utf8_lossy(&run.stderr)
    );
    let said = String::from_utf8_lossy(&run.stdout);
    assert!(
        said.contains(KEYRING_URL) && said.contains(&format!("https://kept.test/{KEYRING_FILE}")),
        "{said}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_kept_copy_that_is_not_https_is_refused() {
    let text = std::fs::read_to_string(common::distribution_file("debian"))
        .expect("distribution")
        .replace(
            &format!("sha256 = \"{KEYRING_SHA}\""),
            &format!("sha256 = \"{KEYRING_SHA}\"\nkept = \"http://kept.test/x.deb\""),
        );
    let said = distro::read(&text).expect_err("refused");
    assert!(said.contains("http://kept.test/x.deb"), "{said}");
}

// ---- our own deb repository

#[test]
fn a_part_naming_our_package_composes_into_the_root_with_our_repository_and_its_key() {
    let p = distro::read(&own_text()).expect("a profile with a repository of ours");
    let [repo] = p.repository.as_slice() else {
        panic!("one repository")
    };
    assert_eq!(repo.suite.as_deref(), Some("trixie"));
    assert_eq!(repo.components, ["main"]);
    // the keys dir apt trusts is ours, with the keyring package's keys copied in (rootfs.rs, as apk's)
    let tools = Deb.tools(Path::new("/w"));
    let tools = osfact::pkgformat::Tools {
        keys: PathBuf::from("/w/keys"),
        ..tools
    };
    let cmd = common::installer_command(&Deb, &p, &tools, "/t", std::env::consts::ARCH);
    assert!(cmd.contains(
        &"--include=systemd-sysv,openssh-server,e2fsprogs,lab-tools-example".to_string()
    ));
    // one more source for the build, after the release and its other suites; a repository of ours is never past its date
    assert_eq!(
        cmd.last().map(String::as_str),
        Some("deb copy:///srv/mirror/3 trixie main")
    );
    // and the root's own apt names it, with its key kept in the root
    let steps = steps(&p, &tools);
    let line = format!(
        "deb [signed-by=/etc/apt/keyrings/linux-phone-oco-lab-tools-test.asc] {OWN_URL} trixie main\n"
    );
    assert!(steps.iter().any(|s| matches!(
        s,
        InstallStep::Write { path, text } if path == Path::new("/t/etc/apt/sources.list") && text.ends_with(&line)
    )));
    assert!(steps.iter().any(|s| matches!(
        s,
        InstallStep::Run(c) if c.last().is_some_and(|to| to == "/t/etc/apt/keyrings/linux-phone-oco-lab-tools-test.asc")
    )));
}

#[test]
fn the_dry_run_writes_our_key_into_the_keys_dir_and_gives_mmdebstrap_the_repository() {
    let dir = scratch("deb-own-dry");
    let profile = dir.join("own.toml");
    std::fs::write(&profile, own_text()).expect("write");
    let run = dry_run(&profile, &dir.join("out"));
    assert!(
        run.status.success(),
        "{}",
        String::from_utf8_lossy(&run.stderr)
    );
    let said = String::from_utf8_lossy(&run.stdout);
    for want in [
        "write the key linux-phone-oco-lab-tools-test.asc into the keys dir",
        "--keyring=/srv/keys",
        "/work/keys/. ",
        &format!("deb [signed-by=/etc/apt/keyrings/linux-phone-oco-lab-tools-test.asc] {OWN_URL} trixie main"),
    ] {
        assert!(said.contains(want), "the dry run lacks `{want}`:\n{said}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_deb_repository_needs_a_suite_components_and_an_armored_openpgp_key() {
    let ok = own_text();
    for (from, to, names) in [
        ("suite = \"trixie\"\n", "", "suite"),
        ("components = [\"main\"]\n", "", "components"),
        (
            "linux-phone-oco-lab-tools-test.asc",
            "linux-phone-oco-lab-tools-test.pub",
            "key_name",
        ),
        ("-----END PGP PUBLIC KEY BLOCK-----", "", "key"),
    ] {
        let text = ok.replace(from, to);
        assert_ne!(text, ok, "{from}");
        let said = distro::read(&text).expect_err("refused");
        assert!(
            said.contains(OWN_URL) && said.contains(names),
            "{names}: {said}"
        );
    }
}

#[test]
fn an_apk_repository_does_not_take_a_suite() {
    let alpine = include_str!("fixtures/distros/alpine.toml").replace(
        "key_name = \"linux-phone-oco-lab-tools-20261117.rsa.pub\"",
        "key_name = \"linux-phone-oco-lab-tools-20261117.rsa.pub\"\nsuite = \"trixie\"",
    );
    let said = distro::read(&alpine).expect_err("refused");
    assert!(said.contains("suite"), "{said}");
}
