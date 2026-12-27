//! A plan's declared slot steps (`[[install.slot_step]]`) run whole on a disk laid out as walleye's in a virtual
//! machine: a GPT with `boot_a` and `boot_b` of 32 MiB and `system_a` and `system_b` of 2684354560 bytes, sparse,
//! found by partition label. The plan is pack's own of walleye's declaration; `install::run` carries it out. A wrong
//! partition name and an image one block larger than its partition are refused with nothing written to that
//! partition; an image as large as its partition is written and read back; the slot the phone runs from is byte for
//! byte as it was. Both ways of writing are run: `android-dd` for the root and, in one plan each, `fastboot` and
//! `android-dd` for the boot image.
//!
//! What runs for real, in the machine: every line a step sends to Android's root shell (the size asked with
//! `blockdev`, the `dd` of the staged copy, the read-back by sha256), and the file's way there.
//!
//! What is stood in for, so this does not show it: `adb` and `fastboot` themselves, the bootloader - its
//! `getvar partition-size` answers the table's size in the line a phone printed, its `flash` is a plain `dd` that
//! guards nothing, so only image-install's own check keeps an image off - and Android's toybox and mksh (the machine's
//! shell and tools are busybox's).
//!
//! The machine, and what a run needs from the host: `common::vm`.

mod common;

use common::phone::{
    hex, ANDROID_ON_B, BOOTLOADER_AFTER_SET_ACTIVE_A, BOOTLOADER_ON_B, SIZE_NOT_REPORTED,
    SIZE_OF_SYSTEM_A,
};
use common::vm::{free_port, host, shell_of, told, Disk, Machine, BOOTED, NETWORK};
use common::walleye::{declaration, keyless, KEPT};
use common::write::{boot_image, pattern, MIB};
use image_install::device::Live;
use image_install::install::{self, Device, Shell, WayBack};
use image_install::plan::{steps_plan_text, Images, StepsPlan};
use std::fs;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

const BOOT: u64 = 32 * MIB as u64;
const SYSTEM: u64 = 2684354560;
const PARTITIONS: [(&str, u64); 4] = [
    ("boot_a", BOOT),
    ("boot_b", BOOT),
    ("system_a", SYSTEM),
    ("system_b", SYSTEM),
];
/// One write's image of the root: small beside its partition, as walleye's is.
const ROOTFS_BYTES: usize = 16 * MIB;

/// The machine's Android stand-in: each partition named as Android names it, then a shell on the network. A test that
/// leaves the machine running ends with it after the longest run of a loaded host.
const NAMED: &str = "mkdir -p /dev/block/by-name /data/local/tmp
for u in /sys/class/block/*/uevent; do
    d=${u%/uevent}; name=$(sed -n 's/^PARTNAME=//p' \"$u\")
    if [ -n \"$name\" ]; then ln -s /dev/${d##*/} /dev/block/by-name/$name; fi
done
";
const SHELL: &str = "telnetd -l /bin/sh
echo THE-IMAGE-IS-UP
n=0
while [ $n -lt 7200 ]; do sleep 1; n=$((n+1)); done
poweroff -f
";

/// A folder of this test's own, removed with all of it (the disk) however the test ends.
struct Folder(PathBuf);

