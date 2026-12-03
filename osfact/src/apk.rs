// SPDX-License-Identifier: MIT OR Apache-2.0
//! The apk adapter of the package-format interface: apk-tools-static installs into a directory as the root of a user
//! namespace of the build, scripts and triggers included, checked against the distro's keys.
//! The source of every argument is named in tests/rootfs_apk.rs (its header).

use crate::distro::Profile;
use crate::pkgformat::{Archive, Fetch, PackageFormat, Tools, EMULATOR_DIR};
use std::collections::BTreeSet;
use std::path::Path;

pub struct Apk;

const TOOLS_PACKAGE: &str = "apk-tools-static";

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

    fn root_tree(&self, p: &Profile, tools: &Tools, tree: &Path, arch: &str) -> Vec<String> {
        let d = &p.distro;
        let mut cmd: Vec<String> = [
            &*tools.installer.to_string_lossy(),
            "--root",
            &tree.to_string_lossy(),
            "--keys-dir",
            &tools.keys.to_string_lossy(),
            "--initdb",
            "--no-cache",
            "--no-interactive",
            "--arch",
            arch,
        ]
        .map(String::from)
        .to_vec();
        for repo in &d.repositories {
            cmd.push("-X".into());
            cmd.push(format!("{}/v{}/{repo}", d.mirror, d.release));
        }
        for repo in &p.repository {
            cmd.push("-X".into());
            cmd.push(repo.url.clone());
        }
        cmd.push("add".into());
        cmd.extend(d.packages.iter().cloned());
        cmd
    }

    fn build_records(&self) -> &'static [&'static str] {
        // apk's log names the build's own directory and times: a build record, not part of the system
        &["var/log/apk.log"]
    }

    fn database(&self) -> &'static str {
        "lib/apk/db/installed"
    }

    fn installed(&self, text: &str) -> BTreeSet<String> {
        // one line `P:NAME` per installed package (the database is the index format with the files added)
        text.lines()
            .filter_map(|l| l.strip_prefix("P:"))
            .map(str::to_string)
            .collect()
    }
}

fn first_repository(p: &Profile) -> Result<&str, String> {
    p.distro
        .repositories
        .first()
        .map(String::as_str)
        .ok_or_else(|| "the profile lists no repository".to_string())
}
