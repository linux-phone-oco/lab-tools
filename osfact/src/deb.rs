// SPDX-License-Identifier: MIT OR Apache-2.0
//! The deb adapter of the package-format interface: mmdebstrap installs the profile's packages into a directory, run as
//! the root of the build's user namespace (so its `root` mode has the CAP_SYS_ADMIN it asks for, and the scripts run
//! as that namespace's root). mmdebstrap is the deb format's own tool, called as apk is: from the host, with apt, dpkg and tar
//! (what it checks first), not downloaded. The source of every argument is named in tests/rootfs_deb.rs (its header).
//! A foreign machine kind runs its scripts under the profile's emulator, a .deb fetched from the pool and unpacked
//! (ar, then its data tar). Not yet: a repository of ours, the distribution's keyring by package: each is refused by
//! name, never skipped.

use crate::distro::Profile;
use crate::pkgformat::{Archive, Fetch, PackageFormat, Tools, EMULATOR_DIR};
use std::path::Path;

pub struct Deb;

const INSTALLER: &str = "mmdebstrap";

/// deb's name for a machine kind of the build (Rust's `std::env::consts::ARCH` spelling).
pub fn architecture(machine: &str) -> Result<&'static str, String> {
    match machine {
        "aarch64" => Ok("arm64"),
        "x86_64" => Ok("amd64"),
        other => Err(format!(
            "the deb adapter has no name for machine kind {other}"
        )),
    }
}

impl PackageFormat for Deb {
    fn fetches(
        &self,
        profile: &Profile,
        host_arch: &str,
        target_arch: &str,
    ) -> Result<Vec<Fetch>, String> {
        architecture(target_arch)?;
        if profile.distro.keys_package.is_some() {
            return Err("the deb adapter has no keyring by package yet: the host's apt keys are used (item osfact-root-deb)".into());
        }
        if !profile.repository.is_empty() {
            return Err(
                "the deb adapter has no repository of ours yet (item osfact-root-deb)".into(),
            );
        }
        if target_arch == host_arch {
            return Ok(Vec::new());
        }
        let e = profile.emulator_for(target_arch).ok_or_else(|| {
            format!("the profile has no [[emulator]] for {target_arch}: the scripts of a root for another machine kind than the host's ({host_arch}) need one")
        })?;
        let pin = profile.pinned(&e.package)?;
        let file = format!(
            "{}_{}_{}.deb",
            e.package,
            without_epoch(&pin.version),
            architecture(host_arch)?
        );
        let source = e.source.as_deref().unwrap_or(&e.package);
        Ok(vec![Fetch {
            url: format!(
                "{}/pool/{}/{}/{source}/{file}",
                profile.distro.mirror,
                e.repository,
                pool_prefix(source)
            ),
            package: e.package.clone(),
            file,
            into: EMULATOR_DIR.to_string(),
            archive: Archive::Deb,
            only: Some(e.program.clone()),
        }])
    }

    fn tools(&self, _work: &Path) -> Tools {
        // the installer and the keyring are the host's: mmdebstrap's own default keyring is apt's trusted one
        Tools {
            installer: INSTALLER.into(),
            keys: Default::default(),
        }
    }

    fn root_tree(&self, p: &Profile, tools: &Tools, tree: &Path, arch: &str) -> Vec<String> {
        let d = &p.distro;
        let mut cmd: Vec<String> = [
            &*tools.installer.to_string_lossy(),
            "--mode=root",
            "--variant=minbase",
        ]
        .map(String::from)
        .to_vec();
        // an arch the adapter has no name for was refused at fetches; the profile's own word then stands
        cmd.push(format!(
            "--architectures={}",
            architecture(arch).unwrap_or(arch)
        ));
        if arch != std::env::consts::ARCH {
            // the namespace's own binfmt registration runs the foreign programs; the host's arch-test check cannot see it (mmdebstrap(1))
            cmd.push("--skip=check/qemu".into());
        }
        cmd.push(format!("--components={}", d.repositories.join(",")));
        cmd.push(format!("--include={}", d.packages.join(",")));
        cmd.push(d.release.clone());
        cmd.push(tree.to_string_lossy().into_owned());
        cmd.push(d.mirror.clone());
        cmd
    }

    fn build_records(&self) -> &'static [&'static str] {
        // dpkg's and apt's logs and ldconfig's cache name the build's own times and paths: a build record, not the system
        &[
            "var/log/dpkg.log",
            "var/log/alternatives.log",
            "var/log/apt/history.log",
            "var/log/apt/term.log",
            "var/cache/ldconfig/aux-cache",
        ]
    }
}

/// A file name leaves out the version's epoch (`1:10.0` is `10.0`): the deb policy, 5.6.12.
fn without_epoch(version: &str) -> &str {
    version.split_once(':').map_or(version, |(_, rest)| rest)
}

/// The pool folder of a source package: its first letter, or `lib` and the next for a lib* source (the deb repository
/// format, "pool").
fn pool_prefix(source: &str) -> &str {
    let cut = if source.starts_with("lib") && source.len() > 3 {
        4
    } else {
        1
    };
    source.get(..cut).unwrap_or(source)
}
