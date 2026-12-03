// SPDX-License-Identifier: MIT OR Apache-2.0
//! The apk adapter of the package-format interface: apk-tools-static installs into a directory as the root of a user
//! namespace of the build, scripts and triggers included, checked against the distro's keys.
//! The source of every argument is named in tests/rootfs_apk.rs (its header).

use crate::distro::Profile;
use crate::pkgformat::{self, Archive, Fetch, InstallStep, PackageFormat, Tools, EMULATOR_DIR};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

pub struct Apk;

const TOOLS_PACKAGE: &str = "apk-tools-static";

/// The packages a root is asked to hold, one name a line: apk's own file, which it reads before every
/// change and writes after it.
const WORLD: &str = "etc/apk/world";

/// The virtual package a pinned install hangs its pins on while it runs (apk's `add --virtual`), removed before the
/// root is done. A pinned install is four steps: apk makes the tree's empty database; the world is written, the base
/// set by name; `add --virtual` installs everything in one transaction, each package at its pinned version and none of
/// the pins in the world; `del` takes the holder away. Measured with apk-tools-static 3.0.9-r0, scripts run, against an
/// index holding newer releases: the tree of the unpinned install of the same versions (docs research
/// apk-installs-pinned-versions-as-the-unpinned-install-does). The name sorts after every package's, on purpose: a
/// holder read first orders the install by the pins' names, and a file then meets its owner's group before the script
/// that makes it (measured: dbus-daemon-launch-helper before dbus).
pub const PINS_HOLDER: &str = "zz-osfact-pins";

impl PackageFormat for Apk {
    fn fetches(
        &self,
        profile: &Profile,
        host_arch: &str,
        target_arch: &str,
    ) -> Result<Vec<Fetch>, String> {
        let keys = profile.distro.keys_package.as_deref().ok_or(
            "an apk profile names the package of its signing keys: keys_package = \"...\"",
        )?;
        let mut wanted = vec![
            (
                TOOLS_PACKAGE.to_string(),
                first_repository(profile)?.to_string(),
                "tools".to_string(),
            ),
            (
                keys.to_string(),
                first_repository(profile)?.to_string(),
                "keys-pkg".to_string(),
            ),
        ];
        if target_arch != host_arch {
            let e = profile.emulator_for(target_arch).ok_or_else(|| {
                format!("the profile has no [[emulator]] for {target_arch}: the scripts of a root for another machine kind than the host's ({host_arch}) need one")
            })?;
            wanted.push((
                e.package.clone(),
                e.repository.clone(),
                EMULATOR_DIR.to_string(),
            ));
        }
        wanted
            .into_iter()
            .map(|(package, repository, into)| {
                let pin = profile.pinned(&package)?;
                let file = format!("{package}-{}.apk", pin.version);
                let base = format!(
                    "{}/v{}/{repository}/{host_arch}",
                    profile.distro.mirror, profile.distro.release
                );
                Ok(Fetch {
                    url: format!("{base}/{file}"),
                    package,
                    file,
                    into,
                    archive: Archive::TarGz,
                    only: None,
                })
            })
            .collect()
    }

    fn tools(&self, work: &Path) -> Tools {
        Tools {
            installer: work.join("tools/sbin/apk.static"),
            keys: work.join("keys-pkg/usr/share/apk/keys"),
        }
    }

