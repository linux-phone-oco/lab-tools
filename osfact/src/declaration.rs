//! What osfact reads from a device's declaration (device.toml) beyond [boot]: the machine kind of the device's
//! packages (`[device] arch`) and the tables that say how the root image reaches the booted image's RAM
//! (`[install.connection]`, `[install.root]`, `[install.way_back]`, `[install.lease.IMAGE]`). These types are the one definition: `pack` reads
//! them, and a program that validates the rest of the device.toml (lpoco-manifest) keeps them unread and calls
//! `check`; only its JSON Schema takes these types, so editors still complete a key. The schema of `[device]` no
//! longer refuses an unknown key (a later key of osfact's is `check`'s to refuse). One key of the lab's `[images.NAME]`
//! is read here too, the sum of the image's root (`root_sha256`); its type, `Sha256Word`, is the one lpoco-manifest's
//! `[images.NAME]` takes for the same key.

use crate::boot::Boot;
use crate::install::{After, Connection, Enter, FromAndroid, RootConnection};
use crate::layer::Layer;
use crate::lease::Lease;
use crate::part::PartName;
use crate::previous_form::{PreviousForm, LEASE_OF_THE_DEVICE};
use crate::slot::Android;
use crate::slot_start::{PartitionRoot, ToBootloader};
use schemars::JsonSchema;
use serde::Deserialize;
use std::collections::BTreeMap;

/// The machine kind of a device's packages, as the package managers name it: never the host's.
#[derive(Debug, Clone, Copy, Deserialize, PartialEq, Eq, JsonSchema)]
pub enum Arch {
    #[serde(rename = "aarch64")]
    Aarch64,
    #[serde(rename = "armv7")]
    Armv7,
    #[serde(rename = "armhf")]
    Armhf,
    #[serde(rename = "x86_64")]
    X86_64,
    #[serde(rename = "x86")]
    X86,
    #[serde(rename = "riscv64")]
    Riscv64,
}

impl Arch {
    /// The word the declaration and the package managers use.
    pub fn as_str(self) -> &'static str {
        match self {
            Arch::Aarch64 => "aarch64",
            Arch::Armv7 => "armv7",
            Arch::Armhf => "armhf",
            Arch::X86_64 => "x86_64",
            Arch::X86 => "x86",
            Arch::Riscv64 => "riscv64",
        }
    }
}

/// How the packed root image reaches the booted image's RAM and is entered (nothing is written to the device).
/// A key osfact does not know is refused, naming it.
#[derive(Debug, Clone, Deserialize, PartialEq, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct InstallTables {
    /// Where a run that succeeded leaves the device: `stay` (when not declared) or `way-back` (the way back is run after
    /// the good run too, and confirmed by its `back_on`).
    pub after: Option<After>,
    /// How the host reaches the booted image: a root shell with no login, its address and port.
    pub connection: Option<Connection>,
    /// The root's own ssh once its init runs (an enter by switch-root ends the telnet shell).
    pub root_connection: Option<RootConnection>,
    /// How a phone that is in Android is brought to fastboot before the boot (adb reboot bootloader).
    pub from_android: Option<FromAndroid>,
    /// What the device's Android needs said for a declared step to be carried out from it: where an image is staged,
    /// the partitions by name, the waits. Without it the declared steps are read and no plan is made of them.
    pub android: Option<Android>,
    /// The boot lease the host keeps while an install's steps run, by the image whose init reads one
    /// (`[install.lease.IMAGE]`: a booted image that restarts the device by itself unless a lease is ahead): its
    /// file on the device, how far ahead each write reaches, how often it is written, and the image's hard limit.
    /// An image with no table here reads no lease, and its plan carries none.
    #[serde(default)]
    #[schemars(with = "BTreeMap<String, Lease>")]
    pub lease: Leases,
    pub root: Option<Root>,
    /// The root on a partition a declared step wrote, entered once the device is started from that slot (a `start`
    /// step): the partition read-only under a tmpfs overlay, handed over to by switch-root.
    pub partition_root: Option<PartitionRoot>,
    pub way_back: Option<WayBackCommand>,
    /// The steps that put an image on the device, in order: each writes one output to one named place by one transport,
    /// activates a slot, or starts the device from it. Refused at read when a step is none or more than one of them.
    #[serde(default)]
    pub step: Vec<InstallStep>,
}

