//! A mount of a partition of the phone's storage changes not one sector of it: firmware, calibration and the vendor's
//! filesystems are never written by us (item firmware-mount-ro-noload). "Read-only" alone is not that. Two things are:
//! the block device set read-only first (BLKROSET, `blockdev --setro`), and a mount that replays nothing. Each
//! filesystem's need is one row of [`FILESYSTEMS`]; the firmware service's script is written from it, and a file a
//! part or a distribution places in a root is judged by it ([`check`]).
//!
//! Sources, Linux 7.3:
//! - ext3, ext4: "ext4 will replay the journal (and thus write to the partition) even when mounted read only. The mount
//!   options "ro,noload" can be used to prevent writes" (Documentation/admin-guide/ext4.rst). That is not all of it:
//!   orphan cleanup writes on a read-only mount, `noload` or not, and is skipped only where `bdev_read_only`
//!   (fs/ext4/orphan.c, ext4_orphan_cleanup, called unconditionally by fs/ext4/super.c).
//! - ext2: no journal, and ext4's driver refuses `noload` for it (fs/ext4/super.c, `Opt_noload` is `MOPT_NO_EXT2`);
//!   orphan cleanup as above.
//! - f2fs: `norecovery` is "disable the roll-forward recovery routine, mounted read-only"
//!   (Documentation/filesystems/f2fs.rst); its orphan inodes are recovered all the same unless the device is read-only
//!   (fs/f2fs/checkpoint.c, f2fs_recover_orphan_inodes).
//! - vfat, msdos: no journal; FAT writes its state only on a read-write mount (fs/fat/inode.c, fat_set_state).
//! - squashfs, erofs: read-only filesystems (Documentation/filesystems/squashfs.rst, erofs.rst).

use crate::root_links::File;
use std::path::Path;

/// What one filesystem needs of a mount for the partition not to be written.
pub struct Filesystem {
    /// Its type, as `blkid` and `mount -t` say it.
    pub name: &'static str,
    /// The options that each stop its replay, the one written first; none where it replays nothing.
    pub no_replay: &'static [&'static str],
    /// Its driver writes through a read-only mount unless the block device itself is read-only.
    pub needs_ro_device: bool,
}

impl Filesystem {
    /// The options a mount of it is given.
    pub fn options(&self) -> String {
        let mut options = vec!["ro"];
        options.extend(self.no_replay.first());
        options.join(",")
    }
}

const fn filesystem(
    name: &'static str,
    no_replay: &'static [&'static str],
    needs_ro_device: bool,
) -> Filesystem {
    Filesystem {
        name,
        no_replay,
        needs_ro_device,
    }
}

/// Every filesystem a phone partition may be mounted as. One not here is not mounted.
pub const FILESYSTEMS: [Filesystem; 8] = [
    filesystem("ext4", &["noload", "norecovery"], true),
    filesystem("ext3", &["noload", "norecovery"], true),
    filesystem("ext2", &[], true),
    filesystem("f2fs", &["norecovery", "disable_roll_forward"], true),
    filesystem("vfat", &[], false),
    filesystem("msdos", &[], false),
    filesystem("squashfs", &[], false),
    filesystem("erofs", &[], false),
];

/// The partition the root is installed on, the one of the storage that is ours to write (and whatever an fstab or a unit
/// mounts at `/`).
const OURS: &str = "userdata";

/// One mount a file asks for, of a partition of the phone's storage.
struct Mount {
    /// The word that names the partition, its variables put in.
    source: String,
    filesystem: Option<String>,
    options: Vec<String>,
    /// The same file sets this device read-only before it mounts it.
    device_read_only: bool,
}

impl Mount {
    /// Why the mount may write the partition; none when it cannot.
    fn writes(&self) -> Option<String> {
        let has = |o: &str| self.options.iter().any(|have| have == o);
        if !has("ro") || has("rw") {
            return Some("is read-write".into());
        }
        let said = self.filesystem.as_deref().unwrap_or("none said");
        let Some(fs) = FILESYSTEMS.iter().find(|fs| fs.name == said) else {
            return Some(format!(
                "names no filesystem that is known to be mountable without a write ({said}; ext4 takes ro,noload)"
            ));
        };
        if !fs.no_replay.is_empty() && !fs.no_replay.iter().any(|o| has(o)) {
            return Some(format!(
                "has no {}: a dirty {} is replayed onto the partition, read-only mount or not",
                fs.no_replay[0], fs.name
            ));
        }
        if fs.needs_ro_device && !self.device_read_only {
            return Some(format!(
                "does not set the device read-only first (blockdev --setro): {} writes through a read-only mount \
                 (orphan cleanup); an fstab line or a unit cannot, so mount it from a script",
                fs.name
            ));
        }
        None
    }
}

