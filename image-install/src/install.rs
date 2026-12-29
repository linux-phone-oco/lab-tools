//! install.toml: how one packed image reaches a device, read, listed (`commands`) and run (`run`).
//! The skeleton knows one way and nothing is written to the device: boot an image from RAM over fastboot (step
//! `boot-from-ram`), push the root image - compressed, its sha256 checked on the device - into RAM over the
//! declared connection (`push`), enter it (`enter`, by chroot), and on any failure the declared way back.
//! Where the booted image restarts the device by itself unless a host keeps a lease ahead, the plan declares it
//! (`lease`) and the run keeps it beside its steps, to its end (`crate::lease`).
//! A second kind of plan writes to the device (`slot_step`, `crate::slot`): an image to a place of the slot the
//! device is not on, read back from the device, and that slot made the one it starts from; it has no RAM step.
//! It may go on to start the device from that slot, keep the lease from its image's answer and enter the root on
//! the partition it wrote (`crate::slot_start`).
//! What a plan does not allow (a write to the slot the device runs from or to a place of no slot, an unknown
//! transport, an entry it does not run) does not parse: a refused plan fails at `read`, naming the value.
//! A device without slots has a third kind (`partition_write`, `crate::partition_write`): a writer booted from RAM,
//! then the image of one partition, named by its partlabel, written and read back (`run_partition`).
//!
//! The device is reached through the `Device` trait: `device::Live` is the real one (fastboot, a root shell over
//! TCP, a pushed stream), a test brings a stand-in.

use crate::battery::{self, BatteryFloor};
use crate::declaration::Declaration;
use crate::lease::{HandedOver, Keeper, Lease};
use crate::partition_run::{self, Reached, Real};
use crate::partition_write::{self, PartitionWrite};
use crate::slot::{self, Android, Slot, SlotStep};
use crate::slot_start::{self, PartitionRoot, ToBootloader};
use image_set::digest;
use serde::{Deserialize, Serialize};
use std::borrow::Cow;
use std::time::{Duration, Instant};

/// Seconds an enter's check may take to hold when the plan does not declare `check_wait`.
pub const DEFAULT_CHECK_WAIT: u32 = 10;

#[derive(Deserialize, Serialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Plan {
    pub install: Install,
}

#[derive(Deserialize, Serialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Install {
    pub device: String,
    /// The environment variable that holds the device's serial; every fastboot call names it.
    pub serial_env: String,
    /// The slot a plan of slot steps means to write, as the declaration's `[install] target_slot` names it: the run
    /// refuses, before anything is written, where the device runs from it. A plan of slot steps without it is not
    /// run: the device is asked nothing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_slot: Option<Slot>,
    /// The slot never written, as the declaration's `[procedures.promote] kept_slot` says it: a run that would write
    /// it refuses before anything is written.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kept_slot: Option<Slot>,
    /// The declaration the plan was made from: `run` refuses the plan while that file reads differently. A plan that
    /// names none (made by hand, or before a plan named one) is run unchecked, and the run says so.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub declaration: Option<Declaration>,
    /// How the host reaches the booted image (a root shell and a port to push to); needed by `push` and `enter`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub connection: Option<Connection>,
    /// How the host reaches the root once its own init runs (an enter by switch-root ends the telnet shell): ssh.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub root_connection: Option<RootConnection>,
    /// How a phone that runs a system is brought to fastboot before step 1 (a run started there stops at it
    /// otherwise); a phone already in fastboot is left as it is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from_android: Option<FromAndroid>,
    /// The battery's question and floor, asked of the bootloader as soon as the device answers in fastboot, before
    /// anything is read from it or sent to it (`crate::battery`); the way back asks nothing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub battery: Option<BatteryFloor>,
    /// The boot lease the host keeps while the steps run, where the booted image restarts the device by itself
    /// unless one is ahead: written every period from the connection's answer to the plan's end, then left to lapse.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lease: Option<Lease>,
    /// What the device's Android needs said for a slot step: where an image is staged, the partitions by name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub android: Option<Android>,
    pub image: Vec<Image>,
    /// The steps that write to the device, run first and in order: an image to a place of the slot the device is not
    /// on, read back from the device, that slot made the one it starts from, and the device started from it
    /// (`crate::slot`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[schemars(with = "Vec<crate::slot::SlotStepText>")]
    pub slot_step: Vec<SlotStep>,
    /// The root on a partition the slot steps wrote, entered once the device is started from that slot
    /// (`crate::slot_start`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub partition_root: Option<PartitionRoot>,
    /// The images written to named partitions by the image booted from RAM, on a device without slots
    /// (`crate::partition_write`). Its plan's one step is that boot.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub partition_write: Option<PartitionWrite>,
    /// The steps of a boot from RAM (nothing written): the boot, the push of the root image, its entry. A plan of
    /// slot steps has none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub step: Vec<Step>,
    /// What a run that went through every step leaves: the device where the last step put it (`stay`, the default:
    /// a real install stays) or taken back by the declared way back (`way-back`: a test run returns). A failed step
    /// always takes the way back.
    #[serde(default, skip_serializing_if = "After::is_default")]
    pub after: After,
    pub way_back: WayBack,
}

/// Where a run that succeeded leaves the device.
#[derive(
    Deserialize, Serialize, Clone, Copy, PartialEq, Eq, Debug, Default, schemars::JsonSchema,
)]
#[serde(rename_all = "kebab-case")]
pub enum After {
    #[default]
    Stay,
    WayBack,
}

impl After {
    fn is_default(&self) -> bool {
        *self == After::Stay
    }
}

/// How a phone that runs a system (Android, or a root of the lab's own) reaches fastboot: three host commands, each as
/// argv (`{serial}` is the device's serial), never run through a shell.
#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(rename = "InstallFromAndroid")]
pub struct FromAndroid {
    /// Ends with status 0 while the phone answers in the system a run starts from (adb get-state; the lab's own way in).
    pub probe: Vec<String>,
    /// Sends the phone to its bootloader (adb reboot bootloader).
    pub reboot: Vec<String>,
    /// Ends with status 0 while the phone answers in fastboot (fastboot getvar product).
    pub fastboot: Vec<String>,
    /// Seconds the phone may take to answer in fastboot after `reboot`.
    pub wait: u32,
    /// Seconds one run of `probe` may take before it is ended, 1 to 120; 5 where not said, and in a wait for the
    /// system to answer 10.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "probe_wait_in_range"
    )]
    #[schemars(range(min = 1, max = PROBE_WAIT_MOST_S))]
    pub probe_wait: Option<u32>,
}

/// The longest one run of the probe can be declared to take.
const PROBE_WAIT_MOST_S: u32 = 120;

/// Out of its range the time is refused by every reader: of a plan, of a declaration's check, of the probe.
fn probe_wait_in_range<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<u32>, D::Error> {
    let s = u32::deserialize(d)?;
    match (1..=PROBE_WAIT_MOST_S).contains(&s) {
        true => Ok(Some(s)),
        false => Err(serde::de::Error::custom(format!(
            "probe_wait is 1 to {PROBE_WAIT_MOST_S} seconds, not {s}"
        ))),
    }
}

impl FromAndroid {
    fn argvs(&self) -> [(&'static str, &Vec<String>); 3] {
        [
            ("probe", &self.probe),
            ("reboot", &self.reboot),
            ("fastboot", &self.fastboot),
        ]
    }
}

/// The root's own sshd: the host's `ssh` is run with these, never through a shell.
#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(rename = "InstallRootConnection")]
pub struct RootConnection {
    pub address: String,
    pub port: u16,
    pub user: String,
    /// The private key's absolute path on the host.
    pub key: String,
    /// Seconds the root's sshd may take to answer after the handover.
    pub wait: u32,
}

impl RootConnection {
    /// `user@address:port`, as the dry run and the log say it.
    pub fn destination(&self) -> String {
        format!("{}@{}:{}", self.user, self.address, self.port)
    }
}

#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(rename = "InstallConnection")]
pub struct Connection {
    pub address: String,
    /// The port of a root shell with no login (telnetd); one command at a time, its end marked.
    pub shell_port: u16,
    /// Seconds the shell may take to answer after the boot.
    pub wait: u32,
    /// With a `start` slot step that hands the device over: one shell line, run by `sh -c` in the started image's own
    /// shell once it answers and before the root is entered, that prints the slot the image started from as a
    /// suffix, `_a` or `_b` (what the device's kernel was told on its command line, or its own way of saying). It
    /// must name the slot written and activated: the bootloader that started another one is seen before the root
    /// on the partition written is entered. Not declared, the image's slot is not asked.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub started_slot: Option<String>,
}

impl Connection {
    /// The connection of a plan that starts no slot (a boot from RAM, a start left to itself): the line that asks
    /// a started image its slot belongs to a start that hands the device over, and is left out.
    pub fn without_started_slot(self) -> Connection {
        Connection {
            started_slot: None,
            ..self
        }
    }
}

#[derive(Deserialize, Serialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Image {
    pub name: String,
    pub file: String,
    /// The sha256 of the file as it is sent (a compressed image: the compressed file's).
    pub sha256: String,
    /// How the file is compressed, if it is: the device unpacks it as `enter` says.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub compression: Option<Compression>,
}

#[derive(Deserialize, Serialize, Clone, Copy, PartialEq, Eq, Debug, schemars::JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Compression {
    Gzip,
    Xz,
}

impl Compression {
    /// The device's command that writes the unpacked tar to its stdout.
    fn unpack(self, file: &str) -> Result<String, String> {
        let file = path(file).map_err(|e| format!("{file:?}: {e}"))?;
        Ok(match self {
            Compression::Gzip => format!("gzip -dc {file}"),
            Compression::Xz => format!("xz -dc {file}"),
        })
    }
}