/// One step of how an image of the device reaches it: `write` an output to a place, `activate` a slot, or `start`
/// the device from it, by a transport. `{other}` in a place or a slot is the slot the device is not on, read at the
/// run, never typed.
#[derive(Debug, Clone, Deserialize, PartialEq, Eq, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct InstallStep {
    /// The output written: a name of the image set (rootfs, boot).
    pub write: Option<String>,
    /// The place `write` goes to (a partition, a file); needed with `write`, refused without it.
    pub to: Option<String>,
    /// The slot made the one the device starts from.
    pub activate: Option<String>,
    /// The slot the device is started from, out of its bootloader, once it is activated: its image answers on
    /// `[install.connection]`.
    pub start: Option<String>,
    /// With `start`, and only `false` says anything: the device is started from the slot and nothing is handed
    /// over - no lease kept, no root entered, nothing sent once its image answers; it is left to itself (a boot
    /// that ends by the image's own means, as a slot's fall-back by its retry count is shown).
    pub hand_over: Option<bool>,
    /// With a `start` that hands over, and only `true` says anything: the device has a second install, the same
    /// steps with this start left to itself. A pack then makes its plan too (install-steps-left-to-itself.toml,
    /// beside install-steps.toml): the start says `hand_over = false`, none of a hand-over's tables is carried
    /// and its `after` is "stay".
    pub also_left_to_itself: Option<bool>,
    /// The transport that carries the step (android-dd, fastboot): the name of a way the lab has to reach the device.
    pub via: String,
}

impl InstallTables {
    /// The device's second install, where its start says one (`also_left_to_itself = true`): the same steps with
    /// that start handing nothing over, so without the tables only a hand-over has and with nothing taken back.
    /// A declared lease and root connection stay: they are the boots' from RAM too, and a pack leaves them out
    /// of a plan whose start hands nothing over; so does the connection's `started_slot`, which asks the started
    /// image only where the plan hands the device over to it.
    pub fn left_to_itself(&self) -> Option<InstallTables> {
        if !self.step.iter().any(InstallStep::packs_left_to_itself_too) {
            return None;
        }
        Some(InstallTables {
            after: Some(After::Stay),
            connection: self
                .connection
                .clone()
                .map(Connection::without_started_slot),
            partition_root: None,
            way_back: self.way_back.clone().map(|w| WayBackCommand {
                to_bootloader: None,
                ..w
            }),
            step: self
                .step
                .iter()
                .cloned()
                .map(|s| match s.packs_left_to_itself_too() {
                    true => InstallStep {
                        hand_over: Some(false),
                        also_left_to_itself: None,
                        ..s
                    },
                    false => s,
                })
                .collect(),
            ..self.clone()
        })
    }
}

impl InstallStep {
    /// Whether a pack makes this start's plan a second time, left to itself.
    fn packs_left_to_itself_too(&self) -> bool {
        self.also_left_to_itself == Some(true)
    }

    /// Whether the step is one write with its place, one activation or one start, by a named transport.
    fn check(&self) -> Result<(), String> {
        let word = |v: &str| !v.trim().is_empty();
        match (&self.write, &self.to, &self.activate, &self.start) {
            (Some(w), Some(t), None, None) if word(w) && word(t) => {}
            (None, None, Some(a), None) if word(a) => {}
            (None, None, None, Some(s)) if word(s) => {}
            _ => {
                return Err(
                    "is one `write` with its `to`, one `activate` or one `start` (one of them, not more, not none)"
                        .into(),
                )
            }
        }
        if self.hand_over.is_some() && self.start.is_none() {
            return Err("says `hand_over`, which only a `start` has (what is handed over is the started image)".into());
        }
        if self.also_left_to_itself.is_some() && self.start.is_none() {
            return Err("says `also_left_to_itself`, which only a `start` has (what is left to itself is the started image)".into());
        }
        if self.packs_left_to_itself_too() && self.hand_over == Some(false) {
            return Err("says `also_left_to_itself = true` and hand_over = false: the start is left to itself already, and a second install is said beside one that hands over".into());
        }
        if word(&self.via) {
            Ok(())
        } else {
            Err("needs a `via`: the transport that carries it".into())
        }
    }
}

