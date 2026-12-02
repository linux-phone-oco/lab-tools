// SPDX-License-Identifier: MIT OR Apache-2.0
//! The deb adapter of the package-format interface: mmdebstrap installs the profile's packages into a directory, run as
//! the root of the build's user namespace (so its `root` mode has the CAP_SYS_ADMIN it asks for, and the scripts run
//! as that namespace's root). mmdebstrap is the deb format's own tool, called as apk is: from the host, with apt, dpkg and tar
//! (what it checks first), not downloaded. The source of every argument is named in tests/rootfs_deb.rs (its header).
//! Not yet: a foreign machine kind (its emulator is a .deb, which the downloads here cannot unpack), a repository of
//! ours, the distribution's keyring by package: each is refused by name, never skipped.

use crate::distro::Profile;
use crate::pkgformat::{Fetch, PackageFormat, Tools};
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
        if target_arch != host_arch {
            return Err(format!(
                "the deb adapter cannot yet run a root of {target_arch} on a {host_arch} host: its emulator is a .deb (item osfact-root-deb)"
            ));
        }
        Ok(Vec::new())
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
