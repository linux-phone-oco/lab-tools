//! Which disks of this machine a file is on: two copies on one disk are one copy, whatever their folders, subvolumes
//! or bind mounts are called. Read off the kernel's own tables, `/proc/self/mountinfo` and `/sys/class/block`.

use std::collections::BTreeSet;
use std::path::Path;

/// The filesystems that are in memory: nothing on them is a copy.
const IN_MEMORY: [&str; 3] = ["tmpfs", "ramfs", "devtmpfs"];

/// The disks under `file`, by name; for a filesystem of no block device (a share), what is mounted.
pub fn under(file: &Path) -> Result<BTreeSet<String>, String> {
    let file = file
        .canonicalize()
        .map_err(|e| format!("cannot read {}: {e}", file.display()))?;
    let table = std::fs::read_to_string("/proc/self/mountinfo")
        .map_err(|e| format!("cannot read /proc/self/mountinfo: {e}"))?;
    let (kind, source) = mount_of(&table, &file).ok_or(format!(
        "{}: no mount of /proc/self/mountinfo holds it",
        file.display()
    ))?;
    if IN_MEMORY.contains(&kind) {
        return Err(format!(
            "{} is on a {kind}, which is in memory: no copy of a way back",
            file.display()
        ));
    }
    let mut disks = BTreeSet::new();
    match Path::new(source).canonicalize() {
        Ok(device) if device.starts_with("/dev") => {
            let name = device.file_name().unwrap_or_default();
            whole(&name.to_string_lossy(), &mut disks);
        }
        _ => {
            disks.insert(source.to_string());
        }
    }
    Ok(disks)
}

/// The kind and the source of the mount that holds `path`: the one with the longest mount point, and of two on one
/// point the later.
fn mount_of<'a>(table: &'a str, path: &Path) -> Option<(&'a str, &'a str)> {
    table
        .lines()
        .filter_map(|line| {
            let (mount, filesystem) = line.split_once(" - ")?;
            // a space in a mount point is written \040
            let point = mount.split(' ').nth(4)?.replace("\\040", " ");
            let mut filesystem = filesystem.split(' ');
            let (kind, source) = (filesystem.next()?, filesystem.next()?);
            path.starts_with(&point)
                .then_some((point.len(), kind, source))
        })
        .max_by_key(|(length, ..)| *length)
        .map(|(_, kind, source)| (kind, source))
}

/// The whole disks a block device stands on: through what it is made of (dm, md), and from a partition to its disk.
fn whole(name: &str, disks: &mut BTreeSet<String>) {
    let entry = Path::new("/sys/class/block").join(name);
    let parts: Vec<String> = std::fs::read_dir(entry.join("slaves"))
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    if !parts.is_empty() {
        for part in parts {
            whole(&part, disks);
        }
        return;
    }
    let disk = entry
        .join("partition")
        .exists()
        .then(|| entry.canonicalize().ok())
        .flatten()
        .and_then(|at| at.parent()?.file_name()?.to_str().map(str::to_string));
    disks.insert(disk.unwrap_or_else(|| name.to_string()));
}

#[cfg(test)]
mod tests {
    use super::*;

    // lines of the lab machine's /proc/self/mountinfo, its mapper's name (a disk's UUID) replaced by `root`
    const TABLE: &str = "44 1 0:37 /@ / rw,noatime shared:1 - btrfs /dev/mapper/root rw,compress=zstd:1,ssd,space_cache=v2,subvolid=334,subvol=/@\n\
        43 40 0:28 / /dev/shm rw,nosuid,nodev shared:3 - tmpfs tmpfs rw,inode64,huge=advise,usrquota\n";

    #[test]
    fn a_path_is_of_the_mount_with_the_longest_point_over_it() {
        for (path, mount) in [
            ("/home/a/way-back.tar", ("btrfs", "/dev/mapper/root")),
            ("/dev/shm/way-back.tar", ("tmpfs", "tmpfs")),
            ("/dev/shmem", ("btrfs", "/dev/mapper/root")),
        ] {
            assert_eq!(mount_of(TABLE, Path::new(path)), Some(mount), "{path}");
        }
    }
}
