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
//! What a run needs from the host: qemu-system-x86_64, sfdisk, cpio, mke2fs, dumpe2fs, modprobe, zstd, the host's
//! kernel with its modules under /usr/lib/modules and a static busybox for the host
//! (~/Projects/walleye-build/busybox-x86_64, or BUSYBOX_X86_64), as bringup's QEMU tests (bringup/tests/common).
//! Without one the test says so and is not known yet; IMAGE_INSTALL_QEMU=required makes that a failure. With /dev/kvm
//! the three take some minutes.

mod common;

use common::write::{boot_image, pattern, Lab, BOOT, MIB, SURYA, USERDATA, WAY_BACK};
use image_install::device::Live;
use image_install::install::{self, Device, Gone, Part, SendLimits, Shell, WayBack};
use image_install::slot_start;
use std::fs;
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom, Write};
use std::net::TcpListener;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::time::{Duration, Instant};

/// The guest's memory. The root image written is larger: it can only arrive as a stream onto the partition.
const MEMORY_MIB: usize = 256;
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
const INIT: &str = "#!/bin/busybox sh
/bin/busybox --install -s /bin
export PATH=/bin
mount -t proc proc /proc
mount -t sysfs sys /sys
mount -t devtmpfs dev /dev
mkdir -p /dev/pts && mount -t devpts devpts /dev/pts
exec > /dev/console 2>&1
while read -r m; do insmod \"$m\" || echo \"insmod $m failed\"; done < /modules.list
for u in /sys/class/block/*/uevent; do
    d=${u%/uevent}; n=/dev/${d##*/}
    if grep -qxF PARTNAME=cust \"$u\"; then
        mkdir -p /mnt && mke2fs $n > /dev/null && mount -t ext4 $n /mnt || echo NOT-IN-USE cust
    fi
    if grep -qxF PARTNAME=swp \"$u\"; then mkswap $n > /dev/null && swapon $n || echo NOT-IN-USE swp; fi
    if grep -qxF PARTNAME=lp \"$u\"; then losetup -f $n || echo NOT-IN-USE lp; fi
done
: > /tmp/restarts
mount --bind /tmp/restarts /proc/sysrq-trigger
ifconfig lo up
n=0
while ! ifconfig eth0 > /dev/null 2>&1 && [ $n -lt 20 ]; do sleep 1; n=$((n+1)); done
ifconfig eth0 10.0.2.15 netmask 255.255.255.0 up
printf '%s\\n' 'nc() {' 'case \"$*\" in' '*@SHORT_PORT@*) busybox nc \"$@\" | busybox head -c @SHORT@ ;;' '*) busybox nc \"$@\" ;;' 'esac' '}' > /etc/shrc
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

struct Host {
    kernel: PathBuf,
    busybox: PathBuf,
    modules: Vec<PathBuf>,
}

/// What a run needs from the host, or none (said) when a part is not there.
fn host() -> Option<Host> {
    let missing = |what: &str| -> Option<Host> {
        let line = format!("skip image-install-qemu host {what}: not known yet");
        assert!(
            std::env::var("IMAGE_INSTALL_QEMU").as_deref() != Ok("required"),
            "{line}"
        );
        eprintln!("{line}");
        None
    };
    let on_path = |tool: &str| {
        std::env::var_os("PATH")
            .is_some_and(|path| std::env::split_paths(&path).any(|d| d.join(tool).is_file()))
    };
    for tool in [
        "qemu-system-x86_64",
        "sfdisk",
        "cpio",
        "mke2fs",
        "dumpe2fs",
        "modprobe",
        "zstd",
    ] {
        if !on_path(tool) {
            return missing(&format!("no {tool}"));
        }
    }
    let busybox = std::env::var_os("BUSYBOX_X86_64")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(std::env::var_os("HOME").unwrap_or_default())
                .join("Projects/walleye-build/busybox-x86_64")
        });
    if !busybox.is_file() {
        return missing(&format!("no {}", busybox.display()));
    }
    let mut kernels: Vec<PathBuf> = fs::read_dir("/usr/lib/modules")
        .into_iter()
        .flatten()
        .flatten()
        .map(|d| d.path())
        .filter(|d| d.join("vmlinuz").is_file())
        .collect();
    kernels.sort();
    let Some(folder) = kernels.pop() else {
        return missing("no host kernel under /usr/lib/modules");
    };
    let version = folder.file_name().unwrap().to_string_lossy().into_owned();
    let mut modules: Vec<PathBuf> = Vec::new();
    for name in ["virtio_pci", "virtio_blk", "virtio_net", "ext4", "loop"] {
        let said = Command::new("modprobe")
            .args(["--set-version", &version, "--show-depends", name])
            .output()
            .unwrap();
        if !said.status.success() {
            return missing(&format!("no module {name} for {version}"));
        }
        for line in String::from_utf8_lossy(&said.stdout).lines() {
            // a module built into the kernel is said `builtin NAME`: nothing to load
            if let Some(file) = line.strip_prefix("insmod ") {
                let file = PathBuf::from(file.split_whitespace().next().unwrap());
                if !modules.contains(&file) {
                    modules.push(file);
                }
            }
        }
    }
    Some(Host {
        kernel: folder.join("vmlinuz"),
        busybox,
        modules,
    })
}