impl Folder {
    fn new() -> Folder {
        let dir =
            std::env::temp_dir().join(format!("image-install-slot-vm-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        Folder(dir)
    }

    fn file(&self, name: &str, bytes: &[u8]) -> String {
        let file = self.0.join(name);
        fs::write(&file, bytes).unwrap();
        file.display().to_string()
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// The phone a plan sees: its partitions are the machine's disk, its root shell is the machine's shell, its
/// bootloader is stood in for (the module's words say what that leaves unshown).
struct Phone<'a> {
    live: Live,
    push: u16,
    disk: &'a Disk,
    dir: &'a Path,
    active: char,
    /// The words of each command a plan's run sent.
    ops: Vec<String>,
}

fn answer(status: i32, text: &str) -> Result<Shell, String> {
    Ok(Shell {
        status,
        text: text.into(),
    })
}

impl Phone<'_> {
    /// One line as `adb shell` runs it: by a shell of its own, its words and its status given back. Sent as a file,
    /// so no line is too long for the machine's terminal.
    fn run_line(&mut self, line: &str) -> Result<Shell, String> {
        let script = self.dir.join("line.sh");
        fs::write(&script, line).map_err(|e| e.to_string())?;
        self.put(&script.display().to_string(), "/tmp/line.sh")?;
        // each line of its words is marked: nothing else the terminal says is taken for them
        let said = self.live.shell(
            "sh /tmp/line.sh > /tmp/out 2>&1; s=$?; sed 's/^/>>/' /tmp/out; (exit $s)",
            120,
        )?;
        let words: String = String::from_utf8_lossy(&said.text)
            .lines()
            .filter_map(|l| l.strip_prefix(">>"))
            .map(|l| format!("{}\n", l.trim_end_matches('\r')))
            .collect();
        answer(said.status, &words)
    }

    /// A host's file written at `to` in the machine, whole when this returns.
    fn put(&mut self, file: &str, to: &str) -> Result<(), String> {
        let port = self.push;
        told(
            &mut self.live,
            &format!(
                "rm -f /tmp/arrived; (nc -l -p {port} > {to} < /dev/null && : > /tmp/arrived) > /dev/null 2>&1 & \
                 n=0; until netstat -ltn | grep -q ':{port} ' || [ $n -ge 200 ]; do usleep 50000; n=$((n+1)); done; \
                 netstat -ltn | grep -q ':{port} '"
            ),
        );
        self.live.send(port, file, 120)?;
        told(
            &mut self.live,
            "n=0; until [ -e /tmp/arrived ] || [ $n -ge 800 ]; do usleep 50000; n=$((n+1)); done; [ -e /tmp/arrived ]",
        );
        Ok(())
    }

    /// The bootloader's `flash`: the file written from the partition's start, nothing asked of it.
    fn flash(&mut self, partition: &str, file: &str) -> Result<Shell, String> {
        self.put(file, "/tmp/flash.img")?;
        self.run_line(&format!(
            "[ -e /dev/block/by-name/{partition} ] || exit 1; \
             dd if=/tmp/flash.img of=/dev/block/by-name/{partition} bs=4096 conv=fsync,notrunc; \
             s=$?; rm -f /tmp/flash.img; exit $s"
        ))
    }

    fn answer(&mut self, argv: &[String]) -> Result<Shell, String> {
        let words: Vec<&str> = argv.iter().map(String::as_str).collect();
        let slot = self.active;
        match words.as_slice() {
            ["fastboot", "-s", "{serial}", "getvar", "current-slot"] => answer(
                0,
                &BOOTLOADER_ON_B.replace("current-slot:b", &format!("current-slot:{slot}")),
            ),
            ["fastboot", "-s", "{serial}", "getvar", "product"] => answer(0, "product: walleye"),
            ["fastboot", "-s", "{serial}", "getvar", flag] if flag.starts_with("slot-") => {
                match slot {
                    'a' => answer(0, BOOTLOADER_AFTER_SET_ACTIVE_A),
                    _ => answer(0, BOOTLOADER_ON_B),
                }
            }
            ["fastboot", "-s", "{serial}", "getvar", variable]
                if variable.starts_with("partition-size:") =>
            {
                let name = &variable["partition-size:".len()..];
                match self.disk.size_of(name) {
                    Some(size) => answer(
                        0,
                        &SIZE_OF_SYSTEM_A
                            .replace("system_a", name)
                            .replace("0xA0000000", &format!("0x{size:X}")),
                    ),
                    None => answer(1, &SIZE_NOT_REPORTED.replace("vbmeta_a", name)),
                }
            }
            ["fastboot", "-s", "{serial}", "flash", partition, file] => self.flash(partition, file),
            ["fastboot", "-s", "{serial}", "set_active", to] => {
                self.active = to.chars().next().ok_or("no slot")?;
                answer(0, "Setting current slot")
            }
            ["fastboot", "-s", "{serial}", "reboot"] => answer(0, "Rebooting"),
            ["adb", "-s", "{serial}", "get-state"] => answer(0, "device"),
            ["adb", "-s", "{serial}", "root"] => answer(0, "adbd is already running as root"),
            ["adb", "-s", "{serial}", "wait-for-device"] => answer(0, ""),
            ["adb", "-s", "{serial}", "reboot", "bootloader"] => answer(0, ""),
            ["adb", "-s", "{serial}", "push", file, staged] => {
                self.put(file, staged)?;
                answer(0, "1 file pushed")
            }
            ["adb", "-s", "{serial}", "shell", "getprop ro.boot.slot_suffix"] => {
                answer(0, &ANDROID_ON_B.replace("_b", &format!("_{slot}")))
            }
            ["adb", "-s", "{serial}", "shell", line] => self.run_line(line),
            _ => answer(1, &format!("the stand-in knows no `{}`", words.join(" "))),
        }
    }

    /// Each partition's content, as one sum: the machine's writes synced, then the disk read on the host. The
    /// machine forgets what it has read, so the next fill from the host is what it reads.
    fn sums(&mut self) -> Vec<(&'static str, String)> {
        told(&mut self.live, "sync; echo 3 > /proc/sys/vm/drop_caches");
        PARTITIONS
            .iter()
            .map(|(name, size)| (*name, sum(self.disk, name, *size)))
            .collect()
    }
}

/// The partition's sum: each MiB that is not all zeros, with its place (the partitions are large and mostly holes).
fn sum(disk: &Disk, name: &str, size: u64) -> String {
    let mut file = fs::File::open(&disk.file).unwrap();
    file.seek(SeekFrom::Start(disk.start_of(name))).unwrap();
    let zeros = vec![0; MIB];
    let mut chunk = vec![0; MIB];
    let mut held = Vec::new();
    for at in 0..size / MIB as u64 {
        file.read_exact(&mut chunk).unwrap();
        if chunk != zeros {
            held.extend_from_slice(format!("{at}:{};", hex(&chunk)).as_bytes());
        }
    }
    hex(&held)
}

impl Device for Phone<'_> {
    fn boot(&mut self, _file: &str) -> Result<(), String> {
        panic!("a plan of slot steps boots nothing from RAM")
    }
    fn connect(&mut self, _wait_s: u32) -> Result<(), String> {
        Err("no image is started by these plans".into())
    }
    fn shell(&mut self, command: &str, _wait_s: u32) -> Result<Shell, String> {
        Err(format!("no image's shell answers: {command}"))
    }
    fn send(&mut self, _port: u16, file: &str, _wait_s: u32) -> Result<u64, String> {
        Err(format!("no image's receiver takes {file}"))
    }
    fn way_back(&mut self, _back: &WayBack) -> Result<(), String> {
        Ok(())
    }
    fn back_on(&mut self, _argv: &[String], _wait_s: u32) -> Result<(), String> {
        Ok(())
    }
    fn said(&mut self, argv: &[String], _limit_s: u32) -> Result<Shell, String> {
        self.ops.push(argv.join(" "));
        self.answer(argv)
    }
    fn host(&mut self, argv: &[String], _wait_s: u32) -> Result<(), String> {
        match self.said(argv, 0)? {
            s if s.status == 0 => Ok(()),
            s => Err(s.shown().into_owned()),
        }
    }
    fn once(&mut self, argv: &[String], limit_s: u32) -> Result<(), String> {
        self.host(argv, limit_s)
    }
}

/// What the four partitions hold before each run: bytes of their own over all a run here may write (a boot
/// partition whole, the start of a system partition) and in their last MiB.
fn fill_stock(disk: &Disk) {
    for (seed, (name, size)) in PARTITIONS.iter().enumerate() {
        let written = (*size).min(BOOT) as usize;
        let bytes = pattern(100 + seed as u64, written);
        disk.fill(name, 0, &bytes);
        disk.fill(name, size - MIB as u64, &bytes[..MIB]);
    }
}

/// A run of `text` on the phone as it stands on slot `on`, and what each partition holds after it.
fn run(
    phone: &mut Phone,
    on: char,
    text: &str,
) -> (Result<(), String>, Vec<(&'static str, String)>) {
    phone.active = on;
    phone.ops.clear();
    let plan = install::read(text).expect("the plan reads");
    let out = install::run(&plan, phone, &mut |_| {});
    (out, phone.sums())
}

/// The partitions that differ between two sums.
fn changed(
    before: &[(&'static str, String)],
    after: &[(&'static str, String)],
) -> Vec<&'static str> {
    before
        .iter()
        .zip(after)
        .filter(|(b, a)| b.1 != a.1)
        .map(|(b, _)| b.0)
        .collect()
}

#[test]
#[cfg_attr(lpoco_no_vm, ignore = "needs a kernel, a static busybox and QEMU")]
fn walleye_s_slot_steps_write_the_other_slot_by_label_and_refuse_a_wrong_name_or_size() {
    let host = host();
    let dir = Folder::new();
    let disk = Disk::laid_out(dir.0.join("disk.img"), &PARTITIONS);
    for (name, size) in PARTITIONS {
        assert_eq!(disk.size_of(name), Some(size), "{name}");
    }
    let rootfs = pattern(1, ROOTFS_BYTES);
    let boot = boot_image(2, BOOT as usize);
    let larger = boot_image(3, BOOT as usize + 4096);
    let root_file = dir.file("rootfs.img", &rootfs);
    // the plan pack makes with this boot image, the boot step by `fastboot` as declared or by `android-dd`
    let plan_of = |declared: &str, name: &str, bytes: &[u8], via: &str| {
        let images = Images {
            rootfs: (root_file.clone(), hex(&rootfs)),
            boot: (dir.file(name, bytes), hex(bytes)),
            root: ("/nowhere/root.tar.gz".into(), "1".repeat(64)),
        };
        let text = match steps_plan_text(declared, &images) {
            Ok(StepsPlan::Plan(text)) => text,
            other => panic!("pack made no plan of the declared steps: {other:?}"),
        };
        let declared = "to = \"boot_{other}\"\nvia = \"fastboot\"";
        assert!(text.contains(declared), "{text}");
        text.replace(
            declared,
            &format!("to = \"boot_{{other}}\"\nvia = \"{via}\""),
        )
    };
    let plan = |name: &str, bytes: &[u8], via: &str| plan_of(&declaration(), name, bytes, via);
    // walleye's write into slot a: the target named and Android's slot b kept
    let named = declaration();
    // and one that keeps slot b but names no target
    let kept_only = keyless() + KEPT;

    let (shell, push) = (free_port(), free_port());
    let init = format!("{BOOTED}{NAMED}{NETWORK}{SHELL}");
    let machine = Machine::start(&host, &dir.0, &init, &[&disk], shell, &[push]);
    fill_stock(&disk);
    let mut phone = Phone {
        live: shell_of(shell),
        push,
        disk: &disk,
        dir: &dir.0,
        active: 'b',
        ops: Vec::new(),
    };
    let stock = phone.sums();
    let sent = |ops: &[String], word: &str| ops.iter().any(|o| o.contains(word));
    // the fill is the same each time: a run that writes nothing leaves this sum
    fill_stock(&disk);
    assert_eq!(phone.sums(), stock);

    // one block larger than boot_a: refused with both sizes, and not one byte of the disk changes - not even the
    // root's partition, whose image comes first: every size is asked before the first write
    for via in ["fastboot", "android-dd"] {
        fill_stock(&disk);
        let (out, after) = run(&mut phone, 'b', &plan("larger.img", &larger, via));
        assert_eq!(changed(&stock, &after), [""; 0], "{via}: {out:?}");
        let why = out.expect_err("an image larger than boot_a was written");
        for word in [
            "boot_a",
            "is 33558528 bytes",
            "(33554432 bytes",
            "nothing is written",
        ] {
            assert!(why.contains(word), "no `{word}` by {via} in: {why}");
        }
        assert!(!sent(&phone.ops, "larger.img"), "{}", phone.ops.join("\n"));
    }

    // a partition that is not there, by either way: nothing of that image is sent, the partitions stay
    for (from, to, named, image) in [
        ("system_{other}", "sytem_{other}", "sytem_a", "rootfs.img"),
        ("boot_{other}", "bot_{other}", "bot_a", "boot.img"),
    ] {
        fill_stock(&disk);
        let (out, after) = run(
            &mut phone,
            'b',
            &plan("boot.img", &boot, "fastboot").replace(from, to),
        );
        let why = out.expect_err("a wrong name was written");
        assert!(
            why.contains(named) && why.contains("nothing is written"),
            "{why}"
        );
        assert_eq!(changed(&stock, &after), [""; 0], "{why}");
        assert!(!sent(&phone.ops, image), "{}", phone.ops.join("\n"));
    }

    // as large as boot_a: written and read back; slot b, which the phone runs from, byte for byte as it was
    for via in ["fastboot", "android-dd"] {
        fill_stock(&disk);
        let (out, after) = run(&mut phone, 'b', &plan("boot.img", &boot, via));
        out.unwrap_or_else(|why| panic!("by {via}: {why}\n{}", machine.console()));
        assert_eq!(changed(&stock, &after), ["boot_a", "system_a"], "{via}");
        assert!(disk.holds("boot_a", 0, boot.len()) == boot, "{via}: boot_a");
        assert!(
            disk.holds("system_a", 0, rootfs.len()) == rootfs,
            "{via}: system_a"
        );
        assert_eq!(
            phone.active, 'b',
            "after = way-back sets the slot it ran from"
        );
    }

    // the plan that wrote a, run again once a is the current slot: refused, and b - which the phone does not run
    // from now, and holds its only way back - is byte for byte as it was, like every partition of the disk
    fill_stock(&disk);
    let text = plan_of(&named, "boot.img", &boot, "fastboot");
    let (out, after) = run(&mut phone, 'b', &text);
    out.unwrap_or_else(|why| panic!("the write into a: {why}\n{}", machine.console()));
    assert_eq!(changed(&stock, &after), ["boot_a", "system_a"]);
    let (out, again) = run(&mut phone, 'a', &text);
    let why = out.expect_err("slot b was written from a");
    for word in ["target is slot a", "runs from slot a", "kept slot is b"] {
        assert!(why.contains(word), "no `{word}` in: {why}");
    }
    assert_eq!(changed(&after, &again), [""; 0], "{why}");
    assert!(
        !sent(&phone.ops, "push") && !sent(&phone.ops, "flash"),
        "{}",
        phone.ops.join("\n")
    );

    // a kept slot alone names no slot to write: not run, the phone asked nothing, the disk as it was
    fill_stock(&disk);
    let (out, after) = run(
        &mut phone,
        'b',
        &plan_of(&kept_only, "boot.img", &boot, "fastboot"),
    );
    let why = out.expect_err("a plan that names no target was run");
    assert!(why.contains("`[install] target_slot`"), "{why}");
    assert_eq!(changed(&stock, &after), [""; 0], "{why}");
    assert!(phone.ops.is_empty(), "{}", phone.ops.join("\n"));
}
