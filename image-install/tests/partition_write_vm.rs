//! `[install.partition_write]` run whole, on disks laid out as surya's in a virtual machine (item
//! osfact-writes-a-phone-without-slots, its proof; surya-lab item surya-write-read-back and procedures/first-write.md):
//! `image-install plan` and `run now --partition` against a QEMU machine that stands for the writer started from
//! memory - busybox, a telnet shell, the disks. `boot` is written, then `userdata`, each read back equal; a wrong
//! name, a wrong size, a name twice, a mounted partition, a missing way back, an image too large, the wrong order and
//! a short write are each refused or seen, named; and the machine killed at each stage of each write leaves the
//! partition reading as the old content, as nothing or as the whole image. Only `fastboot` is stood in for (the
//! machine already runs): every line is the plan's own.
//!
//! The disks: two, as surya's UFS shows two of the logical units written here (its read-off of 2026-12-23):
//! `userdata` and `persist` on one (sda16, sda2), `boot` and `dtbo` on the other (sde46, sde47), each of its size
//! there (report.txt; `userdata` 109918092 KiB in `/proc/partitions`). Sparse files. Beside them two partitions
//! named `frp` for the name that is there twice and three the machine uses: `cust` mounted, `swp` as swap, `lp`
//! behind a loop device (surya has one `frp` and a `cust`, and no `swp` or `lp`). `persist` and `dtbo` are filled
//! first: a write that touched them would show. The root written is a real
//! ext4 labelled `debian`, made as osfact makes it (`mke2fs -t ext4 -O ^has_journal -L`, its `make_image`).

//!
//! The machine, and what a run needs from the host: `common::vm`. With /dev/kvm the three take some minutes.

mod common;

