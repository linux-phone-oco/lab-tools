//! What the kernel counted as written to the disks since it started (Documentation/block/stat.rst: the 7th field
//! is sectors written, the 14th sectors discarded).

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Sectors {
    pub written: u64,
    pub discarded: u64,
}

/// Summed over every whole disk that is not memory. None: any of it could not be read, or there is no such disk.
pub fn written(sys: &Path) -> Option<Sectors> {
    let mut all = Sectors {
        written: 0,
        discarded: 0,
    };
    let mut disks = 0;
    for entry in fs::read_dir(sys.join("class/block")).ok()? {
        let entry = entry.ok()?;
        let name = entry.file_name().into_string().ok()?;
        let memory = ["ram", "loop", "zram"].iter().any(|m| name.starts_with(m));
        if memory || entry.path().join("partition").exists() {
            continue;
        }
        let stat = fs::read_to_string(entry.path().join("stat")).ok()?;
        let fields: Vec<&str> = stat.split_whitespace().collect();
        all.written += fields.get(6)?.parse::<u64>().ok()?;
        all.discarded += fields.get(13)?.parse::<u64>().ok()?;
        disks += 1;
    }
    (disks > 0).then_some(all)
}
