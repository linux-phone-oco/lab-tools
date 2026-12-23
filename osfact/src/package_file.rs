//! A package that is only a file in the lab (docs decision 2026-12-23-a-package-file-of-the-lab-is-said-in-device-toml):
//! no repository gives it, so `device.toml` says which file it is (`[package_files]`: the folder, and for each
//! distribution and package the file's name and sha256). A part names the package as any other; the root build installs
//! the file, and no source of the finished root names it. Whether it may be passed on is said per package, and nothing
//! said counts as may not: the root and its image set say which may not.

use crate::pinned::FromFile;
use image_set::digest::{sha256, Sha256Word};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Component, Path, PathBuf};

/// `[package_files]`: the packages that are files of the lab, by distribution and then by package.
#[derive(Debug, Clone, Deserialize, PartialEq, Eq, JsonSchema)]
pub struct PackageFiles {
    /// The folder the files lie in, relative to the folder of device.toml, as `[images] dir` is (a link kept out of git).
    pub dir: LabFolder,
    /// `[package_files.DISTRIBUTION.PACKAGE]`, the package by the distribution's own name.
    #[serde(flatten)]
    pub of: BTreeMap<String, BTreeMap<PackageName, PackageFile>>,
}

/// `[package_files.DISTRIBUTION.PACKAGE]`: which file the package is.
#[derive(Debug, Clone, Deserialize, PartialEq, Eq, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PackageFile {
    /// The file's name in the folder.
    pub file: FileName,
    /// The sha256 of the file.
    #[schemars(with = "String", regex(pattern = "^[0-9a-f]{64}$"))]
    pub sha256: Sha256Word,
    /// Whether whoever has an image may pass the package on. Left out, it is not said, which counts as may not.
    #[serde(default)]
    pub may_be_passed_on: bool,
}

/// A folder of the lab: relative to the folder of device.toml, never a path of one machine's home.
#[derive(Debug, Clone, Deserialize, PartialEq, Eq, JsonSchema)]
#[serde(try_from = "String")]
#[schemars(with = "String")]
pub struct LabFolder(String);

impl TryFrom<String> for LabFolder {
    type Error = String;
    fn try_from(word: String) -> Result<LabFolder, String> {
        let leaves = Path::new(&word).components().any(|c| {
            matches!(
                c,
                Component::ParentDir | Component::RootDir | Component::Prefix(_)
            )
        });
        if word.is_empty() || word.starts_with('~') || leaves {
            return Err(format!(
                "{word:?} is not a folder of the lab: a path relative to device.toml's folder, without .. and no path of a home"
            ));
        }
        Ok(LabFolder(word))
    }
}

/// A file's name: no folder, not starting with `-` or `.`, no space in it.
#[derive(Debug, Clone, Deserialize, PartialEq, Eq, JsonSchema)]
#[serde(try_from = "String")]
#[schemars(with = "String")]
pub struct FileName(String);

impl TryFrom<String> for FileName {
    type Error = String;
    fn try_from(word: String) -> Result<FileName, String> {
        let odd = |c: char| c == '/' || c.is_whitespace() || c.is_control();
        if word.is_empty() || word.starts_with(['-', '.']) || word.contains(odd) {
            return Err(format!(
                "{word:?} is not a file's name (no folder, no space, not starting with - or .)"
            ));
        }
        Ok(FileName(word))
    }
}

/// A package's name, as a distribution spells one: letters, digits and `+-._`, starting with a letter or digit.
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq, PartialOrd, Ord, JsonSchema)]
#[serde(try_from = "String", into = "String")]
#[schemars(with = "String")]
pub struct PackageName(String);