/// The push of the root image and its entry.
#[derive(Debug, Clone, Deserialize, PartialEq, Eq, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Root {
    /// The device's port the receiver listens on.
    pub port: u16,
    /// The receiver's command, on the device.
    pub receive: String,
    /// Where the receiver writes the compressed root image.
    pub to: String,
    /// Seconds the whole push may take.
    pub wait: u32,
    /// The folder the root is unpacked into (a tmpfs).
    pub path: String,
    pub size_mib: u64,
    /// How the pushed root is entered: a chroot (when not declared) or a switch-root into its own init.
    pub how: Option<Enter>,
    /// Started in the chroot, or the init the switch_root hands over to.
    pub command: String,
    /// One shell line, run by `sh -c` on the device (over ssh to the root after a switch-root): `&&`, `||`, a pipe or
    /// `;` join commands, and a quote the line opens must close. It must end with status 0 once the root is started.
    /// Not a list of words: refused at read when empty, with a line break or other control character, or with a quote
    /// that does not close.
    pub check: Option<String>,
    /// Seconds the check may take to hold, tried every second (10 when not declared).
    pub check_wait: Option<u32>,
    /// Kernel filesystems mounted into the root before the chroot, in this order (none when not declared).
    #[serde(default)]
    pub binds: Vec<crate::install::Bind>,
}

/// How the booted image restarts the device when a step fails or the run ends.
#[derive(Debug, Clone, Deserialize, PartialEq, Eq, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct WayBackCommand {
    /// The restart the booted image is told; absent on a boot-only declaration (no connection), whose way back is the
    /// fastboot reboot and only `back_on` is declared.
    pub command: Option<String>,
    /// An enter by switch-root: the command the root is told over ssh once it has taken over (the shell is gone).
    pub root_command: Option<String>,
    /// The host command, as argv (`{serial}` is the device's serial), that ends with status 0 once the device is on its
    /// known good again: the way back is confirmed by it. Needed: a restart that is only sent is never known to have worked.
    pub back_on: Option<Vec<String>>,
    /// Where a declared step starts the device from the slot written: the tool that sends the image it then runs
    /// to its bootloader (sent over the root's ssh, or through the image's own shell where it declares a receiver;
    /// checked by sha256, run), where the slot is set back before the restart - a restart alone would start the slot
    /// written again.
    pub to_bootloader: Option<ToBootloader>,
}

/// The device's own keys of `[device]`: its name, the machine kind of its packages and the variable that holds its
/// serial. A key osfact does not know is refused, naming it.
#[derive(Debug, Clone, Deserialize, PartialEq, Eq, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Identity {
    /// The device's codename, as its package manager names it (vendor-model)
    pub codename: String,
    /// The machine kind of the device's packages (osfact reads it): aarch64, armv7, armhf, x86_64, x86 or riscv64
    pub arch: Option<Arch>,
    /// The environment variable that holds the device's fastboot serial; by default the codename's words and SERIAL
    /// (the codename vendor-model gives VENDOR_MODEL_SERIAL)
    pub serial_env: Option<String>,
}

/// The parts an image of one distribution takes on this device, each with the run that proved it here. A proving run
/// is the device's to say (one commons part is proven on one device and not on another), so it is declared here and
/// not in the part's file.
#[derive(Debug, Clone, Deserialize, PartialEq, Eq, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Composition {
    /// The distribution the image is of, as its distribution.toml names it.
    pub distribution: String,
    /// The parts the image takes beyond the device's own proven ones, in any order (composing derives the order).
    #[serde(default)]
    pub part: Vec<DeclaredPart>,
}

/// One part of a declared image: its name and the run that proved it on this device.
#[derive(Debug, Clone, Deserialize, PartialEq, Eq, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DeclaredPart {
    /// The part's name, as a `parts/` folder holds it (`health/suite`); a part no tree holds is refused at compose.
    pub name: PartName,
    /// The run that proved the part on this device, one word. Absent: the part is unproven and the image brings it up now.
    pub run: Option<String>,
}

impl Composition {
    /// Whether the table lists each part once and each run as one word.
    fn check(&self) -> Result<(), String> {
        let mut seen: Vec<&PartName> = Vec::new();
        for p in &self.part {
            if seen.contains(&&p.name) {
                return Err(format!(
                    "lists part {} twice (a part has one run on a device)",
                    p.name.as_str()
                ));
            }
            seen.push(&p.name);
            if let Some(r) = &p.run {
                if r == "unproven" {
                    return Err(format!(
                        "part {}: a run named \"unproven\" says the opposite (leave `run` out)",
                        p.name.as_str()
                    ));
                }
                if r.is_empty() || r.contains(char::is_whitespace) {
                    return Err(format!(
                        "part {}: its run {r:?} is not one word",
                        p.name.as_str()
                    ));
                }
            }
        }
        Ok(())
    }
}

