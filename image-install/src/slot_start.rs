//! What follows a plan's activation where the device is started from the slot it wrote (a `start` slot step): the
//! root on the partition written is entered, and the way back first brings the device to its bootloader from the
//! image it runs, because a plain restart would start the slot written again.
//!
//! Before the root is entered the started image proves which slot it started from, where the plan declares the line
//! that asks it (`[install.connection] started_slot`, the device's own fact: `proves_its_slot`): the image answering
//! on the connection says nothing of it, and a bootloader that fell back to the other slot would have the root
//! entered on the partition written while the old slot's image runs.
//!
//! The root (`[install.partition_root]`) is the partition a step wrote, found by its name in the kernel's own
//! `/sys/class/block/*/uevent` (`PARTNAME=`, block/partitions/core.c `part_uevent`; a ramdisk has no udev and so no
//! /dev/disk/by-partlabel), mounted read-only under an overlay whose upper layer is a tmpfs - the run writes
//! nothing to the device beyond the declared writes - and handed over to by switch-root; its check answers over
//! the root's ssh. The way to the bootloader (`[install.way_back.to_bootloader]`) is a tool of the device's lab, sent
//! over that ssh into the root's RAM, checked there by sha256 and run - and, where the table declares a receiver
//! (`port`, `receive`), through the started image's own shell the same way a push step puts a file on a device
//! (`install::Receiver`): that is the way where the root has not taken over (a partition not named, a mount that
//! fails), and the one tried after the ssh where a handover was sent and did not happen. Where it cannot be sent or
//! the bootloader does not answer, nothing is restarted and the error says what a person does by hand.
//! Both are a device lab's answers to this module's questions (docs/README.md, "the start from the slot written";
//! tests/install_slot_start.rs names the research).

use crate::install::{self, Device, Install, Started};
use crate::install_tables::InstallTables;
use crate::lease::HandedOver;
use crate::partlabel::{self, Partlabel};
use crate::slot::{self, Place, Slot};
use serde::{Deserialize, Serialize};

/// Seconds one line of the entry (a mount, the tool's sha256) may take.
const LINE_S: u32 = 60;
/// Seconds the tool may take to reach the device.
const SEND_S: u32 = 60;
/// Seconds the line that sends the device to its bootloader may take to be sent (its answer is lost with the link).
const TELL_S: u32 = 10;

/// Where a root lies: on the partition a step wrote to the slot the device was not on, `NAME_{other}`, or - on a
/// phone without slots - on a partition named by its partlabel alone (`userdata`), never by a device node.
#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Eq)]
#[serde(try_from = "String", into = "String")]
pub enum RootPartition {
    Slot(Place),
    Labelled(Partlabel),
}

impl TryFrom<String> for RootPartition {
    type Error = String;

    fn try_from(text: String) -> Result<RootPartition, String> {
        if text.contains("{other}") {
            return Place::parse(&text).map(RootPartition::Slot);
        }
        if text.ends_with("_a") || text.ends_with("_b") {
            return Err(format!(
                "partition = {text:?}: a slot's partition is named NAME_{{other}}, the slot the device is not on, never a slot by its letter"
            ));
        }
        Partlabel::parse(&text).map(RootPartition::Labelled)
    }
}

impl From<RootPartition> for String {
    fn from(partition: RootPartition) -> String {
        partition.said()
    }
}

impl RootPartition {
    /// As the plan and the dry run say it: `system_{other}`, or the partlabel.
    pub fn said(&self) -> String {
        match self {
            RootPartition::Slot(place) => place.said(),
            RootPartition::Labelled(label) => label.as_str().to_string(),
        }
    }

    /// The partlabel, where the root is named by one.
    pub fn label(&self) -> Option<&Partlabel> {
        match self {
            RootPartition::Slot(_) => None,
            RootPartition::Labelled(label) => Some(label),
        }
    }

    /// The name of the partition once the slot written is known: `system_a`, or the partlabel.
    fn on(&self, written: Option<Slot>) -> Result<String, String> {
        match (self, written) {
            (RootPartition::Slot(place), Some(slot)) => Ok(place.on(slot)),
            (RootPartition::Slot(_), None) => Err("the slot written was not read".into()),
            (RootPartition::Labelled(label), _) => Ok(label.as_str().to_string()),
        }
    }
}