impl PackageName {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Display for PackageName {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl TryFrom<String> for PackageName {
    type Error = String;
    fn try_from(word: String) -> Result<PackageName, String> {
        let plain = |c: char| c.is_ascii_alphanumeric() || "+-._".contains(c);
        if !word.starts_with(|c: char| c.is_ascii_alphanumeric()) || !word.chars().all(plain) {
            return Err(format!("{word:?} is not a package's name"));
        }
        Ok(PackageName(word))
    }
}

impl From<PackageName> for String {
    fn from(name: PackageName) -> String {
        name.0
    }
}

/// One package an image takes from a file: what a pack writes into the composed distribution for the root build, never
/// kept in a distribution's own file.
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GivenPackage {
    pub name: PackageName,
    #[schemars(with = "String", regex(pattern = "^[0-9a-f]{64}$"))]
    pub sha256: Sha256Word,
    pub may_be_passed_on: bool,
    /// Where the file lies on the machine that builds; none where the root is built from a kept folder, which holds it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<PathBuf>,
}

impl GivenPackage {
    /// What the finished root says of it.
    pub fn from_file(&self) -> FromFile {
        FromFile {
            name: self.name.clone(),
            sha256: self.sha256.clone(),
            may_be_passed_on: self.may_be_passed_on,
        }
    }
}

/// The sha256 of each file of GIVEN that may not be passed on: what a kept folder marks beside the file.
pub fn sums_not_passed_on(given: &[GivenPackage]) -> crate::kept::NotPassedOn {
    given
        .iter()
        .filter(|package| !package.may_be_passed_on)
        .map(|package| package.sha256.as_str().to_string())
        .collect()
}

/// The names of the packages of GIVEN that may not be passed on: what an image set says of an image that holds them.
pub fn may_not_be_passed_on(given: &[GivenPackage]) -> Vec<String> {
    given
        .iter()
        .filter(|package| !package.may_be_passed_on)
        .map(|package| package.name.to_string())
        .collect()
}

impl PackageFiles {
    /// The distributions files are given for.
    pub fn distributions(&self) -> impl Iterator<Item = &str> {
        self.of.keys().map(String::as_str)
    }

    /// What a run of DISTRIBUTION's says of each table of another distribution, whose files it does not take: a package a
    /// part names is then a repository's, though the declaration has a file of that name.
    pub fn other_tables_said(&self, distribution: &str) -> Vec<String> {
        let others = self.of.iter().filter(|(name, _)| *name != distribution);
        others
            .map(|(name, packages)| {
                let packages: Vec<&str> = packages.keys().map(PackageName::as_str).collect();
                format!(
                    "[package_files.{name}]: not taken, this image is of {distribution} (files for: {})",
                    packages.join(", ")
                )
            })
            .collect()
    }

    /// The names of the packages files are given for, for DISTRIBUTION.
    pub fn names(&self, distribution: &str) -> impl Iterator<Item = &PackageName> {
        self.of
            .get(distribution)
            .into_iter()
            .flat_map(BTreeMap::keys)
    }

    /// The files given for DISTRIBUTION of the packages WANTED names, by name.
    pub fn named<'a>(
        &'a self,
        distribution: &str,
        wanted: &'a [String],
    ) -> impl Iterator<Item = (&'a PackageName, &'a PackageFile)> {
        self.of
            .get(distribution)
            .into_iter()
            .flatten()
            .filter(|(name, _)| wanted.iter().any(|w| w == name.as_str()))
    }

    /// The names of the packages given for DISTRIBUTION that WANTED does not name: their files are not taken.
    pub fn not_named(&self, distribution: &str, wanted: &[String]) -> Vec<PackageName> {
        self.names(distribution)
            .filter(|name| !wanted.iter().any(|w| w == name.as_str()))
            .cloned()
            .collect()
    }

    /// The packages an image of DISTRIBUTION that holds WANTED takes from files. BESIDE is device.toml's folder; each
    /// file is there with its sha256, or every one that is not is named. FROM_KEPT: the files are a kept folder's, so the
    /// lab's are not asked for.
    pub fn taken(
        &self,
        distribution: &str,
        wanted: &[String],
        beside: &Path,
        from_kept: bool,
    ) -> Result<Vec<GivenPackage>, String> {
        let folder = beside.join(&self.dir.0);
        let mut taken = Vec::new();
        let mut refused = Vec::new();
        for (name, given) in self.named(distribution, wanted) {
            let file = folder.join(&given.file.0);
            let file = match (from_kept, held(&file, &given.sha256)) {
                (true, _) => None,
                (false, Ok(file)) => Some(file),
                (false, Err(why)) => {
                    refused.push(format!("package {name} is a file of the lab: {why}"));
                    continue;
                }
            };
            taken.push(GivenPackage {
                name: name.clone(),
                sha256: given.sha256.clone(),
                may_be_passed_on: given.may_be_passed_on,
                file,
            });
        }
        if refused.is_empty() {
            Ok(taken)
        } else {
            Err(refused.join("\n"))
        }
    }
}

/// FILE by its whole path, a lab's link followed, when it is there with the sha256 SUM.
fn held(file: &Path, sum: &Sha256Word) -> Result<PathBuf, String> {
    let whole = std::fs::canonicalize(file).map_err(|e| format!("{}: {e}", file.display()))?;
    let got = sha256(&whole)?;
    if got == sum.as_str() {
        return Ok(whole);
    }
    Err(format!(
        "{}: sha256 is {got}, not the {} that [package_files] says",
        file.display(),
        sum.as_str()
    ))
}
