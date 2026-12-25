//! The proof of item osfact-profile-is-only-the-distro: a distribution holds the distro and nothing of a device or of
//! a lab, so one Alpine serves every device. A distribution that carries a file (the lab's usb0 address), a service
//! link, or a package a part wants is refused naming it; walleye packs with the one shared Alpine.
//!
//! Where each expected value comes from (a check names its source):
//! the rule: osfact/docs/design.md section 2 ("a distribution holds no device value and no lab value") and section 6
//!   (the rules `osfact check` holds), decision 2026-11-30-osfact-parts-are-declared-units-profile-is-the-distro points 3, 5;
//! the profile that carries device and lab values: tests/fixtures/walleye-today/osfact-alpine.toml (google-walleye-lab
//!   rootfs/osfact-alpine.toml, captured at its origin/main ff6e148a, 2026-11-30): its usb0 files and its modem links;
//! the shared distribution: distributions/alpine/distribution.toml; the parts: tests/fixtures/google-walleye/parts.

mod common;

use osfact::compose;
use osfact::distro;
use osfact::relations;
use osfact::tree::{self, Roots};

fn shared_text() -> String {
    std::fs::read_to_string(common::alpine_file()).unwrap()
}

fn today_text() -> String {
    std::fs::read_to_string(
        common::manifest().join("tests/fixtures/walleye-today/osfact-alpine.toml"),
    )
    .unwrap()
}

fn roots() -> Roots {
    Roots {
        device: Some(common::manifest().join("tests/fixtures/google-walleye")),
        distro: None,
        commons: Some(common::manifest().join("tests/fixtures/commons")),
    }
}

#[test]
fn the_shared_alpine_passes_the_distribution_check() {
    relations::profile("distribution.toml", &shared_text()).expect("only the distro");
}

#[test]
fn a_profile_with_the_labs_files_and_service_links_is_refused_naming_each() {
    let e = relations::profile("osfact-alpine.toml", &today_text()).unwrap_err();
    assert!(e.contains("osfact-alpine.toml"), "{e}");
    // the lab's usb0 address and lease, and root's key: files, which a part places
    for path in [
        "etc/network/interfaces",
        "etc/dnsmasq.conf",
        "root/.ssh/authorized_keys",
    ] {
        assert!(e.contains(path) && e.contains("[[file]]"), "{path}: {e}");
    }
    // the modem's and dnsmasq's service links: services, which a part names and the init adapter links
    for path in [
        "etc/runlevels/default/modemmanager",
        "etc/runlevels/default/dnsmasq",
    ] {
        assert!(e.contains(path) && e.contains("[[enable]]"), "{path}: {e}");
    }
}

#[test]
fn a_package_a_part_wants_in_the_distributions_base_set_is_refused_naming_both() {
    let text = shared_text().replacen(
        "\"dbus\", \"dbus-openrc\",",
        "\"dbus\", \"dbus-openrc\", \"modemmanager\", \"dnsmasq\",",
        1,
    );
    assert!(
        text.contains("\"modemmanager\""),
        "the fixture edit applied"
    );
    let loaded = tree::load(&roots()).expect("the trees read");
    let e = compose::image(distro::read(&text).unwrap(), &loaded, &[])
        .unwrap_err()
        .join("\n");
    assert!(
        e.contains("modemmanager") && e.contains("part modem") && e.contains("distribution"),
        "{e}"
    );
    assert!(
        e.contains("dnsmasq") && e.contains("part lab/usb-access"),
        "{e}"
    );
}

#[test]
fn composing_refuses_a_distribution_that_carries_a_file_or_a_link_before_it_adds_the_parts() {
    let loaded = tree::load(&roots()).expect("the trees read");
    let e = compose::image(distro::read(&today_text()).unwrap(), &loaded, &[])
        .unwrap_err()
        .join("\n");
    assert!(
        e.contains("etc/network/interfaces") && e.contains("[[file]]"),
        "{e}"
    );
    assert!(
        e.contains("etc/runlevels/default/rmtfs") && e.contains("[[enable]]"),
        "{e}"
    );
}

#[test]
fn walleye_packs_with_the_shared_alpine() {
    let out = std::env::temp_dir().join(format!("osfact-only-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&out);
    let built = common::manifest().join("tests/fixtures/boot");
    let proven = std::env::temp_dir().join(format!("osfact-only-device-{}", std::process::id()));
    let run = std::process::Command::new(env!("CARGO_BIN_EXE_osfact"))
        .args(["pack", "now", "--device"])
        // modem, with what only it needs, is the one change this pack brings up
        .arg(common::walleye_with_proven(
            &proven,
            &["core", "lab/usb-access"],
        ))
        .arg("--distro")
        .arg(common::alpine_file())
        .arg("--commons")
        .arg(common::manifest().join("tests/fixtures/commons"))
        .arg("--built")
        .arg(&built)
        .args(["--with", "core,modem,lab/usb-access", "--dry-run", "--out"])
        .arg(&out)
        .output()
        .expect("osfact runs");
    let said = format!(
        "{}{}",
        String::from_utf8_lossy(&run.stdout),
        String::from_utf8_lossy(&run.stderr)
    );
    assert!(run.status.success(), "{said}");
    assert!(
        said.contains("parts: core, lab/usb-access, qcom/modem-userland, modem"),
        "{said}"
    );
    assert!(!out.exists(), "a dry run writes nothing: {said}");
    let _ = std::fs::remove_dir_all(&proven);
}

#[test]
fn a_distribution_file_that_carries_a_file_is_refused_by_pack_and_by_check() {
    let dir = std::env::temp_dir().join(format!("osfact-only-bad-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("distribution.toml");
    std::fs::write(&file, today_text()).unwrap();
    let o = std::process::Command::new(env!("CARGO_BIN_EXE_osfact"))
        .args(["check", "--distro"])
        .arg(&file)
        .output()
        .expect("osfact runs");
    let said = String::from_utf8_lossy(&o.stderr).into_owned();
    assert!(!o.status.success(), "{said}");
    assert!(said.contains("etc/dnsmasq.conf"), "{said}");
}

#[test]
fn pack_refuses_a_distribution_file_that_carries_a_file() {
    let dir = std::env::temp_dir().join(format!("osfact-only-pack-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("distribution.toml");
    std::fs::write(&file, today_text()).unwrap();
    let o = std::process::Command::new(env!("CARGO_BIN_EXE_osfact"))
        .args(["pack", "now", "--device"])
        .arg(common::manifest().join("tests/fixtures/google-walleye/device.toml"))
        .arg("--distro")
        .arg(&file)
        .arg("--built")
        .arg(common::manifest().join("tests/fixtures/boot"))
        .args(["--dry-run", "--out"])
        .arg(dir.join("out"))
        .output()
        .expect("osfact runs");
    let said = String::from_utf8_lossy(&o.stderr).into_owned();
    assert!(!o.status.success(), "{said}");
    assert!(
        said.contains("etc/dnsmasq.conf") && said.contains("[[file]]"),
        "{said}"
    );
}