/// `[install.partition_root]`: the root on a partition, mounted so that nothing is written to it and entered under
/// a tmpfs overlay: after the start from the slot a step wrote it to, or, on a phone without slots, by the image
/// started from memory (install-partition-root.toml).
#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Eq, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(rename = "InstallPartitionRoot")]
pub struct PartitionRoot {
    /// The partition that holds the root: `NAME_{other}`, a place a step of the plan writes; or, on a phone without
    /// slots, the partlabel `[install.partition_write]` writes `rootfs` to.
    #[schemars(with = "String")]
    pub partition: RootPartition,
    /// The folder the root is put together at in the booted image; the partition is mounted read-only at
    /// `PATH.lower` and the overlay's tmpfs at `PATH.overlay`.
    pub path: String,
    /// The size of the tmpfs that takes what the root writes: nothing of it reaches the partition.
    pub overlay_size_mib: u64,
    /// The init the switch_root hands over to.
    pub command: String,
    /// One shell line, run by `sh -c` over ssh to the root: it must end with status 0 once the root has taken over
    /// (the only proof it did).
    pub check: String,
    /// Seconds the check may take to hold, tried every second (10 when not declared).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub check_wait: Option<u32>,
}

/// `[install.way_back.to_bootloader]`: how the image the device was started into is told to reach its bootloader.
#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Eq, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(rename = "InstallToBootloader")]
pub struct ToBootloader {
    /// The tool's absolute path on the host.
    pub file: String,
    /// The tool's sha256: the host's file and the copy on the device are both checked against it.
    pub sha256: String,
    /// Where the tool is put on the device: a path in the root's RAM (nothing of it is written to the device).
    pub to: String,
    /// The command that sends the device to its bootloader, its words as a command line.
    pub command: String,
    /// With `receive`: the device's port the receiver listens on, in the started image's own shell. Declared where
    /// the root may not take over (a partition not named, a mount that fails): the tool is then sent there, as an
    /// `[install.root]` push is, and not over the root's ssh.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub port: Option<u16>,
    /// With `port`: the receiver the started image's own shell runs, its command line; its standard output is
    /// written to `to`, as a push step's `receive`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub receive: Option<String>,
}

impl ToBootloader {
    /// The receiver the started image's own shell runs to take the tool, where the plan declares one.
    fn receiver(&self) -> Option<install::Receiver<'_>> {
        let (port, receive) = (self.port?, self.receive.as_deref()?);
        Some(install::Receiver {
            port,
            receive,
            to: &self.to,
            wait: SEND_S,
        })
    }
}

impl PartitionRoot {
    fn lower(&self) -> String {
        format!("{}.lower", self.path)
    }

    fn overlay(&self) -> String {
        format!("{}.overlay", self.path)
    }

    fn check_wait(&self) -> u32 {
        self.check_wait.unwrap_or(install::DEFAULT_CHECK_WAIT)
    }
}

/// What holds of a declaration whose root is named by a partlabel: the device has no slot steps, and the label is
/// one `[install.partition_write]` writes `rootfs` to - the root entered is the one the device's write puts there,
/// and no other partition can be named.
pub(crate) fn check_declared(i: &InstallTables) -> Result<(), String> {
    let Some(root) = &i.partition_root else {
        return Ok(());
    };
    let at = format!(
        "[install.partition_root] partition = {:?}",
        root.partition.said()
    );
    let Some(label) = root.partition.label() else {
        // NAME_{other} is what a step writes: with no step it would be declared, and no plan would enter it
        return match i.step.is_empty() {
            true => Err(format!(
                "{at}: a slot's partition is entered by a device with [[install.step]], and this one declares none"
            )),
            false => Ok(()),
        };
    };
    if !i.step.is_empty() {
        return Err(format!(
            "{at}: a device with [[install.step]] has slots: its root is NAME_{{other}}"
        ));
    }
    let written = i.partition_write.as_ref().is_some_and(|w| {
        w.partition
            .iter()
            .any(|p| p.write() == "rootfs" && p.partlabel() == label)
    });
    if !written {
        return Err(format!(
            "{at}: [install.partition_write] writes no rootfs to it (the root entered is the one the device's write puts there)"
        ));
    }
    Ok(())
}

