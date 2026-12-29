//! A stand-in phone with two slots, for the tests of a plan's slot steps (it is not a phone; a phone's run is its
//! keeper's). It keeps where it is, its active slot, its partitions and what is staged on it, and answers the host
//! commands osfact runs as adb and fastboot do for these; started from a slot whose boot partition a plan wrote, it
//! is the image of that slot - a shell, then a root that answers ssh. What it says of its slot is what a phone
//! said: tests/fixtures/slot (SOURCES.md there).

use image_install::install::{Device, Shell, WayBack};
use image_install::plan::Images;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

pub const BOOTLOADER_ON_B: &str = include_str!("../fixtures/slot/fastboot-slots-on-b.txt");
/// The slots' flags a phone printed after `set_active a` (SOURCES.md): slot a current, one try, not successful.
pub const BOOTLOADER_AFTER_SET_ACTIVE_A: &str =
    include_str!("../fixtures/slot/fastboot-slots-after-set-active-a.txt");
pub const ANDROID_ON_B: &str = include_str!("../fixtures/slot/android-slot-suffix-on-b.txt");
/// The same bootloader's lines in the shape `getvar all` says them (SOURCES.md).
pub const GETVAR_ALL_ON_B: &str =
    include_str!("../fixtures/slot/fastboot-getvar-all-on-b-slot-lines.txt");

/// What walleye's bootloader said to `getvar battery-voltage`: 4367 mV (SOURCES.md).
pub const BATTERY: &str = include_str!("../fixtures/slot/fastboot-battery-voltage.txt");
/// `getvar battery-soc-ok` answered `yes`: made from the captured form, not captured (SOURCES.md).
pub const BATTERY_OK: &str = include_str!("../fixtures/slot/fastboot-battery-soc-ok.txt");

/// The captured line of `variable`, as the bootloader said it in `getvar all`, its value made `value`.
fn said_as_getvar_all(variable: &str, value: &str) -> Option<String> {
    let line = GETVAR_ALL_ON_B
        .lines()
        .find(|l| l.starts_with(&format!("(bootloader) {variable}:")))?;
    let (name, _) = line.rsplit_once(':')?;
    let space = if line.contains(": ") { " " } else { "" };
    Some(format!("{name}:{space}{value}\n"))
}
/// The command line of an image on the phone's slot b (SOURCES.md): the text the image's shell is asked of.
const IMAGE_CMDLINE_ON_B: &str = include_str!("../fixtures/slot/started-image-cmdline-on-b.txt");
/// The word of that command line that names its slot.
const SLOT_WORD_ON_B: &str = "androidboot.slot_suffix=_b";
/// What the bootloader said of one partition's size, and of a name it does not report (SOURCES.md).
pub const SIZE_OF_SYSTEM_A: &str =
    include_str!("../fixtures/slot/fastboot-partition-size-system-a.txt");
pub const SIZE_NOT_REPORTED: &str =
    include_str!("../fixtures/slot/fastboot-partition-size-unknown.txt");
/// The phone's partition sizes, as its bootloader reported them (SOURCES.md).
const BOOT_SIZE: u64 = 0x200_0000;
const SYSTEM_SIZE: u64 = 0xA000_0000;

pub fn hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// A work folder with a root filesystem image and a boot image of known bytes, each whole 4096-byte blocks.
pub struct Work {
    pub dir: PathBuf,
    pub rootfs: Vec<u8>,
    pub boot: Vec<u8>,
}

