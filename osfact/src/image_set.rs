//! The image set, `image-set.json`: the files one run of osfact made, each with its format, size and sha256, and the
//! device they are for. It is the contract between what makes images and what puts them on a device (docs decision
//! 2026-12-23-osfact-makes-images-image-install-installs-them): a reader needs this file and the files it lists, and
//! nothing else of osfact. It says nothing of where a file goes. `compatible`, `filename`, `size` and `sha256` are
//! RAUC's words. The types are the format; what writes a set is `pack`.

use crate::digest::Sha256Word;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// The set's name, in the folder of the files it lists.
pub const FILE: &str = "image-set.json";
/// The one version of the format this osfact writes and reads.
pub const VERSION: u32 = 2;
/// The schema a set names, at the release that wrote it, so that an editor or another program finds what each key says.
pub const SCHEMA: &str = concat!(
    "https://raw.githubusercontent.com/linux-phone-oco/lab-tools/osfact-v",
    env!("CARGO_PKG_VERSION"),
    "/osfact/schema/image-set.schema.json"
);

/// The files one run made for one device. A set that is there is whole: it is written last, and removed before any
/// file it lists is written again. Two runs at once into one folder are not provided for. A reader refuses a key it
/// does not know, so a new key is a new version.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ImageSet {
    /// Where this format's schema is.
    #[serde(rename = "$schema", skip_serializing_if = "Option::is_none")]
    pub schema: Option<String>,
    /// The version of this format. A reader refuses one it does not know.
    #[schemars(extend("const" = VERSION))]
    pub version: u32,
    /// The device the files are for, by its codename: they are put on no other.
    #[schemars(regex(pattern = "^\\S+$"))]
    pub compatible: String,
    /// The machine kind of the image's packages, as the device's declaration says it.
    #[schemars(regex(pattern = "^\\S+$"))]
    pub arch: String,
    /// The image's name among the device's images, where the run was given one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub image: Option<String>,
    /// The program that made the files, and its version.
    pub made_by: String,
    /// The packages in the image that may not be passed on, by name: those the device's `[package_files]` does not say
    /// `may_be_passed_on` of. Whoever publishes an image refuses it where this names one; empty, it names none.
    #[schemars(inner(regex(pattern = "^\\S+$")), extend("uniqueItems" = true))]
    pub may_not_be_passed_on: Vec<String>,
    /// Each file once: a device may have several, or one.
    #[schemars(length(min = 1))]
    pub files: Vec<ImageFile>,
}

/// One file of a set.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ImageFile {
    /// What the file is of the image: `rootfs`, `boot`, `root`.
    #[schemars(regex(pattern = "^\\S+$"))]
    pub name: String,
    /// The file, beside the set.
    pub filename: PlainName,
    /// The form of its bytes: `ext4`, `android-bootimg`, `tar+gzip`.
    #[schemars(regex(pattern = "^\\S+$"))]
    pub format: String,
    /// Its length in bytes, holes included.
    pub size: u64,
    /// The sha256 of all its bytes.
    #[schemars(with = "String", regex(pattern = "^[0-9a-f]{64}$"))]
    pub sha256: Sha256Word,
}

/// A file's name with no folder in it: letters, digits and `._+-`, not starting with `-` or `.`. The set's folder can
/// then be moved, and the name can stand in a command on a device.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(try_from = "String", into = "String")]
#[schemars(with = "String", extend("pattern" = "^[A-Za-z0-9_+][A-Za-z0-9._+-]*$"))]
pub struct PlainName(String);

impl PlainName {
    pub fn new(name: &str) -> Result<PlainName, String> {
        let plain = |c: char| c.is_ascii_alphanumeric() || "._+-".contains(c);
        if name.is_empty() || name.starts_with(['-', '.']) || !name.chars().all(plain) {
            return Err(format!(
                "{name:?} is no plain file name (letters, digits and ._+-, no folder, not starting with - or .)"
            ));
        }
        Ok(PlainName(name.to_string()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for PlainName {
    type Error = String;
    fn try_from(name: String) -> Result<PlainName, String> {
        PlainName::new(&name)
    }
}

impl From<PlainName> for String {
    fn from(name: PlainName) -> String {
        name.0
    }
}

impl ImageSet {
    /// The set as its file holds it.
    pub fn text(&self) -> String {
        let mut text = serde_json::to_string_pretty(self).expect("a set is JSON");
        text.push('\n');
        text
    }

    /// The set a file holds. Another version is refused as that, before any key of it is read; so is a set with no
    /// file, and one that lists a name or a file twice.
    pub fn read(text: &str) -> Result<ImageSet, String> {
        let value: Value = serde_json::from_str(text).map_err(|e| format!("{FILE}: {e}"))?;
        match value.get("version").and_then(Value::as_u64) {
            Some(version) if version == u64::from(VERSION) => {}
            Some(version) => {
                return Err(format!(
                    "{FILE}: version {version} is not one this osfact reads (it reads {VERSION})"
                ))
            }
            None => return Err(format!("{FILE}: it says no version")),
        }
        // the text again, not the value: a value has already dropped the first of two keys of one name
        let set: ImageSet = serde_json::from_str(text).map_err(|e| format!("{FILE}: {e}"))?;
        let words = [("compatible", &set.compatible), ("arch", &set.arch)];
        let of_files = set
            .files
            .iter()
            .flat_map(|f| [("name", &f.name), ("format", &f.format)]);
        for (key, word) in words.into_iter().chain(of_files) {
            if word.is_empty() || word.contains(char::is_whitespace) {
                return Err(format!("{FILE}: {key} {word:?} is not one word"));
            }
        }
        if set.files.is_empty() {
            return Err(format!("{FILE}: it lists no file"));
        }
        for (n, name) in set.may_not_be_passed_on.iter().enumerate() {
            if name.is_empty() || name.contains(char::is_whitespace) {
                return Err(format!(
                    "{FILE}: may_not_be_passed_on {name:?} is not one word"
                ));
            }
            if set.may_not_be_passed_on[..n].contains(name) {
                return Err(format!("{FILE}: {name} is listed twice"));
            }
        }
        for (n, file) in set.files.iter().enumerate() {
            let earlier = &set.files[..n];
            if earlier.iter().any(|e| e.name == file.name) {
                return Err(format!("{FILE}: {} is listed twice", file.name));
            }
            if earlier.iter().any(|e| e.filename == file.filename) {
                return Err(format!(
                    "{FILE}: {} is listed twice",
                    file.filename.as_str()
                ));
            }
        }
        Ok(set)
    }
}