/// Whether what a plan says beyond its slot steps can be carried out: a start needs the connection its image
/// answers on, a root is a partition the plan wrote and has its ssh, and a run that returns has its way to the
/// bootloader. Without a start none of it belongs to the plan.
pub fn check(i: &Install) -> Result<(), String> {
    let (root, tool) = (&i.partition_root, &i.way_back.to_bootloader);
    // what asks the started image its slot: a part of the connection that only a hand-over to the image uses
    let asked = (
        "[install.connection] started_slot",
        started_slot(i).is_some(),
    );
    // what a hand-over to the started image is made of, each by the name its plan says it by
    let hand_over = [
        ("[install.root_connection]", i.root_connection.is_some()),
        ("[install.lease]", i.lease.is_some()),
        ("[install.partition_root]", root.is_some()),
        ("[install.way_back.to_bootloader]", tool.is_some()),
    ];
    let start = i.slot_step.iter().find(|s| s.starts());
    if start.is_none() {
        let declared = [asked, ("[install.connection]", i.connection.is_some())]
            .into_iter()
            .chain(hand_over);
        return match declared.into_iter().find(|(_, is)| *is) {
            Some((key, _)) => Err(format!(
                "{key} belongs to a plan that starts the device from the slot it wrote (a `start` slot step): a plan of writes and an activation boots no image"
            )),
            None => Ok(()),
        };
    }
    if i.connection.is_none() {
        return Err("a start from the slot written needs [install.connection]: the image answering there is the only sign the slot started".into());
    }
    if i.way_back.via != install::Transport::Fastboot {
        return Err("a start from the slot written has its way back via fastboot: the device is brought to its bootloader first, and restarted from there".into());
    }
    if start == Some(&slot::SlotStep::StartAndStay) {
        if let Some((key, _)) = [asked].into_iter().chain(hand_over).find(|(_, is)| *is) {
            return Err(format!(
                "{key} belongs to a start that hands the device over, and this plan's start says hand_over = false: nothing is kept, entered, sent or asked once the image answers"
            ));
        }
        if i.after == install::After::WayBack {
            return Err("after = \"way-back\" with a start that says hand_over = false: the way back would be sent to an image left to itself (after = \"stay\")".into());
        }
        return Ok(());
    }
    if let Some(line) = started_slot(i) {
        install::shell_line(line)
            .map_err(|why| format!("[install.connection] started_slot = {line:?}: {why}"))?;
    }
    match root {
        None if i.root_connection.is_some() => {
            return Err("[install.root_connection] belongs to a plan with [install.partition_root] (the root's ssh)".into());
        }
        None => {}
        Some(root) => check_root(i, root)?,
    }
    if let Some(tool) = tool {
        check_tool(tool)?;
        if root.is_none() && tool.receiver().is_none() {
            return Err("[install.way_back.to_bootloader] needs [install.partition_root] (the tool is sent over the root's ssh) or a receiver, port and receive (the tool is sent to the started image's own shell)".into());
        }
    }
    if i.after == install::After::WayBack && tool.is_none() {
        return Err("after = \"way-back\" with a start from the slot written needs [install.way_back.to_bootloader]: a restart alone starts the slot written again".into());
    }
    Ok(())
}

fn check_root(i: &Install, root: &PartitionRoot) -> Result<(), String> {
    let at = "[install.partition_root]";
    let RootPartition::Slot(place) = &root.partition else {
        return Err(format!(
            "{at} partition = {:?}: a phone with slots enters its root on NAME_{{other}}, the partition a step of the plan writes",
            root.partition.said()
        ));
    };
    let written = i
        .slot_step
        .iter()
        .any(|s| matches!(s, slot::SlotStep::Write { to, .. } if to == place));
    if !written {
        return Err(format!(
            "{at} partition = {:?}: no step of the plan writes it (the root entered is the one this plan wrote and read back)",
            root.partition.said()
        ));
    }
    check_entry(i, root)
}

/// What a plan that enters a root on a partlabel is: a boot from memory and nothing else, then the root. It writes
/// nothing; what the root lies on is written by the plan of writes.
pub(crate) fn check_labelled(i: &Install, root: &PartitionRoot) -> Result<(), String> {
    let at = "[install.partition_root]";
    let one_boot = matches!(
        i.step.as_slice(),
        [s] if s.action == install::StepAction::BootFromRam
    );
    if !one_boot || i.partition_write.is_some() {
        return Err(format!(
            "{at} partition = {:?}: its plan boots an image from memory and does nothing else before the root is entered: one step, boot-from-ram, and no write",
            root.partition.said()
        ));
    }
    for (key, declared) in [
        ("[install.connection]", i.connection.is_some()),
        (
            "a way_back root_command (sent over ssh once the root has taken over)",
            i.way_back.root_command.is_some(),
        ),
        ("a way_back back_on", i.way_back.back_on.is_some()),
    ] {
        if !declared {
            return Err(format!("{at} needs {key}"));
        }
    }
    if i.way_back.via != install::Transport::Shell {
        return Err(format!(
            "{at}: the way back of an image from memory is sent in its shell (via = \"shell\")"
        ));
    }
    if started_slot(i).is_some() || i.way_back.to_bootloader.is_some() {
        return Err(format!(
            "{at} partition = {:?}: [install.connection] started_slot and [install.way_back.to_bootloader] belong to a start from a slot",
            root.partition.said()
        ));
    }
    check_entry(i, root)
}

