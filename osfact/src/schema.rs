//! The JSON Schema of each kind of file osfact reads, of the composition it prints and of the image set it writes, projected from the Rust
//! types that read or print it - the one source, never written by hand. It is committed in `schema/` (a test holds it
//! byte-equal to this projection), printed by `osfact schema`, and pinned by each file's `#:schema` header so an editor completes a key and marks an unknown one.

use crate::boot::Boot;
use crate::composition::Composed;
use crate::declaration::{Declaration, Identity};
use crate::distro::Profile;
use crate::image_set::ImageSet;
use crate::install::Plan;
use crate::install_tables::InstallTables;
use crate::layer::Layer;
use crate::part::Part;
use schemars::{Schema, SchemaGenerator};
use serde_json::Value;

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
    /// the files a run made, as `osfact pack` writes them down (image-set.json)
    ImageSet,
}

impl Kind {
    pub const ALL: [Kind; 6] = [
        Kind::Declaration,
        Kind::Distro,
        Kind::Install,
        Kind::Part,
        Kind::Composition,
        Kind::ImageSet,
    ];

    /// The word the command line uses.
    pub fn name(self) -> &'static str {
        match self {
            Kind::Declaration => "declaration",
            Kind::Distro => "distro",
            Kind::Install => "install",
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

/// Every table of a declaration. The two sides of the crate read it apart (`Declaration` what makes the images,
/// `InstallTables` how they reach the device), so this top joins their schemas: `install` stands after `boot`.
fn whole_declaration(mut generator: SchemaGenerator) -> Schema {
    // what stands before [install] is asked for first, so that the definitions keep the file's order
    generator.subschema_for::<Identity>();
    generator.subschema_for::<Option<Layer>>();
    generator.subschema_for::<Option<Boot>>();
    let mut install = Some(
        generator
            .subschema_for::<Option<InstallTables>>()
            .to_value(),
    );
    let mut schema = generator.into_root_schema_for::<Declaration>();
    let properties = schema
        .get_mut("properties")
        .and_then(Value::as_object_mut)
        .expect("a table's schema has properties");
    for (key, value) in std::mem::take(properties) {
        let after_boot = key == "boot";
        properties.insert(key, value);
        if after_boot {
            properties.extend(install.take().map(|i| ("install".to_string(), i)));
        }
    }
    schema
}

/// The JSON Schema (draft-07) of a kind, as pretty JSON with a closing newline.
pub fn of(kind: Kind) -> String {
    let generator = schemars::generate::SchemaSettings::draft07().into_generator();
    let schema = match kind {
        Kind::Declaration => whole_declaration(generator),
        Kind::Distro => generator.into_root_schema_for::<Profile>(),
        Kind::Install => generator.into_root_schema_for::<Plan>(),
        Kind::Part => generator.into_root_schema_for::<Part>(),
        Kind::Composition => generator.into_root_schema_for::<Composed>(),
        Kind::ImageSet => generator.into_root_schema_for::<ImageSet>(),
    };
    let mut text = serde_json::to_string_pretty(&schema).expect("a schema is JSON");
    text.push('\n');
    text
}