#[derive(Deserialize, Serialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Step {
    #[serde(rename = "do")]
    pub action: StepAction,
    /// The image the step sends (boot-from-ram: the boot image; push, enter: the root image).
    pub write: String,
    pub via: Transport,
    /// push: the device's port the receiver listens on, the receiver's command, where it writes the file, and the
    /// seconds the whole push may take to end.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub port: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub receive: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wait: Option<u32>,
    /// enter: how (chroot), the folder the root is unpacked into (a tmpfs of `size_mib`), the command started in it
    /// and a command that must succeed once it is started.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub how: Option<Enter>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub root: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size_mib: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub command: Option<String>,
    /// One shell line, run by `sh -c` on the device (over ssh to the root after a switch-root): `&&`, `||`, a pipe or
    /// `;` join commands, and a quote the line opens must close. It must end with status 0 once the root is started.
    /// Not a list of words: refused at read when empty, with a line break or other control character, or with a quote
    /// that does not close.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub check: Option<String>,
    /// enter: seconds the check may take to hold, tried every second ([`DEFAULT_CHECK_WAIT`] when not declared).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub check_wait: Option<u32>,
    /// enter: the kernel's filesystems mounted into the root after it is unpacked and before the chroot, in this order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub binds: Vec<Bind>,
}

/// A kernel filesystem a root needs inside it (services such as a device manager, a bus or udev read them), named
/// by the place it takes in the root. The device's data declares which; image-install knows how each is mounted.
#[derive(Deserialize, Serialize, Clone, Copy, PartialEq, Eq, Debug, schemars::JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Bind {
    /// /proc, a `proc` filesystem.
    Proc,
    /// /sys, a `sysfs` filesystem.
    Sys,
    /// /dev, a bind of the host's /dev.
    Dev,
    /// /dev/pts, a `devpts` filesystem (after `dev`: a bind does not carry it).
    DevPts,
    /// /run, a tmpfs.
    Run,
}

impl Bind {
    /// The folder in the root it is mounted on.
    fn target(self) -> &'static str {
        match self {
            Bind::Proc => "proc",
            Bind::Sys => "sys",
            Bind::Dev => "dev",
            Bind::DevPts => "dev/pts",
            Bind::Run => "run",
        }
    }

    /// The mount's arguments before the target folder.
    fn mount_args(self) -> &'static str {
        match self {
            Bind::Proc => "-t proc proc",
            Bind::Sys => "-t sysfs sysfs",
            Bind::Dev => "--bind /dev",
            Bind::DevPts => "-t devpts devpts",
            Bind::Run => "-t tmpfs tmpfs",
        }
    }

    fn name(self) -> &'static str {
        match self {
            Bind::Proc => "proc",
            Bind::Sys => "sys",
            Bind::Dev => "dev",
            Bind::DevPts => "dev-pts",
            Bind::Run => "run",
        }
    }
}

impl Step {
    pub fn boot_from_ram(image: &str) -> Step {
        Step {
            action: StepAction::BootFromRam,
            write: image.into(),
            via: Transport::Fastboot,
            port: None,
            receive: None,
            to: None,
            wait: None,
            how: None,
            root: None,
            size_mib: None,
            command: None,
            check: None,
            check_wait: None,
            binds: Vec::new(),
        }
    }
}

#[derive(Deserialize, Serialize, Clone, Copy, PartialEq, Eq, Debug, schemars::JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum StepAction {
    BootFromRam,
    Push,
    Enter,
}

#[derive(Deserialize, Serialize, Clone, Copy, PartialEq, Eq, Debug, schemars::JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Transport {
    Fastboot,
    /// A stream to a port of the booted image.
    Network,
    /// Commands in the booted image's root shell.
    Shell,
}

/// How a pushed root is entered. A chroot keeps the ramdisk's shell the run reads; a switch_root replaces the init
/// that shell belongs to, so the plan names the root's own connection (ssh) and its way back from the root, and the
/// check and the way back go there (decisions 2026-11-28-osfact-enter-by-chroot, amended by
/// 2026-11-28-test-image-boots-its-root-by-a-real-init).
#[derive(Deserialize, Serialize, Clone, Copy, PartialEq, Eq, Debug, schemars::JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Enter {
    Chroot,
    SwitchRoot,
}

#[derive(Deserialize, Serialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct WayBack {
    pub via: Transport,
    #[serde(rename = "do")]
    pub action: WayBackAction,
    pub wait: u32,
    /// via shell: the command the booted image is told to restart the device with.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub command: Option<String>,
    /// Once the root has taken over (an enter by switch-root) the shell is gone: the command the root is told over
    /// ssh instead.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub root_command: Option<String>,
    /// What the way back is confirmed by: a command run on the host, as argv (`{serial}` is the device's serial),
    /// that ends with status 0 once the device is on its known good again - and only then: the image it came
    /// from must not answer it. Needed when the way back is sent through the shell (a shell that is told to
    /// restart the device says nothing of whether it did).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub back_on: Option<Vec<String>>,
    /// A plan that starts the device from the slot it wrote: how the image it runs is told to reach its bootloader,
    /// where the slot is set back before the restart (`crate::slot_start`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to_bootloader: Option<ToBootloader>,
}

#[derive(Deserialize, Serialize, schemars::JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum WayBackAction {
    Reboot,
}

pub fn read(text: &str) -> Result<Plan, String> {
    let plan: Plan = toml::from_str(text)
        .map_err(|e| format!("image-install refuses this install.toml: {e}"))?;
    let i = &plan.install;
    // a refusal names the plan's own file, where the plan says which it is
    let name = match &i.partition_write {
        Some(_) => crate::plan::WRITE_PLAN,
        None => "install.toml",
    };
    let refuse = |why: String| Err(format!("image-install refuses this {name}: {why}"));
    if let Some(d) = &i.declaration {
        // a relative path would be looked for from wherever a run stands, not found, and the plan run unchecked
        if !std::path::Path::new(&d.path).is_absolute() {
            return refuse(format!(
                "[install.declaration] path = {:?}: it is absolute",
                d.path
            ));
        }
    }
    if let Err(why) = slot::check(i)
        .and_then(|()| partition_write::check_plan(i))
        .and_then(|()| battery::check_plan(i))
    {
        return refuse(why);
    }
    match (i.slot_step.is_empty(), i.step.first().map(|s| s.action)) {
        (true, Some(StepAction::BootFromRam)) | (false, None) => {}
        (true, _) => return refuse("it has no boot step first".into()),
        (false, Some(_)) => {
            return refuse(
                "a plan of slot steps has no step of a boot from RAM (`step`): it starts the device from the slot it wrote by a `start` slot step, and enters the root by [install.partition_root]".into(),
            )
        }
    }
    for (n, s) in i.step.iter().enumerate() {
        let at = format!("step {} ({:?} {})", n + 1, s.action, s.write);
        if !i.image.iter().any(|m| m.name == s.write) {
            return refuse(format!(
                "{at} writes image '{}', which {name} does not list",
                s.write
            ));
        }
        let need = |v: bool, what: &str| -> Result<(), String> {
            if v {
                Ok(())
            } else {
                Err(format!(
                    "image-install refuses this {name}: {at} needs {what}"
                ))
            }
        };
        if s.action != StepAction::Enter && !s.binds.is_empty() {
            return refuse(format!("{at}: binds belong to an enter step"));
        }
        match s.action {
            StepAction::BootFromRam => need(s.via == Transport::Fastboot, "via = \"fastboot\"")?,
            StepAction::Push => {
                need(i.connection.is_some(), "[install.connection]")?;
                need(s.via == Transport::Network, "via = \"network\"")?;
                need(
                    s.port.is_some() && s.receive.is_some() && s.to.is_some() && s.wait.is_some(),
                    "port, receive, to and wait",
                )?;
            }
            StepAction::Enter => {
                need(i.connection.is_some(), "[install.connection]")?;
                need(s.via == Transport::Shell, "via = \"shell\"")?;
                need(
                    s.root.is_some() && s.size_mib.is_some() && s.command.is_some(),
                    "root, size_mib and command",
                )?;
                match s.how {
                    Some(Enter::Chroot) => {}
                    Some(Enter::SwitchRoot) => {
                        need(
                            i.root_connection.is_some(),
                            "[install.root_connection] (the root's ssh: once its init runs the shell is gone)",
                        )?;
                        need(
                            i.way_back.root_command.is_some(),
                            "a way_back root_command (sent over ssh once the root has taken over)",
                        )?;
                        need(
                            s.check.is_some(),
                            "a check (it answers over ssh: the only proof the root took over)",
                        )?;
                        if !s.binds.is_empty() {
                            return refuse(format!(
                                "{at}: binds belong to a chroot (the root's own init mounts what it needs after a switch-root)"
                            ));
                        }
                        if n + 1 != i.step.len() {
                            return refuse(format!(
                                "{at}: no step may follow a switch-root enter (the shell and the push port are gone after it)"
                            ));
                        }
                    }
                    None => need(false, "how")?,
                }
                for (k, b) in s.binds.iter().enumerate() {
                    if s.binds[..k].contains(b) {
                        return refuse(format!("{at}: binds lists \"{}\" twice", b.name()));
                    }
                    if *b == Bind::Dev && s.binds[..k].contains(&Bind::DevPts) {
                        return refuse(format!("{at}: binds lists \"dev-pts\" before \"dev\" (the bind of dev would cover it)"));
                    }
                }
                if s.check_wait.is_some() {
                    need(s.check.is_some(), "a check (check_wait needs a check)")?;
                    need(s.check_wait != Some(0), "check_wait of at least 1 second")?;
                }
                need(
                    i.step[..n]
                        .iter()
                        .any(|p| p.action == StepAction::Push && p.write == s.write),
                    "a push of the same image before it",
                )?;
            }
        }
    }
    // slot::check has held a plan of slot steps' own root connection
    let switches = i
        .step
        .iter()
        .any(|s| s.action == StepAction::Enter && s.how == Some(Enter::SwitchRoot));
    // a root on a partlabel is handed over to by switch-root with no step of its own that says so
    // (`slot_start::check_labelled`)
    let hands_over = switches || (i.slot_step.is_empty() && i.partition_root.is_some());
    if !hands_over && i.slot_step.is_empty() && i.root_connection.is_some() {
        return refuse(
            "[install.root_connection] belongs to a plan with a switch-root enter".into(),
        );
    }
    if !hands_over && i.way_back.root_command.is_some() {
        return refuse(
            "the way back's root_command belongs to a plan with a switch-root enter".into(),
        );
    }
    if let Some(rc) = &i.root_connection {
        for (key, v) in [("address", &rc.address), ("user", &rc.user)] {
            if v.is_empty()
                || v.starts_with('-')
                || v.chars()
                    .any(|c| c.is_control() || c.is_whitespace() || c == '@')
            {
                return refuse(format!(
                    "root_connection {key} = {v:?}: it is one word that does not start with `-` (ssh would read an option)"
                ));
            }
        }
        if let Err(why) = path(&rc.key) {
            return refuse(format!("root_connection key = {:?}: {why}", rc.key));
        }
    }
    if let Some(c) = &i.way_back.root_command {
        // one shell line of the root, like the way back's own command
        if c.is_empty() || c.chars().any(char::is_control) {
            return refuse(format!(
                "way_back root_command = {c:?}: it is one non-empty shell line"
            ));
        }
    }
    if i.way_back.via == Transport::Shell && i.way_back.command.is_none() {
        return refuse("the way back via shell needs a command".into());
    }
    if i.way_back.via == Transport::Shell && i.way_back.back_on.is_none() {
        return refuse(
            "the way back via shell needs back_on (the host command that ends with status 0 once the device is on its known good: a restart that is only sent is never known to have worked)".into(),
        );
    }
    if let Some(l) = &i.lease {
        if i.connection.is_none() {
            return refuse(
                "[install.lease] needs [install.connection]: the lease is written in the booted image's shell".into(),
            );
        }
        if let Err(why) = l.check().and_then(|()| l.check_bounds(&bounds(i))) {
            return refuse(format!("lease: {why}"));
        }
    }
    if let Some(f) = &i.from_android {
        for (key, argv) in f.argvs() {
            if !argv_ok(argv) {
                return refuse(format!(
                    "from_android {key} is empty (it names a command and its arguments)"
                ));
            }
            if !argv.iter().any(|w| w.contains("{serial}")) {
                return refuse(format!(
                    "from_android {key} does not name {{serial}} (a second device on the bus must never be touched)"
                ));
            }
        }
        if f.wait == 0 {
            return refuse("from_android wait is at least 1 second".into());
        }
    }
    if i.way_back.back_on.as_ref().is_some_and(|c| !argv_ok(c)) {
        return refuse(
            "the way back's back_on is empty (it names a command and its arguments)".into(),
        );
    }
    // every value that reaches a shell line of the device must be sayable as one literal: refused here, naming it
    let mut quoted = Vec::new();
    for (n, s) in i.step.iter().enumerate() {
        let at = format!("step {} ({:?} {})", n + 1, s.action, s.write);
        let mut say = |key: &str, v: &Option<String>, form: Form| {
            if let Some(v) = v {
                let r = match form {
                    Form::Path => path(v),
                    Form::Words => command_line(v),
                    Form::ShellLine => shell_line(v),
                };
                if let Err(why) = r {
                    quoted.push(format!("{at}: {key} = {v:?}: {why}"));
                }
            }
        };
        say("to", &s.to, Form::Path);
        say("root", &s.root, Form::Path);
        say("receive", &s.receive, Form::Words);
        say("command", &s.command, Form::Words);
        say("check", &s.check, Form::ShellLine);
    }
    if let Some(c) = &i.way_back.command {
        if c.chars().any(char::is_control) {
            quoted.push(format!("way_back command = {c:?}: it is one shell line"));
        }
    }
    if let Some(first) = quoted.first() {
        return refuse(first.clone());
    }
    // a plan of slot steps brings the device to its bootloader first: its restart is fastboot's, with a connection too
    if i.slot_step.is_empty() && i.connection.is_some() && i.way_back.via != Transport::Shell {
        return refuse(
            "with a connection the way back is via shell: after the boot the device is not in fastboot".into(),
        );
    }
    // a plan of slot steps ends in the bootloader or in Android, never in a booted image: its restart is fastboot's
    if !i.step.is_empty() && i.after == After::WayBack && i.way_back.via != Transport::Shell {
        return refuse(
            "after = way-back needs a way back via shell: a good run has left fastboot, and a fastboot reboot there fails (declare [install.connection])".into(),
        );
    }
    if i.way_back.via == Transport::Network {
        return refuse("the way back cannot be via network".into());
    }
    Ok(plan)
}

