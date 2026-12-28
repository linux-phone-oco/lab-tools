//! The root on storage: `/` is the overlay lpoco-bringup's `[boot.root]` mounts over a partition held read-only
//! (bringup/src/handover/root.sh: `blockdev --setro`, then `mount -t ext4 -o ro,noload`, then the overlay).
//!
//! `switch_root` moves /proc, /sys and /dev alone (handover/pid1.sh), so the lower's own mount point is gone and
//! /proc/mounts does not name it. The filesystem stays mounted and ext4 says it: /sys/fs/ext4/NODE and
//! /proc/fs/ext4/NODE/options, whose `ro` and `norecovery` are what `-o ro,noload` reads as (captured in a virtual
//! machine: tests/fixtures/came-up/vm-ext4-options). A name written into a file is not taken for it.

use super::Refusal;
use crate::places::Places;
use schemars::JsonSchema;
use serde::Serialize;
use std::fs;

/// A partition of the phone's disks, by its uevent (/sys/class/block/NODE/uevent; tests/fixtures/came-up/
/// vm-system_a.uevent).
#[derive(Debug, Clone)]
pub struct Partition {
    pub node: String,
    /// Its entry in the disk's partition table (PARTN).
    pub number: u32,
    /// Its name in that table (PARTNAME); empty where it has none.
    pub name: String,
    /// The kernel's number of the disk it lies on (DISKSEQ).
    pub disk: String,
}

/// The root's lower filesystem on storage.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Root {
    pub node: String,
    pub partlabel: String,
}

fn text(places: &Places, path: &str) -> Result<String, String> {
    fs::read_to_string(places.root.join(path)).map_err(|e| format!("/{path}: {e}"))
}

fn names(places: &Places, path: &str) -> Result<Vec<String>, String> {
    let said = |e: std::io::Error| format!("/{path}: {e}");
    let mut names = Vec::new();
    for entry in fs::read_dir(places.root.join(path)).map_err(said)? {
        names.push(
            entry
                .map_err(said)?
                .file_name()
                .to_string_lossy()
                .into_owned(),
        );
    }
    names.sort();
    Ok(names)
}

/// Every partition of every disk.
pub fn partitions(places: &Places) -> Result<Vec<Partition>, String> {
    let mut partitions = Vec::new();
    for node in names(places, "sys/class/block")? {
        let Ok(uevent) = text(places, &format!("sys/class/block/{node}/uevent")) else {
            continue;
        };
        let of = |key: &str| {
            uevent
                .lines()
                .find_map(|l| l.strip_prefix(key)?.strip_prefix('='))
                .unwrap_or_default()
        };
        if of("DEVTYPE") != "partition" {
            continue;
        }
        let number = of("PARTN")
            .parse()
            .map_err(|_| format!("the uevent of {node} gives no partition number"))?;
        partitions.push(Partition {
            name: of("PARTNAME").to_string(),
            disk: of("DISKSEQ").to_string(),
            number,
            node,
        });
    }
    Ok(partitions)
}

/// The kind of filesystem at `/`: the last mount there (proc(5), /proc/mounts).
fn kind_at_root(places: &Places) -> Result<String, Refusal> {
    let mounts = text(places, "proc/mounts").map_err(Refusal::cannot_tell)?;
    mounts
        .lines()
        .filter_map(|line| {
            let mut fields = line.split(' ').skip(1);
            (fields.next() == Some("/")).then(|| fields.next())?
        })
        .next_back()
        .map(str::to_string)
        .ok_or_else(|| Refusal::cannot_tell("/proc/mounts names nothing at /"))
}

/// Whether `/` is held in memory: a tmpfs, or what the kernel unpacked its initramfs into.
pub fn in_memory(places: &Places) -> Result<bool, Refusal> {
    let kind = kind_at_root(places)?;
    Ok(matches!(kind.as_str(), "tmpfs" | "rootfs" | "ramfs"))
}

/// The one ext4 filesystem mounted read-only with its journal left as it is.
fn lower(places: &Places) -> Result<String, Refusal> {
    let mounted: Vec<String> = names(places, "sys/fs/ext4")
        .map_err(Refusal::cannot_tell)?
        .into_iter()
        .filter(|name| name != "features")
        .collect();
    let mut lowers = Vec::new();
    for node in &mounted {
        let options =
            text(places, &format!("proc/fs/ext4/{node}/options")).map_err(Refusal::cannot_tell)?;
        let has = |word| options.lines().any(|line| line == word);
        if has("ro") && has("norecovery") {
            lowers.push(node.clone());
        }
    }
    match lowers.as_slice() {
        [one] => Ok(one.clone()),
        [] => Err(Refusal::not_well(format!(
            "no ext4 filesystem is mounted read-only with no recovery (mounted: {})",
            if mounted.is_empty() {
                "none".to_string()
            } else {
                mounted.join(", ")
            }
        ))),
        more => Err(Refusal::cannot_tell(format!(
            "more than one ext4 filesystem is mounted read-only with no recovery ({}): which is under / is not told",
            more.join(", ")
        ))),
    }
}

/// The root on storage, or why this root is not shown to be one.
pub fn root(places: &Places, partitions: &Result<Vec<Partition>, String>) -> Result<Root, Refusal> {
    let kind = kind_at_root(places)?;
    if kind != "overlay" {
        return Err(Refusal::not_well(format!(
            "/ is {kind}, not the overlay over a root on storage"
        )));
    }
    let node = lower(places)?;
    let read_only =
        text(places, &format!("sys/class/block/{node}/ro")).map_err(Refusal::cannot_tell)?;
    if read_only.trim() != "1" {
        return Err(Refusal::not_well(format!(
            "{node} is writable: /sys/class/block/{node}/ro says {}",
            read_only.trim()
        )));
    }
    let partition = partitions
        .as_ref()
        .map_err(|e| Refusal::cannot_tell(e.clone()))?
        .iter()
        .find(|p| p.node == node)
        .ok_or_else(|| Refusal::cannot_tell(format!("{node} is no partition of a disk")))?;
    Ok(Root {
        partlabel: partition.name.clone(),
        node,
    })
}