fn done(command: &mut Command) {
    let status = command.status().unwrap();
    assert!(status.success(), "{command:?} ended with {status}");
}

/// The initramfs: busybox, the init above and the modules the disks and the network need.
fn ramdisk(host: &Host, dir: &Path, short_port: u16) -> PathBuf {
    let root = dir.join("ramdisk-root");
    for folder in ["bin", "dev", "proc", "sys", "tmp", "run", "etc", "lib"] {
        fs::create_dir_all(root.join(folder)).unwrap();
    }
    fs::copy(&host.busybox, root.join("bin/busybox")).unwrap();
    let mut list = String::new();
    for module in &host.modules {
        let file = module.file_name().unwrap().to_string_lossy().into_owned();
        let plain = file.split_once(".ko").expect("a module file").0.to_string() + ".ko";
        done(
            Command::new("zstd")
                .args(["-d", "-q", "-f", "-o"])
                .arg(root.join("lib").join(&plain))
                .arg(module),
        );
        list.push_str(&format!("/lib/{plain}\n"));
    }
    fs::write(root.join("modules.list"), list).unwrap();
    let init = INIT
        .replace("@SHORT_PORT@", &short_port.to_string())
        .replace("@SHORT@", &SHORT.to_string());
    fs::write(root.join("init"), init).unwrap();
    fs::set_permissions(
        root.join("init"),
        std::os::unix::fs::PermissionsExt::from_mode(0o755),
    )
    .unwrap();
    let packed = dir.join("ramdisk");
    done(
        Command::new("sh")
            .args(["-c", "find . | cpio -o -H newc --quiet > \"$1\"", "sh"])
            .arg(&packed)
            .current_dir(&root),
    );
    packed
}

/// A root image: an ext4 of `mib` MiB labelled `debian`, holding one file of bytes no partition holds by chance.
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

/// One disk: a sparse file with a GPT of these partitions (name, bytes).
struct Disk {
    file: PathBuf,
    partitions: Vec<(String, u64, u64)>,
}

impl Disk {
    fn laid_out(file: PathBuf, partitions: &[(&str, u64)]) -> Disk {
        // room for each partition on a 1 MiB boundary, and for the table at both ends
        let mib = MIB as u64;
        let length: u64 = partitions
            .iter()
            .map(|(_, bytes)| bytes.div_ceil(mib) * mib)
            .sum::<u64>()
            + 4 * mib;
        fs::File::create(&file).unwrap().set_len(length).unwrap();
        let script: String = std::iter::once("label: gpt\n".to_string())
            .chain(
                partitions
                    .iter()
                    .map(|(name, bytes)| format!("name=\"{name}\", size={}\n", bytes / 512)),
            )
            .collect();
        let mut sfdisk = Command::new("sfdisk")
            .args(["--quiet", "--no-reread", "--no-tell-kernel"])
            .arg(&file)
            .stdin(Stdio::piped())
            .spawn()
            .unwrap();
        sfdisk
            .stdin
            .take()
            .unwrap()
            .write_all(script.as_bytes())
            .unwrap();
        assert!(sfdisk.wait().unwrap().success(), "sfdisk {script}");
        let said = Command::new("sfdisk")
            .arg("--json")
            .arg(&file)
            .output()
            .unwrap();
        let table: serde_json::Value = serde_json::from_slice(&said.stdout).unwrap();
        let partitions = table["partitiontable"]["partitions"]
            .as_array()
            .expect("partitions")
            .iter()
            .map(|p| {
                (
                    p["name"].as_str().unwrap().to_string(),
                    p["start"].as_u64().unwrap() * 512,
                    p["size"].as_u64().unwrap() * 512,
                )
            })
            .collect();
        Disk { file, partitions }
    }

    fn start_of(&self, name: &str) -> u64 {
        self.partitions
            .iter()
            .find(|p| p.0 == name)
            .map(|p| p.1)
            .unwrap_or_else(|| panic!("no partition {name}"))
    }

    fn holds(&self, name: &str, at: u64, length: usize) -> Vec<u8> {
        let mut disk = fs::File::open(&self.file).unwrap();
        disk.seek(SeekFrom::Start(self.start_of(name) + at))
            .unwrap();
        let mut bytes = vec![0; length];
        disk.read_exact(&mut bytes).unwrap();
        bytes
    }