/// The seconds a plan declares for what it waits on after the boot, in order: the connection's answer, each push,
/// the root's sshd and each enter's check (what a step runs between them is not declared and not counted).
fn bounds(i: &Install) -> Vec<(String, u32)> {
    let mut v = Vec::new();
    if let Some(c) = &i.connection {
        v.push(("the connection's wait".to_string(), c.wait));
    }
    for s in &i.step {
        match s.action {
            StepAction::BootFromRam => {}
            StepAction::Push => v.push((format!("the push of {}", s.write), s.wait.unwrap_or(0))),
            StepAction::Enter => {
                if let (Some(Enter::SwitchRoot), Some(rc)) = (s.how, &i.root_connection) {
                    v.push(("the root's sshd".to_string(), rc.wait));
                }
                if s.check.is_some() {
                    v.push((
                        format!("the check of {}", s.write),
                        s.check_wait.unwrap_or(DEFAULT_CHECK_WAIT),
                    ));
                }
            }
        }
    }
    v.extend(slot_start::bounds(i));
    v.extend(partition_write::bounds(i));
    v
}

/// A host command as argv: a program and its arguments, no control character in any word.
fn argv_ok(argv: &[String]) -> bool {
    !argv.is_empty() && !argv[0].is_empty() && !argv.iter().any(|w| w.chars().any(char::is_control))
}

/// One value as one literal word of a device shell line. A newline would end the line the shell reads and a NUL
/// cannot be said: both are refused.
pub(crate) fn word(v: &str) -> Result<String, String> {
    if v.is_empty() {
        return Err("it is empty".into());
    }
    if v.chars().any(char::is_control) {
        return Err("it holds a control character (a line break, ^C, NUL ...)".into());
    }
    shlex::try_quote(v)
        .map(|q| q.into_owned())
        .map_err(|e| format!("it cannot be quoted: {e}"))
}

/// A command of the plan (the receiver, the entered root's command, a check) as a device shell line: split into
/// words by the shell's own quoting rules (the author quotes a word that holds a space) and every word quoted again,
/// so a `;`, a `$(...)` or a redirection in it is an argument, never shell syntax.
pub(crate) fn command_line(v: &str) -> Result<String, String> {
    let words = shlex::split(v).ok_or("its quotes do not close")?;
    if words.is_empty() {
        return Err("it is empty".into());
    }
    words
        .iter()
        .map(|w| word(w))
        .collect::<Result<Vec<_>, _>>()
        .map(|w| w.join(" "))
}

/// How a value of the plan is said on the device: as one path, as the words of one command, or as one shell line.
#[derive(Clone, Copy)]
enum Form {
    Path,
    Words,
    ShellLine,
}

/// A check as the device is told it: one shell line, run as written by `sh -c`, so `&&`, `||`, a pipe or `;` join
/// commands (as the way back's own command already does; Docker's shell form says the same). Refused when it is not
/// one line of one piece: empty, a line break or other control character, a quote that does not close.
pub(crate) fn shell_line(v: &str) -> Result<String, String> {
    if v.trim().is_empty() {
        return Err("it is empty (the check is one shell line, run by sh -c)".into());
    }
    if v.chars().any(char::is_control) {
        return Err("it holds a control character (the check is one shell line, run by sh -c: no line break, ^C, NUL ...)".into());
    }
    if shlex::split(v).is_none() {
        return Err("its quotes do not close (the check is one shell line, run by sh -c)".into());
    }
    Ok(format!("sh -c {}", word(v)?))
}

pub(crate) fn image<'a>(i: &'a Install, name: &str) -> &'a Image {
    i.image
        .iter()
        .find(|m| m.name == name)
        .expect("read checked that every step's image is listed")
}

pub(crate) fn basename(file: &str) -> &str {
    file.rsplit('/').next().unwrap_or(file)
}

/// The commands of a plan in order, the way back last; of a plan of writes, the writes of every partition.
pub fn commands(plan: &Plan) -> Result<Vec<String>, String> {
    commands_for(plan, None)
}