    fn root_tree(
        &self,
        p: &Profile,
        tools: &Tools,
        tree: &Path,
        arch: &str,
    ) -> Result<Vec<InstallStep>, String> {
        let apk = |first: bool, verb: &[&str], names: Vec<String>| {
            let mut cmd = on_tree(p, tools, tree, arch, first);
            cmd.extend(verb.iter().map(|w| w.to_string()));
            cmd.extend(names);
            InstallStep::Run(cmd)
        };
        let base = p.distro.packages.clone();
        if p.pinned.is_empty() {
            return Ok(vec![apk(true, &["add"], base)]);
        }
        // apk orders an install by its world, name by name: the holder is read last, so the base set orders the install
        // as it does unpinned and the holder only says which version of each
        if let Some(later) = base.iter().find(|name| name.as_str() >= PINS_HOLDER) {
            return Err(format!(
                "package {later} sorts after {PINS_HOLDER}, the package the pins hang on: the pinned install would not be ordered as the unpinned one"
            ));
        }
        let mut pins: Vec<String> = p
            .pinned
            .iter()
            .map(|v| format!("{}={}", v.name, v.version))
            .collect();
        pins.sort();
        Ok(vec![
            apk(true, &["add"], Vec::new()),
            InstallStep::Write {
                path: tree.join(WORLD),
                text: base.iter().map(|name| format!("{name}\n")).collect(),
            },
            apk(false, &["add", "--virtual", PINS_HOLDER], pins),
            apk(false, &["del", PINS_HOLDER], Vec::new()),
        ])
    }

    fn build_records(&self) -> &'static [&'static str] {
        // apk's log names the build's own directory and times: a build record, not part of the system; so is the lock
        // file a second apk command on the same tree leaves (the pinned install runs three)
        &["var/log/apk.log", "lib/apk/db/lock"]
    }

    fn database(&self) -> &'static str {
        "lib/apk/db/installed"
    }

    fn installed_versions(&self, text: &str) -> Result<BTreeMap<String, String>, String> {
        // one stanza per installed package, its lines `P:NAME` and `V:VERSION` (the database is the index format with
        // the files added)
        pkgformat::each_once(text.split("\n\n").filter_map(|stanza| {
            let field = |key: &str| stanza.lines().find_map(|l| l.strip_prefix(key));
            let name = field("P:")?;
            Some(match field("V:") {
                Some(version) => Ok((name.to_string(), version.to_string())),
                None => Err(format!("package {name} has no V: line (its version)")),
            })
        }))
    }

    fn index_names(&self, text: &str) -> Result<BTreeSet<String>, String> {
        let mut names = BTreeSet::new();
        for stanza in pkgformat::stanzas(text) {
            let field = |key: &str| stanza.lines().find_map(|l| l.strip_prefix(key));
            let package = field("P:").ok_or_else(|| {
                let first = stanza.lines().next().unwrap_or_default();
                format!("a stanza has no P: line (it starts '{first}')")
            })?;
            names.insert(package.to_string());
            // p: what the package provides, space-separated, each name with an optional =VERSION
            let provided = field("p:").unwrap_or_default().split_whitespace();
            names.extend(
                provided
                    .filter_map(|p| p.split('=').next())
                    .map(str::to_string),
            );
        }
        Ok(names)
    }
}

/// apk on TREE with the profile's keys and repositories, up to its verb; FIRST makes the tree's database.
fn on_tree(p: &Profile, tools: &Tools, tree: &Path, arch: &str, first: bool) -> Vec<String> {
    let d = &p.distro;
    let mut cmd: Vec<String> = [
        &*tools.installer.to_string_lossy(),
        "--root",
        &tree.to_string_lossy(),
        "--keys-dir",
        &tools.keys.to_string_lossy(),
    ]
    .map(String::from)
    .to_vec();
    if first {
        cmd.push("--initdb".into());
    }
    cmd.extend(["--no-cache", "--no-interactive", "--arch", arch].map(String::from));
    for repo in &d.repositories {
        cmd.push("-X".into());
        cmd.push(format!("{}/v{}/{repo}", d.mirror, d.release));
    }
    for repo in &p.repository {
        cmd.push("-X".into());
        cmd.push(repo.url.clone());
    }
    cmd
}

fn first_repository(p: &Profile) -> Result<&str, String> {
    p.distro
        .repositories
        .first()
        .map(String::as_str)
        .ok_or_else(|| "the profile lists no repository".to_string())
}
