// SPDX-License-Identifier: MIT OR Apache-2.0
//! A distro profile: the data that says which package format a base uses, where its packages are and which ones
//! the image holds. osfact's code names a format (`apk`), never a distro: the distro is this file.

use crate::root_links::{Enable, File, LinkList};
use serde::Deserialize;

#[derive(Deserialize, Debug, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Profile {
    pub distro: Distro,
    /// Downloads the format's tools come from, each checked by its sha256 before it is unpacked.
    #[serde(default)]
    pub pin: Vec<Pin>,
    /// Lists of paths a package ships that its install script would link, which a root built without running scripts
    /// must link itself.
    #[serde(default)]
    pub link_list: Vec<LinkList>,
    /// Links that switch services on (the ones their init system's tool would make, which a script-less install does not).
    #[serde(default)]
    pub enable: Vec<Enable>,
    /// Files the root needs that no package ships, written after the install (the boot reads them).
    #[serde(default)]
    pub file: Vec<File>,
    /// The user-mode emulators that run the scripts of a root for another machine kind, one per machine kind.
    #[serde(default)]
    pub emulator: Vec<Emulator>,
}

/// The program that runs the programs of a root for another machine kind: a pinned package of the format.
#[derive(Deserialize, Debug, Clone, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Emulator {
    /// The machine kind of the root's programs it runs (the `--arch` of rootfs).
    pub arch: String,
    /// The package that carries it (pinned in [[pin]]).
    pub package: String,
    /// The repository the package is in (it is downloaded for the host's machine kind).
    pub repository: String,
    /// The program's path in the unpacked package, relative to it.
    pub program: String,
}

#[derive(Deserialize, Debug, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Distro {
    pub name: String,
    /// The package format: the one word osfact's code knows (`apk`).
    pub format: String,
    pub release: String,
    pub mirror: String,
    pub repositories: Vec<String>,
    pub init: String,
    pub packages: Vec<String>,
    /// The package that carries the distro's signing keys, for formats that check packages against keys.
    pub keys_package: Option<String>,
    /// Paths the finished root must have (relative to it), else the build stops naming the first one missing.
    #[serde(default)]
    pub required_paths: Vec<String>,
    /// Files a package script makes that name one machine, not the image (a machine id): emptied after the scripts, so
    /// each device makes its own at its first boot.
    #[serde(default)]
    pub per_machine: Vec<String>,
}

#[derive(Deserialize, Debug, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Pin {
    pub name: String,
    pub version: String,
    pub sha256: String,
}

impl Profile {
    /// The emulator the profile names for programs of machine kind ARCH.
    pub fn emulator_for(&self, arch: &str) -> Option<&Emulator> {
        self.emulator.iter().find(|e| e.arch == arch)
    }

    pub fn pinned(&self, name: &str) -> Result<&Pin, String> {
        self.pin
            .iter()
            .find(|p| p.name == name)
            .ok_or_else(|| format!("the profile pins no download for {name}"))
    }
}

pub fn read(text: &str) -> Result<Profile, String> {
    toml::from_str(text).map_err(|e| format!("osfact refuses this distro profile: {e}"))
}