use common::vm::{
    done, free_port, host, shell_of, told, which, Disk, Host, Machine, BOOTED, NETWORK,
};
use common::write::{boot_image, pattern, Lab, BOOT, MIB, SURYA, USERDATA, WAY_BACK};
use image_install::device::Live;
use image_install::install::{self, Device, Gone, Part, SendLimits, Shell, WayBack};
use image_install::slot_start;
use std::fs;
use std::io::{BufRead, BufReader};
use std::os::unix::fs::{symlink, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::Duration;

/// The root image written is larger than the guest's memory: it can only arrive as a stream onto the partition.
const ROOTFS_MIB: u64 = 320;

const BOOT_BYTES: usize = 3 * MIB + 5;
/// What the receiver takes on the port where it ends early: the first MiB whole, and part of what follows.
const SHORT: usize = 2_000_000;

const PERSIST: u64 = 33554432;
const DTBO: u64 = 25165824;
/// Each of the two partitions of one name, large enough for the boot image.
const FRP: u64 = 4 * 1024 * 1024;
/// Each partition the machine uses: mounted, swap, behind a loop device.
const CUST: u64 = 8 * 1024 * 1024;

/// The writer started from memory, as far as a write asks of it. Its petter is not there: the line one writes once
/// it guards the boot is written for it. It uses three partitions no write may take: `cust` mounted, `swp` swapped
/// on, `lp` behind a loop device. Its `nc` is busybox's, but on one port, where it ends early - a receiver that dies
/// under a write. A file lies over the kernel's sysrq trigger, so the plan's restart is run and heard without ending
/// the machine.
const IN_USE: &str = "for u in /sys/class/block/*/uevent; do
    d=${u%/uevent}; n=/dev/${d##*/}
    if grep -qxF PARTNAME=cust \"$u\"; then
        mkdir -p /mnt && mke2fs $n > /dev/null && mount -t ext4 $n /mnt || echo NOT-IN-USE cust
    fi
    if grep -qxF PARTNAME=swp \"$u\"; then mkswap $n > /dev/null && swapon $n || echo NOT-IN-USE swp; fi
    if grep -qxF PARTNAME=lp \"$u\"; then losetup -f $n || echo NOT-IN-USE lp; fi
done
: > /tmp/restarts
mount --bind /tmp/restarts /proc/sysrq-trigger
# a `restart2` that says what it was told and does not restart, as one that hangs
printf '#!/bin/sh\\necho restart2 \"$*\" > /dev/console\\n' > /bin/restart2
chmod +x /bin/restart2
";
const AFTER_THE_NETWORK: &str = "printf '%s\\n' 'nc() {' 'case \"$*\" in' '*@SHORT_PORT@*) busybox nc \"$@\" | busybox head -c @SHORT@ ;;' '*) busybox nc \"$@\" ;;' 'esac' '}' > /etc/shrc
echo 'lpoco-lease-petter: GUARDED: stand-in' > /dev/kmsg
# the telnet shells read $ENV: a function there is taken before the shell's own nc applet
ENV=/etc/shrc telnetd -l /bin/sh
echo THE-IMAGE-IS-UP
n=0
# the test ends the machine; this ends one a test left behind, long after the slowest run of a loaded host
while [ $n -lt 7200 ]; do
    if [ -s /tmp/restarts ]; then : > /tmp/restarts; echo THE-WAY-BACK-RAN; fi
    sleep 1
    n=$((n+1))
done
poweroff -f
";

/// The writer's init: the machine booted, the partitions in use, the network, then the shells.
fn init(short_port: u16) -> String {
    let after = AFTER_THE_NETWORK
        .replace("@SHORT_PORT@", &short_port.to_string())
        .replace("@SHORT@", &SHORT.to_string());
    format!("{BOOTED}{IN_USE}{NETWORK}{after}")
}

fn ext4(dir: &Path, mib: u64, payload: usize) -> Vec<u8> {
    let tree = dir.join("tree");
    fs::create_dir_all(&tree).unwrap();
    fs::write(tree.join("payload"), pattern(0x5eed_0001, payload)).unwrap();
    let image = dir.join("ext4.img");
    done(
        Command::new("mke2fs")
            .args([
                "-q",
                "-F",
                "-t",
                "ext4",
                "-O",
                "^has_journal",
                "-L",
                "debian",
                "-d",
            ])
            .arg(&tree)
            .arg(&image)
            .arg(format!("{mib}M")),
    );
    let bytes = fs::read(&image).unwrap();
    fs::remove_dir_all(&tree).unwrap();
    fs::remove_file(&image).unwrap();
    bytes
}

/// The old system's `userdata` as far as these tests ask: a filesystem's magic at its start, a partition table of
/// its own there and that table's backup at its end.
fn old_root(disk: &Disk, size: u64) -> Vec<u8> {
    let mut start = pattern(0x01d0, MIB);
    start[512..520].copy_from_slice(b"EFI PART");
    start[1080..1082].copy_from_slice(&[0x53, 0xef]);
    disk.fill("userdata", 0, &start);
    disk.fill("userdata", size - 512, b"EFI PART");
    start
}

fn old_boot(disk: &Disk) -> Vec<u8> {
    let old = boot_image(0x01d, MIB);
    disk.fill("boot", 0, &old);
    old
}

/// What a partition reads as, or the test fails: the old content, the whole new image, or nothing that reads as one.
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
enum Holds {
    Old,
    New,
    Nothing,
}

fn judge(disk: &Disk, name: &str, old: &[u8], new: &[u8], magic: (u64, &[u8])) -> Holds {
    if disk.holds(name, 0, old.len()) == old {
        Holds::Old
    } else if disk.holds(name, 0, new.len()) == new {
        Holds::New
    } else {
        assert_ne!(
            disk.holds(name, magic.0, magic.1.len()),
            magic.1,
            "{name} holds part of an image behind a good start"
        );
        Holds::Nothing
    }
}

/// How often the plan's way back ran in the machine's shell: its restart writes the kernel's sysrq trigger, which
/// the init holds a file over and says each write of, within a second.
fn ways_back(machine: &Machine) -> usize {
    std::thread::sleep(Duration::from_secs(3));
    machine.console().matches("THE-WAY-BACK-RAN").count()
}

/// The lab, its machine's ports and the declaration surya would have, turned to the machine's address.
struct Bench {
    lab: Lab,
    shell: u16,
    receiver: u16,
    /// A second port for images, on which the machine's receiver ends early.
    short: u16,
    declaration: String,
}

impl Bench {
    fn of(lab: Lab, change: &[(String, String)]) -> Bench {
        let (shell, receiver, short) = (free_port(), free_port(), free_port());
        let table = lab.table(receiver);
        let mut declaration = format!("{SURYA}{table}");
        let mut changes: Vec<(String, String)> = [
            ("address = \"172.16.44.1\"", "address = \"127.0.0.1\""),
            (
                "back_on = [\"lpoco\", \"lab\", \"--device\", \"/home/mll/Projects/linux-phone-oco/surya-lab/device.toml\", \"phone\", \"find\"]",
                // as long as a phone's coming back takes, and no less: the run keeps its shell open meanwhile, and
                // the restart it sent there is run before the shell is hung up
                "back_on = [\"sleep\", \"3\"]",
            ),
            ("back_wait = 240   # seconds", "back_wait = 5   # seconds"),
            // a hold ends once the lease has not been taken for its reach: the shortest its period allows
            (
                "reach = 115\nperiod = 10\nhard_limit = 4500",
                "reach = 13\nperiod = 1\nhard_limit = 4500",
            ),
        ]
        .map(|(a, b)| (a.to_string(), b.to_string()))
        .to_vec();
        changes.push((
            "\nshell_port = 23\nwait = 60".into(),
            format!("\nshell_port = {shell}\nwait = 60"),
        ));
        changes.extend_from_slice(change);
        for (from, to) in &changes {
            assert!(
                declaration.contains(from),
                "surya's declaration has no `{from}`"
            );
            declaration = declaration.replace(from, to);
        }
        // the host has no fastboot to ask: the machine already runs the image
        let tools = lab.dir.join("tools");
        fs::create_dir_all(&tools).unwrap();
        // nothing answers `getvar`: a machine that restarts plain is in no bootloader. A script, not a link to
        // `true`: a many-named coreutils has no program called `fastboot`
        let fastboot = tools.join("fastboot");
        fs::write(&fastboot, "#!/bin/sh\n[ \"$3\" != getvar ]\n").unwrap();
        fs::set_permissions(&fastboot, fs::Permissions::from_mode(0o755)).unwrap();
        symlink(which("sleep"), tools.join("sleep")).unwrap();
        Bench {
            lab,
            shell,
            receiver,
            short,
            declaration,
        }
    }

    fn start(&self, host: &Host, disks: &[&Disk]) -> Machine {
        Machine::start(
            host,
            &self.lab.dir,
            &init(self.short),
            disks,
            self.shell,
            &[self.receiver, self.short],
        )
    }

    /// The plan of the declaration with each `from` made `to`.
    fn planned(&self, changes: &[(&str, &str)]) -> PathBuf {
        let mut declaration = self.declaration.clone();
        for (from, to) in changes {
            assert!(
                declaration.contains(from),
                "the declaration has no `{from}`"
            );
            // every place of it: a label stands in the partition and in its way back's entry
            declaration = declaration.replace(from, to);
        }
        self.lab.declare(&declaration);
        self.lab.write_plan();
        self.lab.dir.join("install-write.toml")
    }

    fn command(&self, partition: &str, plan: &Path) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_image-install"));
        command
            .args(["run", "now", "--partition", partition, "--plan"])
            .arg(plan)
            .env("PATH", self.lab.dir.join("tools"))
            .env("XIAOMI_SURYA_SERIAL", "no-such-phone");
        command
    }

    /// `plan now` of the declaration with `changes`, then `run now --partition` of its write plan.
    fn run(&self, partition: &str, changes: &[(&str, &str)]) -> Output {
        let plan = self.planned(changes);
        self.command(partition, &plan)
            .output()
            .expect("image-install runs")
    }

    /// `run` whose standard output is closed once the run says its first step: what it says after is heard by nobody.
    fn run_unheard(&self, partition: &str, changes: &[(&str, &str)]) -> Output {
        let plan = self.planned(changes);
        let mut child = self
            .command(partition, &plan)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("image-install runs");
        let mut lines = BufReader::new(child.stdout.take().expect("piped")).lines();
        assert!(
            lines.any(|l| l.unwrap().starts_with("step 1 (")),
            "no first step was said"
        );
        drop(lines);
        child.wait_with_output().expect("image-install ends")
    }

    /// A run that ends by holding the device: read until it says it holds, then stopped, as a person would.
    fn run_until_it_holds(&self, partition: &str, changes: &[(&str, &str)]) -> String {
        let plan = self.planned(changes);
        let mut child = self
            .command(partition, &plan)
            .stdout(Stdio::piped())
            .spawn()
            .expect("image-install runs");
        let mut said = String::new();
        for line in BufReader::new(child.stdout.take().expect("piped")).lines() {
            let line = line.unwrap();
            said.push_str(&line);
            said.push('\n');
            if line.starts_with("holding:") {
                break;
            }
        }
        assert!(
            child.try_wait().unwrap().is_none(),
            "the run ended instead of holding:\n{said}"
        );
        child.kill().unwrap();
        child.wait().unwrap();
        said
    }
}

fn said(out: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

#[track_caller]
fn refused(out: &Output, words: &[&str]) {
    let said = said(out);
    assert_eq!(out.status.code(), Some(2), "{said}");
    for word in words {
        assert!(said.contains(word), "no `{word}` in:\n{said}");
    }
}

#[test]
#[cfg_attr(lpoco_no_vm, ignore = "needs a kernel, a static busybox and QEMU")]
fn surya_s_partitions_are_written_by_name_read_back_and_nothing_else_is_touched() {
    let host = host();
    let lab = Lab::new("vm");
    // more than the guest's memory, and what a 320 MiB filesystem holds
    let rootfs = ext4(&lab.dir, ROOTFS_MIB, 270 * MIB + 777);
    let boot = boot_image(0x5eed_0002, BOOT_BYTES);
    lab.images(&rootfs, &boot);
    let dir = lab.dir.clone();
    let sda = Disk::laid_out(
        dir.join("sda.img"),
        &[
            ("persist", PERSIST),
            ("userdata", USERDATA),
            ("frp", FRP),
            ("frp", FRP),
            ("cust", CUST),
            ("swp", CUST),
            ("lp", CUST),
        ],
    );
    let sde = Disk::laid_out(dir.join("sde.img"), &[("boot", BOOT), ("dtbo", DTBO)]);
    let kept = [
        (&sda, "persist", pattern(0x5eed_0003, MIB)),
        (&sde, "dtbo", pattern(0x5eed_0004, MIB)),
    ];
    for (disk, name, bytes) in &kept {
        disk.fill(name, 0, bytes);
    }
    let was_root = old_root(&sda, USERDATA);
    let was_boot = old_boot(&sde);
    let boot_is = || judge(&sde, "boot", &was_boot, &boot, (0, b"ANDROID!"));
    let root_is = || judge(&sda, "userdata", &was_root, &rootfs, (1080, &[0x53, 0xef]));
    let bench = Bench::of(lab, &[]);
    let machine = bench.start(&host, &[&sda, &sde]);

    // no way back, no write: refused on the lab machine, before anything is booted or sent
    let out = bench.run(
        "boot",
        &[("old-system.img\", sha256", "not-there.img\", sha256")],
    );
    refused(&out, &["way back", "not-there.img"]);
    let way_back = dir.join(WAY_BACK[1]);
    let as_declared = fs::read(&way_back).unwrap();
    fs::write(&way_back, "not what was declared").unwrap();
    refused(
        &bench.run("boot", &[]),
        &["way back", WAY_BACK[1], "has sha256"],
    );
    fs::write(&way_back, as_declared).unwrap();
    // an image larger than the partition it would go to
    let out = bench.run(
        "userdata",
        &[(&format!("size = {USERDATA}"), "size = 1048576")],
    );
    refused(
        &out,
        &["rootfs.img", "larger than the partition named userdata"],
    );
    assert_eq!(ways_back(&machine), 0, "nothing was booted: no way back");

    // userdata before boot holds its image: the order the plan declares
    let out = bench.run("userdata", &[]);
    refused(
        &out,
        &[
            "declared before userdata",
            "write it first",
            "nothing was written",
        ],
    );
    // a wrong name, a wrong size, a name that is there twice and a partition in use
    let out = bench.run(
        "boot2",
        &[
            ("allow = [\"boot\"", "allow = [\"boot2\", \"boot\""),
            ("partlabel = \"boot\"", "partlabel = \"boot2\""),
        ],
    );
    refused(
        &out,
        &["no partition is named boot2", "nothing was written"],
    );
    // (a size's line is named from its start: surya's [boot] partition_size ends in the same words)
    let out = bench.run(
        "boot",
        &[(&format!("\nsize = {BOOT}"), "\nsize = 134218240")],
    );
    refused(&out, &["134217728", "134218240", "nothing was written"]);
    for (label, size, word) in [
        ("frp", FRP, "2 partitions are named frp"),
        ("cust", CUST, "is mounted"),
        ("swp", CUST, "is a swap"),
        ("lp", CUST, "is behind a loop device"),
    ] {
        let out = bench.run(
            label,
            &[
                (
                    "allow = [\"boot\"",
                    &format!("allow = [\"{label}\", \"boot\""),
                ),
                ("partlabel = \"boot\"", &format!("partlabel = \"{label}\"")),
                (&format!("\nsize = {BOOT}"), &format!("\nsize = {size}")),
            ],
        );
        refused(&out, &[word, "nothing was written"]);
    }
    assert_eq!(
        (boot_is(), root_is()),
        (Holds::Old, Holds::Old),
        "a refused run wrote"
    );
    assert_eq!(ways_back(&machine), 7, "{}", machine.console());

    // boot by its name, and userdata stays as it was; its words read no further than the first step, as of a pipe
    // that closed: a run holds its device's lease, and ends by what it wrote, not by who listens
    let out = bench.run_unheard("boot", &[]);
    assert!(
        out.status.success(),
        "{}\n{}",
        said(&out),
        machine.console()
    );
    assert_eq!((boot_is(), root_is()), (Holds::New, Holds::Old));

    // then userdata: the whole root, the label `blkid` says, and the old system's backup table at its end gone
    let out = bench.run("userdata", &[]);
    assert!(
        out.status.success(),
        "{}\n{}",
        said(&out),
        machine.console()
    );
    assert!(
        said(&out).contains("userdata written and read back"),
        "{}",
        said(&out)
    );
    assert!(
        !said(&out).contains("could not be discarded"),
        "{}",
        said(&out)
    );
    assert_eq!((boot_is(), root_is()), (Holds::New, Holds::New));
    assert!(sda.holds("userdata", USERDATA - MIB as u64, MIB) == vec![0; MIB]);
    for (disk, name, bytes) in &kept {
        assert!(
            disk.holds(name, 0, bytes.len()) == *bytes,
            "{name} was touched"
        );
    }
    assert_eq!(
        ways_back(&machine),
        7,
        "a run that wrote takes nothing back"
    );

    // a short write, seen and named: on this port the receiver ends early. The device is held, not restarted
    let ports = (
        format!("port = {}", bench.receiver),
        format!("port = {}", bench.short),
    );
    let held = bench.run_until_it_holds("userdata", &[(&ports.0, &ports.1)]);
    for word in [
        "short write",
        // of what is streamed after the first MiB, the receiver took this many
        &format!("{SHORT} of {} bytes arrived", rootfs.len() - MIB),
        "userdata is not proven",
        "Written before and held: boot",
        "no restart is sent",
        WAY_BACK[0],
    ] {
        assert!(held.contains(word), "no `{word}` in:\n{held}");
    }
    assert_eq!((boot_is(), root_is()), (Holds::New, Holds::Nothing));
    assert_eq!(
        ways_back(&machine),
        7,
        "a half-written phone is not restarted"
    );

    // a plan that names the bootloader: `restart2` is looked for, a check fails, the word's line runs in the shell,
    // and where `restart2` restarts nothing the plain restart follows
    let out = bench.run(
        "boot",
        &[
            (
                "stall_wait = 60\n",
                "stall_wait = 60\nrestart_word = \"bootloader\"\n",
            ),
            (&format!("\nsize = {BOOT}"), "\nsize = 134218240"),
            ("back_wait = 5   # seconds", "back_wait = 40   # seconds"),
        ],
    );
    refused(
        &out,
        &[
            "134218240",
            "nothing was written",
            "getvar product",
            "may be in what its storage holds",
        ],
    );
    assert_eq!(ways_back(&machine), 8, "{}", machine.console());
    assert!(
        machine.console().contains("restart2 --command bootloader"),
        "{}",
        machine.console()
    );

    drop(machine);
    for disk in [&sda, &sde] {
        fs::remove_file(&disk.file).unwrap();
    }
}

/// The same machine, for the line that mounts a written root (`[install.partition_root]`,
/// `slot_start::mount_partition_line`): not one byte of the partition changes. The filesystem is left as one in use
/// is when the power goes: a file removed while still open (an orphan, on the list in the superblock), the
/// filesystem frozen so its journal is written out. A twin of it is mounted `ro,noload` alone first, and changes:
/// what this test can see is shown before what it claims.
#[test]
#[cfg_attr(lpoco_no_vm, ignore = "needs a kernel, a static busybox and QEMU")]
fn a_written_root_is_mounted_without_a_byte_of_it_changing() {
    let host = host();
    let lab = Lab::new("vm-root");
    let dir = lab.dir.clone();
    let size = 16 * MIB as u64;
    let made = dir.join("journaled.img");
    done(
        Command::new("mke2fs")
            .args(["-q", "-F", "-t", "ext4"])
            .arg(&made)
            .arg("16M"),
    );
    let disk = Disk::laid_out(
        dir.join("disk.img"),
        &[("system_a", size), ("system_b", size)],
    );
    for name in ["system_a", "system_b"] {
        disk.fill(name, 0, &fs::read(&made).unwrap());
    }
    let (shell, one, two) = (free_port(), free_port(), free_port());
    let node = |name: &str| {
        format!("d=$(grep -lxF PARTNAME={name} /sys/class/block/*/uevent); d=${{d%/uevent}}")
    };

    let machine = Machine::start(&host, &dir, &init(two), &[&disk], shell, &[one, two]);

    let mut live = shell_of(shell);
    for name in ["system_a", "system_b"] {
        told(
            &mut live,
            &format!(
                "{}; mkdir -p /{name} && mount -t ext4 /dev/${{d##*/}} /{name} && echo held > /{name}/held",
                node(name)
            ),
        );
        told(
            &mut live,
            &format!(
                "sleep 1000 3< /{name}/held > /dev/null 2>&1 & rm /{name}/held && sync && fsfreeze --freeze /{name}"
            ),
        );
    }
    drop(machine);
    let before = |name: &str| disk.holds(name, 0, size as usize);
    let (was_a, was_b) = (before("system_a"), before("system_b"));
    // the fixture is what it is meant to be: an orphan on the list, nothing left in the journal
    let part = dir.join("system_a.img");
    fs::write(&part, &was_a).unwrap();
    let header = Command::new("dumpe2fs")
        .arg("-h")
        .arg(&part)
        .output()
        .unwrap();
    let header = String::from_utf8_lossy(&header.stdout).into_owned();
    // an orphan pending: the superblock's list, or the flag of the orphan file a newer mke2fs gives instead
    assert!(
        header.contains("First orphan inode:") || header.contains("orphan_present"),
        "{header}"
    );
    assert!(!header.contains("needs_recovery"), "{header}");

    let machine = Machine::start(&host, &dir, &init(two), &[&disk], shell, &[one, two]);

    let mut live = shell_of(shell);
    told(
        &mut live,
        &format!(
            "{}; mkdir -p /twin && mount -t ext4 -o ro,noload /dev/${{d##*/}} /twin && umount /twin && sync",
            node("system_b")
        ),
    );
    told(&mut live, "mkdir -p /mm.lower");
    let line = slot_start::mount_partition_line("/sys/class/block", "system_a", "/mm.lower");
    told(&mut live, &line);
    // the line of a root named by its partlabel leaves a partition the image has mounted as it is
    let labelled = slot_start::mount_labelled_line("/sys/class/block", "system_a", "/mm.lower");
    let said = live.shell(&labelled, 60).expect("answers");
    assert!(
        said.status != 0 && said.shown().contains("is mounted in the image already"),
        "{}",
        said.shown()
    );
    told(
        &mut live,
        "test -d /mm.lower/lost+found && umount /mm.lower && sync",
    );
    // and mounts one that is not, as the other line does
    told(&mut live, &labelled);
    told(&mut live, "umount /mm.lower && sync");
    // a command given up ends its session (`device::Live`): a receiver it left in the background goes on
    told(
        &mut live,
        "( sleep 3; echo 0 > /tmp/survived ) < /dev/null > /dev/null 2>&1 &",
    );
    assert!(live.shell("sleep 30", 2).is_err(), "given up");
    std::thread::sleep(Duration::from_secs(3));
    told(&mut live, "grep -qx 0 /tmp/survived");
    drop(machine);
    assert!(
        before("system_b") != was_b,
        "`ro,noload` alone left the twin as it was: this test would see no write"
    );
    assert!(
        before("system_a") == was_a,
        "the mount changed the partition"
    );
    fs::remove_file(&disk.file).unwrap();
}

/// Where a write is cut off: the machine is killed before the line that holds these words, amid the stream of what
/// follows the first MiB, or after the line that holds them.
#[derive(Clone, Copy, Debug)]
enum Cut {
    Before(&'static str),
    AmidTheStream,
    After(&'static str),
    BeforeFirstBlock,
    AfterFirstBlock,
}

/// The real device over the machine's shell, which kills the machine at its cut. Only `fastboot boot` is not sent.
struct Killed<'a> {
    live: Live,
    cut: Cut,
    machine: &'a mut Option<Machine>,
}

impl Killed<'_> {
    fn kill(&mut self) -> Result<(), String> {
        self.machine.take();
        Err("the machine was killed".into())
    }
}

impl Device for Killed<'_> {
    fn boot(&mut self, _file: &str) -> Result<(), String> {
        Ok(())
    }
    fn connect(&mut self, wait_s: u32) -> Result<(), String> {
        self.live.connect(wait_s)
    }
    fn shell(&mut self, command: &str, wait_s: u32) -> Result<Shell, String> {
        // the line that writes the first block of the image, the last written
        let first_block = command.contains("write.head of=") && command.contains(" count=1 ");
        match self.cut {
            Cut::Before(words) if command.contains(words) => {
                self.kill()?;
            }
            Cut::BeforeFirstBlock if first_block => {
                self.kill()?;
            }
            Cut::After(words) if command.contains(words) => {
                self.live.shell(command, wait_s)?;
                self.kill()?;
            }
            Cut::AfterFirstBlock if first_block => {
                self.live.shell(command, wait_s)?;
                self.kill()?;
            }
            _ => {}
        }
        self.live.shell(command, wait_s)
    }
    fn send(&mut self, port: u16, file: &str, wait_s: u32) -> Result<u64, String> {
        self.live.send(port, file, wait_s)
    }
    fn send_part(
        &mut self,
        port: u16,
        file: &str,
        part: Part,
        limits: SendLimits,
        gone: Gone,
    ) -> Result<u64, String> {
        if matches!(self.cut, Cut::AmidTheStream) && part.offset > 0 {
            let half = Part {
                length: part.length / 2,
                ..part
            };
            self.live.send_part(port, file, half, limits, gone)?;
            self.kill()?;
            return Err("the machine was killed".into());
        }
        self.live.send_part(port, file, part, limits, gone)
    }
    fn lost(&self) -> bool {
        self.live.lost()
    }
    fn way_back(&mut self, _back: &WayBack) -> Result<(), String> {
        Err("no way back from a killed machine".into())
    }
    fn back_on(&mut self, _argv: &[String], _wait_s: u32) -> Result<(), String> {
        Err("no way back from a killed machine".into())
    }
    fn second(&mut self) -> Result<Box<dyn Device + Send>, String> {
        self.live.second()
    }
}

/// At every stage of each write the machine is killed, and the disk holds the old content, nothing, or the whole
/// image - never part of one behind a good start.
#[test]
#[cfg_attr(lpoco_no_vm, ignore = "needs a kernel, a static busybox and QEMU")]
fn a_machine_killed_at_any_stage_leaves_a_whole_image_or_none() {
    let host = host();
    let small = 8 * MIB as u64;
    let root_size = 64 * MIB as u64;
    let lab = Lab::new("vm-killed");
    let rootfs = ext4(&lab.dir, 16, 6 * MIB);
    let boot = boot_image(0x5eed_0002, BOOT_BYTES);
    lab.images(&rootfs, &boot);
    let dir = lab.dir.clone();
    let sda = Disk::laid_out(dir.join("sda.img"), &[("userdata", root_size)]);
    let sde = Disk::laid_out(dir.join("sde.img"), &[("boot", small)]);
    let bench = Bench::of(
        lab,
        &[
            (format!("size = {USERDATA}"), format!("size = {root_size}")),
            (format!("\nsize = {BOOT}"), format!("\nsize = {small}")),
        ],
    );
    let stages = [
        (Cut::Before("count=1 conv=notrunc,fsync"), Holds::Old),
        // the first block cleared by itself, the rest of the first MiB not yet
        (Cut::After("if=/dev/zero"), Holds::Nothing),
        (Cut::Before("&& mkfifo "), Holds::Nothing),
        (Cut::AmidTheStream, Holds::Nothing),
        (Cut::Before(" skip=1 seek=1 "), Holds::Nothing),
        (Cut::BeforeFirstBlock, Holds::Nothing),
        (Cut::AfterFirstBlock, Holds::New),
    ];
    for partition in ["boot", "userdata"] {
        let mut cuts = stages.to_vec();
        // userdata is discarded between two clearings, and its last MiB cleared too: nothing names an image there
        // once its first MiB was cleared
        if partition == "userdata" {
            cuts.extend([
                (Cut::Before("blkdiscard "), Holds::Nothing),
                (Cut::Before("bs=512 seek="), Holds::Nothing),
            ]);
        }
        for (cut, expected) in cuts {
            let was_root = old_root(&sda, root_size);
            let was_boot = old_boot(&sde);
            if partition == "userdata" {
                sde.fill("boot", 0, &boot);
            }
            let plan_file = bench.planned(&[]);
            let plan = install::read(&fs::read_to_string(plan_file).unwrap()).unwrap();
            let mut machine = Some(bench.start(&host, &[&sda, &sde]));
            let mut device = Killed {
                live: Live::new("none".into(), plan.install.connection.clone()),
                cut,
                machine: &mut machine,
            };
            let mut told = Vec::new();
            let result = install::run_partition(&plan, partition, &mut device, &mut |l| {
                told.push(l.to_string())
            });
            assert!(result.is_err(), "{partition} {cut:?}: {told:?}");
            assert!(
                machine.is_none(),
                "{partition} {cut:?} was not reached: {result:?}"
            );
            let holds = match partition {
                "boot" => judge(&sde, "boot", &was_boot, &boot, (0, b"ANDROID!")),
                _ => judge(&sda, "userdata", &was_root, &rootfs, (1080, &[0x53, 0xef])),
            };
            assert_eq!(holds, expected, "{partition} {cut:?}: {result:?}");
        }
    }
    for disk in [&sda, &sde] {
        fs::remove_file(&disk.file).unwrap();
    }
}
