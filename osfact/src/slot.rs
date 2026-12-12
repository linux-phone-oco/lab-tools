//! The steps of a plan that write to the device (`[[install.slot_step]]`, from a declaration's `[[install.step]]`):
//! an image written to a place of the slot the device is NOT on, and that slot made the one it starts from. The slot
//! it runs from is its way back and is never written: a place is `NAME_{other}` and nothing else parses, and `{other}`
//! is read at the run - twice, by the bootloader and by Android, and the two must agree before anything is written.
//! Every write is read back from the device by sha256 and every activation by the bootloader's own answer: a step
//! is done when the device says so, never when the command that made it ended well.
//!
//! The ways are the ones a device lab proved by hand first (docs/README.md names its procedures; the dd and its
//! read-back are lpoco-attended's `adb_write_partition`): `android-dd`
//! stages the image on Android and writes it with one `dd` as root; `fastboot` flashes it in the bootloader and reads
//! it back from Android; an activation is the bootloader's `set_active`.

use crate::install::{basename, image, Device, FromAndroid, Image, Install};
use serde::{Deserialize, Serialize};

/// The block size of a write and of its read-back: an image is a whole number of these.
const BLOCK: u64 = 4096;
/// Seconds one question to the device (its slot, a restart sent) may take.
const ASK_S: u32 = 15;
/// What adbd says when it will not run as root (a production build), as lpoco-lab reads it.
const NO_ROOT: &str = "cannot run as root";

/// What a device's Android needs said for a write from it; a device's declaration says it once (`[install.android]`).
#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Eq, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(rename = "InstallAndroid")]
pub struct Android {
    /// The folder on the device an image is staged in before its one `dd` (the copy is removed after).
    pub stage: String,
    /// The folder of the device's partitions by name (`/dev/block/by-name`).
    pub by_name: String,
    /// Seconds Android may take to answer adb after a restart.
    pub wait: u32,
    /// Seconds one write with its read-back may take.
    pub write_wait: u32,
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
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Slot {
    A,
    B,
}

impl Slot {
    fn letter(self) -> &'static str {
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

    /// The slot in what `fastboot getvar current-slot` said: the line `current-slot: b` (fastboot's own form, on its
    /// standard error) or `current-slot:b` (as a lab keeps it). Anything else is a doubt.
    pub fn of_bootloader(text: &str) -> Result<Slot, String> {
        text.lines()
            .find_map(|l| l.trim().strip_prefix("current-slot:"))
            .and_then(|v| Slot::of_letter(v.trim()))
            .ok_or_else(|| {
                format!(
                    "the bootloader named no current slot a or b: {:?}",
                    text.trim()
                )
            })
    }

    /// The slot in what Android's `getprop ro.boot.slot_suffix` said: `_a` or `_b`. Anything else is a doubt.
    pub fn of_android(text: &str) -> Result<Slot, String> {
        text.trim()
            .strip_prefix('_')
            .and_then(Slot::of_letter)
            .ok_or_else(|| {
                format!(
                    "Android's slot suffix is {:?}, neither _a nor _b",
                    text.trim()
                )
            })
    }
}

/// How a slot step reaches the device.
#[derive(Deserialize, Serialize, Clone, Copy, Debug, PartialEq, Eq, schemars::JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Way {
    /// From Android, as root: the image staged, one `dd` to the partition.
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
    pub via: Way,
}

/// One slot step, read: an image written to a place, the other slot made the one the device starts from, or the
/// device started from it.
#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Eq)]
#[serde(try_from = "SlotStepText", into = "SlotStepText")]
pub enum SlotStep {
    Write { image: String, to: Place, via: Way },
    Activate,
    Start,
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
            (None, None, None, Some(slot)) => of_the_bootloader("start", slot, SlotStep::Start),
            _ => Err(
                "a slot step is one `write` with its `to`, one `activate` or one `start` (one of them, not more, not none)"
                    .into(),
            ),
        }
    }
}

