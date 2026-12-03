// SPDX-License-Identifier: MIT OR Apache-2.0
//! The JSON Schema of each kind of file osfact reads, and of the composition it prints, projected from the Rust
//! types that read or print it - the one source, never written by hand. It is committed in `schema/` (a test holds it
//! byte-equal to this projection), printed by `osfact schema`, and pinned by each file's `#:schema` header so an editor completes a key and marks an unknown one.

use crate::composition::Composed;
use crate::declaration::Declaration;
use crate::distro::Profile;
use crate::install::Plan;
use crate::part::Part;

/// A kind of file osfact reads, or of data it prints.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    /// a device's declaration (device.toml): the tables osfact owns
    Declaration,
    /// a distro profile
    Distro,
    /// install.toml
    Install,
    /// a part (one file of parts/)
    Part,
    /// a resolved composition, as `osfact compose --format json` prints it
    Composition,
}

impl Kind {
    pub const ALL: [Kind; 5] = [
        Kind::Declaration,
        Kind::Distro,
        Kind::Install,
        Kind::Part,
        Kind::Composition,
    ];

    /// The word the command line uses.
    pub fn name(self) -> &'static str {
        match self {
            Kind::Declaration => "declaration",
            Kind::Distro => "distro",
            Kind::Install => "install",
            Kind::Part => "part",
            Kind::Composition => "composition",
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

/// The JSON Schema (draft-07) of a kind, as pretty JSON with a closing newline.
pub fn of(kind: Kind) -> String {
    let generator = schemars::generate::SchemaSettings::draft07().into_generator();
    let schema = match kind {
        Kind::Declaration => generator.into_root_schema_for::<Declaration>(),
        Kind::Distro => generator.into_root_schema_for::<Profile>(),
        Kind::Install => generator.into_root_schema_for::<Plan>(),
        Kind::Part => generator.into_root_schema_for::<Part>(),
        Kind::Composition => generator.into_root_schema_for::<Composed>(),
    };
    let mut text = serde_json::to_string_pretty(&schema).expect("a schema is JSON");
    text.push('\n');
    text
}
