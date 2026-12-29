//! `[install.partition_write]`: the images a device without slots gets on named partitions, what a declaration and a
//! plan of them must hold, and what the lab machine checks before anything. The writing itself is `partition_run`.
//!
//! **What a write can name is held by the types.** A line that touches a partition takes a `partition_run::Node` and
//! nothing else that names a place; a `Node` is made only by looking a declared `PartitionImage`'s partlabel up on the
//! device; a `PartitionImage` is made only by reading a declaration or a plan (its fields are private, it has no
//! constructor), and its `Partlabel` never names a partition nobody writes. The plan's allow-list says which of the
//! others this device's may.
//!
//! **Two images.** The writer is started from memory, takes the images and holds its lease; it is declared by its
//! file and sum and is written nowhere. What is written comes from the image set.

use crate::install::{self, After, Compression, Install, StepAction};
use crate::install_tables::InstallTables;
use crate::partlabel::Partlabel;
use image_set::digest::{self, Sha256Word};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

/// The name a plan of writes lists the writer's image by.
pub const WRITER: &str = "writer";
/// The restart of the image from memory, sent only while nothing is written: image-install's own line (the kernel's
/// sysrq), so a plan of writes runs no line of the lab's on the device.
pub(crate) const RESTART: &str = "sync; echo b > /proc/sysrq-trigger";
/// The same into the bootloader, where the plan says that word. `restart2` is sent off and the plain restart follows
/// 25 s later (`bring-up`'s `WORD_WAIT_S`): the call that restarts with a word may hang.
pub(crate) const RESTART_BOOTLOADER: &str =
    "sync; restart2 --command bootloader & sleep 25; echo b > /proc/sysrq-trigger";
/// What says the image from memory has the tool of `RESTART_BOOTLOADER`.
pub(crate) const RESTART_WORD_TOOL: &str = "command -v restart2 > /dev/null";

/// Where the restart of a failed check goes, by a word image-install holds the line for.
#[derive(Deserialize, Serialize, Clone, Copy, Debug, PartialEq, Eq, schemars::JsonSchema)]
#[serde(rename_all = "lowercase")]
#[schemars(rename = "InstallRestartWord")]
pub enum RestartWord {
    /// The device's bootloader, by `restart2 --command bootloader` on the image from memory.
    Bootloader,
}

/// The one restart line of a plan of writes.
pub(crate) fn restart_line(word: Option<RestartWord>) -> &'static str {
    match word {
        None => RESTART,
        Some(RestartWord::Bootloader) => RESTART_BOOTLOADER,
    }
}
/// The start of an image that is written after all the rest: what names it (a boot image's header, a filesystem's
/// superblock and label, a partition table) is inside, its first block last of all.
pub(crate) const HEAD: u64 = 1024 * 1024;
/// The block of the head that is written last.
pub(crate) const BLOCK: u64 = 4096;
/// Seconds a long read or write may finish no further piece, where the plan does not say: more than five times what one piece
/// of 16 MiB took at the slowest read-back measured (512 MiB in some 332 s on a busy host emulating the writer: some
/// 11 s a piece). The real phone read 512 MiB back in 4.0 to 4.4 s.
pub(crate) const READ_STALL_WAIT_S: u32 = 60;

pub(crate) fn read_stall_wait() -> u32 {
    READ_STALL_WAIT_S
}

/// A wait at its default is not written into a plan: the plan stays byte for byte what it was, and a tool that does
/// not know the key reads it.
pub(crate) fn is_read_stall_wait(wait: &u32) -> bool {
    *wait == READ_STALL_WAIT_S
}

/// Milliseconds one piece of a read-back is reckoned to take, for a phone nobody has measured: what one of 16 MiB
/// took at the slowest read-back measured, the figure `READ_STALL_WAIT_S` is taken from (512 MiB in some 332 s on a
/// busy host emulating the writer). The real phone read 512 MiB back in 4.0 to 4.4 s.
pub(crate) const READ_BACK_PIECE_MS: u32 = 11_000;

