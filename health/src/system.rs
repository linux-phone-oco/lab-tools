//! What a report was written on: the set the root was made as, the kernel that runs, and what `/` stands on. A
//! reader that asks "is this the phone's own system?" decides by these facts (health/README.md, "What a report was
//! written on"); here is only what is read, never that judgement.

use crate::came_up;
use crate::places::Places;
use schemars::JsonSchema;
use serde::Serialize;
use sha2::{Digest, Sha256};

/// The set a root was made as: the sums of the two files osfact writes into it.
#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct SetSums {
    /// sha256 of /usr/share/osfact/composition: the kernel's tag and the parts.
    pub composition_sha256: String,
    /// sha256 of /usr/share/osfact/packages: each package and its version.
    pub packages_sha256: String,
}

/// What `/` stands on.
#[derive(Debug, Clone, Serialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum StandsOn {
    /// The overlay over a partition held read-only, as `came-up` judges it.
    Storage { partition: String },
    /// A filesystem held in memory.
    Memory,
    /// Neither is shown; `why` says what was read.
    NotKnown { why: String },
}

/// The facts every line of a report carries of what it was written on.
#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct System {
    /// /proc/sys/kernel/version, the build number and stamp (`uname -v`); `kernel` is the release.
    pub kernel_version: Option<String>,
    /// The GNU build id of the running kernel (/sys/kernel/notes): which build, where release and stamp repeat.
    pub kernel_build_id: Option<String>,
    /// sha256 of /proc/cmdline. A sum only: a command line can carry the phone's serial number.
    pub cmdline_sha256: Option<String>,
    /// The set the root was made as; null where either of its two files is not there.
    pub set_sums: Option<SetSums>,
    pub root: StandsOn,
}

/// What the phone at `places` says of itself now.
pub fn read(places: &Places) -> System {
    let version = crate::read(places.root.join("proc/sys/kernel/version"));
    let composition = sum(places, osfact::pack::COMPOSITION_PATH);
    let packages = sum(places, osfact::pinned::PACKAGES_PATH);
    System {
        kernel_version: Some(version).filter(|v| !v.is_empty()),
        kernel_build_id: std::fs::read(places.root.join("sys/kernel/notes"))
            .ok()
            .and_then(|notes| build_id(&notes)),
        cmdline_sha256: sum(places, "proc/cmdline"),
        set_sums: composition
            .zip(packages)
            .map(|(composition, packages)| SetSums {
                composition_sha256: composition,
                packages_sha256: packages,
            }),
        root: stands_on(places),
    }
}

fn stands_on(places: &Places) -> StandsOn {
    match came_up::root_in_memory(places) {
        Ok(true) => return StandsOn::Memory,
        Ok(false) => {}
        Err(why) => return StandsOn::NotKnown { why },
    }
    match came_up::root_on_storage(places) {
        // a partition table may name no partition: its node then
        Ok(root) if root.partlabel.is_empty() => StandsOn::Storage {
            partition: root.node,
        },
        Ok(root) => StandsOn::Storage {
            partition: root.partlabel,
        },
        Err(why) => StandsOn::NotKnown { why },
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// The sha256 of a file of the phone's, as sha256sum says it; none where it cannot be read.
fn sum(places: &Places, path: &str) -> Option<String> {
    let bytes = std::fs::read(places.root.join(path)).ok()?;
    Some(hex(&Sha256::digest(&bytes)))
}

/// The GNU build id among ELF notes (elf(5): name size, value size, type, then name and value each padded to four
/// bytes; NT_GNU_BUILD_ID is 3 under the name "GNU"), in the little-endian order of the machines we build for.
fn build_id(mut notes: &[u8]) -> Option<String> {
    loop {
        let word = |at: usize| {
            let bytes = notes.get(at * 4..at * 4 + 4)?;
            Some(u32::from_le_bytes(bytes.try_into().ok()?) as usize)
        };
        let (name_size, value_size, kind) = (word(0)?, word(1)?, word(2)?);
        let value_at = 12 + name_size.next_multiple_of(4);
        let name = notes.get(12..12 + name_size)?;
        let value = notes.get(value_at..value_at + value_size)?;
        if kind == 3 && name == b"GNU\0" {
            return Some(hex(value));
        }
        notes = notes.get(value_at + value_size.next_multiple_of(4)..)?;
    }
}
