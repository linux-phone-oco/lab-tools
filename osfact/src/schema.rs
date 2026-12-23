//! The JSON Schema of each kind of file osfact reads, of the composition it prints and of the image set it writes, projected from the Rust
//! types that read or print it - the one source, never written by hand. It is committed in `schema/` (a test holds it
//! byte-equal to this projection), printed by `osfact schema`, and pinned by each file's `#:schema` header so an editor completes a key and marks an unknown one.

use crate::composition::Composed;
use crate::declaration::Declaration;
use crate::distro::Profile;
use crate::part::Part;
use image_set::ImageSet;

/// A kind of file osfact reads, or of data it prints.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    /// a device's declaration (device.toml): the tables osfact owns
    Declaration,
    /// a distro profile
    Distro,
    /// a part (one file of parts/)
    Part,
    /// a resolved composition, as `osfact compose --format json` prints it
    Composition,
    /// the files a run made, as `osfact pack` writes them down (image-set.json)
    ImageSet,
}

impl Kind {
    pub const ALL: [Kind; 5] = [
        Kind::Declaration,
        Kind::Distro,
        Kind::Part,
        Kind::Composition,
        Kind::ImageSet,
    ];

    /// The word the command line uses.
    pub fn name(self) -> &'static str {
        match self {
            Kind::Declaration => "declaration",
            Kind::Distro => "distro",
            Kind::Part => "part",
            Kind::Composition => "composition",
            Kind::ImageSet => "image-set",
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
        Kind::Part => generator.into_root_schema_for::<Part>(),
        Kind::Composition => generator.into_root_schema_for::<Composed>(),
        Kind::ImageSet => generator.into_root_schema_for::<ImageSet>(),
    };
    let mut text = serde_json::to_string_pretty(&schema).expect("a schema is JSON");
    text.push('\n');
    text
}