/// `[install.partition_write]` of a declaration and of a plan.
#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Eq, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(rename = "InstallPartitionWrite")]
pub struct PartitionWrite {
    /// The partlabels a write may name on this device: a partition of another is refused.
    #[schemars(with = "Vec<String>")]
    pub allow: Vec<Partlabel>,
    /// The port of the image from memory an image is streamed to; not one of its shell's.
    pub port: u16,
    /// Seconds one image's send may take from its first byte to its last.
    pub send_wait: u32,
    /// Seconds a send may stand still before it is given up.
    pub stall_wait: u32,
    /// Seconds the clearing of a partition may take, and again what follows the send: the flushes and the start
    /// written last. One total for the lines of each of the two: a flush and a discard say nothing while they run.
    /// The long read-backs are not in it (`read_stall_wait`).
    pub wait: u32,
    /// Seconds a long read-back may take over a further piece of 16 MiB, whatever else it prints, before it is given
    /// up: it has no total, and says each piece it has read. 60 where not said.
    #[serde(
        default = "read_stall_wait",
        skip_serializing_if = "is_read_stall_wait"
    )]
    #[schemars(extend("default" = READ_STALL_WAIT_S))]
    pub read_stall_wait: u32,
    /// Milliseconds a read-back takes over a piece of 16 MiB on this device, as a run of it was measured: what the
    /// room under the lease's hard limit is reckoned from, for the two read-backs of a write. Not how long a piece may
    /// stand still (`read_stall_wait`), which it is never above. 11000 where not said, for a phone nobody has
    /// measured.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(extend("default" = READ_BACK_PIECE_MS))]
    pub read_back_piece_ms: Option<u32>,
    /// Where a restart before anything is written goes. `bootloader`: the image from memory restarts by
    /// `restart2 --command bootloader`, looked for before anything is sent, the way back is confirmed by the
    /// bootloader's answer, and after a failed `fastboot boot` nothing is sent. Not said, the plain restart into
    /// whatever the storage holds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub restart_word: Option<RestartWord>,
    /// A text the kernel log of the image from memory holds before anything is written, waited for as long as
    /// `[install.connection] wait` says: e.g. the line by which its watchdog petter says it guards the boot. A literal
    /// text, not a shell line. Not declared, nothing is waited for.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ready_log: Option<String>,
    /// The files of the lab machine that put back what is overwritten, each by its sha256: nothing is booted or sent
    /// unless every one is there and is the one declared.
    pub way_back_files: Vec<WayBackFile>,
    /// The image started from memory to do the writing.
    pub writer: Writer,
    /// The partitions written, in this order: `[[install.partition_write.partition]]`. One run writes one of them, by
    /// name, and only where those before it already hold their images.
    pub partition: Vec<PartitionImage>,
}

/// One file of the way back, on the lab machine.
#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Eq, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(rename = "InstallWayBackFile")]
pub struct WayBackFile {
    /// Its absolute path on the lab machine.
    file: String,
    #[schemars(with = "String", regex(pattern = "^[0-9a-f]{64}$"))]
    sha256: Sha256Word,
    /// The partition this file puts back: one of those written.
    #[schemars(with = "String", regex(pattern = "^[A-Za-z0-9_][A-Za-z0-9_-]*$"))]
    partlabel: Partlabel,
}

/// The image booted from memory that writes.
#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Eq, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(rename = "InstallWriter")]
pub struct Writer {
    /// Its absolute path on the lab machine.
    pub file: String,
    #[schemars(with = "String", regex(pattern = "^[0-9a-f]{64}$"))]
    pub sha256: Sha256Word,
    /// The lease its init reads, by the name `[install.lease.NAME]` gives it: a write is never made without one.
    pub lease: String,
}

/// One image and the partition it is written to.
#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Eq, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(rename = "InstallPartitionImage")]
pub struct PartitionImage {
    /// The image written: a name of the image set (rootfs, boot).
    write: String,
    /// The partition's partlabel: exactly one partition of the device has it. Never a path.
    #[schemars(with = "String", regex(pattern = "^[A-Za-z0-9_][A-Za-z0-9_-]*$"))]
    partlabel: Partlabel,
    /// The partition's size in bytes, as read off the device: another size is another partition.
    size: u64,
    /// The whole partition is discarded first, and its last MiB cleared beside its first: what the old content left
    /// at its end (a partition table's backup) goes too.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    discard: bool,
    /// The image is an ext4 filesystem of this label: held on the lab machine before anything, and asked of the
    /// device's `blkid` after the read-back. A root (`write = "rootfs"`) says it: its image finds it by the label.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    ext4_label: Option<String>,
    /// No file of `way_back_files` puts this partition back: said, not left out.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    nothing_puts_it_back: bool,
}