/// What a root's entry is made of, whatever it lies on.
fn check_entry(i: &Install, root: &PartitionRoot) -> Result<(), String> {
    let at = "[install.partition_root]";
    if i.root_connection.is_none() {
        return Err(format!(
            "{at} needs [install.root_connection] (the root's ssh: its check answers there once its init runs)"
        ));
    }
    slot::plain_path(&root.path).map_err(|why| format!("{at} path = {:?}: {why}", root.path))?;
    if root.path.ends_with('/') {
        return Err(format!(
            "{at} path = {:?}: it names a folder below / with no `/` at its end (PATH.lower and PATH.overlay lie beside it)",
            root.path
        ));
    }
    if root.overlay_size_mib == 0 {
        return Err(format!("{at} overlay_size_mib is at least 1"));
    }
    install::command_line(&root.command)
        .map_err(|why| format!("{at} command = {:?}: {why}", root.command))?;
    install::shell_line(&root.check)
        .map_err(|why| format!("{at} check = {:?}: {why}", root.check))?;
    if root.check_wait == Some(0) {
        return Err(format!("{at} check_wait is at least 1 second"));
    }
    Ok(())
}

fn check_tool(tool: &ToBootloader) -> Result<(), String> {
    let at = "[install.way_back.to_bootloader]";
    if !tool.file.starts_with('/') || tool.file.chars().any(char::is_control) {
        return Err(format!(
            "{at} file = {:?}: it is the tool's absolute path on the host",
            tool.file
        ));
    }
    slot::sha256_word(&tool.sha256)
        .map_err(|why| format!("{at} sha256 = {:?}: {why}", tool.sha256))?;
    install::path(&tool.to).map_err(|why| format!("{at} to = {:?}: {why}", tool.to))?;
    match (tool.port, &tool.receive) {
        (Some(port), None) => {
            return Err(format!(
                "{at} port = {port} needs receive: the receiver the started image's own shell runs and the port it listens on are declared together"
            ))
        }
        (None, Some(receive)) => {
            return Err(format!(
                "{at} receive = {receive:?} needs port: the receiver the started image's own shell runs and the port it listens on are declared together"
            ))
        }
        (Some(_), Some(receive)) => {
            install::command_line(receive)
                .map_err(|why| format!("{at} receive = {receive:?}: {why}"))?;
        }
        (None, None) => {}
    }
    install::command_line(&tool.command)
        .map_err(|why| format!("{at} command = {:?}: {why}", tool.command))?;
    // the command runs the tool that was sent and checked, not another file of the device
    let runs = shlex::split(&tool.command).and_then(|words| words.into_iter().next());
    if runs.as_deref() != Some(tool.to.as_str()) {
        return Err(format!(
            "{at} command = {:?}: its first word is not to = {:?}, the tool sent and checked",
            tool.command, tool.to
        ));
    }
    Ok(())
}

/// The seconds a plan declares for what it waits on once the root is handed over to: the root's sshd, its check.
pub(crate) fn bounds(i: &Install) -> Vec<(String, u32)> {
    let Some(root) = &i.partition_root else {
        return Vec::new();
    };
    let sshd = i
        .root_connection
        .as_ref()
        .map(|rc| ("the root's sshd".to_string(), rc.wait));
    let check = (
        format!("the check of the root on {}", root.partition.said()),
        root.check_wait(),
    );
    sshd.into_iter().chain([check]).collect()
}

/// The line the plan declares for the started image to say the slot it started from, where it declares one.
pub(crate) fn started_slot(i: &Install) -> Option<&str> {
    i.connection.as_ref()?.started_slot.as_deref()
}

/// What the dry run says of the started image's slot: the line and what it must print, or that it is not asked.
pub(crate) fn started_slot_said(i: &Install) -> Result<String, String> {
    let Some(line) = started_slot(i) else {
        return Ok("the slot the started image started from is not asked (not known): no [install.connection] started_slot is declared, so a bootloader that started another slot than {other} is not seen before the root is entered".into());
    };
    Ok(format!(
        "the slot the started image says it started from: on the device, {}; it must print the suffix of {{other}} (_a or _b) - another slot, or an answer that names none, ends the run before the root is entered",
        install::shell_line(line)?
    ))
}