/// The commands of a run of a plan of writes that names the partition `label`; of a plan of writes with no name,
/// those of every partition. A name is refused for another kind of plan, and where the plan writes no such partition.
pub fn commands_for(plan: &Plan, label: Option<&str>) -> Result<Vec<String>, String> {
    let i = &plan.install;
    if label.is_some() && i.partition_write.is_none() {
        return Err(
            "a partition is named for a plan of writes: this plan writes none by name".into(),
        );
    }
    let mut out = Vec::new();
    if let Err(why) = slot::names_its_target(i) {
        out.push(format!(
            "a run refuses this plan before the device is asked anything: {why}"
        ));
    }
    out.extend(partition_write::said_before(i));

    if let Some(f) = &i.from_android {
        out.push(format!(
            "bring the phone to fastboot: if `{}` ends with status 0 within {} s (the running system answers) run `{}`, then wait for `{}` (until status 0, {} s); a phone already in fastboot is left",
            f.probe.join(" "),
            f.probe_wait.unwrap_or(LOOK_S),
            f.reboot.join(" "),
            f.fastboot.join(" "),
            f.wait
        ));
    }
    out.extend(battery::said(i));
    out.extend(slot::said(i)?);
    for s in &i.step {
        let m = image(i, &s.write);
        match s.action {
            StepAction::BootFromRam => {
                out.push(format!("fastboot -s ${} boot {}", i.serial_env, m.file));
                if let Some(c) = &i.connection {
                    out.push(format!(
                        "wait for the connection {}:{} ({} s)",
                        c.address, c.shell_port, c.wait
                    ));
                    if let Some(l) = &i.lease {
                        out.push(format!(
                            "the lease {}: {}",
                            l.path,
                            l.said(c, i.root_connection.as_ref())?
                        ));
                    }
                }
            }
            StepAction::Push => {
                let c = i.connection.as_ref().expect("read checked");
                out.push(format!(
                    "push {} to {}:{} as {}, sha256 {} checked on the device (receiver: {})",
                    basename(&m.file),
                    c.address,
                    s.port.expect("read checked"),
                    s.to.as_deref().expect("read checked"),
                    m.sha256,
                    s.receive.as_deref().expect("read checked"),
                ));
            }
            StepAction::Enter => {
                out.push(format!(
                    "enter {}: {} {} {} (unpacked into a {} MiB tmpfs)",
                    s.write,
                    match s.how.expect("read checked") {
                        Enter::Chroot => "chroot",
                        Enter::SwitchRoot => "switch-root",
                    },
                    s.root.as_deref().expect("read checked"),
                    s.command.as_deref().expect("read checked"),
                    s.size_mib.expect("read checked"),
                ));
                out.extend(enter_lines(i, s)?.said());
            }
        }
    }
    if i.slot_step.is_empty() {
        out.extend(slot_start::root_said(i)?);
    }
    out.extend(partition_run::said(i, label)?);
    out.push(match i.after {
        After::Stay if i.partition_write.is_some() => {
            "after the write: the device stays in the image from memory until its lease lapses, then restarts by itself (after = \"stay\")".to_string()
        }
        After::Stay if i.slot_step.iter().any(SlotStep::starts) => {
            match &i.lease {
                None => "after the last step: the device stays in the image of the slot written (after = \"stay\")",
                Some(_) => "after the last step: the device stays in the image of the slot written until its lease lapses, then restarts by itself - into the slot written, which is the active one (after = \"stay\")",
            }
            .to_string()
        }
        After::Stay if !i.slot_step.is_empty() => {
            "after the last step: the device stays where the last step left it, an activated slot the one it starts from next (after = \"stay\")".to_string()
        }
        After::Stay => {
            match &i.lease {
                None => "after the last step: the device stays in the root (after = \"stay\")",
                Some(_) => "after the last step: the device stays in the root until its lease lapses, then falls back by itself (after = \"stay\")",
            }
            .to_string()
        }
        After::WayBack => {
            "after the last step: the way back below is run (after = \"way-back\")".to_string()
        }
    });
    // a plan of writes takes the device back only while its storage is as it was
    let back = match &i.partition_write {
        Some(_) => "way back, while nothing is written",
        None => "way back",
    };
    out.push(match i.way_back.via {
        Transport::Shell => format!(
            "{back}: in the shell `{}` (wait {} s for {})",
            i.way_back.command.as_deref().unwrap_or_default(),
            i.way_back.wait,
            i.device
        ),
        _ => format!(
            "{back}: fastboot -s ${} reboot (wait {} s for {})",
            i.serial_env, i.way_back.wait, i.device
        ),
    });
    if let (Some(c), Some(rc)) = (&i.way_back.root_command, &i.root_connection) {
        out.push(format!(
            "way back once the root has taken over: over ssh to {} `{c}`",
            rc.destination()
        ));
    }
    if let Some(argv) = &i.way_back.back_on {
        out.push(format!(
            "way back confirmed by: {} (until it ends with status 0, {} s)",
            argv.join(" "),
            i.way_back.wait
        ));
    }
    if restarts_into_bootloader(i) {
        out.push(
            "after a failed `fastboot boot` no restart is sent: the question above says whether the phone is still in its bootloader".to_string(),
        );
    }
    if let Some(w) = &i.partition_write {
        out.push(format!(
            "once the storage changed, a failure takes nothing back and sends no restart: the run holds the device in the image from memory, its lease still written, until it stops answering or the lease's hard limit; the way back is then to put on the device, partition by partition: {}",
            partition_write::way_back_files_said(w, &w.partition)
        ));
    }
    Ok(out)
}

/// What a command said in the device's shell: its exit status and its output.
#[derive(Debug)]
pub struct Shell {
    pub status: i32,
    /// The bytes as they came: what a device writes need be no text. The run's log holds them as they are.
    pub text: Vec<u8>,
}

impl Shell {
    /// The output as it is shown to a person or searched for a text of ours: every valid byte kept, another one
    /// shown as U+FFFD.
    pub fn shown(&self) -> Cow<'_, str> {
        String::from_utf8_lossy(&self.text)
    }

    /// The output as a value that is kept: the text it is, or a refusal where it is none.
    pub fn kept(self) -> Result<String, String> {
        String::from_utf8(self.text).map_err(|e| {
            format!(
                "said bytes that are no text (byte {}): nothing is kept of them",
                e.utf8_error().valid_up_to()
            )
        })
    }
}

/// What a host command said with its two streams apart.
#[derive(Debug)]
pub struct Apart {
    pub status: i32,
    /// Standard output.
    pub out: Vec<u8>,
    /// Standard error.
    pub err: Vec<u8>,
}

impl Apart {
    /// The text a run takes of a command: standard output, then standard error.
    pub fn joined(self) -> Shell {
        Shell {
            status: self.status,
            text: [self.out, self.err].concat(),
        }
    }
}

/// Bytes of a file: `length` of them from `offset`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Part {
    pub offset: u64,
    pub length: u64,
}

/// Asked while a device is waited on: why it is taken to be gone, or nothing while it is not.
pub type Gone<'a> = &'a mut dyn FnMut() -> Option<String>;

/// Told how far a line that says its pieces has got: the pieces finished so far.
pub type Pieces<'a> = &'a mut dyn FnMut(u64);

/// Between two words to the operator of how far such a line is: a healthy one ends before the first.
const TELL: Duration = Duration::from_secs(10);

/// How far a line that says its pieces is, as the operator is told it every `TELL` while it goes on: a slow one can
/// run for its pieces times its limit of standing still.
pub(crate) struct HowFar {
    what: String,
    of: u64,
    told: Instant,
}

impl HowFar {
    pub(crate) fn of(what: &str, of: u64, now: Instant) -> HowFar {
        HowFar {
            what: what.to_string(),
            of,
            told: now,
        }
    }

    /// The words to say, when it is time: `done` pieces are.
    pub(crate) fn heard(&mut self, done: u64, now: Instant) -> Option<String> {
        (now.duration_since(self.told) >= TELL).then(|| {
            self.told = now;
            format!("{}: {done} of {} pieces of 16 MiB done", self.what, self.of)
        })
    }
}

/// How long a send may take: for the port to answer, standing still, and from its first byte to its last.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct SendLimits {
    pub connect_s: u32,
    pub stall_s: u32,
    pub total_s: u32,
}

/// The device as the run sees it. `device::Live` is the real one.
pub trait Device {
    /// `fastboot boot FILE`: the image runs from RAM, nothing is written.
    fn boot(&mut self, file: &str) -> Result<(), String>;
    /// Whether `boot` started its image: where it did not, the device is still in its bootloader.
    fn booted(&self) -> bool {
        true
    }
    /// The root shell answers within `wait_s` seconds.
    fn connect(&mut self, wait_s: u32) -> Result<(), String>;
    /// One command in the root shell, ended within `wait_s` seconds.
    fn shell(&mut self, command: &str, wait_s: u32) -> Result<Shell, String>;
    /// The file's bytes to the device's `port`, the stream closed after the last: the bytes sent. The receiver
    /// may start a moment after the call is made: it is tried for `wait_s` seconds.
    fn send(&mut self, port: u16, file: &str, wait_s: u32) -> Result<u64, String>;
    /// `part` of the file's bytes to the device's `port`, under `limits`, the stream closed after the last; given up
    /// once `gone` says why the device is.
    fn send_part(
        &mut self,
        _port: u16,
        _file: &str,
        _part: Part,
        _limits: SendLimits,
        _gone: Gone,
    ) -> Result<u64, String> {
        Err("this device sends no part of a file".into())
    }
    /// `shell`, given up once `gone` says why the device is: a wait for a device that left is not sat out.
    fn shell_unless(&mut self, command: &str, wait_s: u32, _gone: Gone) -> Result<Shell, String> {
        self.shell(command, wait_s)
    }
    /// `shell_unless` for a line that says each piece it has done: no total, given up once it finishes no further
    /// piece for `still_s` seconds, whatever else it prints; `done` is told the pieces finished each time there are
    /// more. A device that cannot watch what is said holds it to `still_s` in all.
    fn shell_moving(
        &mut self,
        command: &str,
        still_s: u32,
        gone: Gone,
        _done: Pieces,
    ) -> Result<Shell, String> {
        self.shell_unless(command, still_s, gone)
    }
    /// `said`, held the same way.
    fn said_moving(
        &mut self,
        argv: &[String],
        still_s: u32,
        _done: Pieces,
    ) -> Result<Shell, String> {
        self.said(argv, still_s)
    }
    /// `said_moving`, the two streams apart.
    fn said_apart(&mut self, _argv: &[String], _still_s: u32) -> Result<Apart, String> {
        Err("this device does not tell standard error apart".into())
    }
    /// Whether the shell's connection has ended: nothing more is heard over it.
    fn lost(&self) -> bool {
        false
    }
    /// Whether the last shell line or `said` command was given up by its own limit: not by a connection that closed,
    /// a device that left or a failure it said.
    fn timed_out(&self) -> bool {
        false
    }
    /// A line of the run's own words that its record must hold too: a device that writes the run's log writes it.
    fn remark(&mut self, _line: &str) -> Result<(), String> {
        Ok(())
    }
    /// The declared way back, sent.
    fn way_back(&mut self, back: &WayBack) -> Result<(), String>;
    /// The way back worked: the host command `argv` (`{serial}` the device's serial) ends with status 0 within
    /// `wait_s` seconds, tried again until it does.
    fn back_on(&mut self, argv: &[String], wait_s: u32) -> Result<(), String>;
    /// A host command, as argv (`{serial}` the device's serial), run once and ended with status 0 within `limit_s` seconds.
    fn once(&mut self, _argv: &[String], _limit_s: u32) -> Result<(), String> {
        Err("this device runs no host commands".into())
    }
    /// A host command, as argv (`{serial}` the device's serial), ends with status 0 within `wait_s` seconds, tried
    /// again until it does.
    fn host(&mut self, _argv: &[String], _wait_s: u32) -> Result<(), String> {
        Err("this device runs no host commands".into())
    }
    /// `host`, each try given `try_s` seconds: the time a declaration says its command takes.
    fn host_tries(&mut self, argv: &[String], wait_s: u32, _try_s: u32) -> Result<(), String> {
        self.host(argv, wait_s)
    }
    /// A host command, as argv (`{serial}` the device's serial), run once to its end within `limit_s` seconds: its
    /// status and what it said (standard output, then standard error).
    fn said(&mut self, _argv: &[String], _limit_s: u32) -> Result<Shell, String> {
        Err("this device runs no host commands".into())
    }
    /// The root's own sshd answers within `wait_s` seconds (an enter by switch-root): the root has taken over.
    fn connect_root(&mut self, _wait_s: u32) -> Result<(), String> {
        Err("this device has no root connection".into())
    }
    /// One command over ssh in the root that took over, ended within `wait_s` seconds.
    fn root_shell(&mut self, _command: &str, _wait_s: u32) -> Result<Shell, String> {
        Err("this device has no root connection".into())
    }
    /// The host's `file` written as `to` in the root that took over, over its ssh, within `wait_s` seconds.
    fn root_send(&mut self, _file: &str, _to: &str, _wait_s: u32) -> Result<(), String> {
        Err("this device has no root connection".into())
    }
    /// A second connection to the same device, of its own: what is asked of it never waits on this one (the lease
    /// is written through it while a step holds this one).
    fn second(&mut self) -> Result<Box<dyn Device + Send>, String> {
        Err("this device opens no second connection".into())
    }
}