/// Refuses the first of `files` (those a part or a distribution places in a root) that mounts a partition of the
/// phone's storage in a way that may write it. Read: an `fstab`, a systemd `.mount` unit, and the `mount` commands of a
/// script or a unit, with the plain `NAME=value` lines of the file put in for `$NAME`. A source a script makes up while
/// it runs is not seen.
pub fn check_files(files: &[File]) -> Result<(), String> {
    files.iter().try_for_each(|f| check(&f.path, &f.content))
}

fn check(path: &str, content: &str) -> Result<(), String> {
    let name = Path::new(path).file_name().and_then(|n| n.to_str());
    let mounts = if name == Some("fstab") {
        fstab(content)
    } else if path.ends_with(".mount") {
        unit(content)
    } else {
        script(content)
    };
    for m in mounts {
        if let Some(why) = m.writes() {
            return Err(format!(
                "[[file]] {path}: the mount of {} {why}; a partition of the phone is never written",
                m.source
            ));
        }
    }
    Ok(())
}

/// Whether WORD names a partition of the phone's storage, other than the root's.
fn is_partition(word: &str) -> bool {
    let by_name = [
        "/by-partlabel/",
        "/by-partname/",
        "/by-partuuid/",
        "/by-name/",
    ]
    .iter()
    .find_map(|by| word.split_once(by).map(|(_, name)| name))
    .or_else(|| word.strip_prefix("PARTLABEL="))
    .or_else(|| word.strip_prefix("PARTUUID="));
    match by_name {
        Some(name) => name != OURS,
        None => ["/dev/sd", "/dev/mmcblk", "/dev/mapper/"]
            .iter()
            .any(|node| word.starts_with(node)),
    }
}

fn options(list: &str) -> impl Iterator<Item = String> + '_ {
    list.split(',').map(str::to_string)
}

/// fstab(5): spec, mount point, type, options.
fn fstab(content: &str) -> Vec<Mount> {
    content
        .lines()
        .filter_map(|line| {
            let fields: Vec<&str> = line.split_whitespace().collect();
            let source = *fields.first()?;
            // what is mounted at `/` is the root, ours to write, by whatever name
            let root = fields.get(1) == Some(&"/");
            (!source.starts_with('#') && !root && is_partition(source)).then(|| Mount {
                source: source.to_string(),
                filesystem: fields.get(2).map(|t| t.to_string()),
                options: fields.get(3).into_iter().flat_map(|o| options(o)).collect(),
                device_read_only: false,
            })
        })
        .collect()
}

/// systemd.mount(5): `What=`, `Type=`, `Options=` of `[Mount]`.
fn unit(content: &str) -> Vec<Mount> {
    let value = |key: &str| {
        content
            .lines()
            .filter_map(|l| l.trim().split_once('='))
            .filter(|(k, _)| k.trim() == key)
            .map(|(_, v)| v.trim())
            .next_back()
    };
    value("What")
        .filter(|what| value("Where") != Some("/") && is_partition(what))
        .map(|what| Mount {
            source: what.to_string(),
            filesystem: value("Type").map(str::to_string),
            options: value("Options").into_iter().flat_map(options).collect(),
            device_read_only: false,
        })
        .into_iter()
        .collect()
}

/// What a script's lines have said so far.
#[derive(Default)]
struct Script {
    /// `NAME=value`, the latest last.
    values: Vec<(String, String)>,
    /// The devices set read-only and not set writable since.
    read_only: Vec<String>,
    mounts: Vec<Mount>,
}

impl Script {
    fn read(&mut self, content: &str) {
        for command in content.replace("\\\n", " ").lines().flat_map(commands) {
            self.command(&command);
        }
    }