/// The started image says the slot it started from, and it is the slot written and activated. Asked once the image
/// answers and before anything of the root's entry is sent; where no line is declared, nothing is asked. Err with
/// both slots, or with what the image said that names none.
pub(crate) fn proves_its_slot(
    i: &Install,
    written: Slot,
    d: &mut dyn Device,
) -> Result<(), String> {
    let Some(line) = started_slot(i) else {
        return Ok(());
    };
    let line = install::shell_line(line)?;
    let said = d.shell(&line, LINE_S)?;
    if said.status != 0 {
        return Err(format!(
            "`{line}` ended with status {}: {}",
            said.status,
            said.shown().trim()
        ));
    }
    let started = Slot::of_started_image(&said.shown()).map_err(|why| {
        format!(
            "{why}; the slot written and activated is slot {}",
            written.letter()
        )
    })?;
    if started == written {
        return Ok(());
    }
    Err(format!(
        "the image says it started from slot {}, and the slot written and activated is slot {}: the bootloader did not start the slot written, and nothing of the root is entered",
        started.letter(),
        written.letter()
    ))
}

/// The shell line that prints the device node of every partition the kernel names `partition`, one a line: read
/// from `sys_block` (`/sys/class/block`), where each block device's `uevent` holds `PARTNAME=` for a named one.
fn nodes_line(sys_block: &str, partition: &str) -> String {
    partlabel::each_line(sys_block, partition, "echo /dev/${d##*/}")
}

/// The shell line that mounts the one partition named `partition` read-only at `lower`, so that not one byte of it
/// changes, and refuses - mounting nothing, saying what it found - where the kernel names none or more than one. It
/// runs in a subshell: its refusal does not end the shell it is sent to. `sys_block` is `/sys/class/block`.
///
/// "Read-only" alone writes. `ro` still replays an ext4 journal that needs it, which `noload` leaves; and with
/// `noload` too, ext4 cleans up orphan inodes on a read-only mount unless the block device itself is read-only
/// (fs/ext4/orphan.c, `ext4_orphan_cleanup`, `bdev_read_only`). So the node is set read-only first (`blockdev
/// --setro`; where that fails, nothing is mounted), then mounted as ext4 alone: a plan carries `rootfs` as ext4 only
/// and the root entered is one the plan wrote, and a type not known to be left unwritten is not mounted.
pub fn mount_partition_line(sys_block: &str, partition: &str, lower: &str) -> String {
    mount_line(sys_block, partition, lower, "")
}

/// `mount_partition_line` for a root named by its partlabel: a partition the running image has mounted already is
/// left as it is, not set read-only under a live filesystem. `/proc/self/mountinfo` names a mount's device by number.
pub fn mount_labelled_line(sys_block: &str, label: &str, lower: &str) -> String {
    let unmounted = format!(
        "dev=$(cat {sys_block}/${{node##*/}}/dev) && ! grep -q -e \" $dev \" -e \" $node \" /proc/self/mountinfo || {{ echo \"PARTNAME={label}: $node is mounted in the image already, or that cannot be asked: nothing is done to it\"; exit 1; }}; "
    );
    mount_line(sys_block, label, lower, &unmounted)
}

fn mount_line(sys_block: &str, partition: &str, lower: &str, unless: &str) -> String {
    format!(
        "( node=$({}); [ -b \"$node\" ] || {{ echo \"PARTNAME={partition} names no one block device: $node\"; exit 1; }}; {unless}blockdev --setro \"$node\" || {{ echo \"PARTNAME={partition}: $node could not be set read-only: nothing is mounted\"; exit 1; }}; mount -t ext4 -o ro,noload \"$node\" {lower} )",
        nodes_line(sys_block, partition)
    )
}

/// What the entry runs in the booted image's shell, in order: one place, read by the dry run and by the run. The
/// partition's name is `NAME_{other}` in a dry run and the read slot's in a run.
struct RootLines {
    mkdir: String,
    is_mounted: String,
    /// The partition found by its name and mounted read-only; in a subshell, so its refusal does not end the shell.
    mount_partition: String,
    mount_tmpfs: String,
    mkdir_layers: String,
    mount_overlay: String,
    started: Started,
}

impl RootLines {
    fn of(i: &Install, root: &PartitionRoot, partition: &str) -> Result<RootLines, String> {
        let (path, lower, over) = (&root.path, root.lower(), root.overlay());
        let rc = i.root_connection.as_ref().expect("check holds");
        let command = install::command_line(&root.command)?;
        Ok(RootLines {
            mkdir: format!("mkdir -p {lower} {over} {path}"),
            is_mounted: format!("mountpoint -q {path}"),
            mount_partition: match root.partition.label() {
                Some(_) => mount_labelled_line("/sys/class/block", partition, &lower),
                None => mount_partition_line("/sys/class/block", partition, &lower),
            },
            mount_tmpfs: format!(
                "mount -t tmpfs -o size={}m tmpfs {over}",
                root.overlay_size_mib
            ),
            mkdir_layers: format!("mkdir -p {over}/upper {over}/work"),
            mount_overlay: format!(
                "mount -t overlay -o lowerdir={lower},upperdir={over}/upper,workdir={over}/work overlay {path}"
            ),
            started: Started {
                start: install::switch_root_line(path, &command),
                over_ssh: Some((rc.destination(), rc.wait)),
                check: Some(install::shell_line(&root.check)?),
                check_wait: root.check_wait(),
            },
        })
    }