/// Where the run stands for the way back: whether the ramdisk's shell was handed over to the root's own init.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Phase {
    InRamdisk,
    HandedOver,
}

/// The way back sent from where the run stands: the ramdisk's shell, or - after a handover - the root's ssh first
/// (and the shell if that does not take, a handover that did not happen leaves the ramdisk's shell alive).
fn send_back(back: &WayBack, device: &mut dyn Device, at: Phase) -> Result<(), String> {
    match (at, &back.root_command) {
        (Phase::HandedOver, Some(c)) => {
            // ssh ends 255 when the reboot cuts the link, so only a status of 0 is a clean send: anything else is also
            // sent from the ramdisk's shell (the same restart twice is harmless; a handover that did not happen leaves it alive)
            let said = match device.root_shell(c, 10) {
                Ok(s) if s.status == 0 => return Ok(()),
                Ok(s) => format!("ssh ended with status {}", s.status),
                Err(e) => e,
            };
            device
                .way_back(back)
                .map_err(|s| format!("{said}; from the ramdisk's shell too: {s}"))
        }
        _ => device.way_back(back),
    }
}

/// The way back sent, then confirmed by its declared `back_on` within its `wait`: Ok with what the report says when it
/// is known to have worked, Err with what the error line says when it is not (the send may have failed and the device
/// still restarted: it is confirmed either way). Used after a failed step, and after a good run that asks for it.
fn go_back(back: &WayBack, device: &mut dyn Device, at: Phase) -> Result<String, String> {
    // a send that failed may still have restarted the device (the shell dies with it): confirm either way
    let sent = send_back(back, device, at);
    match &back.back_on {
        None => match sent {
            Ok(()) => Ok("the way back was run".into()),
            Err(why) => Err(format!("the way back failed too: {why}")),
        },
        Some(argv) => {
            let said = match sent {
                Ok(()) => "the way back was sent".to_string(),
                Err(why) => format!("sending the way back failed ({why})"),
            };
            match device.back_on(argv, back.wait) {
                Ok(()) => Ok(format!(
                    "the way back was run; {said}, and `{}` answered: the device is back",
                    argv.join(" ")
                )),
                Err(why) => Err(format!(
                    "{said} but `{}` did not answer within {} s: {why}{}",
                    argv.join(" "),
                    back.wait,
                    word_unconfirmed(back)
                )),
            }
        }
    }
}

/// What is said of a way back by the restart word that nothing confirmed: its line falls back to the plain restart,
/// which does not go to the bootloader.
fn word_unconfirmed(back: &WayBack) -> &'static str {
    match back.command.as_deref() == Some(crate::partition_write::RESTART_BOOTLOADER) {
        true => {
            "; the way back's line restarts plain 25 s after a `restart2` that does not restart the phone, so it may be in what its storage holds, not in its bootloader"
        }
        false => "",
    }
}

/// Seconds one look at where the phone is (fastboot or the probe answering) may take, where no other is declared.
const LOOK_S: u32 = 5;

/// A phone that answers fastboot is left; one the probe answers on is sent to its bootloader and waited for; one that
/// answers neither stops the run, naming both and the time each had. Nothing was booted yet, so there is no way back
/// to run.
pub(crate) fn reach_fastboot(f: &FromAndroid, device: &mut dyn Device) -> Result<(), String> {
    let said = |argv: &[String]| argv.join(" ");
    if device.once(&f.fastboot, LOOK_S).is_ok() {
        return Ok(());
    }
    let probe_wait = f.probe_wait.unwrap_or(LOOK_S);
    device.once(&f.probe, probe_wait).map_err(|why| {
        format!(
            "the phone did not answer in fastboot (`{}`) within {LOOK_S} s, and the plan's probe (`{}`) did not answer with status 0 within {probe_wait} s ({why}): put it in its bootloader, or in the system the probe asks",
            said(&f.fastboot),
            said(&f.probe)
        )
    })?;
    device
        .once(&f.reboot, 10)
        .map_err(|e| format!("`{}` failed: {e}", said(&f.reboot)))?;
    device.host(&f.fastboot, f.wait).map_err(|e| {
        format!(
            "the phone did not answer in fastboot (`{}`) within {} s of `{}`: {e}",
            said(&f.fastboot),
            f.wait,
            said(&f.reboot)
        )
    })
}

/// Runs the plan's steps in order. A failing step runs the way back and the error names the step and why.
/// `say` gets one line per step as it starts.
pub fn run(plan: &Plan, device: &mut dyn Device, say: &mut dyn FnMut(&str)) -> Result<(), String> {
    let i = &plan.install;
    if let Some(w) = &i.partition_write {
        return Err(partition_write::name_one(w));
    }

    let handed_over = HandedOver::default();
    let phase = || match handed_over.get() {
        true => Phase::HandedOver,
        false => Phase::InRamdisk,
    };
    let mut lease = Keeper::of(i.lease.as_ref(), device)
        .map_err(|why| format!("before step 1 (the lease's own connection) failed: {why}"))?;
    if !i.slot_step.is_empty() {
        // read() holds that a plan of slot steps has no step of a boot from RAM
        return run_slot_steps(i, device, &mut lease, say);
    }
    if let Some(f) = &i.from_android {
        say("bring the phone to fastboot");
        reach_fastboot(f, device)
            .map_err(|why| format!("before step 1 (bring the phone to fastboot) failed: {why}"))?;
    }
    if let Err(why) = battery::hold(i.battery.as_ref(), device, say) {
        let why = format!("{why}; nothing was written");
        return Err(failed_back(
            i,
            device,
            &mut lease,
            Phase::InRamdisk,
            BATTERY_HELD,
            &why,
        ));
    }
    for (n, s) in i.step.iter().enumerate() {
        let at = format!("step {} ({})", n + 1, step_name(s));
        say(&at);
        // the booted image's shell answers once the first step is done (the boot): the lease is written from then on
        let done = step(i, s, device, &handed_over).and_then(|()| match n {
            0 => lease.start(&handed_over),
            _ => Ok(()),
        });
        if let Err(why) = done {
            return Err(failed_back(i, device, &mut lease, phase(), &at, &why));
        }
    }
    // a root on a partlabel: the image from memory enters it (a plan that writes nothing, `check_labelled`)
    if let Some(root) = &i.partition_root {
        let at = format!("the entry of the root on {}", root.partition.said());
        say(&at);
        if let Err(why) = slot_start::enter(i, root, None, device, &handed_over) {
            return Err(failed_back(i, device, &mut lease, phase(), &at, &why));
        }
    }
    if let Some(said) = lease.end() {
        say(&said);
    }
    match i.after {
        After::Stay => {
            say(match &i.lease {
                None => "the run is done: the device stays in the root it entered (after = \"stay\"); the way back is not run",
                Some(_) => "the run is done: the way back is not run (after = \"stay\"); the device stays in the root it entered until its lease lapses, then falls back by itself",
            });
            Ok(())
        }
        After::WayBack => {
            say("the run is done: taking the device back (after = \"way-back\")");
            let said = go_back(&i.way_back, device, phase())?;
            say(&said);
            Ok(())
        }
    }
}

/// A step of a boot from memory failed: the lease let go, the way back taken, and both said.
fn failed_back(
    i: &Install,
    device: &mut dyn Device,
    lease: &mut Keeper,
    phase: Phase,
    at: &str,
    why: &str,
) -> String {
    let lapsed = lease
        .end()
        .map_or(String::new(), |said| format!("; {said}"));
    let (Ok(back) | Err(back)) = go_back(&i.way_back, device, phase);
    format!("{at} failed: {why}{lapsed}; {back}")
}

