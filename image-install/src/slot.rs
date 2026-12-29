//! The steps of a plan that write to the device (`[[install.slot_step]]`, from a declaration's `[[install.step]]`):
//! an image written to a place of the slot the device is NOT on, and that slot made the one it starts from. The slot
//! it runs from is its way back and is never written: a place is `NAME_{other}` and nothing else parses, and `{other}`
//! is read at the run - twice, by the bootloader and by Android, and the two must agree before anything is written.
//! Every write is read back from the device by sha256 and every activation by the bootloader's own answer: a step
//! is done when the device says so, never when the command that made it ended well. And before anything of an image
//! is sent, the device says how large its partition is: a larger image writes nothing.
//!
//! The ways are the ones a device lab proved by hand first (docs/README.md names its procedures; the dd and its
//! read-back are lpoco-attended's `adb_write_partition`): `android-dd`
//! stages the image on Android and writes it with `dd` as root; `fastboot` flashes it in the bootloader and reads
//! it back from Android; an activation is the bootloader's `set_active`.

use crate::battery;
use crate::install::{basename, image, Device, FromAndroid, HowFar, Image, Install, Shell};
use crate::install_tables;
use serde::{Deserialize, Serialize};
use std::time::Instant;

/// The blocks of one piece a script says it has done, 16 MiB (`partition_write::READ_STALL_WAIT_S` is measured
/// against it).
pub(crate) const PIECE_BLOCKS: u64 = 16 * 1024 * 1024 / BLOCK;
/// The block size of a write and of its read-back: an image is a whole number of these.
pub(crate) const BLOCK: u64 = 4096;
/// Seconds one question to the device (its slot, a restart sent) may take.
const ASK_S: u32 = 15;
/// How an Android sparse image begins: AOSP libsparse, sparse_format.h, `SPARSE_HEADER_MAGIC` 0xed26ff3a, little-endian.
const SPARSE: [u8; 4] = 0xed26_ff3a_u32.to_le_bytes();
/// What adbd says when it will not run as root (a production build), as lpoco-lab reads it.
const NO_ROOT: &str = "cannot run as root";

/// What a device's Android needs said for a write from it; a device's declaration says it once (`[install.android]`).
#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Eq, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(rename = "InstallAndroid")]
pub struct Android {
    /// The folder on the device an image is staged in before it is written (the copy is removed after).
    pub stage: String,
    /// The folder of the device's partitions by name (`/dev/block/by-name`).
    pub by_name: String,
    /// Seconds Android may take to answer adb after a restart.
    pub wait: u32,
    /// Seconds one send of an image may take: `adb push` of the staged copy, or `fastboot flash`. Neither says how
    /// far it is while it runs, so this is a total.
    pub write_wait: u32,
    /// Seconds a script on the device that writes or reads back may take over a further piece of 16 MiB, whatever
    /// else it prints, before it is given up: it has no total, and says each piece it has done. 60 where not said.
    #[serde(
        default = "crate::partition_write::read_stall_wait",
        skip_serializing_if = "crate::partition_write::is_read_stall_wait"
    )]
    #[schemars(extend("default" = crate::partition_write::READ_STALL_WAIT_S))]
    pub stall_wait: u32,
}

/// A place a step writes: a partition of the slot the device is not on, `NAME_{other}`. A place of a named slot, or
/// of no slot, does not parse.
#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Eq)]
#[serde(try_from = "String", into = "String")]
pub struct Place {
    name: String,
}

impl TryFrom<String> for Place {
    type Error = String;

    fn try_from(text: String) -> Result<Place, String> {
        Place::parse(&text)
    }
}

impl From<Place> for String {
    fn from(place: Place) -> String {
        place.said()
    }
}

const OTHER: &str = "{other}";

impl Place {
    pub fn parse(text: &str) -> Result<Place, String> {
        let name = text.strip_suffix("_{other}").unwrap_or_default();
        let plain = !name.is_empty()
            && name
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_');
        if plain {
            Ok(Place { name: name.into() })
        } else {
            Err(format!(
                "the place {text:?} is not NAME_{{other}}: only a partition of the slot the device is not on is written (the slot it runs from is its way back)"
            ))
        }
    }

    /// As the plan and the dry run say it: `system_{other}`.
    pub fn said(&self) -> String {
        format!("{}_{OTHER}", self.name)
    }

    /// The partition's name once the slot is read: `system_a`.
    pub(crate) fn on(&self, other: Slot) -> String {
        format!("{}_{}", self.name, other.letter())
    }
}

/// One of a device's two slots.
#[derive(Deserialize, Serialize, Clone, Copy, Debug, PartialEq, Eq, schemars::JsonSchema)]
#[serde(rename_all = "lowercase")]
#[schemars(rename = "InstallSlotName")]
pub enum Slot {
    A,
    B,
}

impl Slot {
    pub(crate) fn letter(self) -> &'static str {
        match self {
            Slot::A => "a",
            Slot::B => "b",
        }
    }

    fn other(self) -> Slot {
        match self {
            Slot::A => Slot::B,
            Slot::B => Slot::A,
        }
    }

    fn of_letter(letter: &str) -> Option<Slot> {
        match letter {
            "a" => Some(Slot::A),
            "b" => Some(Slot::B),
            _ => None,
        }
    }

    /// The slot in what the bootloader said of `current-slot`, in any of the shapes [`value_of`] reads. Anything
    /// else is a doubt.
    pub fn of_bootloader(text: &str) -> Result<Slot, String> {
        value_of(text, "current-slot")
            .and_then(Slot::of_letter)
            .ok_or_else(|| {
                format!(
                    "the bootloader named no current slot a or b: {:?}",
                    text.trim()
                )
            })
    }

    /// The slot in a suffix as the device's kernel names it: `_a` or `_b`.
    fn of_suffix(text: &str) -> Option<Slot> {
        text.trim().strip_prefix('_').and_then(Slot::of_letter)
    }

    /// The slot in what Android's `getprop ro.boot.slot_suffix` said: `_a` or `_b`. Anything else is a doubt.
    pub fn of_android(text: &str) -> Result<Slot, String> {
        Slot::of_suffix(text).ok_or_else(|| {
            format!(
                "Android's slot suffix is {:?}, neither _a nor _b",
                text.trim()
            )
        })
    }

    /// The slot in what the started image said of the slot it started from (the line `[install.connection]
    /// started_slot` runs): `_a` or `_b`, read as Android's suffix is. Anything else is a doubt.
    pub fn of_started_image(text: &str) -> Result<Slot, String> {
        Slot::of_suffix(text).ok_or_else(|| {
            format!(
                "the started image said {:?}, which names neither _a nor _b",
                text.trim()
            )
        })
    }
}

/// What a bootloader says of a slot it was told to start from, each by its `getvar` name and the word the run says
/// it by: the tries left, whether it gave the slot up, whether a boot from it was confirmed (the names are the
/// A/B bootloader's own: AOSP fastboot's `slot-retry-count`, `slot-unbootable`, `slot-successful`).
const FLAGS: [(&str, &str); 3] = [
    ("slot-retry-count", "retry count"),
    ("slot-unbootable", "unbootable"),
    ("slot-successful", "successful"),
];

/// The value the bootloader named `variable` with, in the first line of `text` that names it: `NAME: VALUE`
/// (fastboot's own form for one variable, on its standard error), `NAME:VALUE` (as a lab keeps it) or
/// `(bootloader) NAME:VALUE` (as `getvar all` says it), spaces around the value not part of it.
fn value_of<'a>(text: &'a str, variable: &str) -> Option<&'a str> {
    text.lines().find_map(|line| {
        let line = line.trim();
        line.strip_prefix("(bootloader) ")
            .unwrap_or(line)
            .strip_prefix(variable)?
            .strip_prefix(':')
            .map(str::trim)
    })
}

/// The value of the flag `name` of `slot` in what the bootloader said. None where no line names it.
pub fn flag_of(text: &str, name: &str, slot: Slot) -> Option<String> {
    value_of(text, &format!("{name}:{}", slot.letter()))
        .filter(|v| !v.is_empty())
        .map(str::to_string)
}

/// How a slot step reaches the device.
#[derive(Deserialize, Serialize, Clone, Copy, Debug, PartialEq, Eq, schemars::JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Way {
    /// From Android, as root: the image staged, then written to the partition by `dd`.
    AndroidDd,
    /// In the bootloader: `fastboot flash`, `fastboot set_active`.
    Fastboot,
}

