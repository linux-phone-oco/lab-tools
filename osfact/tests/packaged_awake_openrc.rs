// SPDX-License-Identifier: MIT OR Apache-2.0
//! The proof of item lpoco-awake-openrc (the package and part half): the lpoco-health package ships the keep-awake
//! service's OpenRC script in its `-openrc` subpackage at /etc/init.d/lpoco-awake, and a root composed for Alpine with the
//! commons part health/awake lists it in the default runlevel. (The check that asks rc-service is
//! health/tests/awake_openrc_check.rs.)
//!
//! Where each expected value comes from (a check names its source):
//! the script's shape - `#!/sbin/openrc-run`, `supervisor=supervise-daemon`, `command`, `command_args`, `pidfile`,
//!   `respawn_delay`, `respawn_max`, `stop_post`, `depend`: openrc-run(8) and OpenRC's service-script-guide.md and
//!   supervise-daemon-guide.md (a supervised daemon stays in the foreground, the default start and stop are kept);
//! its content - what lpoco-awake.service does: `ExecStart=/usr/bin/lpoco-health awake`, `Restart=always`,
//!   `RestartSec=1`, `ExecStopPost` writing lpoco-awake to /sys/power/wake_unlock (health/suite/lpoco-awake.service);
//! the install line and the -openrc subpackage: packaging/alpine/APKBUILD (subpackages=, abuild default_openrc moves /etc/init.d into it);
//! the -openrc package name and the link: osfact/src/initsys.rs `Openrc`, with [names.packages] of the alpine distribution;
//! the link etc/runlevels/default/NAME -> /etc/init.d/NAME: osfact/src/initsys.rs `Openrc` and rc-update(8).

mod common;

use osfact::compose;
use osfact::distro::{self, Profile};
use osfact::tree::{self, Roots};
use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..")
}

fn alpine() -> Profile {
    distro::read(&std::fs::read_to_string(common::alpine_file()).unwrap()).unwrap()
}

#[test]
fn the_package_ships_the_awake_script_in_its_openrc_subpackage() {
    let apkbuild = std::fs::read_to_string(root().join("packaging/alpine/APKBUILD")).unwrap();
    assert!(
        apkbuild.contains("health/suite/lpoco-awake.initd \"$pkgdir\"/etc/init.d/lpoco-awake"),
        "the script lands at /etc/init.d/lpoco-awake, the target the profile enables"
    );
    let path = root().join("health/suite/lpoco-awake.initd");
    let script = std::fs::read_to_string(&path).unwrap();
    assert!(script.starts_with("#!/sbin/openrc-run\n"));
    for line in [
        "supervisor=supervise-daemon",
        "command=/usr/bin/lpoco-health",
        "command_args=awake",
        "pidfile=\"/run/${RC_SVCNAME}.pid\"",
        "respawn_delay=1",
        "respawn_max=0",
    ] {
        assert!(script.lines().any(|l| l == line), "{line}");
    }
    assert!(
        script.contains("stop_post()") && script.contains("/sys/power/wake_unlock"),
        "stopping releases the lock, as ExecStopPost does"
    );
    assert!(
        !script.contains("\nstart()") && !script.contains("\nstop()"),
        "supervise-daemon needs the default start and stop"
    );
    let sh = std::process::Command::new("sh")
        .arg("-n")
        .arg(&path)
        .status()
        .unwrap();
    assert!(sh.success(), "the script parses");
}

#[test]
fn a_root_with_the_awake_part_lists_the_service_in_default() {
    let loaded = tree::load(&Roots {
        device: None,
        distro: None,
        commons: Some(root()),
    })
    .expect("the commons tree loads");
    let image = compose::image(alpine(), &loaded, &["health/awake".to_string()]).expect("composes");
    let p = &image.profile;
    let link = p
        .enable
        .iter()
        .find(|e| e.path == "etc/runlevels/default/lpoco-awake")
        .expect("a default-runlevel link for lpoco-awake");
    assert_eq!(link.target, "/etc/init.d/lpoco-awake");
    assert!(p
        .distro
        .packages
        .contains(&"lpoco-health-openrc".to_string()));
}