    fn prepared(&self) -> [&String; 5] {
        [
            &self.mkdir,
            &self.mount_partition,
            &self.mount_tmpfs,
            &self.mkdir_layers,
            &self.mount_overlay,
        ]
    }
}

/// The entry of the root as the dry run says it; nothing where the plan declares none.
pub(crate) fn root_said(i: &Install) -> Result<Vec<String>, String> {
    let Some(root) = &i.partition_root else {
        return Ok(Vec::new());
    };
    let partition = root.partition.said();
    let lines = RootLines::of(i, root, &partition)?;
    let mut out = vec![format!(
        "enter the root on {partition}: switch-root {} {} (the partition read-only under a {} MiB tmpfs overlay: nothing is written to it)",
        root.path, root.command, root.overlay_size_mib
    )];
    out.extend(
        lines
            .prepared()
            .iter()
            .map(|l| format!("on the device: {l}")),
    );
    out.extend(lines.started.said());
    Ok(out)
}

/// The root on its partition - the one written to slot `written`, or the one of its partlabel - is put together -
/// the partition read-only, a tmpfs over it - and handed over to; its check is run over ssh until it holds or its
/// wait is over.
pub(crate) fn enter(
    i: &Install,
    root: &PartitionRoot,
    written: Option<Slot>,
    d: &mut dyn Device,
    handed_over: &HandedOver,
) -> Result<(), String> {
    let lines = RootLines::of(i, root, &root.partition.on(written)?)?;
    install::held(d, &lines.mkdir, false)?;
    if d.shell(&lines.is_mounted, 10)?.status == 0 {
        return Err(format!(
            "{} is already mounted: a root is entered once",
            root.path
        ));
    }
    for line in &lines.prepared()[1..] {
        install::held(d, line, false)?;
    }
    lines.started.run(d, handed_over)
}

/// The way to the bootloader as the dry run says it.
pub(crate) fn way_back_said(i: &Install, fastboot: &[String]) -> String {
    let wait = i.way_back.wait;
    let then = format!(
        "then wait for `{}` (until status 0, {wait} s)",
        fastboot.join(" ")
    );
    if i.slot_step.contains(&slot::SlotStep::StartAndStay) {
        return "way back once the device was started from {other}: the start hands nothing over (hand_over = false), so nothing is sent to the started image; the device is brought to its bootloader by hand, and nothing is restarted before the slot is set back".to_string();
    }
    let Some(tool) = &i.way_back.to_bootloader else {
        return "way back once the device was started from {other}: no [install.way_back.to_bootloader] is declared, so the device is brought to its bootloader by hand; nothing is restarted before the slot is set back".to_string();
    };
    let ssh = i.root_connection.as_ref().map(|rc| {
        format!(
            "over ssh to {}, {} sent to {} and its sha256 {} checked there, `{}` run",
            rc.destination(),
            tool.file,
            tool.to,
            tool.sha256,
            tool.command,
        )
    });
    let shell = tool.receiver().map(|r| {
        format!(
            "through the started image's own shell, its receiver `{}` listening on port {} and writing {}, {} sent there and its sha256 {} checked on the device, `{}` run",
            r.receive, r.port, tool.to, tool.file, tool.sha256, tool.command,
        )
    });
    let (ways, stops) = match (ssh, shell) {
        (Some(ssh), Some(shell)) => (
            format!("{ssh}; where the root has not taken over or its ssh does not take, {shell}"),
            "neither way takes or",
        ),
        (Some(ssh), None) => (ssh, "the root has not taken over or"),
        (None, Some(shell)) => (shell, "the tool cannot be sent or"),
        (None, None) => (
            "no way to send the tool is declared".into(),
            "the tool cannot be sent or",
        ),
    };
    format!(
        "way back once the device was started from {{other}}: {ways}; {then}; where {stops} the bootloader does not answer nothing is restarted, and the error says the hand step"
    )
}

/// Whether the tool on this host is the one the plan declares, by its sha256; a plan that declares none holds.
/// Asked before anything is written, and again before the tool is sent.
pub(crate) fn tool_is_the_declared_one(i: &Install) -> Result<(), String> {
    let Some(tool) = &i.way_back.to_bootloader else {
        return Ok(());
    };
    let here = image_set::digest::sha256(std::path::Path::new(&tool.file))?;
    if here == tool.sha256 {
        Ok(())
    } else {
        Err(format!(
            "{} is not the declared tool: its sha256 is {here}, the plan says {}",
            tool.file, tool.sha256
        ))
    }
}

