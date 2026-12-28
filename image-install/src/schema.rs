//! The JSON Schema of the file image-install writes and reads, install.toml, and of `probe`'s answer, each projected
//! from the Rust types that read or write it - the one source, never written by hand. They are committed in `schema/`
//! (a test holds each byte-equal to its projection) and printed by `image-install schema`; a plan's `#:schema` header
//! and a probe answer's `$schema` pin theirs, so an editor completes a key and marks an unknown one.

use crate::install::Plan;
use crate::probe::Answer;

/// A kind of file image-install reads or writes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    /// install.toml
    Install,
    /// The answer of `probe now --json`.
    Probe,
}

impl Kind {
    pub const ALL: [Kind; 2] = [Kind::Install, Kind::Probe];

    /// The word the command line uses.
    pub fn name(self) -> &'static str {
        match self {
            Kind::Install => "install",
            Kind::Probe => "probe",
        }
    }

    pub fn parse(word: &str) -> Result<Kind, String> {
        Kind::ALL
            .into_iter()
            .find(|k| k.name() == word.trim())
            .ok_or_else(|| {
                let known: Vec<&str> = Kind::ALL.iter().map(|k| k.name()).collect();
                format!("no schema kind '{word}' (known: {})", known.join(", "))
            })
    }

    /// The committed file's name in `schema/`.
    pub fn file_name(self) -> String {
        format!("{}.schema.json", self.name())
    }
}

/// The first line of every plan image-install writes: the schema of what reads it, at this release's tag
/// (ideal-agent's practice schema-from-the-types).
pub const PLAN_HEADER: &str = concat!(
    "#:schema https://raw.githubusercontent.com/linux-phone-oco/lab-tools/image-install-v",
    env!("CARGO_PKG_VERSION"),
    "/image-install/schema/install.schema.json\n"
);

/// The `$schema` of a probe's answer: its schema at this release's tag.
pub const PROBE_SCHEMA_URL: &str = concat!(
    "https://raw.githubusercontent.com/linux-phone-oco/lab-tools/image-install-v",
    env!("CARGO_PKG_VERSION"),
    "/image-install/schema/probe.schema.json"
);

/// The JSON Schema (draft-07) of a kind, as pretty JSON with a closing newline.
pub fn of(kind: Kind) -> String {
    let generator = schemars::generate::SchemaSettings::draft07().into_generator();
    let schema = match kind {
        Kind::Install => generator.into_root_schema_for::<Plan>(),
        Kind::Probe => generator.into_root_schema_for::<Answer>(),
    };
    let mut text = serde_json::to_string_pretty(&schema).expect("a schema is JSON");
    text.push('\n');
    text
}