/// The tables of a declaration that are the device's: the lab's own tables are not osfact's and are not read.
#[derive(Debug, Deserialize, JsonSchema)]
pub struct Declaration {
    pub device: Identity,
    /// The device layer: what each package format is generated from.
    pub layer: Option<Layer>,
    /// The header facts of the device's boot image, and the lab's keys that boot it.
    pub boot: Option<Boot>,
    pub install: Option<InstallTables>,
    /// The parts each distribution's image takes on this device, each with the run that proved it here.
    #[serde(default)]
    pub composition: Vec<Composition>,
    /// The lab's `[images]`, of which osfact reads one key of each image: the sum of its root (`root_sha256`).
    pub images: Option<DeclaredImages>,
}

/// A sha256, as a word: 64 lowercase hex digits. Read once at the edge, so a value that holds one is one.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(try_from = "String")]
#[schemars(with = "String")]
pub struct Sha256Word(String);

impl Sha256Word {
    pub fn new(word: &str) -> Result<Sha256Word, String> {
        let digit = |b: u8| b.is_ascii_digit() || (b'a'..=b'f').contains(&b);
        if word.len() == 64 && word.bytes().all(digit) {
            Ok(Sha256Word(word.to_string()))
        } else {
            Err(format!(
                "{word:?} is not a sha256 (64 lowercase hex digits)"
            ))
        }
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for Sha256Word {
    type Error = String;
    fn try_from(word: String) -> Result<Sha256Word, String> {
        Sha256Word::new(&word)
    }
}

/// `[images]` as osfact reads it: the lab's table of its images, each `[images.NAME]` one. The rest of the table
/// (the lab's `dir`, each image's `path`, `sha256` and the other keys) is the lab's: lpoco-manifest reads and
/// refuses it, and osfact reads here only the key it holds a pack to, leaving every other unread.
#[derive(Debug, Clone, Default, Deserialize, PartialEq, Eq, JsonSchema)]
pub struct DeclaredImages {
    /// The folder the lab's images live in (the lab's; osfact does not read it).
    pub dir: Option<String>,
    #[serde(flatten)]
    named: BTreeMap<String, DeclaredImage>,
}

/// `[images.NAME]` as osfact reads it: only what a pack is held to.
#[derive(Debug, Clone, Default, Deserialize, PartialEq, Eq, JsonSchema)]
pub struct DeclaredImage {
    /// The sha256 of the root image osfact packs for this image: OUT/rootfs.img, the raw ext4 image file, its bytes as
    /// they are (uncompressed, and not in Android's sparse-image format; the host file is a sparse file, whose sum
    /// is of its whole length), the file a `[[install.step]] write = "rootfs"` puts on its partition and reads back
    /// by sha256. `osfact pack now --image NAME` refuses a root whose sum differs. It is not the sum of
    /// `root.tar.gz` (the root a boot from RAM pushes) nor of the boot image (`sha256`). None says the sum is not
    /// declared.
    pub root_sha256: Option<Sha256Word>,
}

impl Declaration {
    /// The declared sum of the root packed for `image`, if its `[images.IMAGE]` declares one.
    pub fn root_sha256(&self, image: &str) -> Option<&Sha256Word> {
        self.images.as_ref()?.named.get(image)?.root_sha256.as_ref()
    }

    /// The images that declare a sum for their root, by name.
    pub fn images_with_a_root_sum(&self) -> Vec<&str> {
        self.images.as_ref().map_or_else(Vec::new, |i| {
            i.named
                .iter()
                .filter(|(_, image)| image.root_sha256.is_some())
                .map(|(name, _)| name.as_str())
                .collect()
        })
    }
}

/// Whether the tables osfact owns in a declaration (device.toml) are ones it reads: every key spelled as osfact
/// spells it, every value of its kind. The one reader of these tables - a program that reads the rest of the file
/// can read them again with this (decision 2026-11-28-osfact-s-tables-in-device-toml-are-read-and).
pub fn check(text: &str) -> Result<Declaration, String> {
    let d: Declaration = toml::from_str(text).map_err(|e| format!("the declaration: {e}"))?;
    if let Some(l) = &d.layer {
        l.validate().map_err(|e| format!("the declaration: {e}"))?;
    }
    if let Some(i) = &d.install {
        for (n, s) in i.step.iter().enumerate() {
            s.check()
                .map_err(|e| format!("the declaration: install step {} {e}", n + 1))?;
        }
        i.lease
            .check()
            .map_err(|e| format!("the declaration: {e}"))?;
    }
    let mut distributions: Vec<&str> = Vec::new();
    for c in &d.composition {
        if distributions.contains(&c.distribution.as_str()) {
            return Err(format!(
                "the declaration: composition of {} is given twice",
                c.distribution
            ));
        }
        distributions.push(&c.distribution);
        c.check()
            .map_err(|e| format!("the declaration: composition of {} {e}", c.distribution))?;
    }
    Ok(d)
}

/// `[install.lease.IMAGE]`: the leases a device's images read, each by the name of its image (the name the lab's
/// `[images.IMAGE]` gives it; that table is the lab's and is not read here).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Leases {
    by_image: BTreeMap<String, Lease>,
    /// The one lease of the whole device, where the table is written in its previous form
    /// (`previous_form::LEASE_OF_THE_DEVICE`): then no image has a lease of its own.
    of_the_device: Option<Lease>,
}

impl<'de> Deserialize<'de> for Leases {
    /// A table of tables. The table of one lease for the whole device (`[install.lease]` with `path`, as osfact
    /// 0.38 read it) is the previous form: read while `previous_form::LEASE_OF_THE_DEVICE` is, then refused naming
    /// the form that replaced it, not as a value of the wrong kind.
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Leases, D::Error> {
        let table = toml::Table::deserialize(d)?;
        if table.values().all(toml::Value::is_table) {
            return toml::Value::Table(table)
                .try_into()
                .map(|by_image| Leases {
                    by_image,
                    of_the_device: None,
                })
                .map_err(serde::de::Error::custom);
        }
        // the previous form has no table in it: a table of both kinds is neither form, and is refused as today's
        let of_both_kinds = table.values().any(toml::Value::is_table);
        if of_both_kinds || !LEASE_OF_THE_DEVICE.is_read() {
            return Err(serde::de::Error::custom(
                "[install.lease] is one table per image, [install.lease.IMAGE] (the image whose init reads the lease): a lease of the whole device would be carried by the plans of its images that read none",
            ));
        }
        toml::Value::Table(table)
            .try_into()
            .map(|lease| Leases {
                by_image: BTreeMap::new(),
                of_the_device: Some(lease),
            })
            .map_err(serde::de::Error::custom)
    }
}

impl Leases {
    /// Whether each lease is named by one word and can be kept by its own values.
    fn check(&self) -> Result<(), String> {
        if let Some(lease) = &self.of_the_device {
            lease.check().map_err(|e| format!("install lease: {e}"))?;
        }
        for (image, lease) in &self.by_image {
            if image.is_empty() || image.contains(char::is_whitespace) {
                return Err(format!(
                    "install lease of image {image:?}: an image's name is one word"
                ));
            }
            lease
                .check()
                .map_err(|e| format!("install lease of image {image}: {e}"))?;
        }
        Ok(())
    }