impl WayBackFile {
    pub fn file(&self) -> &str {
        &self.file
    }
}

impl PartitionImage {
    pub fn write(&self) -> &str {
        &self.write
    }

    pub fn partlabel(&self) -> &Partlabel {
        &self.partlabel
    }

    pub fn size(&self) -> u64 {
        self.size
    }

    pub fn discard(&self) -> bool {
        self.discard
    }

    pub fn ext4_label(&self) -> Option<&str> {
        self.ext4_label.as_deref()
    }
}

const AT: &str = "[install.partition_write]";

impl PartitionWrite {
    /// What holds of the table by itself.
    fn check(&self) -> Result<(), String> {
        for (key, seconds) in [
            ("wait", self.wait),
            ("send_wait", self.send_wait),
            ("stall_wait", self.stall_wait),
            ("read_stall_wait", self.read_stall_wait),
        ] {
            if seconds == 0 {
                return Err(format!("{AT} {key} is at least 1 second"));
            }
        }
        match self.read_back_piece_ms {
            Some(0) => return Err(format!("{AT} read_back_piece_ms is at least 1 millisecond")),
            Some(ms) if u64::from(ms) > u64::from(self.read_stall_wait) * 1000 => {
                return Err(format!(
                    "{AT} read_back_piece_ms = {ms} is above `read_stall_wait` = {} s: a piece that takes so long is given up as standing still",
                    self.read_stall_wait
                ))
            }
            _ => {}
        }
        if let Some(text) = &self.ready_log {
            if text.is_empty() {
                return Err(format!("{AT} ready_log is empty: every log holds that"));
            }
            install::word(text).map_err(|why| format!("{AT} ready_log = {text:?}: {why}"))?;
        }
        if self.way_back_files.is_empty() {
            return Err(format!(
                "{AT} way_back_files is empty: a write is refused without the files that put back what it overwrites"
            ));
        }
        for f in &self.way_back_files {
            host_path("way_back_files file", &f.file)?;
            if !self.partition.iter().any(|p| p.partlabel == f.partlabel) {
                return Err(format!(
                    "{AT} way_back_files puts back \"{}\", which is not written: a way back is of a partition written",
                    f.partlabel
                ));
            }
        }
        for p in &self.partition {
            let put_back = self
                .way_back_files
                .iter()
                .any(|f| f.partlabel == p.partlabel);
            if put_back == p.nothing_puts_it_back {
                return Err(format!(
                    "{AT} partlabel = \"{}\": {}",
                    p.partlabel,
                    if put_back {
                        "a file of way_back_files puts it back, and it says nothing_puts_it_back"
                    } else {
                        "no file of way_back_files puts it back (say the file's partlabel, or nothing_puts_it_back = true)"
                    }
                ));
            }
            if p.write == "rootfs" && p.ext4_label.is_none() {
                return Err(format!(
                    "{AT} partlabel = \"{}\" takes a root and declares no ext4_label: the root's image is found by its label, and it is held to it",
                    p.partlabel
                ));
            }
        }
        host_path("writer file", &self.writer.file)?;
        if self.partition.is_empty() {
            return Err(format!("{AT} names no partition to write"));
        }
        for label in &self.allow {
            not_a_slots(label)?;
        }
        for (n, p) in self.partition.iter().enumerate() {
            let label = &p.partlabel;
            not_a_slots(label)?;
            if !self.allow.contains(label) {
                return Err(format!(
                    "{AT} partlabel = \"{label}\" is not on the list `allow`: only a partition listed there is written"
                ));
            }
            if p.size < HEAD {
                return Err(format!(
                    "{AT} partlabel = \"{label}\": its size is under 1 MiB, the start an image is written by"
                ));
            }
            if self.partition[..n]
                .iter()
                .any(|q| q.partlabel == p.partlabel)
            {
                return Err(format!(
                    "{AT} partlabel = \"{label}\" is written twice: a partition takes one image"
                ));
            }
            if p.ext4_label
                .as_deref()
                .is_some_and(|l| l.is_empty() || l.len() > 16 || l.contains('"'))
            {
                return Err(format!(
                    "{AT} partlabel = \"{label}\": ext4_label is a filesystem's label of 1 to 16 bytes"
                ));
            }
        }
        Ok(())
    }
}

