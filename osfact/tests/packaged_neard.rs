// SPDX-License-Identifier: MIT OR Apache-2.0
//! The proof of item alpine-neard-packaged (its first part: neard in a repository of ours): the package's declaration
//! and recipe agree with each other and with lpoco-health's, so the conveyor delivers neard into the one signed
//! repository, and its OpenRC script is the init script the test root will enable.
//!
//! Where each expected value comes from (a check names its source):
//! the declaration's keys and the rule that a run's `name` is its APKBUILD's `pkgname`, `repo`/`release`/`key`/`archs`/
//!   `[site] title` equal across packages of one repository: the conveyor's README, "One repository, several packages"
//!   (linux-package-distribution-oco/conveyor, read 2026-11-30);
//! the `# Origin:` line and the licence/url fields (the front page's origin, licence, source): the same README, "What the
//!   page says of each package";
//! `neard` absent from Alpine v3.24 main, community and testing: `apk search neard` in alpine:3.24 and edge/testing's
//!   APKINDEX, 2026-11-29/30 (item note: checked 2026-11-29);
//! neard 0.20's tarball sha512: `sha512sum` of the kernel.org snapshot neard-0.20.tar.gz, 2026-11-30, the abuild build
//!   in alpine:3.24 that produced neard, neard-openrc (etc/init.d/neard), neard-doc and neard-dev;
//! the init script's `#!/sbin/openrc-run` and `need dbus`: Alpine's own scripts (tests/fixtures/apk/init-scripts holds
//!   their paths; dbus-openrc and modemmanager-openrc are `need dbus` services).

use std::path::PathBuf;

fn packaging(file: &str) -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../packaging")
        .join(file);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn conveyor(file: &str) -> toml::Value {
    toml::from_str(&packaging(file)).unwrap_or_else(|e| panic!("{file}: {e}"))
}

fn variable(apkbuild: &str, name: &str) -> String {
    apkbuild
        .lines()
        .find_map(|l| l.strip_prefix(&format!("{name}=")))
        .unwrap_or_else(|| panic!("APKBUILD has no {name}="))
        .trim_matches('"')
        .to_string()
}

#[test]
fn neard_is_declared_as_a_second_package_of_the_one_repository() {
    let neard = conveyor("neard/conveyor.toml");
    let health = conveyor("conveyor.toml");
    let apkbuild = packaging("neard/APKBUILD");
    assert_eq!(neard["package"]["name"].as_str(), Some("neard"));
    assert_eq!(
        neard["package"]["name"].as_str().unwrap(),
        variable(&apkbuild, "pkgname"),
        "a run's declared name is its APKBUILD's pkgname"
    );
    assert_eq!(
        neard["package"]["tag-prefix"].as_str().unwrap(),
        "neard-v",
        "the tag neard-vPKGVER"
    );
    assert_eq!(
        neard["alpine"]["apkbuild"].as_str(),
        Some("packaging/neard/APKBUILD")
    );
    for key in ["key", "release", "repo", "archs"] {
        assert_eq!(neard["alpine"][key], health["alpine"][key], "alpine.{key}");
    }
    assert_eq!(neard["site"]["title"], health["site"]["title"]);
}

#[test]
fn the_recipe_says_its_origin_licence_url_and_ships_an_openrc_script() {
    let apkbuild = packaging("neard/APKBUILD");
    assert!(
        apkbuild.lines().any(|l| l.starts_with("# Origin: ")),
        "the page names the origin from this line"
    );
    assert_eq!(variable(&apkbuild, "license"), "GPL-2.0-only");
    assert!(variable(&apkbuild, "url").starts_with("https://"));
    assert_eq!(variable(&apkbuild, "pkgver"), "0.20");
    assert!(
        variable(&apkbuild, "subpackages").contains("$pkgname-openrc"),
        "the OpenRC script is the -openrc subpackage, as Alpine's packages ship theirs"
    );
    assert!(apkbuild.contains("neard.initd"), "source= names the script");
    assert!(
        apkbuild.contains("\"$pkgdir\"/etc/init.d/neard"),
        "the script lands at /etc/init.d/neard, the target the profile enables"
    );
}

#[test]
fn the_init_script_runs_after_dbus_by_openrc() {
    let script = packaging("neard/neard.initd");
    assert!(script.starts_with("#!/sbin/openrc-run\n"));
    assert!(script.lines().any(|l| l.trim() == "need dbus"));
    assert!(
        script.contains("/usr/libexec/nfc/neard"),
        "the daemon's installed path"
    );
}

#[test]
fn the_packages_workflow_runs_neards_declaration_after_lpoco_health() {
    let workflow = std::fs::read_to_string(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../.github/workflows/packages.yml"),
    )
    .expect("packages.yml");
    assert!(workflow.contains("declaration: packaging/neard/conveyor.toml"));
    assert!(
        workflow.contains("neard-v*) neard=\"$given\""),
        "a neard-v tag given to a run is neard's"
    );
    // the github-pages environment allows main only (a pushed neard-v0.20 was refused, run 46326409828, 2026-11-30)
    assert!(
        !workflow.contains("\n  push:"),
        "a push of a tag cannot deploy"
    );
    assert!(
        workflow.contains("needs: [tag, alpine]"),
        "one repository: neard's job runs after lpoco-health's"
    );
}

#[test]
fn the_init_script_runs_neard_in_the_foreground_and_the_recipe_pins_its_checksum() {
    use sha2::{Digest, Sha512};
    let script = packaging("neard/neard.initd");
    // -n is --nodaemon in neard 0.20's src/main.c option table (`{ "nodaemon", 'n', ...}`); -p takes a plugin list
    assert!(script.contains("command_args=\"${neard_opts:--n}\""));
    let sum: String = Sha512::digest(script.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    let apkbuild = packaging("neard/APKBUILD");
    assert!(
        apkbuild.contains(&format!("{sum}  neard.initd")),
        "the APKBUILD's sha512sums line for neard.initd is {sum}"
    );
}
