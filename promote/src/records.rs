//! The records the gate reads: a virtual machine's run of the write or of the start from storage, a fall-back of a
//! boot image, and who read the evidence. A record is bound to the write in hand by what it names - the lane, the
//! plan's sum, the images' sums and the write tool's version - never by a date: a record of another plan says
//! nothing. What a record shows is read off the files it names by their sums (the run's own log), never off a word of
//! its own.

use crate::run_log;
use crate::sum::Sha256;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// What a run shows.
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
}

impl Kind {
    /// The word a record and a run's log say it with.
    pub fn word(self) -> &'static str {
        match self {
            Kind::Write => "write",
            Kind::GoodRoot => "good-root",
            Kind::FailingRoot => "failing-root",
            Kind::HangingRoot => "hanging-root",
            Kind::Lapse => "lapse",
            Kind::KilledPetter => "killed-petter",
        }
    }
}

/// A file a record speaks of, by its path (`~/`, or from the folder of device.toml) and its sum.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Summed {
    pub file: String,
    pub sha256: Sha256,
}

/// The images of the write a record is of.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Images {
    pub boot: Sha256,
    pub rootfs: Sha256,
}

/// The record of a run (TOML).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Shown {
    pub kind: Kind,
    /// `[procedures.promote] lane`: the lab's name of the phone; never its serial
    pub lane: String,
    /// the sha256 of the plan's file
    pub plan_sha256: Sha256,
    /// what `image-install --version` says
    pub write_tool: String,
    pub images: Images,
    /// the run's own log, as lpoco-attended wrote it
    pub report: Summed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum ReadKind {
    Read,
}

/// Who reads the evidence before a write: each of them, once.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Role {
    LaneCoordinator,
    TopCoordinator,
}

impl Role {
    pub const ALL: [Role; 2] = [Role::LaneCoordinator, Role::TopCoordinator];

    pub fn word(self) -> &'static str {
        match self {
            Role::LaneCoordinator => "lane-coordinator",
            Role::TopCoordinator => "top-coordinator",
        }
    }
}

/// One reader and the sums of what it read. The sums bind the reading to those bytes; that they were read, and read
/// with care, is the reader's word alone.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Reader {
    pub role: Role,
    /// the reader's session: no two readers share one
    pub session: String,
    /// when it read, RFC 3339
    pub at: String,
    pub read: Vec<Summed>,
}

/// The record of the reading (TOML).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Reading {
    pub kind: ReadKind,
    pub lane: String,
    pub plan_sha256: Sha256,
    pub write_tool: String,
    pub images: Images,
    pub reader: Vec<Reader>,
}

/// One record file: of a run, or of the reading.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum Record {
    Shown(Shown),
    Read(Reading),
}

/// The write in hand, which every record names.
pub struct ThisWrite<'a> {
    pub lane: &'a str,
    pub plan_sha256: &'a str,
    pub boot_sha256: &'a str,
    pub rootfs_sha256: &'a str,
    pub tool: &'a str,
}

impl ThisWrite<'_> {
    fn is_named_by(
        &self,
        at: &str,
        lane: &str,
        plan: &Sha256,
        images: &Images,
        tool: &str,
    ) -> Result<(), String> {
        if lane != self.lane {
            return Err(format!(
                "{at} is of the lane {lane:?}, and this phone's is {:?}: it shows another phone's write",
                self.lane
            ));
        }
        for (name, said, is) in [
            ("plan_sha256", plan, self.plan_sha256),
            ("images.boot", &images.boot, self.boot_sha256),
            ("images.rootfs", &images.rootfs, self.rootfs_sha256),
        ] {
            if said.as_str() != is {
                return Err(format!(
                    "{at} names {name} {said}, and the plan in hand has {is}: it shows another write"
                ));
            }
        }
        if tool != self.tool {
            return Err(format!(
                "{at} was made with {tool:?}, and the write is made with {:?}",
                self.tool
            ));
        }
        Ok(())
    }
}

fn text_of(what: &str, file: &Path) -> Result<String, String> {
    std::fs::read_to_string(file)
        .map_err(|e| format!("{what}: no record at {}: {e}", file.display()))
}