impl Way {
    fn name(self) -> &'static str {
        match self {
            Way::AndroidDd => "android-dd",
            Way::Fastboot => "fastboot",
        }
    }

    /// Where the device is while the way writes.
    fn at(self) -> At {
        match self {
            Way::AndroidDd => At::Android,
            Way::Fastboot => At::Bootloader,
        }
    }
}

/// One slot step as its file says it: a `write` with its `to`, or an `activate`, by a `via`.
#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Eq, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(rename = "InstallSlotStep")]
pub struct SlotStepText {
    /// The image written: a name of `[[install.image]]`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub write: Option<String>,
    /// The place `write` goes to: `NAME_{other}`, a partition of the slot the device is not on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to: Option<String>,
    /// The slot made the one the device starts from: `{other}`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub activate: Option<String>,
    /// The slot the device is started from, out of its bootloader: `{other}`, after its activation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start: Option<String>,
    /// With `start`, and only `false` says anything: the device is started and nothing is handed over - no lease
    /// kept, no root entered, nothing sent once its image answers. The plan then carries none of a hand-over's
    /// tables and its `after` is "stay".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hand_over: Option<bool>,
    pub via: Way,
}

/// One slot step, read: an image written to a place, the other slot made the one the device starts from, or the
/// device started from it - handed over to (a lease kept, a root entered), or left to itself.
#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Eq)]
#[serde(try_from = "SlotStepText", into = "SlotStepText")]
pub enum SlotStep {
    Write {
        image: String,
        to: Place,
        via: Way,
    },
    Activate,
    Start,
    /// A start with `hand_over = false`: the image's answer is heard and nothing is sent to it.
    StartAndStay,
}

impl TryFrom<SlotStepText> for SlotStep {
    type Error = String;

    fn try_from(t: SlotStepText) -> Result<SlotStep, String> {
        // an activation and a start name the slot just written and are the bootloader's to do
        let of_the_bootloader = |key: &str, slot: String, step: SlotStep| {
            if slot != OTHER {
                Err(format!(
                    "{key} = {slot:?}: only {OTHER}, the slot just written, is activated and started"
                ))
            } else if t.via != Way::Fastboot {
                Err(format!(
                    "{key} via {}: a slot is activated and started by the bootloader (via = \"fastboot\")",
                    t.via.name()
                ))
            } else {
                Ok(step)
            }
        };
        if t.hand_over.is_some() && t.start.is_none() {
            return Err(
                "`hand_over` is a start's (what is handed over is the started image): a write and an activation say none"
                    .into(),
            );
        }
        let start = match t.hand_over {
            Some(false) => SlotStep::StartAndStay,
            _ => SlotStep::Start,
        };
        match (t.write, t.to, t.activate, t.start) {
            (Some(image), Some(to), None, None) if !image.trim().is_empty() => {
                Ok(SlotStep::Write {
                    image,
                    to: Place::parse(&to)?,
                    via: t.via,
                })
            }
            (None, None, Some(slot), None) => {
                of_the_bootloader("activate", slot, SlotStep::Activate)
            }
            (None, None, None, Some(slot)) => of_the_bootloader("start", slot, start),
            _ => Err(
                "a slot step is one `write` with its `to`, one `activate` or one `start` (one of them, not more, not none)"
                    .into(),
            ),
        }
    }
}

impl From<SlotStep> for SlotStepText {
    fn from(s: SlotStep) -> SlotStepText {
        let of_the_bootloader = SlotStepText {
            write: None,
            to: None,
            activate: None,
            start: None,
            hand_over: None,
            via: Way::Fastboot,
        };
        match s {
            SlotStep::Write { image, to, via } => SlotStepText {
                write: Some(image),
                to: Some(to.said()),
                via,
                ..of_the_bootloader
            },
            SlotStep::Activate => SlotStepText {
                activate: Some(OTHER.into()),
                ..of_the_bootloader
            },
            SlotStep::Start => SlotStepText {
                start: Some(OTHER.into()),
                ..of_the_bootloader
            },
            SlotStep::StartAndStay => SlotStepText {
                start: Some(OTHER.into()),
                hand_over: Some(false),
                ..of_the_bootloader
            },
        }
    }
}

impl SlotStep {
    /// As the run and its errors name the step.
    pub fn name(&self) -> String {
        match self {
            SlotStep::Write { image, to, via } => {
                format!("write {image} to {} via {}", to.said(), via.name())
            }
            SlotStep::Activate => format!("activate {OTHER}"),
            SlotStep::Start => format!("start from {OTHER}"),
            SlotStep::StartAndStay => format!("start from {OTHER} with no hand-over"),
        }
    }

    /// Whether the step starts the device from the slot written, handed over to or not.
    pub fn starts(&self) -> bool {
        matches!(self, SlotStep::Start | SlotStep::StartAndStay)
    }
}

/// Whether a plan's slot steps can be carried out: what they need is declared, each image is listed, each place is
/// written once, an activation is the last write's follower (what is written after it would be the running slot's)
/// and a start, where there is one, follows the activation and ends the steps.
pub fn check(i: &Install) -> Result<(), String> {
    if i.slot_step.is_empty() {
        // a root on a partlabel is entered by the image from memory: a plan of its own, without a slot
        let labelled = i
            .partition_root
            .as_ref()
            .filter(|r| r.partition.label().is_some());
        if let Some(root) = labelled {
            crate::slot_start::check_labelled(i, root)?;
        }
        let declared = [
            (
                "[install.connection] started_slot",
                crate::slot_start::started_slot(i).is_some(),
            ),
            ("[install.android]", i.android.is_some()),
            (
                "[install.partition_root]",
                i.partition_root.is_some() && labelled.is_none(),
            ),
            (
                "[install.way_back.to_bootloader]",
                i.way_back.to_bootloader.is_some(),
            ),
            ("[install] target_slot", i.target_slot.is_some()),
            ("[install] kept_slot", i.kept_slot.is_some()),
        ];
        return match declared.iter().find(|(_, is)| *is) {
            Some((key, _)) => Err(format!("{key} belongs to a plan with slot steps")),
            None => Ok(()),
        };
    }
    if let Some(slot) = i.target_slot.filter(|t| i.kept_slot == Some(*t)) {
        return Err(format!(
            "[install] target_slot = \"{0}\" is the kept slot ([install] kept_slot = \"{0}\"): the kept slot is never written",
            slot.letter()
        ));
    }
    let android = i
        .android
        .as_ref()
        .ok_or("slot steps need [install.android] (where an image is staged, the partitions by name, the waits)")?;
    if i.from_android.is_none() {
        return Err("slot steps need [install.from_android] (how the device is told apart in Android and in its bootloader, and moved between them)".into());
    }
    crate::slot_start::check(i)?;
    if i.way_back.back_on.is_none() {
        return Err("slot steps need the way back's back_on (the host command that ends with status 0 once the device is on its known good)".into());
    }
    for (key, v) in [("stage", &android.stage), ("by_name", &android.by_name)] {
        plain_path(v).map_err(|why| format!("[install.android] {key} = {v:?}: {why}"))?;
    }
    if android.wait == 0 || android.write_wait == 0 || android.stall_wait == 0 {
        return Err(
            "[install.android] wait, write_wait and stall_wait are at least 1 second".into(),
        );
    }
    let mut written: Vec<&Place> = Vec::new();
    for (n, s) in i.slot_step.iter().enumerate() {
        let at = format!("slot step {} ({})", n + 1, s.name());
        match s {
            SlotStep::Write { image, to, .. } => {
                let m = i.image.iter().find(|m| &m.name == image).ok_or_else(|| {
                    format!("{at} writes image '{image}', which install.toml does not list")
                })?;
                if m.compression.is_some() {
                    return Err(format!(
                        "{at}: image '{image}' is compressed (a place holds the image's own bytes: its read-back is their sha256)"
                    ));
                }
                // the file's own name is the staged copy's, said to the device's shell
                plain_path(&format!("/{}", basename(&m.file)))
                    .map_err(|why| format!("{at}: the name of file = {:?}: {why}", m.file))?;
                if m.file.starts_with('-') {
                    return Err(format!(
                        "{at}: file = {:?} starts with `-` (adb and fastboot would read an option)",
                        m.file
                    ));
                }
                sha256_word(&m.sha256)
                    .map_err(|why| format!("{at}: sha256 = {:?}: {why}", m.sha256))?;
                if written.contains(&to) {
                    return Err(format!("{at}: {} is written twice", to.said()));
                }
                written.push(to);
            }
            SlotStep::Activate if i.slot_step[n + 1..].iter().any(|after| !after.starts()) => {
                return Err(format!(
                    "{at}: only a start follows an activation (a write after it would go to the slot the device then starts from)"
                ));
            }
            SlotStep::Start | SlotStep::StartAndStay
                if n == 0 || i.slot_step[n - 1] != SlotStep::Activate =>
            {
                return Err(format!(
                    "{at}: a start follows the activation (the device is started from the slot this plan wrote, read back and made active)"
                ));
            }
            SlotStep::Start | SlotStep::StartAndStay if n + 1 != i.slot_step.len() => {
                return Err(format!("{at}: a start is the last slot step"));
            }
            SlotStep::Start | SlotStep::StartAndStay => {}
            SlotStep::Activate if written.is_empty() => {
                return Err(format!(
                    "{at}: nothing is written before it (a slot is made active once this plan wrote and read back what it starts from)"
                ));
            }
            SlotStep::Activate => {}
        }
    }
    Ok(())
}

