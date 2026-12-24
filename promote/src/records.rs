//! The records the gate reads: a virtual machine's run of the write or of the start from storage, a fall-back of a
//! boot image, and who read the evidence. A record is bound to the write in hand by what it names - the plan's
//! sum, the images' sums and the write tool's version - never by a date: a record of another plan says nothing.

use crate::plan::Plan;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::path::Path;

/// The people or agents whose reading the gate asks for: the lane's coordinator and the Top Coordinator.
const READERS: usize = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Kind {
    /// the write shown whole on a virtual machine's disks laid out as the phone's
    Write,
    /// the start from storage with a good root
    GoodRoot,
    /// with a root that fails, and the fall-back
    FailingRoot,
    /// with a root that hangs, and the fall-back
    HangingRoot,
    /// a boot image whose lease lapsed
    Lapse,
    /// a boot image whose watchdog petter was killed
    KilledPetter,
    /// the evidence read
    Read,
}

/// One record file (TOML).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Record {
    pub kind: Kind,
    /// the sha256 of the plan's file
    pub plan_sha256: String,
    /// what `image-install --version` says
    pub write_tool: String,
    pub images: Images,
    /// who read the evidence, where `kind = "read"`
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub reader: Vec<Reader>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Images {
    pub boot: String,
    pub rootfs: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Reader {
    pub who: String,
    pub at: String,
}

/// The way back's files (TOML, `[procedures.promote] way_back` names it): each with its sum and the copies of it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct WayBack {
    pub file: Vec<Kept>,
}

/// One file of the way back that must be on two devices, and how each copy is read.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Kept {
    pub sha256: String,
    /// where this is an archive: the sums of the files of the way back it holds
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub holds: Vec<String>,
    pub copy: Vec<Copy>,
}

/// A command of this machine that prints the copy's sum, or the record of the day it was read (where the copy is on a
/// device this lab may not touch).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Copy {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub command: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub record: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sha256: Option<String>,
}

/// The way back's declaration read.
pub fn way_back(file: &Path) -> Result<WayBack, String> {
    let text = std::fs::read_to_string(file)
        .map_err(|e| format!("way_back: cannot read {}: {e}", file.display()))?;
    toml::from_str(&text).map_err(|e| format!("way_back: {} is no way back: {e}", file.display()))
}

/// The record at `file` is of this kind and of this very write; `what` is the key that names it, for the refusal.
pub fn holds(
    what: &str,
    file: Option<&Path>,
    kind: Kind,
    plan: &Plan,
    tool: &str,
) -> Result<Record, String> {
    let file = file.ok_or(format!(
        "[procedures.promote] {what} names no record: nothing is written without it"
    ))?;
    let text = std::fs::read_to_string(file)
        .map_err(|e| format!("{what}: no record at {}: {e}", file.display()))?;
    let record: Record = toml::from_str(&text)
        .map_err(|e| format!("{what}: {} is no record: {e}", file.display()))?;
    let at = format!("{what}: {}", file.display());
    if record.kind != kind {
        return Err(format!(
            "{at} is a record of {:?}, not {kind:?}",
            record.kind
        ));
    }
    for (name, said, is) in [
        ("plan_sha256", &record.plan_sha256, &plan.sha256),
        ("images.boot", &record.images.boot, &plan.boot.sha256),
        ("images.rootfs", &record.images.rootfs, &plan.rootfs.sha256),
    ] {
        if said != is {
            return Err(format!(
                "{at} names {name} {said}, and the plan in hand has {is}: it shows another write"
            ));
        }
    }
    if record.write_tool != tool {
        return Err(format!(
            "{at} was made with {:?}, and the write is made with {tool:?}",
            record.write_tool
        ));
    }
    Ok(record)
}

/// The evidence was read by two: the gate's last point, held to the very write that was read.
pub fn read_by_two(file: Option<&Path>, plan: &Plan, tool: &str) -> Result<String, String> {
    let record = holds("read_by", file, Kind::Read, plan, tool)?;
    let who: BTreeSet<&str> = record
        .reader
        .iter()
        .filter(|r| !r.who.trim().is_empty() && !r.at.trim().is_empty())
        .map(|r| r.who.trim())
        .collect();
    if who.len() < READERS {
        return Err(format!(
            "read_by names {} readers of the evidence, and the lane's coordinator and the Top Coordinator each read it before a write",
            who.len()
        ));
    }
    Ok(format!(
        "read by {}",
        record
            .reader
            .iter()
            .map(|r| format!("{} ({})", r.who, r.at))
            .collect::<Vec<_>>()
            .join(", ")
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn held(name: &str, committed: &str, schema: schemars::Schema) {
        let generated = serde_json::to_value(schema).unwrap();
        let committed: serde_json::Value = serde_json::from_str(committed).unwrap();
        if generated != committed {
            let now = serde_json::to_string_pretty(&generated).unwrap();
            let new = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("schema/{name}.new"));
            std::fs::write(&new, now + "\n").unwrap();
            panic!(
                "promote/schema/{name} is not the types': what it should read is written to {}",
                new.display()
            );
        }
    }

    #[test]
    fn the_committed_schemas_are_the_types() {
        let draft07 = || schemars::generate::SchemaSettings::draft07().into_generator();
        held(
            "record.schema.json",
            include_str!("../schema/record.schema.json"),
            draft07().into_root_schema_for::<Record>(),
        );
        held(
            "way-back.schema.json",
            include_str!("../schema/way-back.schema.json"),
            draft07().into_root_schema_for::<WayBack>(),
        );
    }
}