/// The record at `file` is of this kind and of this very write, and its run's log says the run passed; `what` is the
/// key that names it, for the refusal. Gives the record's own file and the log's, for the readers to have read.
pub fn holds(
    what: &str,
    file: Option<&Path>,
    kind: Kind,
    write: &ThisWrite,
    path: impl Fn(&str) -> PathBuf,
) -> Result<[PathBuf; 2], String> {
    let file = file.ok_or(format!(
        "[procedures.promote] {what} names no record: nothing is written without it"
    ))?;
    let record: Shown = toml::from_str(&text_of(what, file)?)
        .map_err(|e| format!("{what}: {} is no record of a run: {e}", file.display()))?;
    let at = format!("{what}: {}", file.display());
    if record.kind != kind {
        return Err(format!(
            "{at} is a record of {}, not {}",
            record.kind.word(),
            kind.word()
        ));
    }
    write.is_named_by(
        &at,
        &record.lane,
        &record.plan_sha256,
        &record.images,
        &record.write_tool,
    )?;
    let report = path(&record.report.file);
    let log = read_summed(&at, "report", &report, &record.report.sha256)?;
    let log = String::from_utf8(log)
        .map_err(|_| format!("{at}: the report {} is no log", report.display()))?;
    run_log::passed(&log, kind, write.plan_sha256)
        .map_err(|e| format!("{at}: {}: {e}", report.display()))?;
    Ok([file.to_path_buf(), report])
}

/// The bytes of a file a record names, held to the sum the record gives it.
pub fn read_summed(at: &str, what: &str, file: &Path, sha256: &Sha256) -> Result<Vec<u8>, String> {
    let bytes =
        std::fs::read(file).map_err(|e| format!("{at}: no {what} at {}: {e}", file.display()))?;
    let is = crate::sum::of_bytes(&bytes);
    if is != sha256.as_str() {
        return Err(format!(
            "{at}: the {what} {} has sha256 {is}, not the {sha256} the record says",
            file.display()
        ));
    }
    Ok(bytes)
}

/// The evidence was read by both: each role once, each in its own session, and each listing every file in `evidence`
/// with the sum it has now. Gives what to say.
pub fn read_by_two(
    file: Option<&Path>,
    write: &ThisWrite,
    evidence: &[PathBuf],
    path: impl Fn(&str) -> PathBuf,
) -> Result<Vec<String>, String> {
    let file = file.ok_or(
        "[procedures.promote] read_by names no record: nothing is written without it".to_string(),
    )?;
    let record: Reading = toml::from_str(&text_of("read_by", file)?)
        .map_err(|e| format!("read_by: {} is no record of a reading: {e}", file.display()))?;
    let at = format!("read_by: {}", file.display());
    write.is_named_by(
        &at,
        &record.lane,
        &record.plan_sha256,
        &record.images,
        &record.write_tool,
    )?;
    let readers: Vec<&Reader> = Role::ALL
        .iter()
        .map(|role| {
            let of_role: Vec<&Reader> =
                record.reader.iter().filter(|r| r.role == *role).collect();
            match of_role.as_slice() {
                [one] => Ok(*one),
                _ => Err(format!(
                    "{at} has {} readers of the role {}, and the lane's coordinator and the Top Coordinator each read it once before a write",
                    of_role.len(),
                    role.word()
                )),
            }
        })
        .collect::<Result<_, String>>()?;
    let sessions: Vec<String> = readers
        .iter()
        .map(|r| r.session.trim().to_lowercase())
        .collect();
    if sessions.iter().any(String::is_empty) || sessions[0] == sessions[1] {
        return Err(format!(
            "{at}: the two readers each name their own session, and these are {:?} and {:?}",
            readers[0].session, readers[1].session
        ));
    }
    let mut now = Vec::new();
    for file in evidence {
        now.push((same(file), file, Sha256::of_file(file)?));
    }
    let mut said = Vec::new();
    for reader in readers {
        let role = reader.role.word();
        chrono::DateTime::parse_from_rfc3339(&reader.at)
            .map_err(|e| format!("{at}: the {role} read at {:?}, no time: {e}", reader.at))?;
        let mut listed = Vec::new();
        for read in &reader.read {
            let file = path(&read.file);
            let is = Sha256::of_file(&file)
                .map_err(|e| format!("{at}: the {role} read {}: {e}", read.file))?;
            if is != read.sha256 {
                return Err(format!(
                    "{at}: the {role} read {} with sha256 {}, and it has {is} now: the reading no longer counts",
                    read.file, read.sha256
                ));
            }
            listed.push(same(&file));
        }
        if let Some((_, missing, sum)) = now.iter().find(|(name, ..)| !listed.contains(name)) {
            return Err(format!(
                "{at}: the {role} lists no reading of {} (sha256 {sum}): each reader reads the plan, the images, the records, their logs and the judge's report",
                missing.display()
            ));
        }
        said.push(format!(
            "read by the {role}, session {}, at {}: {} files by their sums (that they were read is the reader's word)",
            reader.session.trim(),
            reader.at,
            reader.read.len()
        ));
    }
    Ok(said)
}

/// One file said by two names is one file.
fn same(file: &Path) -> PathBuf {
    std::fs::canonicalize(file).unwrap_or_else(|_| file.to_path_buf())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::way_back::WayBack;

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
        held(
            "table.schema.json",
            include_str!("../schema/table.schema.json"),
            draft07().into_root_schema_for::<crate::table::Table>(),
        );
    }
}
