//! The tables of a declaration (device.toml) that say how the root image reaches the booted image's RAM
//! (`[install.connection]`, `[install.root]`, `[install.way_back]`, `[install.lease.IMAGE]`), and how an image of
//! the device is written to it and started. These types are the one definition: `plan` reads them, and a program
//! that validates the rest of the device.toml (lpoco-manifest) keeps them unread and calls `check`; only its JSON
//! Schema takes these types, so editors still complete a key. What makes the images (osfact) reads none of them,
//! and `image-install` reads nothing else of the file but `[device]` and `[boot] back_wait`: a program that reads a
//! declaration whole calls both readers.

use crate::battery::{BatteryFloor, BatteryQuestion};
use crate::install::{After, Connection, Enter, FromAndroid, RootConnection};
use crate::lease::Lease;
use crate::partition_write::PartitionWrite;
use crate::previous_form::PreviousForm;
use crate::slot::{Android, Slot};
use crate::slot_start::{PartitionRoot, ToBootloader};
use schemars::JsonSchema;
use serde::Deserialize;
use std::collections::BTreeMap;

/// How the packed root image reaches the booted image's RAM and is entered (nothing is written to the device).
/// A key image-install does not know is refused, naming it.
#[derive(Debug, Clone, Deserialize, PartialEq, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct InstallTables {
    /// Where a run that succeeded leaves the device: `stay` (when not declared) or `way-back` (the way back is run after
    /// the good run too, and confirmed by its `back_on`).
    pub after: Option<After>,
    /// The slot the declared steps mean to write (`a` or `b`): a run refuses, before anything is written, where the
    /// device runs from it. A plan of slot steps made without it is not run. Never the kept slot
    /// (`[procedures.promote] kept_slot`).
    pub target_slot: Option<Slot>,
    /// How the host reaches the booted image: a root shell with no login, its address and port.
    pub connection: Option<Connection>,
    /// The root's own ssh once its init runs (an enter by switch-root ends the telnet shell).
    pub root_connection: Option<RootConnection>,
    /// How a phone that runs a system is brought to fastboot before the boot (adb reboot bootloader, or the lab's own).
    pub from_android: Option<FromAndroid>,
    /// The bootloader's variable that answers the battery's voltage. With it, every plan asks as soon as the device
    /// answers in fastboot, before anything is read from it or sent to it, and refuses under `[health]
    /// battery_floor_mv` (needed with it) or with no answer that reads as a voltage; with `ok`, the bootloader's own
    /// word on the charge too. A plan made by `plan --put-back` asks the same and goes on. Without it nothing is asked.
    pub battery: Option<BatteryQuestion>,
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
    /// The root on a partition, read-only under a tmpfs overlay, handed over to by switch-root: the one a declared step
    /// wrote, entered once the device is started from that slot (a `start` step); or, on a device without slots, the
    /// partition of the partlabel `[install.partition_write]` writes `rootfs` to, entered by the image booted from
    /// RAM (install-partition-root.toml).
    pub partition_root: Option<PartitionRoot>,
    /// A device without slots: the images written to partitions of declared partlabels by the image booted from RAM,
    /// each read back, refused without the files of the way back. A boot from RAM alone writes nothing; this table
    /// makes its own plan (install-write.toml). Not declared beside `[[install.step]]`.
    pub partition_write: Option<PartitionWrite>,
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

/// `[install.lease.IMAGE]`: the leases a device's images read, each by the name of its image (the name the lab's
/// `[images.IMAGE]` gives it; that table is the lab's and is not read here).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Leases {
    by_image: BTreeMap<String, Lease>,
}

impl<'de> Deserialize<'de> for Leases {
    /// A table of tables. One lease for the whole device (`[install.lease]` with `path`, as osfact 0.38 read it) is
    /// refused naming the form that replaced it, not as a value of the wrong kind.
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Leases, D::Error> {
        let table = toml::Table::deserialize(d)?;
        if !table.values().all(toml::Value::is_table) {
            return Err(serde::de::Error::custom(
                "[install.lease] is one table per image, [install.lease.IMAGE] (the image whose init reads the lease): a lease of the whole device would be carried by the plans of its images that read none",
            ));
        }
        toml::Value::Table(table)
            .try_into()
            .map(|by_image| Leases { by_image })
            .map_err(serde::de::Error::custom)
    }
}