/// One partition of a plan of writes (`[install.partition_write]`), asked for by its name. In order: the lab machine
/// holds the way back, the writer and the images; the writer is started from memory and its lease written; the
/// partition is written (`partition_run::procedure`), which refuses unless those declared before it hold their
/// images. While nothing on the storage changed a failure takes the way back. From then on a failure takes none: what
/// happened is said, and the device is held in the writer, its lease still written, until it is repaired or restarted.
pub fn run_partition(
    plan: &Plan,
    label: &str,
    device: &mut dyn Device,
    say: &mut dyn FnMut(&str),
) -> Result<(), String> {
    let i = &plan.install;
    let w = i
        .partition_write
        .as_ref()
        .ok_or("a partition is named for a plan of writes: this plan writes none by name")?;
    let before_anything =
        |why: String| format!("before anything (what the lab machine holds) failed: {why}");
    let all = partition_write::the_lab_machine_holds(i).map_err(before_anything)?;
    partition_run::the_lease_holds_each_write(i, &all).map_err(before_anything)?;
    let (earlier, target) = partition_write::asked(all, w, label).map_err(before_anything)?;
    let limit = i.lease.as_ref().expect("read checked");

    let handed_over = HandedOver::default();
    let mut lease = Keeper::of(i.lease.as_ref(), device)
        .map_err(|why| format!("before step 1 (the lease's own connection) failed: {why}"))?;
    if let Some(f) = &i.from_android {
        say("bring the phone to fastboot");
        reach_fastboot(f, device)
            .map_err(|why| format!("before step 1 (bring the phone to fastboot) failed: {why}"))?;
    }
    // a failure that changes nothing restarts the device, which starts what the storage holds: earlier runs' writes
    // too, which are named with their way back
    let kept = &w.partition[..earlier.len()];
    let before = if kept.is_empty() {
        String::new()
    } else {
        format!(
            ". Declared before it, and written by earlier runs where they passed: {}; what puts each back: {}",
            names(kept),
            partition_write::way_back_files_said(w, kept)
        )
    };
    // nothing is booted yet: a plan whose way back ends in the bootloader is sent nothing
    if let Err(why) = battery::hold(i.battery.as_ref(), device, say) {
        return Err(taken_back(
            i,
            device,
            &mut lease,
            format!("{BATTERY_HELD} failed: {why}{before}"),
            Some("no restart is sent"),
        ));
    }
    say("step 1 (boot the writer from memory)");
    if let Err(why) =
        step(i, &i.step[0], device, &handed_over).and_then(|()| lease.start(&handed_over))
    {
        // after a failed `fastboot boot` the device is most likely still in its bootloader
        let unbooted = (!device.booted()).then_some("`fastboot boot` failed: no restart is sent");
        return Err(taken_back(
            i,
            device,
            &mut lease,
            format!("step 1 (boot the writer) failed: {why}{before}"),
            unbooted,
        ));
    }

    say(&format!(
        "write {} to the partition named {label}",
        target.partition.write()
    ));
    let (done, written_from, reached, gone) = {
        let mut real = Real {
            device: &mut *device,
            write: w,
            lease: &lease,
            limit,
            connect_wait: i.connection.as_ref().expect("read checked").wait,
            say: &mut *say,
            began: false,
            until: Instant::now() + Duration::from_secs(w.wait.into()),
            used: Vec::new(),
            seen: None,
            doing: ("checks", Instant::now()),
            reached: Reached::Nothing,
            answered: false,
        };
        let connect_wait = real.connect_wait;
        let done = partition_run::procedure(&mut real, w, connect_wait, &earlier, &target);
        // a phone that left is said first, by name
        let stopped = real.stopped(label);
        let gone = stopped.is_some();
        let done = done.map_err(|why| match stopped {
            Some(stopped) => format!("{stopped}: {why}"),
            None => why,
        });
        // what cannot be undone begins only after the device said its uptime
        (
            done,
            real.seen.filter(|_| real.began),
            real.reached.clone(),
            gone,
        )
    };
    match (done, written_from) {
        (Ok(()), _) => {
            if let Some(said) = lease.end() {
                say(&said);
            }
            say(&format!(
                "the run is done: {label} written and read back; the device stays in the image from memory until its lease lapses, then restarts by itself"
            ));
            Ok(())
        }
        (Err(why), None) => Err(taken_back(
            i,
            device,
            &mut lease,
            format!("before {label} was touched, failed: {why}{before}"),
            None,
        )),
        (Err(why), Some(seen)) => {
            let report = format!(
                "writing {label} failed: {why}. {}. Written before and held: {}; not touched: {}. Nothing is undone and no restart is sent. The way back, to put on the device, partition by partition: {}",
                partition_run::left_on(label, &reached),
                names(&w.partition[..earlier.len()]),
                names(&w.partition[earlier.len() + 1..]),
                // what this run and the ones before it changed
                partition_write::way_back_files_said(w, &w.partition[..=earlier.len()])
            );
            say(&report);
            let ended = partition_run::hold(limit, &lease, device, seen, gone, say);
            let lapsed = lease
                .end()
                .map_or(String::new(), |said| format!("; {said}"));
            Err(format!("{report}. {ended}{lapsed}"))
        }
    }
}

/// The labels of `of`, as a report lists them.
fn names(of: &[partition_write::PartitionImage]) -> String {
    let all: Vec<&str> = of.iter().map(|p| p.partlabel().as_str()).collect();
    if all.is_empty() {
        "none".to_string()
    } else {
        all.join(", ")
    }
}

/// What a run's error calls a refusal of the battery floor, before the first step.
const BATTERY_HELD: &str = "before step 1 (the battery floor)";

/// A plan of writes' failure while this run changed nothing: the way back, and the error says it wrote nothing.
/// `unbooted`, where nothing runs on the device from memory, says why a plan whose way back ends in the bootloader
/// sends nothing: the device is where such a plan means it to end.
fn taken_back(
    i: &Install,
    device: &mut dyn Device,
    lease: &mut Keeper,
    why: String,
    unbooted: Option<&str>,
) -> String {
    let lapsed = lease
        .end()
        .map_or(String::new(), |said| format!("; {said}"));
    let back = match unbooted.filter(|_| restarts_into_bootloader(i)) {
        Some(left) => left_in_bootloader(&i.way_back, device, left),
        None => {
            let (Ok(back) | Err(back)) = go_back(&i.way_back, device, Phase::InRamdisk);
            back
        }
    };
    format!("{why}; nothing was written by this run{lapsed}; {back}")
}

pub(crate) fn restarts_into_bootloader(i: &Install) -> bool {
    i.partition_write
        .as_ref()
        .is_some_and(|w| w.restart_word.is_some())
}

/// What is said where nothing is sent to a device left in its bootloader. A `fastboot boot`'s failure does not prove
/// that the image never started (it may have been killed, or have lost its status, after the phone jumped): only the
/// bootloader's answer says where the phone is.
fn left_in_bootloader(back: &WayBack, device: &mut dyn Device, left: &str) -> String {
    let argv = back.back_on.as_ref().expect("read checked");
    let asked = argv.join(" ");
    match device.back_on(argv, back.wait) {
        Ok(()) => format!("{left}; the phone is in its bootloader: `{asked}` answered"),
        Err(why) => format!(
            "{left}; where the phone is is not known: `{asked}` did not answer within {} s: {why}",
            back.wait
        ),
    }
}

/// `run_partition`, with every operation on the device written to the log file `log`, as `run_logged`.
pub fn run_partition_logged(
    plan: &Plan,
    label: &str,
    device: &mut dyn Device,
    log: &std::path::Path,
    say: &mut dyn FnMut(&str),
) -> Result<(), String> {
    let mut logged = crate::log::Logged::new(device, Box::new(log_file(log)?));
    run_partition(plan, label, &mut logged, say).map_err(|e| {
        logged.run_failed(&e);
        format!("{e}; every line sent and answered is in {}", log.display())
    })
}

/// A plan's slot steps: the slot read, each step carried out and read back in order, and - where the plan starts
/// the device from the slot it wrote - the lease kept from its image's answer and the root on the partition
/// entered; a failing one takes the way back and the error names the step and why. A run that went through leaves
/// the device as `after` says.
fn run_slot_steps(
    i: &Install,
    device: &mut dyn Device,
    lease: &mut Keeper,
    say: &mut dyn FnMut(&str),
) -> Result<(), String> {
    // nothing was asked of the device yet, so these refusals undo nothing
    slot::target_of(i)
        .map_err(|why| format!("before slot step 1 (the plan's target slot) failed: {why}"))?;
    // what the way back needs is held before anything is written
    slot_start::tool_is_the_declared_one(i)
        .map_err(|why| format!("before slot step 1 (the way to the bootloader) failed: {why}"))?;
    let mut stand = slot::Stand::new();
    let handed_over = HandedOver::default();
    let done = slot_steps(i, device, &mut stand, lease, &handed_over, say)
        .and_then(|()| image_proves_its_slot(i, device, &stand, say))
        .and_then(|()| enter_partition_root(i, device, &stand, &handed_over, say));
    if let Err(why) = done {
        // said before the way back, which undoes the activation
        let written = stand.said_written(i);
        let (Ok(back) | Err(back)) = slot_way_back(i, device, &mut stand, &handed_over, lease);
        return Err(format!("{why}; {written}; {back}"));
    }

    match i.after {
        After::Stay => {
            if let Some(said) = lease.end() {
                say(&said);
            }
            say(match (stand.started(), stand.activated()) {
                (true, _) => "the run is done: the way back is not run (after = \"stay\"); the device stays in the image of the slot written",
                (false, true) => "the run is done: the way back is not run (after = \"stay\"); the device is in its bootloader and starts from the slot written next",
                (false, false) => "the run is done: the way back is not run (after = \"stay\"); the device stays where the last step left it",
            });
            Ok(())
        }
        After::WayBack => {
            say("the run is done: taking the device back (after = \"way-back\")");
            // said before the way back, which undoes the activation
            let written = stand.said_written(i);
            let said = slot_way_back(i, device, &mut stand, &handed_over, lease)
                .map_err(|why| format!("{why}; {written}"))?;
            say(&said);
            Ok(())
        }
    }
}