/// A path or a file name that is one plain word wherever it is said: absolute, of letters, digits and `_ - . /`,
/// with no `..`.
pub(crate) fn plain_path(v: &str) -> Result<(), String> {
    let ok = v.starts_with('/')
        && !v.contains("..")
        && v.chars()
            .all(|c| c.is_ascii_alphanumeric() || "_-./".contains(c));
    if ok {
        Ok(())
    } else {
        Err("it is not an absolute path of letters, digits and _ - . / (it is said to the device's shell as it is)".into())
    }
}

/// A sha256 as `sha256sum` prints it: 64 hex digits, lowercase. It is said to the device's shell as it is.
pub(crate) fn sha256_word(v: &str) -> Result<(), String> {
    let hex = |c: char| c.is_ascii_digit() || ('a'..='f').contains(&c);
    if v.len() == 64 && v.chars().all(hex) {
        Ok(())
    } else {
        Err("it is not a sha256 (64 hex digits, lowercase)".into())
    }
}

/// The host commands the steps are made of, as argv (`{serial}` is the device's serial): one place, read by the dry
/// run and by the run.
pub(crate) mod argv {
    fn words(w: &[&str]) -> Vec<String> {
        w.iter().map(|s| s.to_string()).collect()
    }
    pub fn bootloader_slot() -> Vec<String> {
        words(&["fastboot", "-s", "{serial}", "getvar", "current-slot"])
    }
    pub fn android_slot() -> Vec<String> {
        android_shell("getprop ro.boot.slot_suffix")
    }
    pub fn android_root() -> Vec<String> {
        words(&["adb", "-s", "{serial}", "root"])
    }
    pub fn android_waited_for() -> Vec<String> {
        words(&["adb", "-s", "{serial}", "wait-for-device"])
    }
    pub fn android_shell(line: &str) -> Vec<String> {
        words(&["adb", "-s", "{serial}", "shell", line])
    }
    pub fn android_size(node: &str) -> Vec<String> {
        android_shell(&format!("blockdev --getsize64 {node}"))
    }
    pub fn bootloader_size(partition: &str) -> Vec<String> {
        words(&[
            "fastboot",
            "-s",
            "{serial}",
            "getvar",
            &format!("partition-size:{partition}"),
        ])
    }
    pub fn stage(file: &str, staged: &str) -> Vec<String> {
        words(&["adb", "-s", "{serial}", "push", file, staged])
    }
    pub fn flash(partition: &str, file: &str) -> Vec<String> {
        words(&["fastboot", "-s", "{serial}", "flash", partition, file])
    }
    pub fn set_active(slot: &str) -> Vec<String> {
        words(&["fastboot", "-s", "{serial}", "set_active", slot])
    }
    pub fn slot_flag(name: &str, slot: &str) -> Vec<String> {
        words(&[
            "fastboot",
            "-s",
            "{serial}",
            "getvar",
            &format!("{name}:{slot}"),
        ])
    }
    pub fn leave_bootloader() -> Vec<String> {
        words(&["fastboot", "-s", "{serial}", "reboot"])
    }
}

/// `dd` over the first `blocks` blocks in pieces of `PIECE_BLOCKS`, each said once done on descriptor 3: the script's
/// own output, whatever a pipe takes of the line's. `dd` takes the piece's first block as `${p%:*}` and its count as
/// `${p#*:}`, counted here: Android's shell counts in 32 bits, and a system partition is past 2 GiB.
fn piecewise(blocks: u64, dd: &str) -> String {
    let pieces: Vec<String> = (0..blocks.div_ceil(PIECE_BLOCKS))
        .map(|n| {
            let first = n * PIECE_BLOCKS;
            format!("{first}:{}", PIECE_BLOCKS.min(blocks - first))
        })
        .collect();
    format!(
        "for p in {}; do {dd}; echo PIECE >&3; done",
        pieces.join(" ")
    )
}

/// The line that prints the sha256 of `source`'s first `blocks` blocks.
fn sum_of(source: &str, blocks: u64) -> String {
    let dd = format!("dd if={source} bs={BLOCK} skip=${{p%:*}} count=${{p#*:}} 2>/dev/null");
    format!("{} | sha256sum | cut -d' ' -f1", piecewise(blocks, &dd))
}

/// The root script of a write: it refuses a staged copy that is not the image's length or sha256 before it writes,
/// writes, and prints the sha256 of what the partition now holds over the image's length - its last line
/// (lpoco-attended's `write_script`, proven on a phone by its lab, here in pieces).
pub(crate) fn write_script(node: &str, staged: &str, sha256: &str, blocks: u64) -> String {
    let bytes = blocks * BLOCK;
    let staged_sum = sum_of(staged, blocks);
    let write = piecewise(
        blocks,
        &format!(
            "dd if={staged} of={node} bs={BLOCK} skip=${{p%:*}} seek=${{p%:*}} count=${{p#*:}} conv=fsync,notrunc 2>/dev/null"
        ),
    );
    let node_sum = sum_of(node, blocks);
    // `$size` bare: a `wc` that pads its count still compares equal
    format!(
        "set -e; exec 3>&1; \
         size=$(wc -c < {staged}); \
         [ $size = {bytes} ] || {{ echo \"the staged image is $size bytes, not the image's {bytes}\" >&2; exit 1; }}; \
         [ \"$({staged_sum})\" = {sha256} ] || {{ echo \"the staged image is not the image's sha256\" >&2; exit 1; }}; \
         [ -e {node} ] || {{ echo \"no partition node {node}\" >&2; exit 1; }}; \
         {write}; \
         blockdev --flushbufs {node} 2>/dev/null || true; \
         {node_sum}"
    )
}

/// The root script of a read-back alone: the sha256 of the partition's first `blocks` blocks, its last line.
pub(crate) fn read_back_script(node: &str, blocks: u64) -> String {
    let node_sum = sum_of(node, blocks);
    format!(
        "set -e; exec 3>&1; [ -e {node} ] || {{ echo \"no partition node {node}\" >&2; exit 1; }}; \
         {node_sum}"
    )
}

/// The sum a write or a read-back said: its last line.
pub(crate) fn sum_said(said: &str) -> &str {
    said.lines().last().unwrap_or("").trim()
}

/// A host command's text when it ended with status 0, or what it said when it did not. The text is kept, so it is
/// the bytes' own or the command fails: a byte that is none is never made one.
pub(crate) fn asked(
    device: &mut dyn Device,
    argv: &[String],
    limit_s: u32,
) -> Result<String, String> {
    let said = device.said(argv, limit_s)?;
    ended_well(argv, said)
}

fn ended_well(argv: &[String], said: Shell) -> Result<String, String> {
    if said.status == 0 {
        said.kept()
            .map_err(|why| format!("`{}` {why}", argv.join(" ")))
    } else {
        Err(format!(
            "`{}` ended with status {}: {}",
            argv.join(" "),
            said.status,
            said.shown().trim()
        ))
    }
}

/// Android answering (`probe`, within `wait` seconds) with adbd as root: the one way a partition is reached from it.
pub(crate) fn root_in_android(
    from: &FromAndroid,
    wait: u32,
    device: &mut dyn Device,
) -> Result<(), String> {
    match from.probe_wait {
        Some(try_s) => device.host_tries(&from.probe, wait, try_s),
        None => device.host(&from.probe, wait),
    }
    .map_err(|e| {
        format!(
            "the plan's probe (`{}`) did not answer with status 0 within {wait} s: {e}",
            from.probe.join(" ")
        )
    })?;
    // adbd restarts as root and is waited for (lpoco-lab's adb_root does the same); one that is root already
    // says so and stays, and one that will not be root says so with status 0
    let said = asked(device, &argv::android_root(), ASK_S)?;
    if said.contains(NO_ROOT) {
        return Err(format!("adb root was refused: {}", said.trim()));
    }
    asked(device, &argv::android_waited_for(), wait)?;
    let user = asked(device, &argv::android_shell("id -u"), ASK_S)?;
    if user.trim() != "0" {
        return Err(format!(
            "Android's shell is user {:?}, not root (0): a partition is read and written as root",
            user.trim()
        ));
    }
    Ok(())
}

