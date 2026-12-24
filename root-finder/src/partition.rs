//! The kernel names a partition of a partition table in its uevent (`PARTNAME=`, block/partitions/core.c). The
//! node's letters move from start to start; the name does not. Its device number (`MAJOR=`, `MINOR=`) and its size
//! (`size`, in 512-byte sectors) say what the node of that letter has to be.

use std::fs;
use std::path::Path;

/// A partition as sysfs lists it.
#[derive(Debug, PartialEq, Eq)]
pub struct Listed {
    /// the kernel's name of this start
    pub device: String,
    pub number: (u32, u32),
    pub bytes: u64,
}

/// The partitions called `name`. An error: the list itself could not be read, or no partition in it has any name -
/// the loop and ram devices are listed with no storage at all.
pub fn named(sys: &Path, name: &str) -> Result<Vec<Listed>, String> {
    let class = sys.join("class/block");
    let entries = fs::read_dir(&class).map_err(|e| format!("{}: {e}", class.display()))?;
    let wanted = format!("PARTNAME={name}");
    let (mut any, mut found) = (false, Vec::new());
    for entry in entries {
        let entry = entry.map_err(|e| format!("{}: {e}", class.display()))?;
        let uevent = read(&entry.path().join("uevent"))?;
        any |= uevent.lines().any(|line| line.starts_with("PARTNAME="));
        if uevent.lines().any(|line| line == wanted) {
            let device = entry
                .file_name()
                .into_string()
                .map_err(|name| format!("{}: the name {name:?} is not UTF-8", class.display()))?;
            found.push(listed(&entry.path(), device, &uevent)?);
        }
    }
    if !any {
        return Err(format!(
            "{} lists no partition with a name",
            class.display()
        ));
    }
    found.sort_by(|a, b| a.device.cmp(&b.device));
    Ok(found)
}

fn listed(sys: &Path, device: String, uevent: &str) -> Result<Listed, String> {
    let of = |key: &str| {
        uevent
            .lines()
            .find_map(|line| line.strip_prefix(key))
            .and_then(|value| value.parse().ok())
            .ok_or_else(|| format!("{}: no {key} in its uevent", sys.display()))
    };
    let size = read(&sys.join("size"))?;
    let bytes = size
        .trim()
        .parse::<u64>()
        .ok()
        .and_then(|sectors| sectors.checked_mul(512))
        .ok_or_else(|| format!("{}: its size is {size:?}", sys.display()))?;
    Ok(Listed {
        number: (of("MAJOR=")?, of("MINOR=")?),
        device,
        bytes,
    })
}

fn read(file: &Path) -> Result<String, String> {
    fs::read_to_string(file).map_err(|e| format!("{}: {e}", file.display()))
}