    fn fill(&self, name: &str, at: u64, bytes: &[u8]) {
        let mut disk = fs::OpenOptions::new().write(true).open(&self.file).unwrap();
        disk.seek(SeekFrom::Start(self.start_of(name) + at))
            .unwrap();
        disk.write_all(bytes).unwrap();
    }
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

fn free_port() -> u16 {
    TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
}

struct Machine {
    child: Child,
    console: PathBuf,
}

impl Machine {
    /// The machine started with these disks, the host's ports forwarded to its shell and to the two ports images are
    /// sent to, and waited for until its init says it is up.
    fn start(host: &Host, dir: &Path, disks: &[&Disk], shell: u16, images: [u16; 2]) -> Machine {
        let console = dir.join("console.txt");
        let _ = fs::remove_file(&console);
        let accel = if fs::OpenOptions::new().write(true).open("/dev/kvm").is_ok() {
            "kvm"
        } else {
            "tcg"
        };
        let mut qemu = Command::new("qemu-system-x86_64");
        qemu.args(["-machine", &format!("accel={accel}"), "-cpu", "max"])
            .args(["-m", &MEMORY_MIB.to_string()])
            .args(["-display", "none", "-no-reboot", "-monitor", "none"])
            .arg("-serial")
            .arg(format!("file:{}", console.display()))
            .arg("-kernel")
            .arg(&host.kernel)
            .arg("-initrd")
            .arg(ramdisk(host, dir, images[1]))
            .args(["-append", "console=ttyS0 panic=-1 quiet"])
            .arg("-netdev")
            .arg(format!(
                "user,id=cable,hostfwd=tcp:127.0.0.1:{shell}-:23{}",
                images
                    .map(|p| format!(",hostfwd=tcp:127.0.0.1:{p}-:{p}"))
                    .concat()
            ))
            .args(["-device", "virtio-net-pci,netdev=cable"]);
        for disk in disks {
            qemu.arg("-drive").arg(format!(
                "file={},format=raw,if=virtio,cache=unsafe,discard=unmap",
                disk.file.display()
            ));
        }
        let child = qemu.stdin(Stdio::null()).spawn().expect("qemu starts");
        let machine = Machine { child, console };
        let until = Instant::now() + Duration::from_secs(180);
        while !machine.console().contains("THE-IMAGE-IS-UP") {
            assert!(
                Instant::now() < until,
                "the machine did not come up:\n{}",
                machine.console()
            );
            std::thread::sleep(Duration::from_millis(200));
        }
        assert!(
            !machine.console().contains("NOT-IN-USE"),
            "{}",
            machine.console()
        );

        machine
    }

    fn console(&self) -> String {
        String::from_utf8_lossy(&fs::read(&self.console).unwrap_or_default()).into_owned()
    }

    /// How often the plan's way back ran in the machine's shell: its restart writes the kernel's sysrq trigger, which
    /// the init holds a file over and says each write of, within a second.
    fn ways_back(&self) -> usize {
        std::thread::sleep(Duration::from_secs(3));
        self.console().matches("THE-WAY-BACK-RAN").count()
    }
}

impl Drop for Machine {
    /// The machine gone at once, as a phone that restarts: nothing of it is synced.
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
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
        symlink("/usr/bin/true", tools.join("fastboot")).unwrap();
        symlink("/usr/bin/sleep", tools.join("sleep")).unwrap();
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
            disks,
            self.shell,
            [self.receiver, self.short],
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
fn surya_s_partitions_are_written_by_name_read_back_and_nothing_else_is_touched() {
    let Some(host) = host() else { return };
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
    assert_eq!(machine.ways_back(), 0, "nothing was booted: no way back");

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
    assert_eq!(machine.ways_back(), 7, "{}", machine.console());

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
        machine.ways_back(),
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
        machine.ways_back(),
        7,
        "a half-written phone is not restarted"
    );

    drop(machine);
    for disk in [&sda, &sde] {
        fs::remove_file(&disk.file).unwrap();
    }
}

/// A shell of the machine, and one line run there that must end with status 0.
fn shell_of(port: u16) -> Live {
    let connection = install::Connection {
        address: "127.0.0.1".into(),
        shell_port: port,
        wait: 60,
        started_slot: None,
    };
    let mut live = Live::new("none".into(), Some(connection));
    live.connect(60).expect("the machine's shell");
    live
}

fn told(live: &mut Live, line: &str) {
    let said = live.shell(line, 60).expect("answers");
    assert_eq!(said.status, 0, "{line}: {}", said.shown());
}

/// The same machine, for the line that mounts a written root (`[install.partition_root]`,
/// `slot_start::mount_partition_line`): not one byte of the partition changes. The filesystem is left as one in use
/// is when the power goes: a file removed while still open (an orphan, on the list in the superblock), the
/// filesystem frozen so its journal is written out. A twin of it is mounted `ro,noload` alone first, and changes:
/// what this test can see is shown before what it claims.
#[test]
fn a_written_root_is_mounted_without_a_byte_of_it_changing() {
    let Some(host) = host() else { return };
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

    let machine = Machine::start(&host, &dir, &[&disk], shell, [one, two]);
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

    let machine = Machine::start(&host, &dir, &[&disk], shell, [one, two]);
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
fn a_machine_killed_at_any_stage_leaves_a_whole_image_or_none() {
    let Some(host) = host() else { return };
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