impl From<SlotStep> for SlotStepText {
    fn from(s: SlotStep) -> SlotStepText {
        match s {
            SlotStep::Write { image, to, via } => SlotStepText {
                write: Some(image),
                to: Some(to.said()),
                activate: None,
                start: None,
                via,
            },
            SlotStep::Activate => SlotStepText {
                write: None,
                to: None,
                activate: Some(OTHER.into()),
                start: None,
                via: Way::Fastboot,
            },
            SlotStep::Start => SlotStepText {
                write: None,
                to: None,
                activate: None,
                start: Some(OTHER.into()),
                via: Way::Fastboot,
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
        }
    }
}

/// Whether a plan's slot steps can be carried out: what they need is declared, each image is listed, each place is
/// written once, an activation is the last write's follower (what is written after it would be the running slot's)
/// and a start, where there is one, follows the activation and ends the steps.
pub fn check(i: &Install) -> Result<(), String> {
    if i.slot_step.is_empty() {
        let declared = [
            ("[install.android]", i.android.is_some()),
            ("[install.partition_root]", i.partition_root.is_some()),
            (
                "[install.way_back.to_bootloader]",
                i.way_back.to_bootloader.is_some(),
            ),
        ];
        return match declared.iter().find(|(_, is)| *is) {
            Some((key, _)) => Err(format!("{key} belongs to a plan with slot steps")),
            None => Ok(()),
        };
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
    if android.wait == 0 || android.write_wait == 0 {
        return Err("[install.android] wait and write_wait are at least 1 second".into());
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
            SlotStep::Activate
                if i.slot_step[n + 1..]
                    .iter()
                    .any(|after| !matches!(after, SlotStep::Start)) =>
            {
                return Err(format!(
                    "{at}: only a start follows an activation (a write after it would go to the slot the device then starts from)"
                ));
            }
            SlotStep::Start if n == 0 || i.slot_step[n - 1] != SlotStep::Activate => {
                return Err(format!(
                    "{at}: a start follows the activation (the device is started from the slot this plan wrote, read back and made active)"
                ));
            }
            SlotStep::Start if n + 1 != i.slot_step.len() => {
                return Err(format!("{at}: a start is the last slot step"));
            }
            SlotStep::Start => {}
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
mod argv {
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
    pub fn stage(file: &str, staged: &str) -> Vec<String> {
        words(&["adb", "-s", "{serial}", "push", file, staged])
    }
    pub fn flash(partition: &str, file: &str) -> Vec<String> {
        words(&["fastboot", "-s", "{serial}", "flash", partition, file])
    }
    pub fn set_active(slot: &str) -> Vec<String> {
        words(&["fastboot", "-s", "{serial}", "set_active", slot])
    }
    pub fn leave_bootloader() -> Vec<String> {
        words(&["fastboot", "-s", "{serial}", "reboot"])
    }
}

/// The root script of the one `dd`: it refuses a staged copy that is not whole blocks or not the image's sha256
/// before it writes, writes, and prints the sha256 of what the partition now holds over the image's length - its
/// last line (lpoco-attended's `write_script`, proven on a phone by its lab).
fn write_script(node: &str, staged: &str, sha256: &str) -> String {
    format!(
        "set -e; \
         size=$(wc -c < {staged}); \
         [ \"$size\" -gt 0 ] && [ $((size % {BLOCK})) -eq 0 ] || {{ echo \"the staged image is $size bytes, not whole {BLOCK}-byte blocks\" >&2; exit 1; }}; \
         [ \"$(sha256sum {staged} | cut -d' ' -f1)\" = {sha256} ] || {{ echo \"the staged image is not the image's sha256\" >&2; exit 1; }}; \
         [ -e {node} ] || {{ echo \"no partition node {node}\" >&2; exit 1; }}; \
         blocks=$((size / {BLOCK})); \
         dd if={staged} of={node} bs={BLOCK} count=$blocks conv=fsync,notrunc 2>/dev/null; \
         blockdev --flushbufs {node} 2>/dev/null || true; \
         dd if={node} bs={BLOCK} count=$blocks 2>/dev/null | sha256sum | cut -d' ' -f1"
    )
}

/// The root script of a read-back alone: the sha256 of the partition's first `blocks` blocks, its last line.
fn read_back_script(node: &str, blocks: u64) -> String {
    format!(
        "set -e; [ -e {node} ] || {{ echo \"no partition node {node}\" >&2; exit 1; }}; \
         dd if={node} bs={BLOCK} count={blocks} 2>/dev/null | sha256sum | cut -d' ' -f1"
    )
}

/// The slot steps as the dry run says them: each step, then its read-back; the slot's reading first and what the
/// way back does about a start and an activation last. Nothing is asked of the device and no image is read.
pub fn said(i: &Install) -> Result<Vec<String>, String> {
    let Some(android) = &i.android else {
        return Ok(Vec::new());
    };
    let serial = format!("${}", i.serial_env);
    let say = |argv: Vec<String>| argv.join(" ").replace("{serial}", &serial);
    let mut out = vec![format!(
        "read the slot the device runs from: `{}` in the bootloader and `{}` in Android must name the same slot; {OTHER} is the other one, and nothing is written before the two agree",
        say(argv::bootloader_slot()),
        say(argv::android_slot()),
    )];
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
                            "write {name} to {} (android-dd): in Android as root, `{}`, then one dd of the staged copy to {node}",
                            to.said(),
                            say(argv::stage(&m.file, &staged)),
                        ));
                        out.push(format!(
                            "read back: the same script reads {node} over the image's length, and its sha256 is {} or the step fails; the staged copy is removed",
                            m.sha256
                        ));
                    }
                    Way::Fastboot => {
                        out.push(format!(
                            "write {name} to {} (fastboot): in the bootloader, `{}`",
                            to.said(),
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
            }
            SlotStep::Start => {
                let c = i.connection.as_ref().expect("check holds");
                out.push(format!(
                    "start from {OTHER} (fastboot): in the bootloader, once `{}` names {OTHER}, `{}`",
                    say(argv::bootloader_slot()),
                    say(argv::leave_bootloader()),
                ));
                out.push(format!(
                    "wait for the connection {}:{} ({} s): the image of the slot written answers there",
                    c.address, c.shell_port, c.wait
                ));
                if let Some(l) = &i.lease {
                    out.push(format!(
                        "the lease {}: {}",
                        l.path,
                        l.said(c, i.root_connection.as_ref())?
                    ));
                }
                out.extend(crate::slot_start::root_said(i)?);
            }
        }
    }
    if i.slot_step.contains(&SlotStep::Start) {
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
}

impl Stand {
    pub fn new() -> Stand {
        Stand {
            at: None,
            ran_from: None,
            set_back_to: None,
            started: false,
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
}

impl<'a> Run<'a> {
    pub fn of(install: &'a Install, device: &'a mut dyn Device, stand: &'a mut Stand) -> Run<'a> {
        Run {
            android: install.android.as_ref().expect("check holds"),
            from_android: install.from_android.as_ref().expect("check holds"),
            install,
            device,
            stand,
        }
    }

    /// A host command's text when it ended with status 0, or what it said when it did not.
    fn ask(&mut self, argv: &[String], limit_s: u32) -> Result<String, String> {
        let said = self.device.said(argv, limit_s)?;
        if said.status == 0 {
            Ok(said.text)
        } else {
            Err(format!(
                "`{}` ended with status {}: {}",
                argv.join(" "),
                said.status,
                said.text.trim()
            ))
        }
    }

    fn reach_bootloader(&mut self) -> Result<(), String> {
        if self.stand.at != Some(At::Bootloader) {
            crate::install::reach_fastboot(self.from_android, self.device)?;
            self.stand.at = Some(At::Bootloader);
        }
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
        let wait = self.android.wait;
        let answers = |d: &mut dyn Device, probe: &[String]| {
            d.host(probe, wait)
                .map_err(|e| format!("Android did not answer adb within {wait} s: {e}"))
        };
        answers(self.device, &self.from_android.probe)?;
        // adbd restarts as root and is waited for (lpoco-lab's adb_root does the same); one that is root already
        // says so and stays, and one that will not be root says so with status 0
        let said = self.ask(&argv::android_root(), ASK_S)?;
        if said.contains(NO_ROOT) {
            return Err(format!("adb root was refused: {}", said.trim()));
        }
        self.ask(&argv::android_waited_for(), wait)?;
        let user = self.ask(&argv::android_shell("id -u"), ASK_S)?;
        if user.trim() != "0" {
            return Err(format!(
                "Android's shell is user {:?}, not root (0): a partition is read and written as root",
                user.trim()
            ));
        }
        self.stand.at = Some(At::Android);
        Ok(())
    }

    fn bootloader_slot(&mut self) -> Result<Slot, String> {
        self.reach_bootloader()?;
        Slot::of_bootloader(&self.ask(&argv::bootloader_slot(), ASK_S)?)
    }

    fn android_slot(&mut self) -> Result<Slot, String> {
        self.reach_android()?;
        Slot::of_android(&self.ask(&argv::android_slot(), ASK_S)?)
    }

    /// The slot the device runs from, read by its bootloader and by Android: the two must agree.
    pub fn read_the_slot(&mut self) -> Result<Slot, String> {
        let (bootloader, android) = (self.bootloader_slot()?, self.android_slot()?);
        if bootloader != android {
            return Err(format!(
                "the bootloader says the device is on slot {} and Android says {}: nothing is written while they disagree",
                bootloader.letter(),
                android.letter()
            ));
        }
        self.stand.ran_from = Some(bootloader);
        Ok(bootloader)
    }

    /// One slot step, carried out and read back. The slot read at the start is read again where the step runs, and
    /// a device found on another slot is not written.
    pub fn step(&mut self, s: &SlotStep) -> Result<(), String> {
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
                let blocks = whole_blocks(m)?;
                let partition = to.on(ran_from.other());
                let node = format!("{}/{partition}", self.android.by_name);
                let write_wait = self.android.write_wait;
                let read_back = match via {
                    Way::AndroidDd => {
                        self.still_on(ran_from, At::Android)?;
                        let staged = format!("{}/{}", self.android.stage, basename(&m.file));
                        let wrote = self
                            .ask(&argv::stage(&m.file, &staged), write_wait)
                            .and_then(|_| {
                                self.ask(
                                    &argv::android_shell(&write_script(&node, &staged, &m.sha256)),
                                    write_wait,
                                )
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
                        self.still_on(ran_from, At::Bootloader)?;
                        self.ask(&argv::flash(&partition, &m.file), write_wait)?;
                        self.reach_android()?;
                        self.ask(
                            &argv::android_shell(&read_back_script(&node, blocks)),
                            write_wait,
                        )?
                    }
                };
                let there = read_back.lines().last().unwrap_or("").trim();
                if there == m.sha256 {
                    Ok(())
                } else {
                    Err(format!(
                        "{partition} read back as {there:?}, not the image's {}",
                        m.sha256
                    ))
                }
            }
            SlotStep::Activate => {
                self.still_on(ran_from, At::Bootloader)?;
                let other = ran_from.other();
                // noted before it is sent: a send whose answer is lost may still have switched the slot
                self.stand.set_back_to = Some(ran_from);
                self.ask(&argv::set_active(other.letter()), ASK_S)?;
                let now = self.bootloader_slot()?;
                if now == other {
                    Ok(())
                } else {
                    Err(format!(
                        "after set_active {} the bootloader's current slot is {}",
                        other.letter(),
                        now.letter()
                    ))
                }
            }
            SlotStep::Start => {
                let other = ran_from.other();
                let now = self.bootloader_slot()?;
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
                })
            }
        }
    }

    /// The device, where the step runs, is still on the slot read at the start.
    fn still_on(&mut self, ran_from: Slot, at: At) -> Result<(), String> {
        let now = match at {
            At::Bootloader => self.bootloader_slot()?,
            At::Android => self.android_slot()?,
        };
        if now == ran_from {
            Ok(())
        } else {
            Err(format!(
                "the device is on slot {} and was on {} at the start: nothing is written",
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
        self.stand.at = None; // wherever a failed step left it
        let now = self
            .bootloader_slot()
            .and_then(|now| match now == ran_from {
                true => Ok(now),
                false => {
                    self.ask(&argv::set_active(ran_from.letter()), ASK_S)?;
                    self.bootloader_slot()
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

/// The image's length in blocks: the file on this host is the plan's image (its sha256) and a whole number of blocks.
fn whole_blocks(m: &Image) -> Result<u64, String> {
    let file = std::path::Path::new(&m.file);
    let here = crate::rootfs::sha256(file)?;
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
            "{} is {size} bytes, not whole {BLOCK}-byte blocks: nothing is written",
            m.file
        ));
    }
    Ok(size / BLOCK)
}

#[cfg(test)]
mod tests {
    use super::*;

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
        let (ok, said) = run_script(&write_script(&node, &staged, &sha(&image)));
        assert!(ok, "{said}");
        assert_eq!(said.lines().last().unwrap().trim(), sha(&image));
        let held = std::fs::read(&node).unwrap();
        assert_eq!(held[..image.len()], image[..]);
        assert_eq!(held[image.len()..], before[image.len()..]);
        // the read-back alone says the same of the same blocks
        let (ok, said) = run_script(&read_back_script(&node, 2));
        assert!(ok);
        assert_eq!(said.trim(), sha(&image));
    }

    #[test]
    fn the_write_script_writes_nothing_when_the_staged_copy_or_the_node_is_not_what_it_must_be() {
        let image = vec![1u8; BLOCK as usize];
        let stock = vec![9u8; BLOCK as usize];
        // another sha256 than the image's
        let (staged, node) = files("sha", &image, Some(&stock));
        let (ok, _) = run_script(&write_script(&node, &staged, &sha(b"another image")));
        assert!(!ok);
        assert_eq!(std::fs::read(&node).unwrap(), stock);
        // not whole blocks
        let short = vec![1u8; BLOCK as usize - 1];
        let (staged, node) = files("blocks", &short, Some(&stock));
        let (ok, _) = run_script(&write_script(&node, &staged, &sha(&short)));
        assert!(!ok);
        assert_eq!(std::fs::read(&node).unwrap(), stock);
        // no node: nothing is made in its place
        let (staged, node) = files("node", &image, None);
        let (ok, _) = run_script(&write_script(&node, &staged, &sha(&image)));
        assert!(!ok);
        assert!(!std::path::Path::new(&node).exists());
        let (ok, _) = run_script(&read_back_script(&node, 1));
        assert!(!ok);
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