fn slot_steps(
    i: &Install,
    device: &mut dyn Device,
    stand: &mut slot::Stand,
    lease: &mut Keeper,
    handed_over: &HandedOver,
    say: &mut dyn FnMut(&str),
) -> Result<(), String> {
    let mut run = slot::Run::of(i, device, stand);
    say("read the slot the device runs from");
    run.read_the_slot(say).map_err(|why| {
        format!("before slot step 1 (read the slot the device runs from) failed: {why}")
    })?;
    say("hold every image to its partition");
    run.every_image_fits().map_err(|why| {
        format!("before slot step 1 (hold every image to its partition) failed: {why}")
    })?;

    for (n, s) in i.slot_step.iter().enumerate() {
        let at = format!("slot step {} ({})", n + 1, s.name());
        say(&at);
        // the started image's shell answers once a start is done: the lease is written from then on
        let device_said = run
            .step(s, say)
            .and_then(|said| match s {
                SlotStep::Start => lease.start(handed_over).map(|()| said),
                _ => Ok(said),
            })
            .map_err(|why| format!("{at} failed: {why}"))?;
        if let Some(line) = device_said {
            say(&line);
        }
    }
    Ok(())
}

/// The started image says the slot it started from, where the plan declares the line that asks it: it must be the
/// slot written and activated, or the run ends before anything of the root is entered.
fn image_proves_its_slot(
    i: &Install,
    device: &mut dyn Device,
    stand: &slot::Stand,
    say: &mut dyn FnMut(&str),
) -> Result<(), String> {
    if slot_start::started_slot(i).is_none() {
        return Ok(());
    }
    let at = "the slot the started image says it started from";
    say(at);
    let written = stand
        .written()
        .ok_or_else(|| format!("{at} failed: the slot the device ran from was not read"))?;
    slot_start::proves_its_slot(i, written, device).map_err(|why| format!("{at} failed: {why}"))
}

/// The root on the partition the plan wrote, entered where the plan declares one.
fn enter_partition_root(
    i: &Install,
    device: &mut dyn Device,
    stand: &slot::Stand,
    handed_over: &HandedOver,
    say: &mut dyn FnMut(&str),
) -> Result<(), String> {
    let Some(root) = &i.partition_root else {
        return Ok(());
    };
    let at = format!("the entry of the root on {}", root.partition.said());
    say(&at);
    let written = stand
        .written()
        .ok_or_else(|| format!("{at} failed: the slot the device ran from was not read"))?;
    slot_start::enter(i, root, Some(written), device, handed_over)
        .map_err(|why| format!("{at} failed: {why}"))
}

/// The way back of a plan of slot steps. A device that was started from the slot written is first brought to its
/// bootloader from the image it runs. Then an activation that was sent is undone (the slot the device ran from
/// made active again, read back) - and where either fails nothing is restarted, a restart would start the slot
/// written; then the device is restarted out of its bootloader and confirmed by `back_on`.
fn slot_way_back(
    i: &Install,
    device: &mut dyn Device,
    stand: &mut slot::Stand,
    handed_over: &HandedOver,
    lease: &mut Keeper,
) -> Result<String, String> {
    let reached = stand.started().then(|| {
        let fastboot = &i.from_android.as_ref().expect("read checked").fastboot;
        slot_start::reach_bootloader(i, device, handed_over.get(), fastboot)
    });
    // the lease was kept until the device was told to leave its image: a lapse before that restarts it into the
    // slot written, under the tool being sent
    let lapsed = lease.end();
    let with_lease = |said: String| match &lapsed {
        Some(lapsed) => format!("{lapsed}; {said}"),
        None => said,
    };
    set_back_and_restart(i, device, stand, reached)
        .map(with_lease)
        .map_err(with_lease)
}

/// The rest of a slot plan's way back, the device where `reached` says: the slot set back, then the restart.
fn set_back_and_restart(
    i: &Install,
    device: &mut dyn Device,
    stand: &mut slot::Stand,
    reached: Option<Result<String, String>>,
) -> Result<String, String> {
    let slot = slot::Run::of(i, device, stand).slot_back();
    let joined = |said: String, slot: Option<String>| match slot {
        Some(slot) => format!("{said}; {slot}"),
        None => said,
    };
    // a device still in the image it was started into is not in its bootloader: the slot's part says the hand step
    let slot = match (reached, slot) {
        (Some(Err(why)), Err(by_hand)) => {
            return Err(format!(
                "the device was not brought to its bootloader ({why}); {by_hand}"
            ))
        }
        (Some(Ok(said)), Err(by_hand)) => return Err(format!("{said}; {by_hand}")),
        (Some(Err(why)), Ok(slot)) => Some(joined(
            format!("its tool did not bring the device to its bootloader ({why}), where it answered all the same"),
            slot,
        )),
        (Some(Ok(said)), Ok(slot)) => Some(joined(said, slot)),
        (None, slot) => slot?,
    };
    let back = if stand.in_android() {
        // nothing to restart: only confirmed
        let argv = i.way_back.back_on.as_ref().expect("read checked");
        device
            .back_on(argv, i.way_back.wait)
            .map(|()| format!("`{}` answered: the device is back", argv.join(" ")))
            .map_err(|why| {
                format!(
                    "`{}` did not answer within {} s: {why}",
                    argv.join(" "),
                    i.way_back.wait
                )
            })
    } else {
        go_back(&i.way_back, device, Phase::InRamdisk)
    };
    let with_slot = |said: String| match &slot {
        Some(slot) => format!("{slot}; {said}"),
        None => said,
    };
    back.map(with_slot).map_err(with_slot)
}

fn log_file(log: &std::path::Path) -> Result<std::fs::File, String> {
    std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(log)
        .map_err(|e| format!("the run's log {}: {e}", log.display()))
}

/// `run`, with every operation on the device written to the log file `log` (created, or appended to: a run again keeps the one before it):
/// a run that fails says where its device-side text is.
pub fn run_logged(
    plan: &Plan,
    device: &mut dyn Device,
    log: &std::path::Path,
    say: &mut dyn FnMut(&str),
) -> Result<(), String> {
    let mut logged = crate::log::Logged::new(device, Box::new(log_file(log)?));
    run(plan, &mut logged, say).map_err(|e| {
        logged.run_failed(&e);
        format!("{e}; every line sent and answered is in {}", log.display())
    })
}

fn step_name(s: &Step) -> String {
    match s.action {
        StepAction::BootFromRam => format!("boot {}", s.write),
        StepAction::Push => format!("push {}", s.write),
        StepAction::Enter => format!("enter {}", s.write),
    }
}

fn step(i: &Install, s: &Step, d: &mut dyn Device, handed_over: &HandedOver) -> Result<(), String> {
    let m = image(i, &s.write);
    match s.action {
        StepAction::BootFromRam => {
            d.boot(&m.file)?;
            if let Some(c) = &i.connection {
                d.connect(c.wait)
                    .map_err(|e| format!("no connection to {}:{}: {e}", c.address, c.shell_port))?;
            }
            Ok(())
        }
        StepAction::Push => push(s, m, d),
        StepAction::Enter => enter(i, s, d, handed_over),
    }
}

/// The shell line that starts the receiver as a background job: its own line (no end marker rides on it), its
/// input closed - a job that holds the tty's input is stopped by the shell's job control, as a telnet shell
/// does (osfact's first phone run; the same fix in a device lab's `Shell::background`). Its end is noted in `status`.
pub fn receiver_line(receive: &str, to: &str, status: &str) -> String {
    format!("( {receive} > {to}; echo $? > {status} ) </dev/null > /dev/null 2>&1 &")
}

/// The receiver is started on the device (its end noted in a status file), the file is sent, and what the device
/// holds is hashed on the device and compared with the packed sha256: a copy that is not the packed one is never entered.
fn push(s: &Step, m: &Image, d: &mut dyn Device) -> Result<(), String> {
    let (port, receive, to, wait) = (
        s.port.expect("read checked"),
        s.receive.as_deref().expect("read checked"),
        s.to.as_deref().expect("read checked"),
        s.wait.expect("read checked"),
    );
    let here = digest::sha256(std::path::Path::new(&m.file))?;
    if here != m.sha256 {
        return Err(format!(
            "{} is not the packed image: its sha256 is {here}, the plan says {}",
            m.file, m.sha256
        ));
    }
    let there = Receiver {
        port,
        receive,
        to,
        wait,
    }
    .take(d, &m.file)?;
    if there != m.sha256 {
        return Err(format!(
            "sha256 on the device is {there}, the packed image's is {}",
            m.sha256
        ));
    }
    Ok(())
}

/// A receiver the booted image's own shell runs and the port it listens on: what a push step and the tool that
/// reaches the bootloader (`[install.way_back.to_bootloader]`) both declare to put a host file on the device.
pub(crate) struct Receiver<'a> {
    /// The device's port the receiver listens on.
    pub(crate) port: u16,
    /// The receiver's command, its standard output written to `to`.
    pub(crate) receive: &'a str,
    /// Where the receiver writes the file on the device.
    pub(crate) to: &'a str,
    /// The seconds the whole send may take to end.
    pub(crate) wait: u32,
}

impl Receiver<'_> {
    /// The receiver is started on the device (its end noted in a status file), the file is sent, and what the device
    /// holds is hashed on the device: its sha256, for the caller to hold to the one it declared.
    pub(crate) fn take(&self, d: &mut dyn Device, file: &str) -> Result<String, String> {
        let say = |what: &str, v: Result<String, String>| v.map_err(|e| format!("{what}: {e}"));
        let to = say("to", path(self.to))?;
        let status = say("to", path(&format!("{}.status", self.to)))?;
        let receive = say("receive", command_line(self.receive))?;
        d.shell(&format!("rm -f {status} {to}"), 5)?;
        d.shell(&receiver_line(&receive, &to, &status), 5)?;
        let wait = self.wait;
        d.send(self.port, file, wait)?;
        let until = Instant::now() + Duration::from_secs(wait.into());
        loop {
            let got = d.shell(&format!("cat {status}"), 5)?;
            match number_line(&got.shown()) {
                Some(0) => break,
                Some(n) => return Err(format!("the receiver ended with status {n}")),
                None if Instant::now() >= until => {
                    return Err(format!(
                        "the receiver did not end within {wait} s of the push"
                    ))
                }
                None => std::thread::sleep(Duration::from_secs(1)),
            }
        }
        let got = d.shell(&format!("sha256sum {to}"), 60)?;
        digest_in(&got.shown()).ok_or_else(|| {
            format!(
                "sha256sum on the device said no digest: {}",
                got.shown().trim()
            )
        })
    }
}

