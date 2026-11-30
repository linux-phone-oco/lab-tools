// SPDX-License-Identifier: MIT OR Apache-2.0
//! The proof of item osfact-services-and-names-neutral: one modem part, named once, enables its services in an Alpine
//! root as runlevel links and in a Debian root as a systemd preset, and its packages are resolved per distribution.
//!
//! Where each expected value comes from (a check names its source):
//! the parts: tests/fixtures/google-walleye/parts/modem.toml and commons/parts/qcom/modem-userland.toml (design.md section 4);
//! the Alpine side: the link RUNLEVEL/NAME -> /etc/init.d/NAME and an `-openrc` subpackage per service
//!   (tests/services.rs, rc-update(8), tests/fixtures/apk/init-scripts);
//! the Debian side: a preset file `enable UNIT` under etc/systemd/system-preset (systemd.preset(5)), the unit's own
//!   spelling `ModemManager.service` and the package qrtr-tools (design.md section 4's Debian example, tests/fixtures/distros/debian.toml).
//! The real Debian root awaits the deb adapter (item osfact-root-deb): this composes the image its build would read.

use osfact::compose;
use osfact::distro::{self, Profile};
use osfact::tree::{self, Roots};
use std::path::{Path, PathBuf};

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

fn loaded() -> Vec<tree::Loaded> {
    tree::load(&Roots {
        device: Some(fixtures().join("google-walleye")),
        distro: None,
        commons: Some(fixtures().join("commons")),
    })
    .expect("the trees read")
}

fn alpine() -> Profile {
    let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("distributions/alpine/distribution.toml");
    distro::read(&std::fs::read_to_string(file).unwrap()).unwrap()
}

fn debian() -> Profile {
    distro::read(&std::fs::read_to_string(fixtures().join("distros/debian.toml")).unwrap()).unwrap()
}

fn modem() -> Vec<String> {
    vec!["modem".to_string()]
}

const PRESET: &str = "etc/systemd/system-preset/50-osfact.preset";

#[test]
fn the_modem_part_is_runlevel_links_and_openrc_packages_in_the_openrc_distribution() {
    let image = compose::image(alpine(), &loaded(), &modem()).expect("composes");
    let p = &image.profile;
    for s in ["rmtfs", "tqftpserv", "modemmanager"] {
        let link = p
            .enable
            .iter()
            .find(|e| e.path == format!("etc/runlevels/default/{s}"))
            .unwrap_or_else(|| panic!("no runlevel link for {s}"));
        assert_eq!(link.target, format!("/etc/init.d/{s}"));
        assert!(p.distro.packages.contains(&format!("{s}-openrc")), "{s}");
    }
    assert!(p.distro.packages.contains(&"qrtr".to_string()));
    assert!(!p.file.iter().any(|f| f.path == PRESET));
}

#[test]
fn the_same_part_is_a_preset_and_the_distributions_names_in_the_systemd_distribution() {
    let image = compose::image(debian(), &loaded(), &modem()).expect("composes");
    let p = &image.profile;
    let preset = p
        .file
        .iter()
        .find(|f| f.path == PRESET)
        .expect("a preset file");
    assert_eq!(
        preset.content,
        "enable ModemManager.service\nenable rmtfs.service\nenable tqftpserv.service\n"
    );
    assert!(
        !p.enable.iter().any(|e| e.path.contains("runlevels")),
        "{:?}",
        p.enable
    );
    for want in ["qrtr-tools", "rmtfs", "tqftpserv", "modemmanager"] {
        assert!(p.distro.packages.contains(&want.to_string()), "{want}");
    }
    assert!(!p.distro.packages.contains(&"qrtr".to_string()));
    assert!(
        !p.distro.packages.iter().any(|n| n.ends_with("-openrc")),
        "{:?}",
        p.distro.packages
    );
    // the composed profile reads back as it was written
    let again = distro::read(&distro::write(p).expect("written")).expect("read back");
    assert_eq!(again.distro.packages, p.distro.packages);
    assert_eq!(again.file.len(), p.file.len());
}

#[test]
fn an_init_osfact_has_no_adapter_for_is_refused_naming_it_and_the_part() {
    let mut p = alpine();
    p.distro.init = "runit".to_string();
    let refused = compose::image(p, &loaded(), &modem()).expect_err("no adapter");
    let all = refused.join("\n");
    assert!(all.contains("runit") && all.contains("modem"), "{all}");
}

#[test]
fn a_base_service_at_a_runlevel_the_init_does_not_have_is_refused_naming_both() {
    let mut p = debian();
    p.services.insert("boot".into(), vec!["networking".into()]);
    let refused = compose::image(p, &loaded(), &[]).expect_err("systemd has no runlevel boot");
    let all = refused.join("\n");
    assert!(all.contains("boot") && all.contains("systemd"), "{all}");
}

#[test]
fn a_service_the_distribution_runs_at_another_level_is_still_refused_naming_both() {
    let mut p = alpine();
    p.services.insert("boot".into(), vec!["rmtfs".into()]);
    let refused = compose::image(p, &loaded(), &modem()).expect_err("two ways");
    let all = refused.join("\n");
    assert!(
        all.contains("rmtfs")
            && all.contains("runlevels/boot/rmtfs")
            && all.contains("runlevels/default/rmtfs"),
        "{all}"
    );
}

#[test]
fn a_part_naming_a_service_the_distribution_already_wires_still_gets_its_openrc_package() {
    // sshd is wired by the distribution at default; a part naming it adds only what the init needs for it
    let dir = std::env::temp_dir().join(format!("osfact-sshd-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("parts")).unwrap();
    std::fs::write(
        dir.join("parts/ssh.toml"),
        "for = \"ssh\"\nservices = [\"sshd\"]\n",
    )
    .unwrap();
    let l = tree::load(&Roots {
        device: Some(dir.clone()),
        distro: None,
        commons: None,
    })
    .expect("reads");
    let image = compose::image(alpine(), &l, &["ssh".to_string()]).expect("composes");
    assert!(image
        .profile
        .distro
        .packages
        .contains(&"sshd-openrc".to_string()));
    assert_eq!(
        image
            .profile
            .enable
            .iter()
            .filter(|e| e.path == "etc/runlevels/default/sshd")
            .count(),
        1
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_distribution_may_run_one_service_at_two_levels() {
    let mut p = alpine();
    p.services.insert("default".into(), vec!["udev".into()]);
    let image = compose::image(p, &loaded(), &[]).expect("openrc allows it");
    let at = |level: &str| {
        image
            .profile
            .enable
            .iter()
            .any(|e| e.path == format!("etc/runlevels/{level}/udev"))
    };
    assert!(at("sysinit") && at("default"));
}

#[test]
fn a_map_to_no_package_or_to_a_path_is_refused_naming_the_part() {
    let mut p = debian();
    p.names.packages.insert("rmtfs".into(), vec![]);
    p.names.services.insert("tqftpserv".into(), "../x".into());
    let all = compose::image(p, &loaded(), &modem())
        .expect_err("refused")
        .join("\n");
    assert!(
        all.contains("rmtfs") && all.contains("maps to none"),
        "{all}"
    );
    assert!(
        all.contains("tqftpserv") && all.contains("not a plain name"),
        "{all}"
    );
}