/// Where the tool is put and run from: the root that took over, over its ssh, or the started image's own shell,
/// which takes the file through the receiver the plan declares.
enum Way<'a> {
    RootSsh,
    ImageShell(install::Receiver<'a>),
}

impl<'a> Way<'a> {
    /// The ways to the bootloader in the order they are tried: the root's ssh first once the root was handed over to
    /// (and the image's shell if that does not take - a handover that did not happen leaves the image's shell alive,
    /// as `install::send_back` has it), the image's shell alone where the root has not taken over.
    fn tried(
        tool: &'a ToBootloader,
        handed_over: bool,
    ) -> Result<(Way<'a>, Option<Way<'a>>), String> {
        match (handed_over, tool.receiver()) {
            (true, receiver) => Ok((Way::RootSsh, receiver.map(Way::ImageShell))),
            (false, Some(receiver)) => Ok((Way::ImageShell(receiver), None)),
            (false, None) => Err("the root has not taken over, and no receiver (port, receive) is declared for the image's own shell: the tool that reaches the bootloader is sent only over the root's ssh".into()),
        }
    }

    /// One line on the device by this way.
    fn shell(&self, d: &mut dyn Device, line: &str, wait_s: u32) -> Result<install::Shell, String> {
        match self {
            Way::RootSsh => d.root_shell(line, wait_s),
            Way::ImageShell(_) => d.shell(line, wait_s),
        }
    }

    /// The tool sent by this way, its sha256 read back on the device and held to the declared one, made executable
    /// and run. Nothing is run that did not arrive as the declared tool.
    fn tell(&self, tool: &ToBootloader, d: &mut dyn Device) -> Result<(), String> {
        let to = install::path(&tool.to)?;
        let there = match self {
            Way::RootSsh => {
                d.root_send(&tool.file, &tool.to, SEND_S)?;
                let said = self.shell(d, &format!("sha256sum {to}"), LINE_S)?;
                install::digest_in(&said.shown()).unwrap_or_default()
            }
            Way::ImageShell(receiver) => receiver.take(d, &tool.file)?,
        };
        if there != tool.sha256 {
            return Err(format!(
                "the tool on the device read back as {there:?}, not {}: it is not run",
                tool.sha256
            ));
        }
        install::held(d, &format!("chmod +x {to}"), matches!(self, Way::RootSsh))?;
        // the link is cut by the restart it asks for, so an answer lost or a status of ssh's own says nothing; a shell
        // that could not run the tool (126, 127) says so, and the bootloader is not waited for
        if let Ok(said) = self.shell(d, &install::command_line(&tool.command)?, TELL_S) {
            if [126, 127].contains(&said.status) {
                return Err(format!(
                    "`{}` could not be run (status {}): {}",
                    tool.command,
                    said.status,
                    said.shown().trim()
                ));
            }
        }
        Ok(())
    }
}

