//! A partition found by its partlabel: the name its GPT gives it and the kernel says (`PARTNAME=` in
//! `/sys/class/block/*/uevent`; a ramdisk has no udev). The one way image-install finds one: a write to a named
//! partition (`crate::partition_write`) and the root entered on a slot's partition (`crate::slot_start`) both ask it.
//!
//! A `Partlabel` is a label a write may name. No value of it names a partition nobody writes: a phone's radio
//! calibration and identity, and its boot chain. Reading or making one of those is refused, whatever a declaration
//! allows.

use serde::{Deserialize, Serialize};

/// Calibration, identity and radio, by their whole names. Sources: surya's read-off list (surya-lab device.toml
/// `[procedures.surya-read-off] partitions`: persist, the modem's stores) and the names of its partition table
/// (tests/fixtures/surya-present/by-name.txt) for the radio's firmware and the other stores of what is the phone's own.
const NEVER: [&str; 17] = [
    "persist",
    "modemst1",
    "modemst2",
    "fsg",
    "fsc",
    "modem",
    "bluetooth",
    "dsp",
    "devinfo",
    "cdt",
    "ddr",
    "limits",
    "keystore",
    "secdata",
    "ssd",
    "spunvm",
    "uefivarstore",
];

/// The boot chain, by how its names begin (each has copies and A/B halves: `xbl_config`, `tzbak`, `abl_a`). From
/// google-walleye-lab boot-chain.toml `[boot_chain] ab_stems`, the list its flashes never change, and what surya's
/// partition table names beside them: its SoC has `aop` where walleye's has `rpm`.
const NEVER_STEMS: [&str; 21] = [
    "abl",
    "aop",
    "apdp",
    "cmnlib",
    "cmnlib64",
    "devcfg",
    "hyp",
    "imagefv",
    "keymaster",
    "lockbooter",
    "mdtp",
    "msadp",
    "multiimg",
    "pmic",
    "qupfw",
    "rpm",
    "storsec",
    "toolsfv",
    "tz",
    "uefisecapp",
    "xbl",
];

/// A partlabel a write may name: letters, digits, `_` and `-`, so it is one literal word of a shell line; never a
/// path and so never a device node (the `sdX` letters are not stable across starts); never one of the partitions
/// nobody writes.
#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Eq)]
#[serde(try_from = "String", into = "String")]
pub struct Partlabel(String);

impl Partlabel {
    pub fn parse(text: &str) -> Result<Partlabel, String> {
        let plain = !text.is_empty()
            && !text.starts_with('-')
            && text
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-');
        if !plain {
            return Err(format!(
                "partlabel = {text:?}: a partition is named by its partlabel alone (letters, digits, `_`, `-`), never by a path: the sdX letters are not stable across starts"
            ));
        }
        let lower = text.to_ascii_lowercase();
        if NEVER.contains(&lower.as_str()) || NEVER_STEMS.iter().any(|s| lower.starts_with(s)) {
            return Err(format!(
                "partlabel = {text:?}: nobody writes it (calibration, radio or the boot chain), whatever a declaration allows"
            ));
        }
        Ok(Partlabel(text.to_string()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Display for Partlabel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl TryFrom<String> for Partlabel {
    type Error = String;

    fn try_from(text: String) -> Result<Partlabel, String> {
        Partlabel::parse(&text)
    }
}

impl From<Partlabel> for String {
    fn from(label: Partlabel) -> String {
        label.0
    }
}

/// The shell line that runs `each` for every block device the kernel names `label`, read from `sys_block`
/// (`/sys/class/block`); `$d` is the device's folder there, its last word the node's name under `/dev`. `label` is
/// one literal word already (a `Partlabel`, or a slot's `NAME_a`).
pub(crate) fn each_line(sys_block: &str, label: &str, each: &str) -> String {
    format!(
        "for u in {sys_block}/*/uevent; do if grep -qxF PARTNAME={label} \"$u\"; then d=${{u%/uevent}}; {each}; fi; done"
    )
}