/// The slot steps as the dry run says them: each step, then its read-back; the slot's reading first and what the
/// way back does about a start and an activation last. Nothing is asked of the device and no image is read.
pub fn said(i: &Install) -> Result<Vec<String>, String> {
    let Some(android) = &i.android else {
        return Ok(Vec::new());
    };
    let serial = format!("${}", i.serial_env);
    let say = |argv: Vec<String>| argv.join(" ").replace("{serial}", &serial);
    let target = i.target_slot.map_or(String::new(), |t| {
        format!(
            "; the plan's target is slot {}: refused where the device runs from it",
            t.letter()
        )
    });
    let kept = i.kept_slot.map_or(String::new(), |k| {
        format!("; slot {} is kept: refused where {OTHER} is it", k.letter())
    });
    let mut out = vec![
        format!(
            "read the slot the device runs from: `{}` in the bootloader and `{}` in Android must name the same slot; {OTHER} is the other one, and nothing is written before the two agree{target}{kept}",
            say(argv::bootloader_slot()),
            say(argv::android_slot()),
        ),
        "before the first write every image is held to its partition's size, as the device says it where the step writes: one that does not fit writes nothing".into(),
    ];
    for s in &i.slot_step {
        match s {
            SlotStep::Write {
                image: name,
                to,
                via,
            } => {
                let m = image(i, name);
                let node = format!("{}/{}", android.by_name, to.said());
                match via {
                    Way::AndroidDd => {
                        let staged = format!("{}/{}", android.stage, basename(&m.file));
                        out.push(format!(
                            "write {name} to {} (android-dd): in Android as root, once `{}` says a size no smaller than the image's (else this step writes nothing), `{}`, then the staged copy written by dd to {node}, 16 MiB at a time",
                            to.said(),
                            say(argv::android_size(&node)),
                            say(argv::stage(&m.file, &staged)),
                        ));
                        out.push(format!(
                            "read back: the same script reads {node} over the image's length, and its sha256 is {} or the step fails; the staged copy is removed",
                            m.sha256
                        ));
                    }
                    Way::Fastboot => {
                        out.push(format!(
                            "write {name} to {} (fastboot): in the bootloader, once `{}` says a size no smaller than the image's (else this step writes nothing), `{}`",
                            to.said(),
                            say(argv::bootloader_size(&to.said())),
                            say(argv::flash(&to.said(), &m.file)),
                        ));
                        out.push(format!(
                            "read back: the device is taken to Android (`{}`), where {node} is read as root over the image's length, and its sha256 is {} or the step fails",
                            say(argv::leave_bootloader()),
                            m.sha256
                        ));
                    }
                }
            }
            SlotStep::Activate => {
                out.push(format!(
                    "activate {OTHER} (fastboot): in the bootloader, `{}`",
                    say(argv::set_active(OTHER)),
                ));
                out.push(format!(
                    "read back: `{}` names {OTHER} or the step fails",
                    say(argv::bootloader_slot()),
                ));
                let asked: Vec<String> = FLAGS
                    .iter()
                    .map(|(name, _)| format!("`{}`", say(argv::slot_flag(name, OTHER))))
                    .collect();
                out.push(format!(
                    "the tries the bootloader gives {OTHER}, said and never judged: {} (what it does not name is said not known)",
                    asked.join(", "),
                ));
            }
            SlotStep::Start | SlotStep::StartAndStay => {
                let c = i.connection.as_ref().expect("check holds");
                out.push(format!(
                    "{} (fastboot): in the bootloader, once `{}` names {OTHER}, `{}`",
                    s.name(),
                    say(argv::bootloader_slot()),
                    say(argv::leave_bootloader()),
                ));
                out.push(format!(
                    "wait for the connection {}:{} ({} s): the image of the slot written answers there",
                    c.address, c.shell_port, c.wait
                ));
                if *s == SlotStep::StartAndStay {
                    out.push(
                        "no hand-over (hand_over = false): no lease is kept, no root is entered and nothing is sent to the started image; it is left to itself"
                            .into(),
                    );
                    continue;
                }
                if let Some(l) = &i.lease {
                    out.push(format!(
                        "the lease {}: {}",
                        l.path,
                        l.said(c, i.root_connection.as_ref())?
                    ));
                }
                out.push(crate::slot_start::started_slot_said(i)?);
                out.extend(crate::slot_start::root_said(i)?);
            }
        }
    }
    if i.slot_step.iter().any(SlotStep::starts) {
        let fastboot = &i.from_android.as_ref().expect("check holds").fastboot;
        out.push(crate::slot_start::way_back_said(i, fastboot).replace("{serial}", &serial));
    }
    if i.slot_step.contains(&SlotStep::Activate) {
        out.push(format!(
            "way back once an activation was sent: in the bootloader, `{}`, read back by `{}`, before the restart below",
            say(argv::set_active("THE-SLOT-IT-RAN-FROM")),
            say(argv::bootloader_slot()),
        ));
    }
    Ok(out)
}

/// Where the device is, as the run last left it.
#[derive(Clone, Copy, PartialEq, Eq)]
enum At {
    Bootloader,
    Android,
}

/// What the way back has to undo and where it starts from, kept while the slot steps run.
pub struct Stand {
    at: Option<At>,
    /// The slot the device ran from at the start, once read.
    ran_from: Option<Slot>,
    /// Once `set_active` was sent (whether or not its answer came): the slot the way back makes active again.
    set_back_to: Option<Slot>,
    /// Once the start from the slot written was sent (whether or not its image answered): the way back first
    /// brings the device to its bootloader.
    started: bool,
    /// Each partition a write was sent to, and whether it was read back as the image.
    sent: Vec<(String, bool)>,
}

impl Stand {
    pub fn new() -> Stand {
        Stand {
            at: None,
            ran_from: None,
            set_back_to: None,
            started: false,
            sent: Vec::new(),
        }
    }

    /// Whether the device is known to be out of its bootloader (a restart sent there would fail).
    pub fn in_android(&self) -> bool {
        self.at == Some(At::Android)
    }

    /// Whether the plan's last slot step left the other slot the active one.
    pub fn activated(&self) -> bool {
        self.set_back_to.is_some()
    }

    /// Whether the device was sent out of its bootloader to start from the slot written.
    pub fn started(&self) -> bool {
        self.started
    }

    /// The slot the plan writes, once the slot the device runs from is read.
    pub fn written(&self) -> Option<Slot> {
        self.ran_from.map(Slot::other)
    }

    /// What the run wrote of the plan's writes, said with the error of a step: a later one that was refused leaves
    /// the earlier ones written, and whoever reads it must know which partition holds what. Asked before the way
    /// back, which undoes the activation.
    pub fn said_written(&self, i: &Install) -> String {
        let Some(slot) = self.written() else {
            return "written by this run: nothing".into();
        };
        let places: Vec<String> = i
            .slot_step
            .iter()
            .filter_map(|s| {
                let SlotStep::Write { to, .. } = s else {
                    return None;
                };
                let partition = to.on(slot);
                let holds = match self.sent.iter().find(|(name, _)| *name == partition) {
                    None => "as before",
                    Some((_, true)) => "new",
                    Some((_, false)) => {
                        "not known (its write was sent and not read back as the image)"
                    }
                };
                Some(format!("{partition} {holds}"))
            })
            .collect();
        let activation = match self.set_back_to {
            Some(ran_from) => format!("set_active {} was sent", ran_from.other().letter()),
            None => "nothing activated".into(),
        };
        format!("written by this run: {}; {activation}", places.join(", "))
    }
}

impl Default for Stand {
    fn default() -> Stand {
        Stand::new()
    }
}

/// The run of a plan's slot steps on one device: its declared values and where the device stands.
pub struct Run<'a> {
    install: &'a Install,
    android: &'a Android,
    from_android: &'a FromAndroid,
    device: &'a mut dyn Device,
    stand: &'a mut Stand,
    /// Whether the images flashed in the bootloader fit, asked while the device was there for its slot.
    flashed_fit: Result<(), String>,
}

