//! The folder of one pack. `pack --out` is where a device's packs go, and each pack has a folder of its own in it,
//! named by its content: the first 12 hex digits of its image set's sha256. The set names each image by its sha256, so
//! the same images give the same folder and other images another one, and a finished folder is never written again: what
//! was planned from it stays what was planned (a plan names each file by path and sha256). A pack is built in a folder
//! of its own beside them and gets its name once it is whole.
//!
//! osfact knows no plan and needs none, and depends on no program that makes one: every plan is made from an image set
//! (the crate `image-set`), so a folder that holds a set is never a place a pack is written to.

use image_set::{digest, ImageSet, FILE};
use std::fs;
use std::path::{Path, PathBuf};

/// The digits of its set's sha256 a folder is named by.
const DIGITS: usize = 12;

/// A pack on its way into ROOT.
pub struct PackFolder {
    root: PathBuf,
    building: PathBuf,
}

/// The folder a pack ended in.
#[derive(Debug)]
pub struct Named {
    pub folder: PathBuf,
    /// The same images were packed before: that folder is as it was.
    pub was_there: bool,
}

impl PackFolder {
    /// A folder of this run's own to build in, in ROOT; nothing is made here. A ROOT that holds an image set is a pack's
    /// folder, or a folder a plan was made from, and is refused.
    pub fn new(root: &Path) -> Result<PackFolder, String> {
        if root.join(FILE).exists() {
            return Err(format!(
                "{}: holds {FILE}, the set of an earlier run that a plan may name the files of: it is never written again. Give --out the folder the packs go into; each pack gets a folder of its own there, named by its content",
                root.display()
            ));
        }
        let building = root.join(format!(".packing-{}", std::process::id()));
        if building.exists() {
            return Err(format!(
                "{}: left of an earlier run: remove it",
                building.display()
            ));
        }
        Ok(PackFolder {
            root: root.to_path_buf(),
            building,
        })
    }

    /// Where the pack is built.
    pub fn building(&self) -> &Path {
        &self.building
    }

    /// What is said of the name before it is known (a dry run).
    pub fn said_before(&self) -> String {
        format!(
            "pack folder: in {}, named by the first {DIGITS} hex digits of its {FILE}'s sha256",
            self.root.display()
        )
    }

    /// The whole pack in `building`, moved to the name of its content. Where that folder is there already and is what
    /// its set says, it stays as it is and what was just built goes; where it is not, neither is touched.
    pub fn name(self) -> Result<Named, String> {
        let folder = self.root.join(name_of(&self.building)?);
        if !folder.exists() {
            match fs::rename(&self.building, &folder) {
                Ok(()) => {
                    return Ok(Named {
                        folder,
                        was_there: false,
                    })
                }
                // a run beside this one named its pack first
                Err(_) if folder.exists() => {}
                Err(e) => {
                    return Err(format!(
                        "{} not moved to {}: {e}",
                        self.building.display(),
                        folder.display()
                    ))
                }
            }
        }
        is_the_pack(&folder, &self.building).map_err(|why| {
            format!(
                "{} is there and is not this pack ({why}): it is not written again, and the pack just made is left in {}",
                folder.display(),
                self.building.display()
            )
        })?;
        if let Err(e) = fs::remove_dir_all(&self.building) {
            crate::pack::say(&format!("{}: not removed: {e}", self.building.display()));
        }
        Ok(Named {
            folder,
            was_there: true,
        })
    }
}

/// Refuses to write into the finished folder of a pack: one that is named by the set it holds.
pub fn never_rewritten(out: &Path) -> Result<(), String> {
    // a folder that is not there, or holds no set, is no pack's
    let Ok(real) = fs::canonicalize(out) else {
        return Ok(());
    };
    if !real.join(FILE).is_file() {
        return Ok(());
    }
    let name = name_of(&real)?;
    if real.file_name().is_some_and(|n| n == name.as_str()) {
        return Err(format!(
            "{}: the finished folder of a pack (named by its {FILE}): it is never written again; give --out another folder",
            out.display()
        ));
    }
    Ok(())
}

/// The name of the folder's content.
fn name_of(folder: &Path) -> Result<String, String> {
    let sum = digest::sha256(&folder.join(FILE))?;
    Ok(sum.chars().take(DIGITS).collect())
}

/// Whether FOLDER holds the set BUILT holds and each file the set lists has the sha256 it says.
fn is_the_pack(folder: &Path, built: &Path) -> Result<(), String> {
    let text = |dir: &Path| {
        let file = dir.join(FILE);
        fs::read_to_string(&file).map_err(|e| format!("{}: {e}", file.display()))
    };
    let set = text(folder)?;
    if set != text(built)? {
        return Err(format!("another {FILE}"));
    }
    for file in ImageSet::read(&set)?.files {
        let name = file.filename.as_str();
        let sum = digest::sha256(&folder.join(name))?;
        if sum != file.sha256.as_str() {
            return Err(format!("{name} has sha256 {sum}, not the one its set says"));
        }
    }
    Ok(())
}