fn host_path(key: &str, file: &str) -> Result<(), String> {
    if !file.starts_with('/') || file.chars().any(char::is_control) {
        return Err(format!(
            "{AT} {key} = {file:?}: it is the file's absolute path on the lab machine"
        ));
    }
    Ok(())
}

fn not_a_slots(label: &Partlabel) -> Result<(), String> {
    let text = label.as_str();
    if text.ends_with("_a") || text.ends_with("_b") {
        return Err(format!(
            "{AT} partlabel = {text:?}: a slot's partition is written by [[install.step]] to NAME_{{other}}, which never writes the slot the device runs from"
        ));
    }
    Ok(())
}

/// What holds of a declaration that says writes: the table, and what it says beside the rest of `[install]`.
pub(crate) fn check_declared(i: &InstallTables) -> Result<(), String> {
    let Some(w) = &i.partition_write else {
        return Ok(());
    };
    if !i.step.is_empty() {
        return Err(format!(
            "{AT} and [[install.step]] are both declared: a device has slots, written by its steps, or has none"
        ));
    }
    w.check()?;
    let ports = [
        (
            "[install.connection] shell_port",
            i.connection.as_ref().map(|c| c.shell_port),
        ),
        (
            "[install.root_connection] port",
            i.root_connection.as_ref().map(|r| r.port),
        ),
    ];
    for (key, port) in ports {
        if port == Some(w.port) {
            return Err(format!(
                "{AT} port = {} is {key}: the image would be fed to what already listens there",
                w.port
            ));
        }
    }
    if !i.lease.by_image().contains_key(&w.writer.lease) {
        return Err(format!(
            "{AT} writer lease = {:?}: no [install.lease.{}] is declared, and a write is never made without a lease",
            w.writer.lease, w.writer.lease
        ));
    }
    Ok(())
}

/// Whether a plan of writes is the one its declaration makes now, of the plan's own images: the plan is made again
/// and compared whole - the device, the variable that holds its serial, the table, the lease, the connection, the
/// way back and its `back_on`, every step. A plan changed by hand is refused, whatever its sums say.
pub(crate) fn is_as_declared(plan: &Install, declaration: &str) -> Result<(), String> {
    let named = |name: &str| {
        plan.image.iter().find(|m| m.name == name).map_or_else(
            || (String::new(), "0".repeat(64)),
            |m| (m.file.clone(), m.sha256.clone()),
        )
    };
    let images = crate::plan::Images {
        rootfs: named("rootfs"),
        boot: named("boot"),
        root: named("root"),
    };
    let made = crate::plan::write_plan_text_for_image(declaration, &images)?
        .ok_or("it declares no [install.partition_write]")?;
    let table = |text: &str| -> Result<toml::Table, String> {
        let mut plan: toml::Table = toml::from_str(text).map_err(|e| e.to_string())?;
        match plan.remove("install") {
            Some(toml::Value::Table(install)) => Ok(install),
            _ => Err("a plan has no [install]".into()),
        }
    };
    let made = table(&made)?;
    let mut asked = match toml::Value::try_from(plan).map_err(|e| e.to_string())? {
        toml::Value::Table(install) => install,
        _ => return Err("a plan's [install] is a table".into()),
    };
    // the declaration's own name and sum are asked before
    asked.remove("declaration");
    // what a plan does with a floor not passed is no declaration's word: that sum holds it
    if let Some(toml::Value::Table(battery)) = asked.get_mut("battery") {
        battery.remove("not_passed");
    }
    let differ: Vec<String> = made
        .keys()
        .chain(asked.keys().filter(|k| !made.contains_key(*k)))
        .filter(|k| made.get(*k) != asked.get(*k))
        .map(|k| format!("[install.{k}]"))
        .collect();
    if differ.is_empty() {
        return Ok(());
    }
    Err(format!(
        "the plan's {} is not what the declaration makes: it was changed after it was made",
        differ.join(", ")
    ))
}