impl Leases {
    /// Whether each lease is named by one word and can be kept by its own values.
    fn check(&self) -> Result<(), String> {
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

    /// The lease of each image that reads one, by the image's name.
    pub fn by_image(&self) -> &BTreeMap<String, Lease> {
        &self.by_image
    }

    /// The lease the plan of `image` carries: its own, or none where it declares none. A pack that names no image
    /// is refused where images declare leases: which plan it makes is not known.
    pub fn of(&self, image: Option<&str>) -> Result<Option<&Lease>, String> {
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

/// The refusal of a declaration that says no `[boot]`, where a plan needs its back_wait.
const NO_BOOT: &str = "the declaration has no [boot] table";

/// `[device]` as image-install reads it: the codename a set must be for, and the variable that holds the serial.
/// `arch` is taken and not read: it is what the images are made for. The keys are osfact's `[device]` (its
/// `declaration::Identity`), which this program does not depend on; a test of lpoco-manifest, which reads both,
/// holds the two to the same keys.
#[derive(Debug, Clone, Deserialize, PartialEq, Eq, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Identity {
    /// The device's codename, as its package manager names it (vendor-model)
    pub codename: String,
    /// The machine kind of the device's packages (what makes the images reads it)
    pub arch: Option<String>,
    /// The environment variable that holds the device's fastboot serial; by default the codename's words and SERIAL
    /// (the codename vendor-model gives VENDOR_MODEL_SERIAL)
    pub serial_env: Option<String>,
}

/// What image-install reads of a declaration: who the device is, how long its way back waits, how an image
/// reaches it, which slot is kept and - where `[install.battery]` asks for it - the battery's floor. Every other
/// table, and every other key of `[boot]`, `[health]` and `[procedures.promote]`, is osfact's or the lab's and is not
/// read here.
#[derive(Debug, Deserialize)]
pub struct DeclaredInstall {
    pub device: Identity,
    boot: Option<BootWait>,
    pub install: Option<InstallTables>,
    procedures: Option<Procedures>,
    health: Option<Health>,
}

/// `[health]` is the lab's; its `battery_floor_mv` is the device's one declaration of the floor. Its form is looked at
/// only where `[install.battery]` asks for it: a declaration that does not ask is read as before, whatever it says.
#[derive(Debug, Deserialize)]
struct Health {
    battery_floor_mv: Option<toml::Value>,
}

/// `[procedures]`, of which only the promote procedure's kept slot is read.
#[derive(Debug, Deserialize)]
struct Procedures {
    promote: Option<Promote>,
}

/// `[procedures.promote]` is lpoco-promote's: its `kept_slot` is the one declaration of the slot never written.
#[derive(Debug, Deserialize)]
struct Promote {
    kept_slot: Option<Slot>,
}

#[derive(Debug, Deserialize)]
struct BootWait {
    back_wait: Option<u32>,
}

impl DeclaredInstall {
    /// Seconds the way back waits (`[boot] back_wait`), which every plan carries.
    pub(crate) fn back_wait(&self) -> Result<u32, String> {
        Ok(self
            .boot
            .as_ref()
            .ok_or(NO_BOOT)?
            .back_wait
            .ok_or("[boot] says no back_wait (seconds the way back waits)")?)
    }

    /// The slot the declaration keeps (`[procedures.promote] kept_slot`), which every plan of slot steps carries.
    pub(crate) fn kept_slot(&self) -> Option<Slot> {
        self.procedures.as_ref()?.promote.as_ref()?.kept_slot
    }

    /// The battery's question and floor, which every plan carries where `[install.battery]` is declared.
    pub(crate) fn battery(&self) -> Option<BatteryFloor> {
        let question = self.install.as_ref()?.battery.as_ref()?;
        let floor = self.health.as_ref()?.battery_floor_mv.as_ref()?;
        Some(BatteryFloor {
            variable: question.variable.clone(),
            floor_mv: u32::try_from(floor.as_integer()?).ok()?,
            not_passed: Default::default(),
            ok: question.ok.clone(),
        })
    }

    /// The previous forms this declaration is written in (`previous_form`): each still read, each a warning its
    /// reader gives. No form is between two releases now; the next one to be replaced is named here.
    pub fn previous_forms(&self) -> Vec<&'static PreviousForm> {
        Vec::new()
    }
}

/// The values of a declaration that `DeclaredInstall` takes - `[device]`, `[boot] back_wait`, `[install]`,
/// `[procedures.promote] kept_slot` and, with `[install.battery]`, `[health] battery_floor_mv` - as the file writes
/// them, and nothing of the rest of it. A plan names their sum (`crate::declaration`). Refused as `check` refuses.
pub(crate) fn values_read(text: &str) -> Result<toml::Table, String> {
    // every field the reader takes is kept below: a new one, of either type, stops the build here until it is
    let DeclaredInstall {
        device: _,
        boot: None | Some(BootWait { back_wait: _ }),
        install,
        procedures:
            None
            | Some(Procedures {
                promote: None | Some(Promote { kept_slot: _ }),
            }),
        health: None
        | Some(Health {
            battery_floor_mv: _,
        }),
    } = check(text)?;
    let mut file: toml::Table =
        toml::from_str(text).map_err(|e| format!("the declaration: {e}"))?;
    let back_wait = file.get("boot").and_then(|b| b.get("back_wait")).cloned();
    let kept = file
        .get("procedures")
        .and_then(|p| p.get("promote")?.get("kept_slot"))
        .cloned();
    // the floor is read only for the question: without one, a plan stays as it was whatever `[health]` says
    let floor = file
        .get("health")
        .and_then(|h| h.get("battery_floor_mv"))
        .cloned()
        .filter(|_| install.is_some_and(|i| i.battery.is_some()));
    file.retain(|key, _| key == "device" || key == "install");
    let one = |key: &str, value: toml::Value| toml::Table::from_iter([(key.to_string(), value)]);
    if let Some(floor) = floor {
        file.insert("health".to_string(), one("battery_floor_mv", floor).into());
    }
    if let Some(back_wait) = back_wait {
        file.insert("boot".to_string(), one("back_wait", back_wait).into());
    }
    if let Some(kept) = kept {
        let promote = one("kept_slot", kept).into();
        file.insert("procedures".to_string(), one("promote", promote).into());
    }
    Ok(file)
}

/// Whether the [install] of a declaration (device.toml) is one image-install reads: every key spelled as it spells
/// it, every value of its kind. The one reader of these tables; the refusal is worded as osfact's of the rest of the
/// file ("the declaration: ...").
pub fn check(text: &str) -> Result<DeclaredInstall, String> {
    let d: DeclaredInstall = toml::from_str(text).map_err(|e| format!("the declaration: {e}"))?;
    if let Some(i) = &d.install {
        for (n, s) in i.step.iter().enumerate() {
            s.check()
                .map_err(|e| format!("the declaration: install step {} {e}", n + 1))?;
        }
        i.lease
            .check()
            .map_err(|e| format!("the declaration: {e}"))?;
        crate::partition_write::check_declared(i).map_err(|e| format!("the declaration: {e}"))?;
        crate::slot_start::check_declared(i).map_err(|e| format!("the declaration: {e}"))?;
        if let Some(question) = &i.battery {
            crate::battery::check_question(&question.variable, question.ok.as_ref())
                .map_err(|e| format!("the declaration: {e}"))?;
            if d.battery().is_none() {
                return Err("the declaration: [install.battery] asks the bootloader for the battery and [health] declares no battery_floor_mv, a whole number of millivolts, to hold its answer to".into());
            }
        }
    }
    Ok(d)
}
