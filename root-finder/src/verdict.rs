use crate::ext4::{self, Judged};
use crate::node::Nodes;
use crate::partition::{self, Listed};
use crate::Sectors;
use schemars::{JsonSchema, Schema, SchemaGenerator};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// What is looked for, and where the machine lists its partitions and their nodes.
pub struct Wanted {
    pub partition: String,
    pub label: String,
    pub sys: PathBuf,
    pub dev: PathBuf,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "verdict", rename_all = "kebab-case")]
pub enum Verdict {
    /// a whole filesystem with our label, on the partition's node of this name
    Root { device: String },
    /// read, and it is not a root of ours
    NoRoot {
        #[serde(flatten)]
        reason: Reason,
    },
    /// our label, and somebody wrote to it: a finding, never to be repaired on the way
    Unclean { found: Finding },
    /// not known: something could not be read
    Unread { why: String },
}

impl Verdict {
    /// The program's exit status for it.
    pub fn exit_code(&self) -> i32 {
        match self {
            Verdict::Root { .. } => 0,
            Verdict::NoRoot { .. } => 1,
            Verdict::Unread { .. } => 2,
            Verdict::Unclean { .. } => 3,
        }
    }
}

// the variants are braced so that each is an object in the flattened line
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "reason", rename_all = "kebab-case")]
pub enum Reason {
    NoPartition {},
    SeveralPartitions { count: usize },
    NoExtFilesystem {},
    JournalDevice {},
    OtherLabel { label: String },
    LargerThanPartition {},
    BadChecksum {},
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Finding {
    NeedsRecovery,
    ErrorsFound,
}

/// The one line the finder says.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Report {
    /// the partition's name that was looked for
    pub partition: String,
    #[serde(flatten)]
    pub verdict: Verdict,
    /// the whole disks' counters since the machine started; null: they could not be read
    #[schemars(required, schema_with = "counted")]
    pub sectors: Option<Sectors>,
}

/// Always written, so required; null where it could not be read.
fn counted(generator: &mut SchemaGenerator) -> Schema {
    generator.subschema_for::<Option<Sectors>>()
}

impl Report {
    pub fn line(&self) -> String {
        serde_json::to_string(self).expect("strings and numbers only")
    }
}

pub fn look(wanted: &Wanted, nodes: &dyn Nodes) -> Verdict {
    let found = match partition::named(&wanted.sys, &wanted.partition) {
        Ok(found) => found,
        Err(why) => return Verdict::Unread { why },
    };
    match found.as_slice() {
        [] => no_root(Reason::NoPartition {}),
        [one] => on(wanted, nodes, one).unwrap_or_else(|why| Verdict::Unread { why }),
        more => no_root(Reason::SeveralPartitions { count: more.len() }),
    }
}

/// The node is the listed partition's, is set read-only, and only then read.
fn on(wanted: &Wanted, nodes: &dyn Nodes, listed: &Listed) -> Result<Verdict, String> {
    let path = wanted.dev.join(&listed.device);
    let failed = |what: &str, e: std::io::Error| format!("{}: {what}: {e}", path.display());
    let mut node = nodes.open(&path).map_err(|e| failed("open", e))?;
    let number = node.number().map_err(|e| failed("its device number", e))?;
    if number != listed.number {
        return Err(format!(
            "{}: it is device {}:{}, sysfs lists {}:{} under its name",
            path.display(),
            number.0,
            number.1,
            listed.number.0,
            listed.number.1
        ));
    }
    node.set_read_only()
        .map_err(|e| failed("set read-only", e))?;
    let mut head = [0; ext4::HEAD];
    node.head(&mut head).map_err(|e| failed("read", e))?;
    let judged = ext4::judge(&head, &wanted.label, listed.bytes)
        .map_err(|why| format!("{}: {why}", path.display()))?;
    Ok(match judged {
        Judged::Whole => Verdict::Root {
            device: listed.device.clone(),
        },
        Judged::NoFilesystem => no_root(Reason::NoExtFilesystem {}),
        Judged::JournalDevice => no_root(Reason::JournalDevice {}),
        Judged::OtherLabel(label) => no_root(Reason::OtherLabel { label }),
        Judged::LargerThanPartition => no_root(Reason::LargerThanPartition {}),
        Judged::BadChecksum => no_root(Reason::BadChecksum {}),
        Judged::NeedsRecovery => unclean(Finding::NeedsRecovery),
        Judged::ErrorsFound => unclean(Finding::ErrorsFound),
    })
}

fn no_root(reason: Reason) -> Verdict {
    Verdict::NoRoot { reason }
}

fn unclean(found: Finding) -> Verdict {
    Verdict::Unclean { found }
}