/// What holds of a plan that writes: it boots the writer from memory and does nothing else first, keeps a lease,
/// lists each image as a file a partition takes, never the writer's own, and has no line of the lab's for the device
/// to run.
pub(crate) fn check_plan(i: &Install) -> Result<(), String> {
    let Some(w) = &i.partition_write else {
        return Ok(());
    };
    w.check()?;
    let boots_the_writer = i.slot_step.is_empty()
        && i.step.len() == 1
        && i.step[0].action == StepAction::BootFromRam
        && i.step[0].write == WRITER;
    if !boots_the_writer {
        return Err(format!(
            "{AT} belongs to a plan whose one step is the boot from memory of the image `{WRITER}`"
        ));
    }
    let listed = i.image.iter().find(|m| m.name == WRITER);
    if listed.is_none_or(|m| m.file != w.writer.file || m.sha256 != w.writer.sha256.as_str()) {
        return Err(format!(
            "{AT} writer: the plan's image `{WRITER}` is not that file with that sha256"
        ));
    }
    let Some(c) = &i.connection else {
        return Err(format!(
            "{AT} needs [install.connection] (the image from memory is told over it what to write)"
        ));
    };
    if c.shell_port == w.port {
        return Err(format!(
            "{AT} port = {} is [install.connection] shell_port: the image would be fed to the shell",
            w.port
        ));
    }
    if i.after != After::Stay {
        return Err(format!(
            "{AT}: after = \"way-back\" has no place in it: a write leaves the device in the image from memory, and the way back's confirmation asks for what was overwritten"
        ));
    }
    for p in &w.partition {
        let Some(m) = i.image.iter().find(|m| m.name == p.write) else {
            return Err(format!(
                "{AT} writes image '{}', which the plan does not list",
                p.write
            ));
        };
        if let Some(compression) = m.compression {
            let kind = match compression {
                Compression::Gzip => "tar+gzip",
                Compression::Xz => "tar+xz",
            };
            return Err(format!(
                "{AT} writes image '{}', a {kind} archive: a partition takes an image as it lies (rootfs, boot)",
                p.write
            ));
        }
        if m.sha256 == w.writer.sha256.as_str() {
            return Err(format!(
                "{AT} writes to \"{}\" the writer's own image (sha256 {}): the writer is started from memory and written nowhere; the image written is another file",
                p.partlabel, m.sha256
            ));
        }
    }
    let Some(lease) = &i.lease else {
        return Err(format!(
            "{AT} needs a lease: without one the image from memory restarts at its own window, under the write"
        ));
    };
    if !in_ram(&lease.path) {
        return Err(format!(
            "{AT}: [install.lease] path = {:?}: in a plan of writes the lease is a file under /run or /tmp, with no `..`",
            lease.path
        ));
    }
    let restart = restart_line(w.restart_word);
    if i.way_back.command.as_deref() != Some(restart) || i.way_back.root_command.is_some() {
        return Err(format!(
            "{AT}: the way back of a plan of writes is the restart {restart:?} and no other line"
        ));
    }
    Ok(())
}

/// Whether a path is a file in the RAM of the image from memory.
fn in_ram(path: &str) -> bool {
    (path.starts_with("/run/") || path.starts_with("/tmp/")) && path.split('/').all(|p| p != "..")
}

/// What the lab machine holds before anything is booted: each file of the way back is the declared one, the writer's
/// file is the declared one, and each image written is the plan's, fits its partition and is what its partition
/// declares it to be. Returns each partition to write with what was read of its image; none for another plan.
pub(crate) fn the_lab_machine_holds(i: &Install) -> Result<Vec<Target<'_>>, String> {
    let Some(w) = &i.partition_write else {
        return Ok(Vec::new());
    };
    for f in &w.way_back_files {
        is_the_declared(&f.file, f.sha256.as_str())
            .map_err(|e| format!("the way back's file {e}"))?;
    }
    is_the_declared(&w.writer.file, w.writer.sha256.as_str())
        .map_err(|e| format!("the writer's image {e}"))?;
    images(i, w)
}

/// Every partition's image, read once each, in the declared order.
pub(crate) fn images<'a>(i: &'a Install, w: &'a PartitionWrite) -> Result<Vec<Target<'a>>, String> {
    w.partition.iter().map(|p| target(i, p)).collect()
}

