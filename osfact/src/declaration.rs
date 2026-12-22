//! What osfact reads from a device's declaration (device.toml) beyond [boot] to make its images: the machine kind of
//! the device's packages (`[device] arch`), the device layer and the parts of each image. These types are the one
//! definition: `pack` reads them, and a program that validates the rest of the device.toml (lpoco-manifest) keeps them
//! unread and calls `check`; only its JSON Schema takes these types, so editors still complete a key. The schema of
//! `[device]` no longer refuses an unknown key (a later key of osfact's is `check`'s to refuse). One key of the lab's
//! `[images.NAME]` is read here too, the sum of the image's root (`root_sha256`); its type, `Sha256Word`, is the one
//! lpoco-manifest's `[images.NAME]` takes for the same key. The tables that say how an image reaches the device
//! (`[install]`) are the device side's, with their own reader (`install_tables`): nothing here reads them.

use crate::boot::Boot;
use crate::layer::Layer;
use crate::part::PartName;
use schemars::JsonSchema;
use serde::Deserialize;
use std::collections::BTreeMap;

/// The machine kind of a device's packages, as the package managers name it: never the host's.
#[derive(Debug, Clone, Copy, Deserialize, PartialEq, Eq, JsonSchema)]
pub enum Arch {
    #[serde(rename = "aarch64")]
    Aarch64,
    #[serde(rename = "armv7")]
    Armv7,
    #[serde(rename = "armhf")]
    Armhf,
    #[serde(rename = "x86_64")]
    X86_64,
    #[serde(rename = "x86")]
    X86,
    #[serde(rename = "riscv64")]
    Riscv64,
}

impl Arch {
    /// The word the declaration and the package managers use.
    pub fn as_str(self) -> &'static str {
        match self {
            Arch::Aarch64 => "aarch64",
            Arch::Armv7 => "armv7",
            Arch::Armhf => "armhf",
            Arch::X86_64 => "x86_64",
            Arch::X86 => "x86",
            Arch::Riscv64 => "riscv64",
        }
    }
}

/// The device's own keys of `[device]`: its name, the machine kind of its packages and the variable that holds its
/// serial. A key osfact does not know is refused, naming it.
#[derive(Debug, Clone, Deserialize, PartialEq, Eq, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Identity {
    /// The device's codename, as its package manager names it (vendor-model)
    pub codename: String,
    /// The machine kind of the device's packages (osfact reads it): aarch64, armv7, armhf, x86_64, x86 or riscv64
    pub arch: Option<Arch>,
    /// The environment variable that holds the device's fastboot serial; by default the codename's words and SERIAL
    /// (the codename vendor-model gives VENDOR_MODEL_SERIAL)
    pub serial_env: Option<String>,
}

/// The parts an image of one distribution takes on this device, each with the run that proved it here. A proving run
/// is the device's to say (one commons part is proven on one device and not on another), so it is declared here and
/// not in the part's file.
#[derive(Debug, Clone, Deserialize, PartialEq, Eq, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Composition {
    /// The distribution the image is of, as its distribution.toml names it.
    pub distribution: String,
    /// The parts the image takes beyond the device's own proven ones, in any order (composing derives the order).
    #[serde(default)]
    pub part: Vec<DeclaredPart>,
}

/// One part of a declared image: its name and the run that proved it on this device.
#[derive(Debug, Clone, Deserialize, PartialEq, Eq, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DeclaredPart {
    /// The part's name, as a `parts/` folder holds it (`health/suite`); a part no tree holds is refused at compose.
    pub name: PartName,
    /// The run that proved the part on this device, one word. Absent: the part is unproven and the image brings it up now.
    pub run: Option<String>,
}

impl Composition {
    /// Whether the table lists each part once and each run as one word.
    fn check(&self) -> Result<(), String> {
        let mut seen: Vec<&PartName> = Vec::new();
        for p in &self.part {
            if seen.contains(&&p.name) {
                return Err(format!(
                    "lists part {} twice (a part has one run on a device)",
                    p.name.as_str()
                ));
            }
            seen.push(&p.name);
            if let Some(r) = &p.run {
                if r == "unproven" {
                    return Err(format!(
                        "part {}: a run named \"unproven\" says the opposite (leave `run` out)",
                        p.name.as_str()
                    ));
                }
                if r.is_empty() || r.contains(char::is_whitespace) {
                    return Err(format!(
                        "part {}: its run {r:?} is not one word",
                        p.name.as_str()
                    ));
                }
            }
        }
        Ok(())
    }
}