    fn command(&mut self, words: &[String]) {
        let words: Vec<String> = words.iter().map(|w| put_in(w, &self.values)).collect();
        for (name, value) in words.iter().filter_map(|w| w.split_once('=')) {
            if name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
                self.values.push((name.to_string(), value.to_string()));
            }
        }
        let says = |flag: &str| {
            words.iter().any(|w| w.ends_with("blockdev")) && words.iter().any(|w| w == flag)
        };
        let partitions = words.iter().filter(|w| is_partition(w));
        if says("--setro") {
            self.read_only.extend(partitions.cloned());
        } else if says("--setrw") {
            let writable: Vec<&String> = partitions.collect();
            self.read_only.retain(|d| !writable.contains(&d));
        }
        if let Some(at) = words.iter().position(|w| is_mount(w)) {
            self.mounts
                .extend(mount_command(&words[at + 1..], &self.read_only));
        }
        // the script a `-c` is given is a script too (sh(1))
        if let Some(at) = words.iter().position(|w| w == "-c") {
            if let Some(inner) = words.get(at + 1).filter(|w| w.contains(' ')) {
                self.read(inner);
            }
        }
    }
}

/// Whether WORD is the command `mount`, bare, by its path, or after a unit's `Exec*=` and its prefixes.
fn is_mount(word: &str) -> bool {
    let command = match word.split_once('=') {
        Some((key, command)) if key.starts_with("Exec") => {
            command.trim_start_matches(['-', '+', '!', '@', ':'])
        }
        _ => word,
    };
    command == "mount" || command.ends_with("bin/mount")
}

/// The commands of one line, each its words as a shell splits them: what quotes hold is one word, a command ends at
/// `;`, `|`, `&` or a parenthesis outside quotes, and a `#` that begins a word ends the line.
fn commands(line: &str) -> Vec<Vec<String>> {
    let mut commands = vec![Vec::new()];
    let mut word: Option<String> = None;
    let mut quote = None;
    let mut chars = line.chars();
    while let Some(c) = chars.next() {
        let ends_command = quote.is_none() && ";|&()".contains(c);
        if ends_command || (quote.is_none() && c.is_whitespace()) {
            if let (Some(words), Some(word)) = (commands.last_mut(), word.take()) {
                words.push(word);
            }
            if ends_command {
                commands.push(Vec::new());
            }
        } else if quote == Some(c) {
            quote = None;
        } else if quote.is_none() && (c == '"' || c == '\'') {
            quote = Some(c);
            word.get_or_insert_with(String::new);
        } else if quote.is_none() && c == '#' && word.is_none() {
            break;
        } else if c == '\\' && quote != Some('\'') {
            word.get_or_insert_with(String::new).extend(chars.next());
        } else {
            word.get_or_insert_with(String::new).push(c);
        }
    }
    if let (Some(words), Some(word)) = (commands.last_mut(), word) {
        words.push(word);
    }
    commands
}

/// The `mount` commands of a script, in order, knowing what was set read-only before each.
fn script(content: &str) -> Vec<Mount> {
    let mut script = Script::default();
    script.read(content);
    script.mounts
}

/// The arguments of one `mount` (mount(8)): the mount they ask for, when a partition is among them.
fn mount_command(args: &[String], read_only: &[String]) -> Option<Mount> {
    let source = args.iter().find(|w| is_partition(w))?.clone();
    let mut mount = Mount {
        device_read_only: read_only.contains(&source),
        source,
        filesystem: None,
        options: Vec::new(),
    };
    let mut args = args.iter();
    while let Some(word) = args.next() {
        let (flag, attached) = match word.split_once('=') {
            Some((flag, value)) if flag.starts_with("--") => (flag, Some(value)),
            _ if word.len() > 2 && (word.starts_with("-o") || word.starts_with("-t")) => {
                (&word[..2], Some(&word[2..]))
            }
            _ => (word.as_str(), None),
        };
        let mut value = || {
            attached
                .map(str::to_string)
                .or_else(|| args.next().cloned())
        };
        match flag {
            "-r" | "--read-only" => mount.options.push("ro".into()),
            "-o" | "--options" => mount
                .options
                .extend(value().iter().flat_map(|v| options(v))),
            "-t" | "--types" => mount.filesystem = value(),
            _ => {}
        }
    }
    Some(mount)
}

/// WORD with `$NAME` and `${NAME}` replaced by the values the file gave them.
fn put_in(word: &str, values: &[(String, String)]) -> String {
    values
        .iter()
        .rev()
        .fold(word.to_string(), |word, (name, value)| {
            let whole = word.replace(&format!("${{{name}}}"), value);
            match whole.strip_suffix(&format!("${name}")) {
                Some(head) => format!("{head}{value}"),
                None => whole.replace(&format!("${name}/"), &format!("{value}/")),
            }
        })
}