/// What the dry run says is held on the lab machine, before anything.
pub(crate) fn said_before(i: &Install) -> Vec<String> {
    let Some(w) = &i.partition_write else {
        return Vec::new();
    };
    let way_back = w.way_back_files.iter().map(|f| {
        format!(
            "on the lab machine: the way back's {}, which puts back {}, has sha256 {}",
            f.file,
            f.partlabel,
            f.sha256.as_str()
        )
    });
    let writer = format!(
        "on the lab machine: the writer's {} has sha256 {}",
        w.writer.file,
        w.writer.sha256.as_str()
    );
    let images = w.partition.iter().map(|p| {
        let m = install::image(i, &p.write);
        let labelled = p
            .ext4_label
            .as_ref()
            .map_or(String::new(), |l| format!(", an ext4 filesystem labelled {l:?}"));
        format!(
            "on the lab machine: {} has sha256 {}{labelled} and is no larger than the partition named {} ({} bytes)",
            m.file, m.sha256, p.partlabel, p.size
        )
    });
    way_back.chain([writer]).chain(images).collect()
}

/// What puts back each of `written`, as a failure after a write and the dry run say it, partition by partition.
pub(crate) fn way_back_files_said(w: &PartitionWrite, written: &[PartitionImage]) -> String {
    written
        .iter()
        .map(|p| {
            let files: Vec<String> = w
                .way_back_files
                .iter()
                .filter(|f| f.partlabel == p.partlabel)
                .map(|f| format!("{} (sha256 {})", f.file, f.sha256.as_str()))
                .collect();
            match files.is_empty() {
                true => format!("{}: nothing puts it back", p.partlabel),
                false => format!("{}: {}", p.partlabel, files.join(", ")),
            }
        })
        .collect::<Vec<_>>()
        .join("; ")
}

/// The partitions' names in the declared order, as a run is asked for one of them.
fn names(w: &PartitionWrite) -> String {
    w.partition
        .iter()
        .map(|p| p.partlabel.as_str())
        .collect::<Vec<_>>()
        .join(", ")
}

/// What a plan of writes says where no partition is named.
pub fn name_one(w: &PartitionWrite) -> String {
    format!(
        "a plan of writes writes one partition a run, asked for by its name (--partition NAME): {}, in this order",
        names(w)
    )
}

/// Of all the partitions a plan writes, the one a run names, with those declared before it.
pub(crate) fn asked<'a>(
    mut all: Vec<Target<'a>>,
    w: &PartitionWrite,
    label: &str,
) -> Result<(Vec<Target<'a>>, Target<'a>), String> {
    let at = all
        .iter()
        .position(|t| t.partition.partlabel.as_str() == label)
        .ok_or_else(|| {
            format!(
                "the plan writes no partition named {label:?}: it writes {}, in this order",
                names(w)
            )
        })?;
    all.truncate(at + 1);
    let target = all.pop().expect("cut to hold it");
    Ok((all, target))
}

/// The seconds a plan declares for what it waits on to write: the image being ready, and one partition's write (a
/// run writes one).
pub(crate) fn bounds(i: &Install) -> Vec<(String, u32)> {
    let Some(w) = &i.partition_write else {
        return Vec::new();
    };
    let ready = w.ready_log.iter().map(|_| {
        let wait = i.connection.as_ref().map_or(0, |c| c.wait);
        ("the image being ready".to_string(), wait)
    });
    let connect_wait = i.connection.as_ref().map_or(0, |c| c.wait);
    ready
        .chain([(
            "one partition's write (every line's own limit)".to_string(),
            crate::partition_run::needed(w, connect_wait),
        )])
        .collect()
}

fn is_the_declared(file: &str, sha256: &str) -> Result<(), String> {
    let have = digest::sha256(Path::new(file))?;
    if have != sha256 {
        return Err(format!("{file} has sha256 {have}, the plan says {sha256}"));
    }
    Ok(())
}

/// One partition to write, with what the lab machine read of its image.
pub(crate) struct Target<'a> {
    pub(crate) partition: &'a PartitionImage,
    pub(crate) file: &'a str,
    pub(crate) image: ImageRead,
}

/// An image's length and sums: of its head (its first MiB, written last), of the head but its first block (read back
/// before that block is written), of what follows the head, and of the whole.
pub(crate) struct ImageRead {
    pub(crate) length: u64,
    pub(crate) head: u64,
    pub(crate) head_sha256: String,
    pub(crate) body_sha256: String,
    pub(crate) rest_sha256: String,
    pub(crate) sha256: String,
}

impl Target<'_> {
    pub(crate) fn rest(&self) -> u64 {
        self.image.length - self.image.head
    }
}

