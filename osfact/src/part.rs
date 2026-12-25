//! A part: one declared unit of an image - what one piece of the system needs, listed once (design.md section 1).
//! Its name is its place in a `parts/` folder (`qcom/modem-userland` is parts/qcom/modem-userland.toml), never written
//! inside it. A part holds no distribution value: packages and services are neutral names the distribution maps.

use crate::root_links::File;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// A part's name: its path under `parts/` without `.toml`, plain lower-case words joined by `-` and `/`.
#[derive(
    Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(try_from = "String", into = "String")]
#[schemars(with = "String")]
pub struct PartName(String);

impl PartName {
    pub fn new(word: &str) -> Result<PartName, String> {
        let plain = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-';
        let ok = !word.is_empty()
            && word
                .split('/')
                .all(|seg| !seg.is_empty() && seg.chars().all(plain));
        if ok {
            Ok(PartName(word.to_string()))
        } else {
            Err(format!(
                "'{word}' is not a part name (lower-case words joined by - and /, as a path under parts/)"
            ))
        }
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for PartName {
    type Error = String;
    fn try_from(word: String) -> Result<PartName, String> {
        PartName::new(&word)
    }
}

impl From<PartName> for String {
    fn from(n: PartName) -> String {
        n.0
    }
}

/// What a part asks of the kernel: topic branches (the device's list says their order), config fragments and device-tree
/// overlays, each named by its path in the lab.
#[derive(Debug, Clone, Default, Deserialize, Serialize, PartialEq, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct KernelNeeds {
    #[serde(default)]
    pub topics: Vec<String>,
    #[serde(default)]
    pub config: Vec<String>,
    #[serde(default)]
    pub overlays: Vec<String>,
}

/// Firmware a part's hardware loads: the device's own partitions, read at install, never packaged.
#[derive(Debug, Clone, Default, Deserialize, Serialize, PartialEq, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Firmware {
    #[serde(default)]
    pub from_partitions: Vec<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Part {
    /// Why the part exists, in the reader's words (the one carrier of the why).
    #[serde(rename = "for")]
    pub purpose: String,
    /// The parts it pulls in, once each.
    #[serde(default)]
    pub needs: Vec<PartName>,
    /// Packages by neutral name; the distribution maps each to its own.
    #[serde(default)]
    pub packages: Vec<String>,
    /// Services by neutral name; the distribution's init enables each (and installs what the init needs for it).
    #[serde(default)]
    pub services: Vec<String>,
    /// Services a package of the image brings and switches on that must stay off here, by neutral name, in the shape of
    /// the distribution's init (systemd: the unit masked; OpenRC: in no runlevel, though a service that needs it starts
    /// it). One that no package brings is refused when the root is built.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub services_off: Vec<String>,
    /// Interfaces and the fixed address of each: the program the distribution names sets them, so a part places no file
    /// for it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub network: Vec<crate::netsys::Address>,
    /// Health checks of lab-tools' suite, by id, run after the install: the part's proof.
    #[serde(default)]
    pub health: Vec<String>,
    /// The run that proved the part. Absent: the part is unproven and enters an image only when named.
    pub proven: Option<String>,
    pub kernel: Option<KernelNeeds>,
    pub firmware: Option<Firmware>,
    /// Files the part places in the root: config, a udev rule, by path, mode and content.
    #[serde(default)]
    pub file: Vec<File>,
    /// What the part needs in the ramdisk: early modules, files, links (the image's ramdisk is generated from the union).
    pub ramdisk: Option<crate::ramdisk::Ramdisk>,
}

pub fn read(text: &str) -> Result<Part, String> {
    let part: Part = toml::from_str(text).map_err(|e| e.to_string())?;
    crate::root_links::check_file_paths(&part.file)?;
    crate::mounts::check_files(&part.file)?;
    Ok(part)
}
