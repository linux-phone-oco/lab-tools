// SPDX-License-Identifier: MIT OR Apache-2.0
//! The package-format interface: what a format must say for osfact to make a root tree from a profile without
//! root. A format is a name in a profile (`format = "apk"`); its adapter lives in its own module (`apk`), so a
//! second format (deb) is one more adapter and one more line in `for_format`, and nothing else changes.

use crate::distro::Profile;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

/// Under WORK, where the emulator's package is unpacked.
pub const EMULATOR_DIR: &str = "emulator";

/// How a download is unpacked into its folder.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Archive {
    /// A gzip tar (an apk).
    TarGz,
    /// An ar archive whose data.tar.xz holds the files (a deb, deb(5)).
    Deb,
}

/// One download the format's tools come from: a pinned package, unpacked into `WORK/into`.
pub struct Fetch {
    pub package: String,
    pub file: String,
    pub url: String,
    pub into: String,
    pub archive: Archive,
    /// The one file of the download wanted (path inside it), when the rest is not: a deb only; None unpacks all.
    pub only: Option<String>,
}

/// The tools a root tree is made with, once their downloads are unpacked under WORK.
pub struct Tools {
    pub installer: PathBuf,
    pub keys: PathBuf,
}

pub trait PackageFormat {
    /// The downloads (each must be pinned in the profile), for a host of the given machine kind: the format's tools and
    /// keys, and, when the root is for another machine kind (TARGET_ARCH), the profile's emulator for it.
    fn fetches(
        &self,
        profile: &Profile,
        host_arch: &str,
        target_arch: &str,
    ) -> Result<Vec<Fetch>, String>;
    /// Where the tools are after the downloads were unpacked under WORK.
    fn tools(&self, work: &Path) -> Tools;
    /// The command (program first) that installs the profile's packages into an empty TREE, scripts included: it is run
    /// as the root of a user namespace of the build (rootfs.rs), with the emulator registered when the arch differs.
    fn root_tree(&self, profile: &Profile, tools: &Tools, tree: &Path, arch: &str) -> Vec<String>;
    /// Files the install leaves that name the build, not the system: removed from the tree, relative to it.
    fn build_records(&self) -> &'static [&'static str];
    /// Where a root keeps the format's record of what is installed in it, relative to the root.
    fn database(&self) -> &'static str;
    /// The names of the packages that record's TEXT says are installed.
    fn installed(&self, text: &str) -> BTreeSet<String>;
}

pub fn for_format(format: &str) -> Result<Box<dyn PackageFormat>, String> {
    match format {
        "apk" => Ok(Box::new(crate::apk::Apk)),
        "deb" => Ok(Box::new(crate::deb::Deb)),
        other => Err(format!(
            "osfact knows no package format '{other}' (known: apk, deb)"
        )),
    }
}