/// The image of one declared partition, read once: it is the plan's, it fits, and its label is the declared one.
pub(crate) fn target<'a>(i: &'a Install, p: &'a PartitionImage) -> Result<Target<'a>, String> {
    let m = install::image(i, &p.write);
    let image = read(&m.file)?;
    if image.sha256 != m.sha256 {
        return Err(format!(
            "{} is not the planned image: its sha256 is {}, the plan says {}",
            m.file, image.sha256, m.sha256
        ));
    }
    if image.length > p.size {
        return Err(format!(
            "{} is {} bytes, larger than the partition named {} ({} bytes)",
            m.file, image.length, p.partlabel, p.size
        ));
    }
    // what an image must be at the least: more than the block written last, and for `boot` an Android boot image (a
    // root is held to its ext4 label below)
    if image.length <= BLOCK {
        return Err(format!(
            "{} is {} bytes: no image of 4 KiB or less is written",
            m.file, image.length
        ));
    }
    if p.write == "boot" && !begins_with(&m.file, b"ANDROID!")? {
        return Err(format!(
            "{} is not an Android boot image (it does not begin ANDROID!), as `write = \"boot\"` says of it",
            m.file
        ));
    }
    if let Some(label) = &p.ext4_label {
        let found = ext4_label(&m.file)?;
        if found.as_deref() != Some(label.as_str()) {
            return Err(format!(
                "{} is not an ext4 filesystem labelled {label:?} (it is {}), as the partition named {} declares",
                m.file,
                found.map_or("no ext4 filesystem".into(), |l| format!("labelled {l:?}")),
                p.partlabel
            ));
        }
    }
    Ok(Target {
        partition: p,
        file: &m.file,
        image,
    })
}

fn begins_with(file: &str, magic: &[u8; 8]) -> Result<bool, String> {
    let at = |e: std::io::Error| format!("{file}: {e}");
    let mut start = [0; 8];
    std::fs::File::open(file)
        .map_err(at)?
        .read_exact(&mut start)
        .map_err(at)?;
    Ok(&start == magic)
}

fn read(file: &str) -> Result<ImageRead, String> {
    let at = |e: std::io::Error| format!("{file}: {e}");
    let mut f = std::fs::File::open(file).map_err(at)?;
    let length = f.metadata().map_err(at)?.len();
    let head = length.min(HEAD);
    let (mut of_head, mut of_body) = (Sha256::new(), Sha256::new());
    let (mut of_rest, mut of_all) = (Sha256::new(), Sha256::new());
    let mut buffer = vec![0; 64 * 1024];
    let mut done = 0;
    while done < length {
        let want = if done < head {
            head - done
        } else {
            length - done
        };
        let want = usize::try_from(want).map_or(buffer.len(), |w| w.min(buffer.len()));
        f.read_exact(&mut buffer[..want]).map_err(at)?;
        if done < head {
            of_head.update(&buffer[..want]);
            // what of these bytes lies behind the first block
            let skip = usize::try_from(BLOCK.saturating_sub(done)).map_or(want, |s| s.min(want));
            of_body.update(&buffer[skip..want]);
        } else {
            of_rest.update(&buffer[..want]);
        }
        of_all.update(&buffer[..want]);
        done += want as u64;
    }
    let hex = |h: Sha256| -> String { h.finalize().iter().map(|b| format!("{b:02x}")).collect() };
    Ok(ImageRead {
        length,
        head,
        head_sha256: hex(of_head),
        body_sha256: hex(of_body),
        rest_sha256: hex(of_rest),
        sha256: hex(of_all),
    })
}

/// The label of the ext4 filesystem a file holds, or none where it holds none: the superblock lies at byte 1024,
/// its magic `0xEF53` at 0x38 of it and its 16 bytes of label at 0x78 (the kernel's ext4 disk layout).
fn ext4_label(file: &str) -> Result<Option<String>, String> {
    let at = |e: std::io::Error| format!("{file}: {e}");
    let mut f = std::fs::File::open(file).map_err(at)?;
    let mut superblock = [0; 0x88];
    f.seek(SeekFrom::Start(1024)).map_err(at)?;
    if f.read_exact(&mut superblock).is_err() || superblock[0x38..0x3a] != [0x53, 0xef] {
        return Ok(None);
    }
    let label: Vec<u8> = superblock[0x78..0x88]
        .iter()
        .copied()
        .take_while(|b| *b != 0)
        .collect();
    Ok(Some(String::from_utf8_lossy(&label).into_owned()))
}