/// The device, started from the slot written, is brought to its bootloader: the declared tool sent over the root's
/// ssh once the root has taken over (and through the started image's own shell where a receiver is declared and the
/// ssh does not take), through the image's own shell where the root has not taken over - checked by sha256 and run -
/// then the bootloader waited for. Ok with what the report says; Err with why it is not there.
pub(crate) fn reach_bootloader(
    i: &Install,
    d: &mut dyn Device,
    handed_over: bool,
    fastboot: &[String],
) -> Result<String, String> {
    let tool = i
        .way_back
        .to_bootloader
        .as_ref()
        .ok_or(match i.slot_step.contains(&slot::SlotStep::StartAndStay) {
            true => "the plan's start hands nothing over (hand_over = false), so no tool is sent to the started image",
            false => "the plan declares no [install.way_back.to_bootloader]",
        })?;
    let (first, then) = Way::tried(tool, handed_over)?;
    tool_is_the_declared_one(i)?;
    // the second way is tried only where the first ended before the command was run: once it was, the tool is not sent again
    let by = match (first.tell(tool, d), then) {
        (Ok(()), _) => String::new(),
        (Err(why), None) => return Err(why),
        (Err(ssh), Some(shell)) => {
            shell
                .tell(tool, d)
                .map_err(|shell| format!("{ssh}; from the image's shell too: {shell}"))?;
            format!(" (sent through the image's own shell: the root's ssh did not take: {ssh})")
        }
    };
    d.host(fastboot, i.way_back.wait).map_err(|why| {
        format!(
            "`{}` was run and the bootloader did not answer within {} s: {why}",
            tool.command, i.way_back.wait
        )
    })?;
    Ok(format!(
        "the device reached its bootloader by `{}`{by}",
        tool.command
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    // what a kernel said of two partitions, one named and one not: tests/fixtures/slot/SOURCES.md
    const NAMED: &str = include_str!("../tests/fixtures/slot/uevent-partition-named-root.txt");
    const UNNAMED: &str = include_str!("../tests/fixtures/slot/uevent-partition-unnamed.txt");

    /// A folder as /sys/class/block holds them, of the two captured partitions, and what `nodes_line` prints for
    /// `partition` there, run by this host's `sh`.
    fn nodes(tag: &str, partition: &str) -> String {
        let dir = std::env::temp_dir().join(format!("osfact-uevent-{tag}-{}", std::process::id()));
        for (name, uevent) in [("nvme0n1p1", UNNAMED), ("nvme0n1p2", NAMED)] {
            std::fs::create_dir_all(dir.join(name)).unwrap();
            std::fs::write(dir.join(name).join("uevent"), uevent).unwrap();
        }
        let out = std::process::Command::new("sh")
            .args(["-c", &nodes_line(&dir.display().to_string(), partition)])
            .output()
            .expect("sh runs");
        assert!(out.status.success());
        let _ = std::fs::remove_dir_all(dir);
        String::from_utf8_lossy(&out.stdout).into_owned()
    }

    #[test]
    fn a_name_of_no_partition_or_of_two_mounts_nothing_and_leaves_the_shell_alive() {
        let dir = std::env::temp_dir().join(format!("osfact-uevent-two-{}", std::process::id()));
        for name in ["sda1", "sdb1"] {
            std::fs::create_dir_all(dir.join(name)).unwrap();
            std::fs::write(dir.join(name).join("uevent"), NAMED).unwrap();
        }
        let sys = dir.display().to_string();
        for (partition, found) in [("root", "/dev/sda1 /dev/sdb1"), ("system_b", "")] {
            // a `mount` that says it ran: reached, it would be the line's last word
            let line = mount_partition_line(&sys, partition, "/lower");
            let script = format!("mount() {{ echo MOUNTED \"$@\"; }}; {line}; echo \"alive $?\"");
            let out = std::process::Command::new("sh")
                .args(["-c", &script])
                .output()
                .expect("sh runs");
            let said = String::from_utf8_lossy(&out.stdout).replace('\n', " ");
            assert!(!said.contains("MOUNTED"), "{said}");
            assert!(
                said.contains(&format!("names no one block device: {found}")),
                "{said}"
            );
            assert!(said.trim_end().ends_with("alive 1"), "{said}");
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    /// The line run by this host's `sh` with `blockdev` and `mount` that only say they were asked: the node is set
    /// read-only before the mount, and where that fails nothing is mounted. The one change to the line is its `-b`
    /// (is it a block device) made `-n` (is there a word): the node of a captured partition is none on this host.
    #[test]
    fn the_node_is_set_read_only_before_it_is_mounted_and_not_mounted_where_that_fails() {
        let dir = std::env::temp_dir().join(format!("osfact-uevent-ro-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("nvme0n1p2")).unwrap();
        std::fs::write(dir.join("nvme0n1p2/uevent"), NAMED).unwrap();
        let line = mount_partition_line(&dir.display().to_string(), "root", "/lower")
            .replace("[ -b \"$node\" ]", "[ -n \"$node\" ]");
        let run = |blockdev_ends: u8| {
            let script = format!(
                "blockdev() {{ echo BLOCKDEV \"$@\"; return {blockdev_ends}; }}; mount() {{ echo MOUNT \"$@\"; }}; {line}; echo \"alive $?\""
            );
            let out = std::process::Command::new("sh")
                .args(["-c", &script])
                .output()
                .expect("sh runs");
            String::from_utf8_lossy(&out.stdout).into_owned()
        };
        assert_eq!(
            run(0),
            "BLOCKDEV --setro /dev/nvme0n1p2\nMOUNT -t ext4 -o ro,noload /dev/nvme0n1p2 /lower\nalive 0\n"
        );
        assert_eq!(
            run(1),
            "BLOCKDEV --setro /dev/nvme0n1p2\nPARTNAME=root: /dev/nvme0n1p2 could not be set read-only: nothing is mounted\nalive 1\n"
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_partition_is_found_by_the_name_the_kernel_says_and_by_nothing_else() {
        assert_eq!(nodes("named", "root"), "/dev/nvme0n1p2\n");
        // a name no partition has, a name that is only the start of one, and a value of another key
        for other in ["system_b", "roo", "nvme0n1p1"] {
            assert_eq!(nodes("other", other), "", "{other}");
        }
    }
}