/// The tables of a declaration that are the device's: the lab's own tables are not osfact's and are not read.
#[derive(Debug, Deserialize, JsonSchema)]
pub struct Declaration {
    pub device: Identity,
    /// The device layer: what each package format is generated from.
    pub layer: Option<Layer>,
    /// The header facts of the device's boot image, and the lab's keys that boot it.
    pub boot: Option<Boot>,
    /// The parts each distribution's image takes on this device, each with the run that proved it here.
    #[serde(default)]
    pub composition: Vec<Composition>,
    /// The lab's `[images]`, of which osfact reads one key of each image: the sum of its root (`root_sha256`).
    pub images: Option<DeclaredImages>,
}

/// A sha256, as a word: 64 lowercase hex digits. Read once at the edge, so a value that holds one is one.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(try_from = "String")]
#[schemars(with = "String")]
pub struct Sha256Word(String);

impl Sha256Word {
    pub fn new(word: &str) -> Result<Sha256Word, String> {
        let digit = |b: u8| b.is_ascii_digit() || (b'a'..=b'f').contains(&b);
        if word.len() == 64 && word.bytes().all(digit) {
            Ok(Sha256Word(word.to_string()))
        } else {
            Err(format!(
                "{word:?} is not a sha256 (64 lowercase hex digits)"
            ))
        }
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for Sha256Word {
    type Error = String;
    fn try_from(word: String) -> Result<Sha256Word, String> {
        Sha256Word::new(&word)
    }
}

/// `[images]` as osfact reads it: the lab's table of its images, each `[images.NAME]` one. The rest of the table
/// (the lab's `dir`, each image's `path`, `sha256` and the other keys) is the lab's: lpoco-manifest reads and
/// refuses it, and osfact reads here only the key it holds a pack to, leaving every other unread.
#[derive(Debug, Clone, Default, Deserialize, PartialEq, Eq, JsonSchema)]
pub struct DeclaredImages {
    /// The folder the lab's images live in (the lab's; osfact does not read it).
    pub dir: Option<String>,
    #[serde(flatten)]
    named: BTreeMap<String, DeclaredImage>,
}

/// `[images.NAME]` as osfact reads it: only what a pack is held to.
#[derive(Debug, Clone, Default, Deserialize, PartialEq, Eq, JsonSchema)]
pub struct DeclaredImage {
    /// The sha256 of the root image osfact packs for this image: OUT/rootfs.img, the raw ext4 image file, its bytes as
    /// they are (uncompressed, and not in Android's sparse-image format; the host file is a sparse file, whose sum
    /// is of its whole length), the file a `[[install.step]] write = "rootfs"` puts on its partition and reads back
    /// by sha256. `osfact pack now --image NAME` refuses a root whose sum differs. It is not the sum of
    /// `root.tar.gz` (the root a boot from RAM pushes) nor of the boot image (`sha256`). None says the sum is not
    /// declared.
    pub root_sha256: Option<Sha256Word>,
}

impl Declaration {
    /// The declared sum of the root packed for `image`, if its `[images.IMAGE]` declares one.
    pub fn root_sha256(&self, image: &str) -> Option<&Sha256Word> {
        self.images.as_ref()?.named.get(image)?.root_sha256.as_ref()
    }

    /// The images that declare a sum for their root, by name.
    pub fn images_with_a_root_sum(&self) -> Vec<&str> {
        self.images.as_ref().map_or_else(Vec::new, |i| {
            i.named
                .iter()
                .filter(|(_, image)| image.root_sha256.is_some())
                .map(|(name, _)| name.as_str())
                .collect()
        })
    }
}

/// Whether the tables of a declaration (device.toml) that make its images are ones osfact reads: every key spelled as
/// osfact spells it, every value of its kind. The one reader of these tables - a program that reads the rest of the
/// file can read them again with this (decision 2026-11-28-osfact-s-tables-in-device-toml-are-read-and). [install] is
/// not among them and is left unread: `install_tables::check` reads it, and what refuses a declaration whole calls both.
pub fn check(text: &str) -> Result<Declaration, String> {
    let d: Declaration = toml::from_str(text).map_err(|e| format!("the declaration: {e}"))?;
    if let Some(l) = &d.layer {
        l.validate().map_err(|e| format!("the declaration: {e}"))?;
    }
    let mut distributions: Vec<&str> = Vec::new();
    for c in &d.composition {
        if distributions.contains(&c.distribution.as_str()) {
            return Err(format!(
                "the declaration: composition of {} is given twice",
                c.distribution
            ));
        }
        distributions.push(&c.distribution);
        c.check()
            .map_err(|e| format!("the declaration: composition of {} {e}", c.distribution))?;
    }
    Ok(d)
}