    /// The lease of each image that reads one, by the image's name. A lease of the whole device (the previous
    /// form) is no image's and is not here.
    pub fn by_image(&self) -> &BTreeMap<String, Lease> {
        &self.by_image
    }

    /// The previous form the table is written in, if it is.
    fn previous_form(&self) -> Option<&'static PreviousForm> {
        self.of_the_device.as_ref().map(|_| &LEASE_OF_THE_DEVICE)
    }

    /// The lease the plan of `image` carries: its own, or none where it declares none. A pack that names no image
    /// is refused where images declare leases: which plan it makes is not known. A lease of the whole device (the
    /// previous form) is carried by every plan, as osfact 0.38 carried it.
    pub fn of(&self, image: Option<&str>) -> Result<Option<&Lease>, String> {
        if let Some(lease) = &self.of_the_device {
            return Ok(Some(lease));
        }
        match image {
            Some(image) => Ok(self.by_image.get(image)),
            None if self.by_image.is_empty() => Ok(None),
            None => Err(format!(
                "[install.lease] declares a lease for {} and the pack names no image: say --image NAME (an image that declares none packs a plan without a lease)",
                self.by_image.keys().map(String::as_str).collect::<Vec<_>>().join(", ")
            )),
        }
    }
}

impl Declaration {
    /// The previous forms this declaration is written in (`previous_form`): each still read, each a warning its
    /// reader gives.
    pub fn previous_forms(&self) -> Vec<&'static PreviousForm> {
        self.install
            .iter()
            .filter_map(|i| i.lease.previous_form())
            .collect()
    }
}