impl Work {
    pub fn new(tag: &str) -> Work {
        let dir = std::env::temp_dir().join(format!("osfact-slot-{tag}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let rootfs: Vec<u8> = (0..3 * 4096u32).map(|i| (i % 251) as u8).collect();
        let boot: Vec<u8> = (0..2 * 4096u32).map(|i| (i % 13) as u8).collect();
        std::fs::write(dir.join("rootfs.img"), &rootfs).unwrap();
        std::fs::write(dir.join("boot.img"), &boot).unwrap();
        Work { dir, rootfs, boot }
    }

    pub fn file(&self, name: &str) -> String {
        self.dir.join(name).display().to_string()
    }

    pub fn packed(&self) -> Images {
        Images {
            rootfs: (self.file("rootfs.img"), hex(&self.rootfs)),
            boot: (self.file("boot.img"), hex(&self.boot)),
            root: (self.file("root.tar.gz"), "1".repeat(64)),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum At {
    Android,
    Bootloader,
    /// The image of a slot a plan wrote: its ramdisk's shell answers.
    Image,
    /// The root that image handed over to: its ssh answers.
    Root,
    /// A handover that never came up: nothing answers.
    Nowhere,
}

#[derive(Default)]
pub struct Faults {
    /// the flash ends well and the partition holds other bytes
    pub flash_writes_other_bytes: bool,
    /// this file is made again (other bytes) when the bootloader is asked a second time for the size of boot_a:
    /// after the host's run held it to the plan's sum and before the flash opens it
    pub rebuilt_when_sized_again: Option<std::path::PathBuf>,
    /// Android says another slot than the bootloader
    pub android_names_the_other_slot: bool,
    /// Android's answer for its slot holds a byte that is no text
    pub android_says_no_text: bool,
    /// `set_active` to the new slot ends well and the slot stays
    pub activation_does_not_take: bool,
    /// the first `set_active` loses its answer after the slot changed
    pub activation_loses_its_answer: bool,
    /// a production build: `adb root` ends with status 0 and says it cannot
    pub adbd_will_not_be_root: bool,
    /// every `set_active` after the first ends well and the slot stays: the way back cannot set the slot again
    pub set_back_does_not_take: bool,
    /// Android names the other slot from its second answer on: the phone is no longer where it was read
    pub slot_changes_after_reading: bool,
    /// the bootloader knows no variable of a slot's flags: each `getvar slot-...` ends with status 1
    pub bootloader_names_no_flags: bool,
    /// the image of the slot written never answers on its connection
    pub image_does_not_answer: bool,
    /// the image's kernel names no partition as the plan does
    pub partition_is_not_named: bool,
    /// the image's mount refuses the overlay's options: it ends with [`OVERLAY_REFUSED`]
    pub overlay_mount_is_refused: bool,
    /// the root holds no init at the plan's command: the image's switch_root ends with [`SWITCH_ROOT_REFUSED`]
    pub root_holds_no_init: bool,
    /// the root never comes up after the handover
    pub root_does_not_come_up: bool,
    /// the root's check never holds
    pub check_fails: bool,
    /// the tool that reaches the bootloader arrives as other bytes
    pub tool_arrives_changed: bool,
    /// the image's switch_root line loses its answer and hands nothing over: its shell is still the place
    pub switch_root_answer_is_lost: bool,
    /// the tool runs and the phone stays in the root
    pub tool_does_not_reach_the_bootloader: bool,
    /// the bootloader started the slot the phone was on before the activation: the image's command line is the
    /// captured one, of an image on slot b, whatever slot the plan wrote
    pub image_is_on_the_old_slot: bool,
    /// the image's command line holds no word that names a slot
    pub image_names_no_slot: bool,
    /// the bootloader answers each variable as its `getvar all` says it: `(bootloader) NAME:VALUE`
    pub bootloader_answers_as_getvar_all: bool,
    /// the first host command holding these words is cut short: by its own limit (true), or because the device's
    /// connection closed
    pub cut: Option<(&'static str, bool)>,
    /// from this ask of the battery on (1: the first) the bootloader gives no answer
    pub battery_silent_from: Option<u32>,
    /// what the bootloader says to the battery's question in place of the captured answer
    pub battery_says: Option<&'static str>,
    /// what the bootloader says to `getvar battery-soc-ok` in place of the made answer (SOURCES.md)
    pub battery_ok_says: Option<&'static str>,
}

pub struct Stand {
    /// how often the bootloader was asked its battery
    battery_asked: u32,
    pub ops: Vec<String>,
    /// Each host command run to its end, with the seconds it was waited for.
    pub waits: Vec<(String, u32)>,
    pub at: At,
    pub active: char,
    pub partitions: BTreeMap<String, Vec<u8>>,
    /// each partition's size, as both Android and the bootloader say it
    pub sizes: BTreeMap<String, u64>,
    pub staged: BTreeMap<String, Vec<u8>>,
    pub faults: Faults,
    /// whether the last host command was cut by its own limit
    timed_out: bool,
    pub set_actives: u32,
    /// how often Android was asked its slot
    pub slot_asked: u32,
    /// what was sent into the root over ssh, or to the port a receiver of the image's shell listens on, by its path there
    pub sent: BTreeMap<String, Vec<u8>>,
    /// where the receiver started in the image's shell writes, and the file its end is noted in
    receiver: Option<(String, String)>,
    /// the files the image's shell was told to hold in its RAM, by path (a receiver's end note)
    notes: BTreeMap<String, String>,
    /// the lease's writes, each by the connection it went over (`shell`, `ssh`)
    pub lease: Arc<Mutex<Vec<&'static str>>>,
}

fn ok(text: &str) -> Result<Shell, String> {
    Ok(Shell {
        status: 0,
        text: text.into(),
    })
}

fn failed(text: String) -> Result<Shell, String> {
    Ok(Shell {
        status: 1,
        text: text.into(),
    })
}

/// What busybox's mount said, and the status it ended with, when the overlay line carried an option the kernel
/// refuses: walleye's image (boot.img 9cc8c10a) in QEMU, google-walleye-lab at bd44d007,
/// research/walleye-bootimage/2026-12-13-step-2-enter-in-qemu/made-up-option/telnet.txt.
pub const OVERLAY_REFUSED: (i32, &str) = (
    255,
    "mount: mounting overlay on /mm failed: Invalid argument",
);

/// What the shell of walleye's image said, in QEMU, to a switch_root line in the foreground whose root holds no
/// init at the command (tests/fixtures/switch-root/SOURCES.md).
pub const NO_INIT_IN_THE_FOREGROUND: &str =
    include_str!("../fixtures/switch-root/foreground-no-init.telnet.txt");
/// The same line started in the background, as osfact 0.41.1 sent it.
const NO_INIT_IN_THE_BACKGROUND: &str =
    include_str!("../fixtures/switch-root/background-no-init.telnet.txt");
/// A line in the foreground whose root holds the init: the image hands over.
const HANDED_OVER_IN_THE_FOREGROUND: &str =
    include_str!("../fixtures/switch-root/foreground-pass.telnet.txt");

/// The capturing tool's own line after each one it sent: it prints the end word and the status.
const END_ECHO: &str = "echo \"walleye-\"\"enter-end $?\"";

/// The status and the words of the switch_root line in one of those captures: what the shell printed between
/// the line and the capturing tool's own `echo`, and the number after its end word `walleye-enter-end`.
pub fn switch_root_answer(captured: &str) -> (i32, String) {
    let after = captured
        .lines()
        .skip_while(|l| !l.contains("switch_root"))
        .skip(1);
    let words: Vec<&str> = after
        .clone()
        .take_while(|l| !l.ends_with(END_ECHO))
        .collect();
    let status = after
        .filter_map(|l| l.strip_prefix("walleye-enter-end "))
        .next()
        .and_then(|n| n.trim().parse().ok())
        .expect("the capture ends its switch_root line with a status");
    (status, words.join("\n"))
}

impl Stand {
    pub fn new(at: At, faults: Faults) -> Stand {
        let partitions = ["system_a", "system_b", "boot_a", "boot_b"]
            .into_iter()
            .map(|p| (p.to_string(), format!("stock {p}").into_bytes()))
            .collect();
        let sizes = [
            ("system_a", SYSTEM_SIZE),
            ("system_b", SYSTEM_SIZE),
            ("boot_a", BOOT_SIZE),
            ("boot_b", BOOT_SIZE),
        ]
        .into_iter()
        .map(|(p, size)| (p.to_string(), size))
        .collect();
        Stand {
            battery_asked: 0,
            ops: Vec::new(),
            waits: Vec::new(),
            at,
            active: 'b',
            partitions,
            sizes,
            staged: BTreeMap::new(),
            faults,
            timed_out: false,
            set_actives: 0,
            slot_asked: 0,
            sent: BTreeMap::new(),
            receiver: None,
            notes: BTreeMap::new(),
            lease: Arc::default(),
        }
    }

    pub fn said(&self) -> String {
        self.ops.join("\n")
    }

    pub fn pos(&self, needle: &str) -> usize {
        self.ops
            .iter()
            .position(|o| o.contains(needle))
            .unwrap_or_else(|| panic!("no op `{needle}` in:\n{}", self.said()))
    }

    pub fn count(&self, needle: &str) -> usize {
        self.ops.iter().filter(|o| o.contains(needle)).count()
    }

    /// Out of the bootloader: into Android from a slot whose boot partition is stock, into the image a plan wrote
    /// from the other.
    fn leave_the_bootloader(&mut self) {
        let boot = &self.partitions[&format!("boot_{}", self.active)];
        self.at = match boot.starts_with(b"stock") {
            true => At::Android,
            false => At::Image,
        };
    }

    fn answer(&mut self, argv: &[String]) -> Result<Shell, String> {
        let words: Vec<&str> = argv.iter().map(String::as_str).collect();
        match (self.at, words.as_slice()) {
            (At::Bootloader, ["fastboot", "-s", "{serial}", "getvar", "current-slot"])
                if self.faults.bootloader_answers_as_getvar_all =>
            {
                ok(
                    &said_as_getvar_all("current-slot", &self.active.to_string())
                        .ok_or("the capture names no current slot")?,
                )
            }
            (At::Bootloader, ["fastboot", "-s", "{serial}", "getvar", "current-slot"]) => {
                ok(&BOOTLOADER_ON_B
                    .replace("current-slot:b", &format!("current-slot:{}", self.active)))
            }
            // a slot's flag: the lines the phone printed, with a made active (after `set_active a`) or on b
            (At::Bootloader, ["fastboot", "-s", "{serial}", "getvar", flag])
                if flag.starts_with("slot-") =>
            {
                match (self.faults.bootloader_names_no_flags, self.active) {
                    (true, _) => failed(format!("the stand-in names no {flag}")),
                    (false, active) => {
                        let printed = match active {
                            'a' => BOOTLOADER_AFTER_SET_ACTIVE_A,
                            _ => BOOTLOADER_ON_B,
                        };
                        if !self.faults.bootloader_answers_as_getvar_all {
                            return ok(printed);
                        }
                        let said = printed
                            .lines()
                            .find_map(|l| l.strip_prefix(&format!("{flag}:")))
                            .and_then(|value| said_as_getvar_all(flag, value))
                            .ok_or_else(|| format!("the captures name no {flag}"))?;
                        ok(&said)
                    }
                }
            }
            (At::Bootloader, ["fastboot", "-s", "{serial}", "getvar", "product"]) => {
                ok("product: walleye")
            }
            (At::Bootloader, ["fastboot", "-s", "{serial}", "getvar", "battery-voltage"]) => {
                self.battery_asked += 1;
                match self.faults.battery_silent_from {
                    Some(from) if self.battery_asked >= from => {
                        Err("the command did not end in time".into())
                    }
                    _ => ok(self.faults.battery_says.unwrap_or(BATTERY)),
                }
            }
            (At::Bootloader, ["fastboot", "-s", "{serial}", "getvar", "battery-soc-ok"]) => {
                ok(self.faults.battery_ok_says.unwrap_or(BATTERY_OK))
            }
            (At::Bootloader, ["fastboot", "-s", "{serial}", "getvar", variable])
                if variable.starts_with("partition-size:") =>
            {
                let name = &variable["partition-size:".len()..];
                if let Some(file) = &self.faults.rebuilt_when_sized_again {
                    if name == "boot_a" && self.count(variable) == 2 {
                        std::fs::write(file, b"packed again").map_err(|e| e.to_string())?;
                    }
                }
                match self.sizes.get(name) {
                    Some(size) if self.faults.bootloader_answers_as_getvar_all => {
                        ok(&said_as_getvar_all(variable, &format!("0x{size:X}"))
                            .ok_or_else(|| format!("the capture names no {variable}"))?)
                    }
                    Some(size) => ok(&SIZE_OF_SYSTEM_A
                        .replace("system_a", name)
                        .replace("0xA0000000", &format!("0x{size:X}"))),
                    None => failed(SIZE_NOT_REPORTED.replace("vbmeta_a", name)),
                }
            }
            (At::Bootloader, ["fastboot", "-s", "{serial}", "flash", partition, file]) => {
                let mut bytes = std::fs::read(file).map_err(|e| format!("{file}: {e}"))?;
                if self.faults.flash_writes_other_bytes {
                    bytes[0] ^= 1;
                }
                self.partitions.insert(partition.to_string(), bytes);
                ok("Finished.")
            }
            (At::Bootloader, ["fastboot", "-s", "{serial}", "set_active", slot]) => {
                self.set_actives += 1;
                let first = self.set_actives == 1;
                let stays = match first {
                    true => self.faults.activation_does_not_take,
                    false => self.faults.set_back_does_not_take,
                };
                if !stays {
                    self.active = slot.chars().next().unwrap();
                }
                if first && self.faults.activation_loses_its_answer {
                    return Err("fastboot did not end within 15 s".into());
                }
                ok("Setting current slot")
            }
            (At::Bootloader, ["fastboot", "-s", "{serial}", "reboot"]) => {
                self.leave_the_bootloader();
                ok("Rebooting")
            }
            (At::Android, ["adb", "-s", "{serial}", "get-state"]) => ok("device"),
            (At::Android, ["adb", "-s", "{serial}", "root"]) => {
                match self.faults.adbd_will_not_be_root {
                    true => ok("adbd cannot run as root in production builds"),
                    false => ok("adbd is already running as root"),
                }
            }
            (At::Android, ["adb", "-s", "{serial}", "wait-for-device"]) => ok(""),
            (At::Android, ["adb", "-s", "{serial}", "shell", "id -u"]) => ok("0\n"),
            (At::Android, ["adb", "-s", "{serial}", "reboot", "bootloader"]) => {
                self.at = At::Bootloader;
                ok("")
            }
            (At::Android, ["adb", "-s", "{serial}", "push", file, staged]) => {
                let bytes = std::fs::read(file).map_err(|e| format!("{file}: {e}"))?;
                self.staged.insert(staged.to_string(), bytes);
                ok("1 file pushed")
            }
            (At::Android, ["adb", "-s", "{serial}", "shell", line]) => self.android_shell(line),
            _ => failed(format!(
                "the phone is in {:?}: no answer to {}",
                self.at,
                words.join(" ")
            )),
        }
    }

    /// The few lines osfact runs in Android's root shell, answered as the phone's toybox does for these.
    fn android_shell(&mut self, line: &str) -> Result<Shell, String> {
        let say = |text: String| {
            Ok(Shell {
                status: 0,
                text: text.into(),
            })
        };
        if line == "getprop ro.boot.slot_suffix" {
            self.slot_asked += 1;
            if self.faults.android_says_no_text {
                return Ok(Shell {
                    status: 0,
                    text: b"_b\x80\n".to_vec(),
                });
            }
            let other = self.faults.android_names_the_other_slot
                || (self.faults.slot_changes_after_reading && self.slot_asked > 1);
            let slot = match (other, self.active) {
                (false, slot) => slot,
                (true, 'b') => 'a',
                (true, _) => 'b',
            };
            return say(ANDROID_ON_B.replace("_b", &format!("_{slot}")));
        }
        if let Some(staged) = line.strip_prefix("rm -f ") {
            self.staged.remove(staged);
            return say(String::new());
        }
        if let Some(partition) = line.strip_prefix("blockdev --getsize64 /dev/block/by-name/") {
            return match self.sizes.get(partition) {
                Some(size) => say(format!("{size}\n")),
                // the stand-in's own words: image-install reads the status, and says them on
                None => Ok(Shell {
                    status: 1,
                    text: format!("blockdev: no /dev/block/by-name/{partition}").into(),
                }),
            };
        }
        let word_after = |key: &str| {
            line.split_whitespace()
                .find_map(|w| w.strip_prefix(key))
                .map(|w| w.trim_end_matches(';').to_string())
        };
        let node = word_after("if=/dev/block/by-name/").or(word_after("of=/dev/block/by-name/"));
        // the write: dd if=STAGED of=NODE, then the read-back
        if let (Some(staged), Some(partition)) = (
            word_after("if=/data/local/tmp/"),
            word_after("of=/dev/block/by-name/"),
        ) {
            let bytes = self
                .staged
                .get(&format!("/data/local/tmp/{staged}"))
                .ok_or("nothing is staged")?
                .clone();
            let read = hex(&bytes);
            self.partitions.insert(partition, bytes);
            return say(format!("{read}\n"));
        }
        // the read-back alone
        if let Some(partition) = node {
            let held = self.partitions.get(&partition).ok_or("no such partition")?;
            return say(format!("{}\n", hex(held)));
        }
        Ok(Shell {
            status: 127,
            text: format!("not a line of this stand-in: {line}").into(),
        })
    }

    /// A line in the shell of the image a plan wrote: its kernel names the partitions of the phone, and a
    /// switch_root hands over to the root.
    fn image_shell(&mut self, line: &str) -> Result<Shell, String> {
        if line.starts_with("mountpoint -q") {
            return failed(String::new());
        }
        if line.contains("/proc/cmdline") {
            return self.asked_of_the_command_line(line);
        }
        if let Some(named) = line.split("PARTNAME=").nth(1) {
            let partition = named.split([' ', '"']).next().unwrap_or_default();
            let known = self.partitions.contains_key(partition);
            return match known && !self.faults.partition_is_not_named {
                true => ok(""),
                false => failed(format!("PARTNAME={partition} names no one block device: ")),
            };
        }
        if line.starts_with("mount -t overlay") && self.faults.overlay_mount_is_refused {
            let (status, text) = OVERLAY_REFUSED;
            return Ok(Shell {
                status,
                text: text.into(),
            });
        }
        if line.contains("switch_root") && self.faults.switch_root_answer_is_lost {
            return Err("the shell closed the connection".into());
        }
        if let Some(said) = self.receiving_line(line) {
            return said;
        }
        if line.contains("switch_root") && self.faults.root_holds_no_init {
            // the shell starts a line that ends in `&` in the background: it ends 0 at once whatever its command
            // comes to, and its words go where the line sends them
            let (status, text) = match line.trim_end().ends_with('&') {
                true => switch_root_answer(NO_INIT_IN_THE_BACKGROUND),
                false => switch_root_answer(NO_INIT_IN_THE_FOREGROUND),
            };
            return Ok(Shell {
                status,
                text: text.into(),
            });
        }
        if line.contains("switch_root") {
            self.at = match self.faults.root_does_not_come_up {
                true => At::Nowhere,
                false => At::Root,
            };
            // a line in the foreground that hands over ends 0 and says so
            if !line.trim_end().ends_with('&') {
                let (status, text) = switch_root_answer(HANDED_OVER_IN_THE_FOREGROUND);
                return Ok(Shell {
                    status,
                    text: text.into(),
                });
            }
        }
        ok("")
    }

    /// A line that reads the image's command line, run for real by this host's `sh` over the text the phone
    /// printed (the captured line of an image on slot b), with the slot the image is on put in its word: the
    /// slot the plan wrote once it is the active one, or the captured slot where the phone started the old one.
    fn asked_of_the_command_line(&mut self, line: &str) -> Result<Shell, String> {
        static FILES: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let text = match (
            self.faults.image_names_no_slot,
            self.faults.image_is_on_the_old_slot,
        ) {
            (true, _) => IMAGE_CMDLINE_ON_B.replace(&format!(" {SLOT_WORD_ON_B}"), ""),
            (false, true) => IMAGE_CMDLINE_ON_B.to_string(),
            (false, false) => IMAGE_CMDLINE_ON_B.replace(
                SLOT_WORD_ON_B,
                &format!("androidboot.slot_suffix=_{}", self.active),
            ),
        };
        let n = FILES.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let file = std::env::temp_dir().join(format!("osfact-cmdline-{}-{n}", std::process::id()));
        std::fs::write(&file, text).map_err(|e| format!("{}: {e}", file.display()))?;
        let out = std::process::Command::new("sh")
            .args([
                "-c",
                &line.replace("/proc/cmdline", &file.display().to_string()),
            ])
            .output()
            .map_err(|e| format!("sh: {e}"));
        let _ = std::fs::remove_file(&file);
        let out = out?;
        Ok(Shell {
            status: out.status.code().unwrap_or(-1),
            text: [out.stdout, out.stderr].concat(),
        })
    }

    /// What the image's shell does with the lines of a file received on it: the receiver started as a background
    /// job (where it writes, and the file its end is noted in), the files removed, the end note read, the
    /// digest of what arrived, the tool made executable and run - which takes the phone to its bootloader and so
    /// cuts the link. None for any other line.
    fn receiving_line(&mut self, line: &str) -> Option<Result<Shell, String>> {
        let started = line.strip_prefix("( ").and_then(|l| {
            let (_, rest) = l.split_once(" > ")?;
            let (to, rest) = rest.split_once("; echo $? > ")?;
            Some((to.to_string(), rest.split_once(" )")?.0.to_string()))
        });
        if started.is_some() {
            self.receiver = started;
            return Some(ok(""));
        }
        if let Some(files) = line.strip_prefix("rm -f ") {
            for file in files.split_whitespace() {
                self.sent.remove(file);
                self.notes.remove(file);
            }
            return Some(ok(""));
        }
        if let Some(file) = line.strip_prefix("cat ") {
            return Some(match self.notes.get(file) {
                Some(note) => ok(&format!("{note}\n")),
                None => failed(format!(
                    "cat: can't open '{file}': No such file or directory"
                )),
            });
        }
        if let Some(file) = line.strip_prefix("sha256sum ") {
            return Some(match self.sent.get(file) {
                Some(held) => ok(&format!("{}  {file}\n", hex(held))),
                None => failed(format!("sha256sum: {file}: No such file or directory")),
            });
        }
        if line.starts_with("chmod +x ") {
            return Some(ok(""));
        }
        if line.ends_with("--command bootloader") && !self.faults.tool_does_not_reach_the_bootloader
        {
            self.at = At::Bootloader;
            return Some(Err("the shell closed the connection".into()));
        }
        None
    }

    /// A line over ssh in the root: the tool's sha256, the check, and the tool, which takes the phone to its
    /// bootloader and so cuts the link.
    fn root_line(&mut self, line: &str) -> Result<Shell, String> {
        if let Some(file) = line.strip_prefix("sha256sum ") {
            let held = self.sent.get(file).ok_or("no such file")?;
            return ok(&format!("{}  {file}\n", hex(held)));
        }
        if line.starts_with("sh -c ") && self.faults.check_fails {
            return failed("the check does not hold".into());
        }
        if line.ends_with("--command bootloader") && !self.faults.tool_does_not_reach_the_bootloader
        {
            self.at = At::Bootloader;
            return Err("ssh ended: the link was cut".into());
        }
        ok("")
    }
}

/// The lease's own connection to the stand-in: it notes each write by the connection it went over.
struct LeaseLine(Arc<Mutex<Vec<&'static str>>>);

impl LeaseLine {
    fn wrote(&mut self, over: &'static str) -> Result<Shell, String> {
        self.0.lock().unwrap().push(over);
        ok("")
    }
}

impl Device for LeaseLine {
    fn boot(&mut self, _file: &str) -> Result<(), String> {
        panic!("the lease's connection boots nothing")
    }
    fn connect(&mut self, _wait_s: u32) -> Result<(), String> {
        Ok(())
    }
    fn shell(&mut self, _command: &str, _wait_s: u32) -> Result<Shell, String> {
        self.wrote("shell")
    }
    fn root_shell(&mut self, _command: &str, _wait_s: u32) -> Result<Shell, String> {
        self.wrote("ssh")
    }
    fn send(&mut self, _port: u16, _file: &str, _wait_s: u32) -> Result<u64, String> {
        panic!("the lease's connection pushes nothing")
    }
    fn way_back(&mut self, _back: &WayBack) -> Result<(), String> {
        panic!("the lease's connection takes no way back")
    }
    fn back_on(&mut self, _argv: &[String], _wait_s: u32) -> Result<(), String> {
        panic!("the lease's connection confirms nothing")
    }
}

impl Device for Stand {
    fn boot(&mut self, _file: &str) -> Result<(), String> {
        panic!("a plan of slot steps boots nothing from RAM")
    }
    fn connect(&mut self, _wait_s: u32) -> Result<(), String> {
        self.ops.push("connect".into());
        match self.at == At::Image && !self.faults.image_does_not_answer {
            true => Ok(()),
            false => Err("no answer".into()),
        }
    }
    fn shell(&mut self, command: &str, _wait_s: u32) -> Result<Shell, String> {
        self.ops.push(format!("shell: {command}"));
        match self.at {
            At::Image => self.image_shell(command),
            _ => Err("the shell closed the connection".into()),
        }
    }
    fn connect_root(&mut self, _wait_s: u32) -> Result<(), String> {
        self.ops.push("connect to the root".into());
        match self.at {
            At::Root => Ok(()),
            _ => Err("ssh did not answer".into()),
        }
    }
    fn root_shell(&mut self, command: &str, _wait_s: u32) -> Result<Shell, String> {
        self.ops.push(format!("ssh: {command}"));
        match self.at {
            At::Root => self.root_line(command),
            _ => Err("ssh did not answer".into()),
        }
    }
    fn root_send(&mut self, file: &str, to: &str, _wait_s: u32) -> Result<(), String> {
        self.ops.push(format!("ssh send: {file} as {to}"));
        if self.at != At::Root {
            return Err("ssh did not answer".into());
        }
        let mut bytes = std::fs::read(file).map_err(|e| format!("{file}: {e}"))?;
        if self.faults.tool_arrives_changed {
            bytes[0] ^= 1;
        }
        self.sent.insert(to.to_string(), bytes);
        Ok(())
    }
    fn second(&mut self) -> Result<Box<dyn Device + Send>, String> {
        Ok(Box::new(LeaseLine(self.lease.clone())))
    }
    /// The file to the port of the receiver the image's shell was told to start: its bytes are what the receiver
    /// writes at its path.
    fn send(&mut self, port: u16, file: &str, _wait_s: u32) -> Result<u64, String> {
        self.ops.push(format!("send {port}: {file}"));
        let receiver = self.receiver.clone().filter(|_| self.at == At::Image);
        let Some((to, note)) = receiver else {
            return Err("nothing listens on the image's port".into());
        };
        let mut bytes = std::fs::read(file).map_err(|e| format!("{file}: {e}"))?;
        if self.faults.tool_arrives_changed {
            bytes[0] ^= 1;
        }
        let n = bytes.len() as u64;
        self.sent.insert(to, bytes);
        self.notes.insert(note, "0".into());
        Ok(n)
    }
    fn way_back(&mut self, _back: &WayBack) -> Result<(), String> {
        self.ops.push("way back: fastboot reboot".into());
        match self.at {
            At::Bootloader => {
                self.leave_the_bootloader();
                Ok(())
            }
            _ => Err("no device in the bootloader".into()),
        }
    }
    fn back_on(&mut self, argv: &[String], _wait_s: u32) -> Result<(), String> {
        self.ops.push(format!("back on: {}", argv.join(" ")));
        match self.at {
            At::Android => Ok(()),
            _ => Err("adb does not answer".into()),
        }
    }
    fn said(&mut self, argv: &[String], limit_s: u32) -> Result<Shell, String> {
        self.ops.push(argv.join(" "));
        self.waits.push((argv.join(" "), limit_s));
        self.timed_out = false;
        if let Some((words, by_limit)) = self.faults.cut {
            if argv.join(" ").contains(words) {
                self.faults.cut = None;
                self.timed_out = by_limit;
                return Err(match by_limit {
                    true => "the command did not end in time",
                    false => "the shell closed the connection",
                }
                .into());
            }
        }
        self.answer(argv)
    }
    fn timed_out(&self) -> bool {
        self.timed_out
    }
    fn once(&mut self, argv: &[String], _limit_s: u32) -> Result<(), String> {
        self.host(argv, 0)
    }
    fn host(&mut self, argv: &[String], _wait_s: u32) -> Result<(), String> {
        self.ops.push(argv.join(" "));
        match self.answer(argv)? {
            s if s.status == 0 => Ok(()),
            s => Err(s.shown().into_owned()),
        }
    }
}