/// What `enter` runs on the device, as shell lines in order: one place, read by the dry run and by the run.
struct EnterLines {
    mkdir: String,
    is_mounted: String,
    mount: String,
    unpack: String,
    remove: String,
    /// Per declared bind: its name, the mkdir of its folder in the root and its mount.
    binds: Vec<(&'static str, String, String)>,
    started: Started,
}

impl EnterLines {
    /// The lines as the dry run says them: the check last, with how long it is tried.
    fn said(&self) -> Vec<String> {
        let binds = self
            .binds
            .iter()
            .flat_map(|(_, mkdir, mount)| [mkdir, mount]);
        [&self.mkdir, &self.mount, &self.unpack, &self.remove]
            .into_iter()
            .chain(binds)
            .map(|l| format!("on the device: {l}"))
            .chain(self.started.said())
            .collect()
    }
}

/// How a root that is put together is started and known to run, as shell lines: read by the dry run and by the run.
pub(crate) struct Started {
    pub(crate) start: String,
    /// A switch-root: the root's ssh destination and the seconds its sshd may take; the check is run there.
    pub(crate) over_ssh: Option<(String, u32)>,
    pub(crate) check: Option<String>,
    pub(crate) check_wait: u32,
}

impl Started {
    /// The lines as the dry run says them: the check last, with how long it is tried.
    pub(crate) fn said(&self) -> Vec<String> {
        let mut v = vec![format!("on the device: {}", self.start)];
        if let Some((to, wait)) = &self.over_ssh {
            v.push(format!("wait for the root's sshd at {to} ({wait} s)"));
        }
        if let Some(c) = &self.check {
            let place = match &self.over_ssh {
                Some((to, _)) => format!("over ssh to {to}"),
                None => "on the device".into(),
            };
            v.push(format!(
                "{place}: {c} (tried every second for {} s)",
                self.check_wait
            ));
        }
        v
    }

    /// The command is started in the root (or, by switch-root, handed the ramdisk's place: the telnet shell is
    /// gone, the root's sshd answers), and the check run every second until it holds or its wait is over - over
    /// ssh after a switch-root. A switch_root the shell itself says failed has handed nothing over: the run ends
    /// there with its status and words, the root's sshd not waited for.
    pub(crate) fn run(&self, d: &mut dyn Device, handed_over: &HandedOver) -> Result<(), String> {
        if let Some((to, wait)) = &self.over_ssh {
            // a line sent may have handed over even when its answer is lost: the way back goes to the root first from here
            handed_over.set();
            // the line that ends the shell may lose its answer to the handover itself: an error here is not a failure,
            // the sshd answering is the proof; a status the shell did say is
            let lost = match d.shell(&self.start, 60) {
                Ok(r) if r.status != 0 => {
                    // the shell answered, so it is still the image's: the way back starts from before the handover
                    // (not known yet: a line a signal ended, status above 128, with the handover under way)
                    handed_over.take_back();
                    return Err(format!(
                        "`{}` ended with status {}: {}",
                        self.start,
                        r.status,
                        r.shown().trim()
                    ));
                }
                Ok(_) => None,
                Err(lost) => Some(lost),
            };
            d.connect_root(*wait).map_err(|e| {
                let line = lost.map_or(String::new(), |lost| {
                    format!("; `{}` gave no answer of its own: {lost}", self.start)
                });
                format!("the root's sshd at {to} did not answer after the handover: {e}{line}")
            })?;
        } else {
            held(d, &self.start, false)?;
        }
        let ssh = self.over_ssh.is_some();
        if let Some(check) = &self.check {
            let until = Instant::now() + Duration::from_secs(self.check_wait.into());
            while let Err(last) = held(d, check, ssh) {
                if Instant::now() >= until {
                    return Err(format!(
                        "the check `{check}` did not hold within {} s of the start (its last try: {last})",
                        self.check_wait
                    ));
                }
                std::thread::sleep(Duration::from_secs(1));
            }
        }
        Ok(())
    }
}

/// The line that hands the image's place to the root at `root` and its `command`: a path and the command's
/// words, both already safe for the shell. It runs in the foreground with its words kept, so a switch_root that fails at once - no such command in
/// the root, a root that is no mount point - answers with its status and what it said (`Started::run`); one that
/// hands over takes the shell with it, and its lost answer is no failure. A backgrounded line always ended 0 and
/// said nothing (tests/fixtures/switch-root/SOURCES.md).
pub(crate) fn switch_root_line(root: &str, command: &str) -> String {
    format!("switch_root {root} {command}")
}

/// One line on the device - in the booted image's shell, or over ssh in the root - that must end with status 0.
pub(crate) fn held(d: &mut dyn Device, c: &str, ssh: bool) -> Result<(), String> {
    let r = if ssh {
        d.root_shell(c, 60)?
    } else {
        d.shell(c, 60)?
    };
    if r.status == 0 {
        Ok(())
    } else {
        Err(format!(
            "`{c}` ended with status {}: {}",
            r.status,
            r.shown().trim()
        ))
    }
}

fn enter_lines(i: &Install, s: &Step) -> Result<EnterLines, String> {
    let push = i
        .step
        .iter()
        .find(|p| p.action == StepAction::Push && p.write == s.write)
        .expect("read checked");
    let m = image(i, &s.write);
    let (from, root) = (
        push.to.as_deref().expect("read checked"),
        s.root.as_deref().expect("read checked"),
    );
    let say = |what: &str, v: Result<String, String>| v.map_err(|e| format!("{what}: {e}"));
    let (from_q, root_q) = (say("to", path(from))?, say("root", path(root))?);
    let command = say(
        "command",
        command_line(s.command.as_deref().expect("read checked")),
    )?;
    let binds = s
        .binds
        .iter()
        .map(|b| {
            let target = say(
                &format!("binds {}", b.name()),
                path(&format!("{root}/{}", b.target())),
            )?;
            Ok((
                b.name(),
                format!("mkdir -p {target}"),
                format!("mount {} {target}", b.mount_args()),
            ))
        })
        .collect::<Result<Vec<_>, String>>()?;
    let unpack = match m.compression {
        Some(c) => c.unpack(from)?,
        None => format!("cat {from_q}"),
    };
    Ok(EnterLines {
        mkdir: format!("mkdir -p {root_q}"),
        is_mounted: format!("mountpoint -q {root_q}"),
        mount: format!(
            "mount -t tmpfs -o size={}m tmpfs {root_q}",
            s.size_mib.expect("read checked")
        ),
        unpack: format!("{unpack} | tar -x -C {root_q}"),
        remove: format!("rm -f {from_q}"),
        binds,
        started: Started {
            start: match s.how.expect("read checked") {
                Enter::Chroot => format!("setsid chroot {root_q} {command} > /dev/null 2>&1 &"),
                Enter::SwitchRoot => switch_root_line(&root_q, &command),
            },
            over_ssh: (s.how == Some(Enter::SwitchRoot))
                .then(|| i.root_connection.as_ref().expect("read checked"))
                .map(|rc| (rc.destination(), rc.wait)),
            check: s
                .check
                .as_deref()
                .map(|c| say("check", shell_line(c)))
                .transpose()?,
            check_wait: s.check_wait.unwrap_or(DEFAULT_CHECK_WAIT),
        },
    })
}

/// The pushed root is unpacked into a tmpfs, the file removed, its binds mounted, and the root started and checked
/// (`Started::run`).
fn enter(
    i: &Install,
    s: &Step,
    d: &mut dyn Device,
    handed_over: &HandedOver,
) -> Result<(), String> {
    let lines = enter_lines(i, s)?;
    let root = s.root.as_deref().expect("read checked");
    held(d, &lines.mkdir, false)?;
    if d.shell(&lines.is_mounted, 10)?.status == 0 {
        return Err(format!("{root} is already mounted: a root is entered once"));
    }
    held(d, &lines.mount, false)?;
    held(d, &lines.unpack, false)?;
    held(d, &lines.remove, false)?;
    for (name, mkdir, mount) in &lines.binds {
        held(d, mkdir, false)
            .and_then(|()| held(d, mount, false))
            .map_err(|e| format!("bind {name}: {e}"))?;
    }
    lines.started.run(d, handed_over)
}

/// The first line of a shell's text that is only a number (a status file's content, not the echoed command).
fn number_line(text: &str) -> Option<i32> {
    text.lines().find_map(|l| l.trim().parse::<i32>().ok())
}

/// The sha256 a `sha256sum` line holds: a 64-character hex word.
pub(crate) fn digest_in(text: &str) -> Option<String> {
    text.split_whitespace()
        .find(|w| w.len() == 64 && w.bytes().all(|b| b.is_ascii_hexdigit()))
        .map(str::to_lowercase)
}

/// A path on the device: absolute, so no plan value can be read by a command as an option (`-rf`), and one word.
pub(crate) fn path(v: &str) -> Result<String, String> {
    if !v.starts_with('/') {
        return Err(
            "it is not an absolute path (a value that starts with `-` would be an option)".into(),
        );
    }
    word(v)
}

#[cfg(test)]
mod how_far {
    use super::{HowFar, TELL};
    use std::time::{Duration, Instant};

    #[test]
    fn a_slow_line_is_said_every_ten_seconds_and_a_quick_one_not_at_all() {
        let began = Instant::now();
        let after = |s| began + Duration::from_secs(s);
        let mut far = HowFar::of("read-back of the whole image", 32, began);
        assert_eq!(far.heard(32, after(4)), None);
        assert_eq!(
            far.heard(1, began + TELL).as_deref(),
            Some("read-back of the whole image: 1 of 32 pieces of 16 MiB done")
        );
        assert_eq!(far.heard(2, after(19)), None);
        assert!(far.heard(3, after(20)).is_some());
    }
}