impl<'a> Run<'a> {
    pub fn of(install: &'a Install, device: &'a mut dyn Device, stand: &'a mut Stand) -> Run<'a> {
        Run {
            android: install.android.as_ref().expect("check holds"),
            from_android: install.from_android.as_ref().expect("check holds"),
            install,
            device,
            stand,
            flashed_fit: Ok(()),
        }
    }

    fn ask(&mut self, argv: &[String], limit_s: u32) -> Result<String, String> {
        asked(self.device, argv, limit_s)
    }

    /// `ask` of a root script in Android that says each of its `pieces` pieces as it is done (`piecewise`): no total,
    /// given up once it finishes no further one for `stall_wait`. The operator is told how far `what` is meanwhile.
    fn ask_script(
        &mut self,
        script: &str,
        what: &str,
        pieces: u64,
        told: &mut dyn FnMut(&str),
    ) -> Result<String, String> {
        let still = self.android.stall_wait;
        let argv = argv::android_shell(script);
        let mut far = HowFar::of(what, pieces, Instant::now());
        let said = self
            .device
            .said_moving(&argv, still, &mut |done| {
                if let Some(words) = far.heard(done, Instant::now()) {
                    told(&words);
                }
            })
            .map_err(|why| {
                self.cut_by_limit(
                    why,
                    &format!(
                        "its limit: `[install.android] stall_wait` = {still} s without a further piece of 16 MiB, of {pieces}; the script has no total"
                    ),
                )
            })?;
        ended_well(&argv, said)
    }

    /// `ask` of a send of an image, which says nothing of how far it is while it runs: one total.
    fn ask_send(&mut self, argv: &[String]) -> Result<String, String> {
        let total = self.android.write_wait;
        self.ask(argv, total).map_err(|why| {
            self.cut_by_limit(
                why,
                &format!("its limit: `[install.android] write_wait` = {total} s, one send's total"),
            )
        })
    }

    /// What a command that was not heard failed with, naming `limit` only where that limit is what cut it: a
    /// connection that closed or a phone that left is not blamed on one.
    fn cut_by_limit(&self, why: String, limit: &str) -> String {
        match self.device.timed_out() {
            true => format!("{why} ({limit})"),
            false => why,
        }
    }

    /// The bootloader, for what the plan does there: a device that comes to it is held to its battery floor before
    /// anything else (`crate::battery`), and `told` hears what a plan that goes on says of it.
    fn reach_bootloader(&mut self, told: &mut dyn FnMut(&str)) -> Result<(), String> {
        if self.stand.at != Some(At::Bootloader) {
            self.enter_bootloader()?;
            battery::hold(self.install.battery.as_ref(), self.device, told)?;
        }
        Ok(())
    }
    /// The bootloader with nothing asked of the battery: the way back's, which a floor must not stop.
    fn enter_bootloader(&mut self) -> Result<(), String> {
        crate::install::reach_fastboot(self.from_android, self.device)?;
        self.stand.at = Some(At::Bootloader);
        Ok(())
    }

    /// The device in Android with adbd as root: left there if it is, else sent out of its bootloader and waited for.
    fn reach_android(&mut self) -> Result<(), String> {
        if self.stand.at == Some(At::Android) {
            return Ok(());
        }
        if self.stand.at == Some(At::Bootloader) {
            self.ask(&argv::leave_bootloader(), ASK_S)?;
        }
        self.stand.at = None;
        root_in_android(self.from_android, self.android.wait, self.device)?;
        self.stand.at = Some(At::Android);
        Ok(())
    }

    fn bootloader_slot(&mut self, told: &mut dyn FnMut(&str)) -> Result<Slot, String> {
        self.reach_bootloader(told)?;
        Slot::of_bootloader(&self.ask(&argv::bootloader_slot(), ASK_S)?)
    }

    fn android_slot(&mut self) -> Result<Slot, String> {
        self.reach_android()?;
        Slot::of_android(&self.ask(&argv::android_slot(), ASK_S)?)
    }

    /// The slot the device runs from, read by its bootloader and by Android: the two must agree, and the plan's
    /// target and the kept slot must allow the other one to be written.
    pub fn read_the_slot(&mut self, told: &mut dyn FnMut(&str)) -> Result<Slot, String> {
        let bootloader = self.bootloader_slot(told)?;
        // asked now, while the device is in its bootloader, so that it makes no trip there of its own for it;
        // judged by `every_image_fits`, once the slot is agreed
        self.flashed_fit = self.images_fit(Way::Fastboot, bootloader.other());
        let android = self.android_slot()?;
        if bootloader != android {
            return Err(format!(
                "the bootloader says the device is on slot {} and Android says {}: nothing is written while they disagree",
                bootloader.letter(),
                android.letter()
            ));
        }
        may_write(target_of(self.install)?, bootloader, self.install.kept_slot)?;
        self.stand.ran_from = Some(bootloader);
        Ok(bootloader)
    }

    /// Asked before the first write: the image of every write is the plan's and fits its partition, so that one
    /// that does not leaves the places of the earlier steps unwritten too. Each step asks again where it runs.
    pub fn every_image_fits(&mut self) -> Result<(), String> {
        std::mem::replace(&mut self.flashed_fit, Ok(()))?;
        let written = self
            .stand
            .written()
            .ok_or("the slot the device runs from was not read: nothing is written")?;
        self.images_fit(Way::AndroidDd, written)
    }

    /// The writes by `via`, each image held to its partition of `slot`; the device is where `via` writes.
    fn images_fit(&mut self, via: Way, slot: Slot) -> Result<(), String> {
        let install = self.install;
        for (n, s) in install.slot_step.iter().enumerate() {
            let SlotStep::Write {
                image: name,
                to,
                via: by,
            } = s
            else {
                continue;
            };
            if *by != via {
                continue;
            }
            let m = image(install, name);
            let partition = to.on(slot);
            let node = format!("{}/{partition}", self.android.by_name);
            whole_blocks(m, via)
                .and_then(|blocks| {
                    let room = self.room(via, &partition, &node)?;
                    fits(&m.file, blocks * BLOCK, &partition, room)
                })
                .map_err(|why| format!("slot step {} ({}): {why}", n + 1, s.name()))?;
        }
        Ok(())
    }

    /// What the bootloader says of `slot`'s tries, asked once its activation was read back: said as it names
    /// them and never judged (how many tries a `set_active` gives is the device's own, and its lab's to hold). A flag
    /// the bootloader does not name is not known, and the activation holds all the same.
    fn flags_said(&mut self, slot: Slot) -> String {
        let said: Vec<String> = FLAGS
            .iter()
            .map(|(name, word)| {
                let value = self
                    .ask(&argv::slot_flag(name, slot.letter()), ASK_S)
                    .ok()
                    .and_then(|text| flag_of(&text, name, slot));
                format!("{word} {}", value.as_deref().unwrap_or("not known"))
            })
            .collect();
        format!(
            "slot {} after set_active: {}",
            slot.letter(),
            said.join(", ")
        )
    }

    /// The bytes `partition` holds, as the device says where the step writes: the block device's own size in
    /// Android, `partition-size` in the bootloader. A size not said refuses: nothing is written unmeasured.
    fn room(&mut self, via: Way, partition: &str, node: &str) -> Result<u64, String> {
        let room = match via {
            Way::AndroidDd => self
                .ask(&argv::android_size(node), ASK_S)
                .and_then(|said| size_of_android(&said)),
            Way::Fastboot => self
                .ask(&argv::bootloader_size(partition), ASK_S)
                .and_then(|said| size_of_bootloader(&said, partition)),
        };
        room.map_err(|why| {
            format!("the size of {partition} was not said, so nothing is written to it: {why}")
        })
    }

    /// One slot step, carried out and read back; Ok with what the device said that the run says on (a slot's
    /// flags after its activation). The slot read at the start is read again where the step runs, and a device
    /// found on another slot is not written.
    pub fn step(
        &mut self,
        s: &SlotStep,
        told: &mut dyn FnMut(&str),
    ) -> Result<Option<String>, String> {
        let ran_from = self
            .stand
            .ran_from
            .ok_or("the slot the device runs from was not read: nothing is written")?;
        match s {
            SlotStep::Write {
                image: name,
                to,
                via,
            } => {
                let m = image(self.install, name);
                let blocks = whole_blocks(m, *via)?;

                let partition = to.on(ran_from.other());
                let node = format!("{}/{partition}", self.android.by_name);
                self.still_on(ran_from, via.at(), told)?;
                // asked before anything of the image is sent: one that does not fit writes nothing
                let room = self.room(*via, &partition, &node)?;
                fits(&m.file, blocks * BLOCK, &partition, room)?;
                let read_back = match via {
                    Way::AndroidDd => {
                        let staged = format!("{}/{}", self.android.stage, basename(&m.file));
                        let wrote = self.ask_send(&argv::stage(&m.file, &staged)).and_then(|_| {
                            // noted before it is sent: a write whose answer is lost may have written
                            self.stand.sent.push((partition.clone(), false));
                            // the staged copy summed, the partition written, then summed
                            let script = write_script(&node, &staged, &m.sha256, blocks);
                            let pieces = 3 * blocks.div_ceil(PIECE_BLOCKS);
                            self.ask_script(&script, &format!("write of {partition}"), pieces, told)
                        });

                        // the copy is taken off whether or not it was whole and the write held
                        let removed =
                            self.ask(&argv::android_shell(&format!("rm -f {staged}")), ASK_S);
                        let wrote = wrote?;
                        removed.map_err(|e| {
                            format!("the staged copy {staged} was not removed: {e}")
                        })?;
                        wrote
                    }
                    Way::Fastboot => {
                        // fastboot opens the file itself: one packed again since it was read is not flashed
                        whole_blocks(m, *via)?;
                        self.stand.sent.push((partition.clone(), false));
                        self.ask_send(&argv::flash(&partition, &m.file))?;
                        self.reach_android()?;
                        self.ask_script(
                            &read_back_script(&node, blocks),
                            &format!("read-back of {partition}"),
                            blocks.div_ceil(PIECE_BLOCKS),
                            told,
                        )?
                    }
                };
                let there = sum_said(&read_back);
                if there == m.sha256 {
                    if let Some((_, read)) = self.stand.sent.last_mut() {
                        *read = true;
                    }
                    Ok(None)
                } else {
                    Err(format!(
                        "{partition} read back as {there:?}, not the image's {}",
                        m.sha256
                    ))
                }
            }
            SlotStep::Activate => {
                self.still_on(ran_from, At::Bootloader, told)?;
                let other = ran_from.other();
                // noted before it is sent: a send whose answer is lost may still have switched the slot
                self.stand.set_back_to = Some(ran_from);
                self.ask(&argv::set_active(other.letter()), ASK_S)?;
                let now = self.bootloader_slot(told)?;
                if now == other {
                    Ok(Some(self.flags_said(other)))
                } else {
                    Err(format!(
                        "after set_active {} the bootloader's current slot is {}",
                        other.letter(),
                        now.letter()
                    ))
                }
            }
            SlotStep::Start | SlotStep::StartAndStay => {
                let other = ran_from.other();
                let now = self.bootloader_slot(told)?;
                if now != other {
                    return Err(format!(
                        "the bootloader's current slot is {}, not the slot written ({}): nothing is started",
                        now.letter(),
                        other.letter()
                    ));
                }
                let c = self.install.connection.as_ref().expect("check holds");
                // noted before it is sent: a send whose answer is lost may still have started the slot
                self.stand.started = true;
                self.stand.at = None;
                self.ask(&argv::leave_bootloader(), ASK_S)?;
                self.device.connect(c.wait).map_err(|e| {
                    format!(
                        "the image of slot {} did not answer at {}:{}: {e}",
                        other.letter(),
                        c.address,
                        c.shell_port
                    )
                })?;
                Ok(None)
            }
        }
    }

    /// The device, where the step runs, is still on the slot read at the start.
    fn still_on(
        &mut self,
        ran_from: Slot,
        at: At,
        told: &mut dyn FnMut(&str),
    ) -> Result<(), String> {
        let now = match at {
            At::Bootloader => self.bootloader_slot(told)?,
            At::Android => self.android_slot()?,
        };
        if now == ran_from {
            Ok(())
        } else {
            Err(format!(
                "the device is on slot {} and was on {} at the start: this step writes nothing",
                now.letter(),
                ran_from.letter()
            ))
        }
    }

    /// The way back's part that is the slot's: once an activation was sent, the slot the device ran from is made
    /// the active one again and read back. Ok with what the report says; Err with what a person does by hand.
    pub fn slot_back(&mut self) -> Result<Option<String>, String> {
        let Some(ran_from) = self.stand.set_back_to else {
            return Ok(None);
        };
        let by_hand = |why: String| {
            format!(
                "the slot was NOT set back ({why}); by hand, in the bootloader: fastboot set_active {} && fastboot reboot",
                ran_from.letter()
            )
        };
        // wherever a failed step left it
        self.stand.at = None;
        // the way back is in the bootloader already where it reads the slot: nothing is asked of the battery
        let told = &mut |_: &str| {};
        let now = self
            .enter_bootloader()
            .and_then(|()| self.bootloader_slot(told))
            .and_then(|now| match now == ran_from {
                true => Ok(now),
                false => {
                    self.ask(&argv::set_active(ran_from.letter()), ASK_S)?;
                    self.bootloader_slot(told)
                }
            })
            .map_err(by_hand)?;
        if now != ran_from {
            return Err(by_hand(format!(
                "after set_active {} the bootloader's current slot is {}",
                ran_from.letter(),
                now.letter()
            )));
        }
        self.stand.set_back_to = None;
        Ok(Some(format!(
            "slot {} is the active one again (read back from the bootloader)",
            ran_from.letter()
        )))
    }
}

/// The slot a plan of slot steps writes, which it names or is not run: a plan that names none writes whichever slot
/// the device does not run from, a second run over what the first left to fall back on. A kept slot alone leaves
/// that choice to the device too.
pub fn target_of(i: &Install) -> Result<Slot, String> {
    i.target_slot.ok_or_else(|| "this plan of slot steps names no target_slot, so it would write whichever slot the device does not run from: a lab declares in its declaration `[install] target_slot` (the slot the plan writes; `[procedures.promote] kept_slot`, the slot never written, does not say it) and makes the plan again".into())
}

/// Why a run refuses this plan for its target before the device is asked anything, so that a dry run and `check`
/// refuse it too. A plan without slot steps names no target.
pub fn names_its_target(i: &Install) -> Result<(), String> {
    if i.slot_step.is_empty() {
        return Ok(());
    }
    target_of(i).map(drop)
}

/// Whether the plan may write the other slot of a device that runs from `from`: never where the plan's target is
/// the slot it runs from, and never the kept slot.
fn may_write(target: Slot, from: Slot, kept: Option<Slot>) -> Result<(), String> {
    let to = from.other();
    let why = match (target == from, kept == Some(to)) {
        (true, _) => "the slot the device runs from is never written".into(),
        (false, true) => format!("it would write slot {}, the kept slot", to.letter()),
        (false, false) => return Ok(()),
    };
    let kept = kept.map_or("not declared", Slot::letter);
    Err(format!(
        "the plan's target is slot {}, the device runs from slot {}, the kept slot is {kept}: {why}, so nothing is written",
        target.letter(),
        from.letter()
    ))
}

/// Whether a plan of slot steps holds the slot rules its declaration declares now. The plan carries them to hold
/// where no declaration is read; where one is, a plan changed by hand does not drop or move them.
pub(crate) fn is_as_declared(plan: &Install, declaration: &str) -> Result<(), String> {
    if plan.slot_step.is_empty() {
        return Ok(());
    }
    let declared = install_tables::check(declaration)?;
    let rules = (
        declared.install.as_ref().and_then(|i| i.target_slot),
        declared.kept_slot(),
    );
    if (plan.target_slot, plan.kept_slot) == rules {
        return Ok(());
    }
    let said = |slot: Option<Slot>| slot.map_or("none", Slot::letter);
    Err(format!(
        "the plan's target_slot and kept_slot are {} and {}, the declaration's are {} and {}",
        said(plan.target_slot),
        said(plan.kept_slot),
        said(rules.0),
        said(rules.1)
    ))
}

/// The image's length in blocks: the file on this host is the plan's image (its sha256), a whole number of blocks
/// and no Android sparse image, which neither way writes as it is.
fn whole_blocks(m: &Image, via: Way) -> Result<u64, String> {
    let file = std::path::Path::new(&m.file);
    let here = image_set::digest::sha256(file)?;
    if here != m.sha256 {
        return Err(format!(
            "{} is not the plan's image: its sha256 is {here}, the plan says {}",
            m.file, m.sha256
        ));
    }
    let size = std::fs::metadata(file)
        .map_err(|e| format!("{}: {e}", m.file))?
        .len();
    if size == 0 || size % BLOCK != 0 {
        return Err(format!(
            "{} is {size} bytes, not whole {BLOCK}-byte blocks: it is not written",
            m.file
        ));
    }
    let mut first = [0; 4];
    std::fs::File::open(file)
        .and_then(|mut f| std::io::Read::read_exact(&mut f, &mut first))
        .map_err(|e| format!("{}: {e}", m.file))?;
    if first == SPARSE {
        let would = match via {
            Way::Fastboot => {
                "`fastboot flash` writes what it expands to, which the file's size does not measure"
            }
            Way::AndroidDd => {
                "`dd` would write the sparse file's own bytes, not the image it stands for"
            }
        };
        return Err(format!(
            "{} is an Android sparse image: {would}, so it is not written",
            m.file
        ));
    }
    Ok(size / BLOCK)
}

/// The size in what Android's `blockdev --getsize64` said: the bytes, and nothing else.
fn size_of_android(text: &str) -> Result<u64, String> {
    text.trim()
        .parse()
        .map_err(|_| format!("Android said {:?}, which is no size", text.trim()))
}

/// The size in what the bootloader said of `partition-size:NAME`: hexadecimal, `0x` first, in any of the shapes
/// [`value_of`] reads (a bootloader pads it with spaces). Anything else is a doubt.
fn size_of_bootloader(text: &str, partition: &str) -> Result<u64, String> {
    value_of(text, &format!("partition-size:{partition}"))
        .and_then(|v| v.strip_prefix("0x"))
        // digits alone: the parser would take a sign
        .filter(|hex| hex.bytes().all(|b| b.is_ascii_hexdigit()))
        .and_then(|hex| u64::from_str_radix(hex, 16).ok())
        .ok_or_else(|| {
            format!(
                "the bootloader named no size of {partition}: {:?}",
                text.trim()
            )
        })
}

/// Whether an image of `bytes` goes into `partition`, which holds `room`: one as large as the partition does.
/// Asked of both ways of writing, so both refuse alike.
fn fits(file: &str, bytes: u64, partition: &str, room: u64) -> Result<(), String> {
    if bytes <= room {
        return Ok(());
    }
    Err(format!(
        "{file} is {bytes} bytes, larger than the partition {partition} ({room} bytes, as the device says): nothing is written to it"
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZE_OF_SYSTEM_A: &str =
        include_str!("../tests/fixtures/slot/fastboot-partition-size-system-a.txt");
    const SIZE_NOT_REPORTED: &str =
        include_str!("../tests/fixtures/slot/fastboot-partition-size-unknown.txt");

    /// Walleye's own lines as its bootloader says them in `getvar all` (tests/fixtures/slot/SOURCES.md).
    const GETVAR_ALL_ON_B: &str =
        include_str!("../tests/fixtures/slot/fastboot-getvar-all-on-b-slot-lines.txt");

    #[test]
    fn the_slot_and_the_sizes_are_read_in_the_bootloaders_own_shape() {
        assert_eq!(Slot::of_bootloader(GETVAR_ALL_ON_B), Ok(Slot::B));
        for (partition, size) in [
            ("boot_a", 0x200_0000),
            ("boot_b", 0x200_0000),
            ("system_a", 0xA000_0000),
            ("system_b", 0xA000_0000),
        ] {
            assert_eq!(
                size_of_bootloader(GETVAR_ALL_ON_B, partition),
                Ok(size),
                "{partition}"
            );
        }
        assert!(size_of_bootloader(GETVAR_ALL_ON_B, "vendor_a").is_err());
        assert_eq!(
            flag_of(GETVAR_ALL_ON_B, "slot-unbootable", Slot::A).as_deref(),
            Some("yes")
        );
        assert_eq!(
            flag_of(GETVAR_ALL_ON_B, "slot-retry-count", Slot::B).as_deref(),
            Some("0")
        );
    }

    #[test]
    fn a_partitions_size_is_read_from_what_a_phone_said_and_nothing_else() {
        // the phone's own line, two spaces before the number: tests/fixtures/slot/SOURCES.md
        assert_eq!(
            size_of_bootloader(SIZE_OF_SYSTEM_A, "system_a"),
            Ok(0xA000_0000)
        );
        // another partition's line, a name not reported, no number, a number that is not hex
        for doubt in [
            SIZE_OF_SYSTEM_A,
            SIZE_NOT_REPORTED,
            "partition-size:system_b: ",
            "partition-size:system_b: 33554432",
            "partition-size:system_b: 0x",
            "partition-size:system_b: 0x+10",
        ] {
            assert!(size_of_bootloader(doubt, "system_b").is_err(), "{doubt:?}");
        }
        assert_eq!(size_of_android("33554432\n"), Ok(33554432));
        for doubt in ["", "blockdev: not found", "33554432 bytes"] {
            assert!(size_of_android(doubt).is_err(), "{doubt:?}");
        }
    }

    /// Lines in the shape `getvar all` says them that are not the answer asked: another partition's or slot's, a
    /// longer name of the same start, and the name asked with no value or one of another kind.
    #[test]
    fn a_prefixed_line_that_is_not_the_one_asked_is_no_answer() {
        let other = "(bootloader) partition-size:system_a:0xA0000000";
        assert_eq!(
            size_of_bootloader(
                &format!("{other}\npartition-size:system_b: 0x20"),
                "system_b"
            ),
            Ok(0x20)
        );
        for doubt in [
            other,
            "(bootloader) partition-size:system_b_raw:0xA0000000",
            "(bootloader) partition-size:system_b:33554432",
            "(bootloader) partition-size:system_b:",
        ] {
            assert!(size_of_bootloader(doubt, "system_b").is_err(), "{doubt:?}");
        }
        for doubt in [
            "(bootloader) slot-unbootable:b:yes",
            "(bootloader) slot-unbootable-reason:a:yes",
            "(bootloader) slot-unbootable:a:",
        ] {
            assert_eq!(
                flag_of(doubt, "slot-unbootable", Slot::A),
                None,
                "{doubt:?}"
            );
        }
        for doubt in [
            "(bootloader) current-slot-suffix:_b",
            "(bootloader) current-slot:",
        ] {
            assert!(Slot::of_bootloader(doubt).is_err(), "{doubt:?}");
        }
    }

    /// A plan read from a file never targets the slot it keeps ([`check`]); this holds for one that was not read, at
    /// the last place before a write.
    #[test]
    fn the_kept_slot_is_never_the_one_written() {
        let why = may_write(Slot::B, Slot::A, Some(Slot::B)).expect_err("slot b is kept");
        assert!(
            why.contains("it would write slot b, the kept slot"),
            "{why}"
        );
        assert_eq!(may_write(Slot::B, Slot::A, Some(Slot::A)), Ok(()));
    }

    // what a phone said: tests/fixtures/slot/SOURCES.md
    const BOOTLOADER_ON_B: &str = include_str!("../tests/fixtures/slot/fastboot-slots-on-b.txt");
    const ANDROID_ON_B: &str = include_str!("../tests/fixtures/slot/android-slot-suffix-on-b.txt");

    #[test]
    fn the_slot_a_phone_named_is_read_from_both_sides() {
        assert_eq!(Slot::of_bootloader(BOOTLOADER_ON_B), Ok(Slot::B));
        assert_eq!(Slot::of_android(ANDROID_ON_B), Ok(Slot::B));
        // fastboot's own form (its source prints `NAME: VALUE`), with the line it ends on
        assert_eq!(
            Slot::of_bootloader("current-slot: a\nFinished. Total time: 0.001s\n"),
            Ok(Slot::A)
        );
        for doubt in ["", "current-slot: c", "slot-successful:a:yes"] {
            assert!(Slot::of_bootloader(doubt).is_err(), "{doubt:?}");
        }
        for doubt in ["", "b", "_c", "a"] {
            assert!(Slot::of_android(doubt).is_err(), "{doubt:?}");
        }
    }

    /// A slot's flag is read in both forms, and only by its whole name and its own slot.
    #[test]
    fn a_slots_flag_is_read_as_a_lab_keeps_it_and_as_fastboot_prints_it() {
        // the lines the phone's lab kept (tests/fixtures/slot/SOURCES.md): slot b's retry count 0, a's successful
        assert_eq!(
            flag_of(BOOTLOADER_ON_B, "slot-retry-count", Slot::B).as_deref(),
            Some("0")
        );
        assert_eq!(
            flag_of(BOOTLOADER_ON_B, "slot-successful", Slot::A).as_deref(),
            Some("yes")
        );
        // fastboot's own form, `NAME: VALUE` with the line it ends on (as `current-slot: a` above; the value here
        // is typed, the form is not captured for this variable: SOURCES.md)
        assert_eq!(
            flag_of(
                "slot-retry-count:a: 1\nFinished. Total time: 0.001s\n",
                "slot-retry-count",
                Slot::A
            )
            .as_deref(),
            Some("1")
        );
        for none in [
            "",
            "slot-retry-count:b: 1",
            "slot-retry-count:a:",
            "current-slot: a",
        ] {
            assert_eq!(flag_of(none, "slot-retry-count", Slot::A), None, "{none:?}");
        }
    }

    /// A staged copy and a partition node as two files, and the script run by this host's `sh`: its status and what
    /// it printed. (A file is not a partition: `blockdev` fails on it and the script goes on, as on a device without it.)
    fn run_script(script: &str) -> (bool, String) {
        let out = std::process::Command::new("sh")
            .args(["-c", script])
            .output()
            .expect("sh runs");
        (
            out.status.success(),
            String::from_utf8_lossy(&out.stdout).into_owned(),
        )
    }

    fn files(tag: &str, staged: &[u8], node: Option<&[u8]>) -> (String, String) {
        let dir = std::env::temp_dir().join(format!("osfact-script-{tag}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (s, n) = (dir.join("staged.img"), dir.join("node"));
        std::fs::write(&s, staged).unwrap();
        let _ = std::fs::remove_file(&n);
        if let Some(held) = node {
            std::fs::write(&n, held).unwrap();
        }
        (s.display().to_string(), n.display().to_string())
    }

    fn sha(bytes: &[u8]) -> String {
        use sha2::{Digest, Sha256};
        Sha256::digest(bytes)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect()
    }

    #[test]
    fn the_write_script_writes_the_image_over_its_length_and_prints_what_the_node_holds() {
        let image: Vec<u8> = (0..2 * BLOCK as u32).map(|i| (i % 241) as u8).collect();
        // the node is longer than the image, as a partition is: what follows the image stays
        let before = vec![7u8; 3 * BLOCK as usize];
        let (staged, node) = files("good", &image, Some(&before));
        let script = write_script(&node, &staged, &sha(&image), 2);
        // no sum in the device's shell: it counts in 32 bits
        assert!(!script.contains("$(("), "{script}");
        let (ok, said) = run_script(&script);
        assert!(ok, "{said}");
        assert_eq!(said.lines().last().unwrap().trim(), sha(&image));
        let held = std::fs::read(&node).unwrap();
        assert_eq!(held[..image.len()], image[..]);
        assert_eq!(held[image.len()..], before[image.len()..]);
        // the read-back alone says the same of the same blocks
        let (ok, said) = run_script(&read_back_script(&node, 2));
        assert!(ok);
        assert_eq!(said.lines().last().unwrap().trim(), sha(&image));
    }

    /// A write longer than a piece is hashed, written and read back in pieces, each said as it is done: what the
    /// host's limit on standing still counts. The node holds the same, and the sum is the last line.
    #[test]
    fn a_long_write_and_its_read_back_say_every_piece_they_have_done() {
        let blocks = 2 * PIECE_BLOCKS + 1;
        let image: Vec<u8> = (0..blocks * BLOCK).map(|i| (i % 251) as u8).collect();
        let before = vec![7u8; ((blocks + 1) * BLOCK) as usize];
        let (staged, node) = files("pieces", &image, Some(&before));
        let (ok, said) = run_script(&write_script(&node, &staged, &sha(&image), blocks));
        assert!(ok, "{said}");
        // three pieces, each of the staged copy's sum, of the write and of the read-back
        assert_eq!(said.matches("PIECE\n").count(), 9, "{said}");
        assert_eq!(said.lines().last().unwrap().trim(), sha(&image));
        let held = std::fs::read(&node).unwrap();
        assert_eq!(held[..image.len()], image[..]);
        assert_eq!(held[image.len()..], before[image.len()..]);
        let (ok, said) = run_script(&read_back_script(&node, blocks));
        assert!(ok);
        assert_eq!(said.matches("PIECE\n").count(), 3, "{said}");
        assert_eq!(said.lines().last().unwrap().trim(), sha(&image));
    }

    #[test]
    fn the_write_script_writes_nothing_when_the_staged_copy_or_the_node_is_not_what_it_must_be() {
        let image = vec![1u8; BLOCK as usize];
        let stock = vec![9u8; BLOCK as usize];
        // another sha256 than the image's
        let (staged, node) = files("sha", &image, Some(&stock));
        let (ok, _) = run_script(&write_script(&node, &staged, &sha(b"another image"), 1));
        assert!(!ok);
        assert_eq!(std::fs::read(&node).unwrap(), stock);
        // another length than the image's
        let short = vec![1u8; BLOCK as usize - 1];
        let (staged, node) = files("blocks", &short, Some(&stock));
        let (ok, _) = run_script(&write_script(&node, &staged, &sha(&short), 1));
        assert!(!ok);
        assert_eq!(std::fs::read(&node).unwrap(), stock);
        // no node: nothing is made in its place
        let (staged, node) = files("node", &image, None);
        let (ok, _) = run_script(&write_script(&node, &staged, &sha(&image), 1));
        assert!(!ok);
        assert!(!std::path::Path::new(&node).exists());
        let (ok, _) = run_script(&read_back_script(&node, 1));
        assert!(!ok);
    }

    /// A sparse image's file is smaller than what it writes, so its length measures nothing.
    #[test]
    fn a_sparse_image_is_not_written() {
        let mut bytes = vec![0; BLOCK as usize];
        bytes[..4].copy_from_slice(&[0x3a, 0xff, 0x26, 0xed]);
        let (staged, _) = files("sparse", &bytes, None);
        let image = Image {
            name: "rootfs".into(),
            file: staged,
            sha256: sha(&bytes),
            compression: None,
        };
        for (via, would) in [(Way::Fastboot, "expands to"), (Way::AndroidDd, "`dd`")] {
            let why = whole_blocks(&image, via).expect_err("a sparse image was taken");
            assert!(
                why.contains("sparse") && why.contains(would) && why.contains("it is not written"),
                "{why}"
            );
        }
    }

    /// A lab's review of its pack rests on the text a write runs: byte for byte as at tag image-install-v0.5.0, for
    /// the same arguments (tests/fixtures/before-the-probe/SOURCES.md).
    #[test]
    fn the_scripts_of_a_write_are_those_of_0_5_0() {
        let node = "/dev/block/by-name/system_a";
        let staged = "/data/local/tmp/rootfs.img";
        let sha = "ab".repeat(32);
        for (blocks, write, read) in [
            (
                1,
                include_str!("../tests/fixtures/before-the-probe/write-script-1-blocks.txt"),
                include_str!("../tests/fixtures/before-the-probe/read-back-script-1-blocks.txt"),
            ),
            (
                2 * PIECE_BLOCKS + 513,
                include_str!("../tests/fixtures/before-the-probe/write-script-8705-blocks.txt"),
                include_str!("../tests/fixtures/before-the-probe/read-back-script-8705-blocks.txt"),
            ),
        ] {
            assert_eq!(write_script(node, staged, &sha, blocks) + "\n", write);
            assert_eq!(read_back_script(node, blocks) + "\n", read);
        }
    }

    #[test]
    fn the_dry_run_of_a_slot_plan_is_that_of_0_5_0() {
        let plan = crate::install::read(include_str!(
            "../tests/fixtures/before-the-probe/slot-plan.toml"
        ))
        .expect("the plan reads");
        let lines = crate::install::commands_for(&plan, None).expect("a dry run");
        // what differs on purpose since: the probe's time is said, and no system is named that the plan does not
        let then = include_str!("../tests/fixtures/before-the-probe/slot-plan-dry-run.txt")
            .replace(
                "ends with status 0 (in Android)",
                "ends with status 0 within 5 s (the running system answers)",
            );
        assert_eq!(lines.join("\n") + "\n", then);
    }

    #[test]
    fn a_place_is_a_partition_of_the_other_slot_and_nothing_else() {
        let place = Place::parse("system_{other}").expect("a place of the other slot");
        assert_eq!(place.said(), "system_{other}");
        assert_eq!(place.on(Slot::A), "system_a");
        for refused in [
            "system_a",
            "system_b",
            "userdata",
            "_{other}",
            "{other}",
            "system_{current}",
            "../x_{other}",
            "sys tem_{other}",
        ] {
            assert!(
                Place::parse(refused).is_err(),
                "{refused} was read as a place"
            );
        }
    }
}
