//! The versions a root holds, and a later root pinned to them. The root build writes the version of every installed
//! package into the root (`usr/share/osfact/packages`, one line `package NAME VERSION`, by name), read from the
//! format's own database once the install ran; the pack keeps a copy as OUT/packages. Given back to a later pack
//! (`pack now --pins FILE`), the file is the pins: the root build installs those versions and no other, and stops when
//! the root it made does not hold exactly them. So a proven root packs to the same bytes from the same inputs whatever
//! its repositories gained since - or the pack says which version no repository holds any more.
//!
//! Of a package installed from a file of the lab (`package_file`) it says one line more, `file NAME SHA256 WORD`: the
//! file it was, and whether it may be passed on.
//!
//! The file is beside the root's composition, not in it: the composition's text is known before the build (`osfact
//! compose` gives it, `osfact verify` compares it), the versions only after the first install.

use crate::package_file::PackageName;
use image_set::digest::Sha256Word;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Where the root says the version of every package it holds.
pub const PACKAGES_PATH: &str = "usr/share/osfact/packages";

/// One package at the exact version a root held, in the distribution's own words.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PackageVersion {
    pub name: String,
    pub version: String,
}

/// The packages file of a root whose database gave VERSIONS.
pub fn text(versions: &BTreeMap<String, String>) -> String {
    versions
        .iter()
        .map(|(name, version)| format!("package {name} {version}\n"))
        .collect()
}

/// The line that says the date a root's packages were taken at, where its format pins by date.
const DATE: &str = "date ";
/// The line that says which file a package was installed from.
const FILE: &str = "file ";
/// Its last word: whether the package may be passed on.
const MAY: &str = "may-be-passed-on";
const MAY_NOT: &str = "may-not-be-passed-on";

/// What a root says of a package installed from a file of the lab.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FromFile {
    pub name: PackageName,
    #[schemars(with = "String", regex(pattern = "^[0-9a-f]{64}$"))]
    pub sha256: Sha256Word,
    pub may_be_passed_on: bool,
}

impl FromFile {
    fn line(&self) -> String {
        let word = if self.may_be_passed_on { MAY } else { MAY_NOT };
        format!("{FILE}{} {} {word}\n", self.name, self.sha256.as_str())
    }
}

/// The packages file of a root taken from the archive as of DATE, FILES of it installed from files: that date, a line
/// for each file, then `text`.
pub fn root_text(
    date: Option<&str>,
    files: &[FromFile],
    versions: &BTreeMap<String, String>,
) -> String {
    let mut said = date.map(|d| format!("{DATE}{d}\n")).unwrap_or_default();
    said.extend(files.iter().map(FromFile::line));
    said + &text(versions)
}

/// Whether TEXT is a date as `[snapshot]` and a packages file say it (`YYYYMMDDTHHMMSSZ`).
pub fn check_date(text: &str) -> Result<(), String> {
    let formed = text.len() == 16
        && text.bytes().enumerate().all(|(at, byte)| match at {
            8 => byte == b'T',
            15 => byte == b'Z',
            _ => byte.is_ascii_digit(),
        });
    formed
        .then_some(())
        .ok_or_else(|| format!("{text:?} is not a date as YYYYMMDDTHHMMSSZ"))
}

/// The date a packages file says, none for a root that pins by its versions alone. Two dates, or one that is not a
/// date, are refused.
pub fn date(text: &str) -> Result<Option<String>, String> {
    let mut said = text.lines().filter_map(|l| l.strip_prefix(DATE));
    let date = said.next();
    if said.next().is_some() {
        return Err("a packages file says one date".into());
    }
    date.map(|d| check_date(d).map(|()| d.to_string()))
        .transpose()
}

/// The packages a packages file says were installed from files, in its order. A line that is not `file NAME SHA256
/// WORD`, or a file said twice for one package, is refused.
pub fn from_files(text: &str) -> Result<Vec<FromFile>, String> {
    let mut files: Vec<FromFile> = Vec::new();
    for line in text.lines().filter(|l| l.starts_with(FILE)) {
        let refused = || {
            format!("not a line of a packages file (file NAME SHA256 {MAY}|{MAY_NOT}): {line:?}")
        };
        let words: Vec<&str> = line.split_whitespace().collect();
        let ["file", name, sum, word] = words[..] else {
            return Err(refused());
        };
        let may_be_passed_on = match word {
            MAY => true,
            MAY_NOT => false,
            _ => return Err(refused()),
        };
        let name = PackageName::try_from(name.to_string()).map_err(|e| format!("file: {e}"))?;
        if files.iter().any(|f| f.name == name) {
            return Err(format!("package {name} is said to be two files"));
        }
        files.push(FromFile {
            sha256: Sha256Word::new(sum).map_err(|e| format!("file {name}: {e}"))?,
            name,
            may_be_passed_on,
        });
    }
    Ok(files)
}

/// The pins a packages file holds, in its order. A line that is none of a packages file's (`package NAME VERSION`, a
/// `file` line, its one `date` line), or a package named twice, is refused: a pin is never guessed.
pub fn read(text: &str) -> Result<Vec<PackageVersion>, String> {
    date(text)?;
    from_files(text)?;
    let mut pins: Vec<PackageVersion> = Vec::new();
    let of_packages = |l: &&str| !l.starts_with(DATE) && !l.starts_with(FILE);
    for line in text.lines().filter(of_packages) {
        let words: Vec<&str> = line.split_whitespace().collect();
        let ["package", name, version] = words[..] else {
            return Err(format!(
                "not a line of a packages file (package NAME VERSION): {line:?}"
            ));
        };
        if pins.iter().any(|p| p.name == name) {
            return Err(format!("package {name} is pinned twice"));
        }
        pins.push(PackageVersion {
            name: name.to_string(),
            version: version.to_string(),
        });
    }
    Ok(pins)
}

/// Whether a root whose database gave INSTALLED holds exactly PINS; every difference is named.
pub fn held(pins: &[PackageVersion], installed: &BTreeMap<String, String>) -> Result<(), String> {
    let mut differences = Vec::new();
    for pin in pins {
        match installed.get(&pin.name) {
            Some(version) if *version == pin.version => {}
            Some(version) => {
                differences.push(format!("{} {version} (pinned {})", pin.name, pin.version))
            }
            None => differences.push(format!(
                "{} {} is pinned and not in the root",
                pin.name, pin.version
            )),
        }
    }
    for (name, version) in installed {
        if !pins.iter().any(|p| p.name == *name) {
            differences.push(format!("{name} {version} is in the root and not pinned"));
        }
    }
    if differences.is_empty() {
        return Ok(());
    }
    Err(format!(
        "the root does not hold exactly its pins: {}",
        differences.join("; ")
    ))
}
