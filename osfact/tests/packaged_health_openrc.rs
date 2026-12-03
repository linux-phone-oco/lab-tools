// SPDX-License-Identifier: MIT OR Apache-2.0
//! The proof of item health-openrc-after-boot (the package half): the lpoco-health package ships its OpenRC script as
//! the `-openrc` subpackage at /etc/init.d/lpoco-health, and a root composed for Alpine with the service enabled lists it
//! in the default runlevel and asks for that subpackage. (The wait and run are tested in health/tests/after_boot.rs, the
//! script on a real OpenRC in health/tests/openrc_after_boot_state.rs.)
//!
//! Where each expected value comes from (a check names its source):
//! the `-openrc` subpackage and the script at /etc/init.d/NAME: Alpine's own packages (tests/fixtures/apk/init-scripts
//!   holds their paths) and packaging/neard/APKBUILD, which this repository already ships so;
//! the link etc/runlevels/default/NAME -> /etc/init.d/NAME: osfact/src/initsys.rs `Openrc` and rc-update(8), the same
//!   check as tests/services_by_init.rs;
//! `#!/sbin/openrc-run`: the neard script and OpenRC's openrc-run(8).

mod common;

use osfact::compose;
use osfact::distro::{self, Profile};
use osfact::tree::{self, Roots};
use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..")
}

fn alpine() -> Profile {
    let file = common::alpine_file();
    distro::read(&std::fs::read_to_string(file).unwrap()).unwrap()
}

#[test]
fn the_package_ships_the_script_as_its_openrc_subpackage() {
    let apkbuild = std::fs::read_to_string(root().join("packaging/alpine/APKBUILD")).unwrap();
    assert!(
        apkbuild
            .lines()
            .any(|l| l.starts_with("subpackages=") && l.contains("$pkgname-openrc")),
        "subpackages= names $pkgname-openrc"
    );
    assert!(
        apkbuild.contains("health/suite/lpoco-health.initd \"$pkgdir\"/etc/init.d/lpoco-health"),
        "the script lands at /etc/init.d/lpoco-health, the target the profile enables"
    );
    let script = std::fs::read_to_string(root().join("health/suite/lpoco-health.initd")).unwrap();
    assert!(script.starts_with("#!/sbin/openrc-run\n"));
    assert!(script.contains("/usr/bin/lpoco-health after-boot"));
    assert!(
        !script.contains("start-stop-daemon --start"),
        "a oneshot gives OpenRC no daemon to watch (health/tests/openrc_after_boot_state.rs)"
    );
    assert!(
        script.contains("--pidfile"),
        "stop needs the pidfile to find the wait"
    );
    let sh = std::process::Command::new("sh")
        .arg("-n")
        .arg(root().join("health/suite/lpoco-health.initd"))
        .status()
        .unwrap();
    assert!(sh.success(), "the script parses");
}

#[test]
fn a_root_with_the_service_enabled_lists_it_in_default() {
    let dir = std::env::temp_dir().join(format!("osfact-health-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("parts")).unwrap();
    std::fs::write(
        dir.join("parts/health.toml"),
        "for = \"the phone's health once after boot\"\npackages = [\"lpoco-health\"]\nservices = [\"lpoco-health\"]\n",
    )
    .unwrap();
    let loaded = tree::load(&Roots {
        device: Some(dir),
        distro: None,
        commons: None,
    })
    .expect("the tree reads");
    let image = compose::image(alpine(), &loaded, &["health".to_string()]).expect("composes");
    let p = &image.profile;
    let link = p
        .enable
        .iter()
        .find(|e| e.path == "etc/runlevels/default/lpoco-health")
        .expect("a default-runlevel link for lpoco-health");
    assert_eq!(link.target, "/etc/init.d/lpoco-health");
    assert!(p
        .distro
        .packages
        .contains(&"lpoco-health-openrc".to_string()));
}
