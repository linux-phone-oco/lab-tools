//! A virtual machine that stands for a phone's running image: busybox, a telnet shell and disks with a GPT, for the
//! tests that run a plan's own lines against partitions (`partition_write_vm`, `slot_write_vm`).
//!
//! What a run needs from the host: qemu-system-x86_64, sfdisk, cpio, mke2fs, dumpe2fs, modprobe, zstd, the host's
//! kernel with its modules under /usr/lib/modules and a static busybox for the host
//! (~/Projects/walleye-build/busybox-x86_64, or BUSYBOX_X86_64), as bringup's QEMU tests (bringup/tests/common).
//! Without one the test says so and is not known yet; IMAGE_INSTALL_QEMU=required makes that a failure.

use super::write::MIB;
use image_install::device::Live;
use image_install::install::{self, Device};
use std::fs;
use std::io::{Read, Seek, SeekFrom, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

/// The guest's memory.
const MEMORY_MIB: usize = 256;

/// The start of an init: busybox's applets, the kernel's filesystems and the modules the disks and network need.
pub const BOOTED: &str = "#!/bin/busybox sh
/bin/busybox --install -s /bin
export PATH=/bin
mount -t proc proc /proc
mount -t sysfs sys /sys
mount -t devtmpfs dev /dev
mkdir -p /dev/pts && mount -t devpts devpts /dev/pts
exec > /dev/console 2>&1
while read -r m; do insmod \"$m\" || echo \"insmod $m failed\"; done < /modules.list
";

/// The machine's address on the user network, once its interface is there.
pub const NETWORK: &str = "ifconfig lo up
n=0
while ! ifconfig eth0 > /dev/null 2>&1 && [ $n -lt 20 ]; do sleep 1; n=$((n+1)); done
ifconfig eth0 10.0.2.15 netmask 255.255.255.0 up
";

pub struct Host {
    kernel: PathBuf,
    busybox: PathBuf,
    modules: Vec<PathBuf>,
}

/// The program `name` as PATH finds it: a test that needs a program this machine lacks fails, saying so.
pub fn which(name: &str) -> PathBuf {
    std::env::var_os("PATH")
        .and_then(|path| {
            std::env::split_paths(&path)
                .map(|d| d.join(name))
                .find(|f| f.is_file())
        })
        .unwrap_or_else(|| panic!("needs {name} on PATH"))
}

/// What a run needs from the host, or none (said) when a part is not there.
pub fn host() -> Option<Host> {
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

pub fn done(command: &mut Command) {
    let status = command.status().unwrap();
    assert!(status.success(), "{command:?} ended with {status}");
}

/// The initramfs: busybox, the init and the modules the disks and the network need.
fn ramdisk(host: &Host, dir: &Path, init: &str) -> PathBuf {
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

/// One disk: a sparse file with a GPT of these partitions (name, bytes).
pub struct Disk {
    pub file: PathBuf,
    partitions: Vec<(String, u64, u64)>,
}

impl Disk {
    pub fn laid_out(file: PathBuf, partitions: &[(&str, u64)]) -> Disk {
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

    fn partition(&self, name: &str) -> &(String, u64, u64) {
        self.partitions
            .iter()
            .find(|p| p.0 == name)
            .unwrap_or_else(|| panic!("no partition {name}"))
    }

    /// The partition's size in bytes, as the table written says it, or none for a name that table does not hold.
    pub fn size_of(&self, name: &str) -> Option<u64> {
        self.partitions.iter().find(|p| p.0 == name).map(|p| p.2)
    }

    /// Where on the disk the partition starts, in bytes.
    pub fn start_of(&self, name: &str) -> u64 {
        self.partition(name).1
    }

    pub fn holds(&self, name: &str, at: u64, length: usize) -> Vec<u8> {
        let mut disk = fs::File::open(&self.file).unwrap();
        disk.seek(SeekFrom::Start(self.start_of(name) + at))
            .unwrap();
        let mut bytes = vec![0; length];
        disk.read_exact(&mut bytes).unwrap();
        bytes
    }

    pub fn fill(&self, name: &str, at: u64, bytes: &[u8]) {
        let mut disk = fs::OpenOptions::new().write(true).open(&self.file).unwrap();
        disk.seek(SeekFrom::Start(self.partition(name).1 + at))
            .unwrap();
        disk.write_all(bytes).unwrap();
    }
}

pub fn free_port() -> u16 {
    TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
}

pub struct Machine {
    child: Child,
    console: PathBuf,
}

impl Machine {
    /// The machine started with this init and these disks, the host's ports forwarded to its shell and to the ports
    /// images are sent to, and waited for until its init says it is up (`THE-IMAGE-IS-UP`).
    pub fn start(
        host: &Host,
        dir: &Path,
        init: &str,
        disks: &[&Disk],
        shell: u16,
        images: &[u16],
    ) -> Machine {
        let console = dir.join("console.txt");
        let _ = fs::remove_file(&console);
        let accel = if fs::OpenOptions::new().write(true).open("/dev/kvm").is_ok() {
            "kvm"
        } else {
            "tcg"
        };
        let forwards: String = images
            .iter()
            .map(|p| format!(",hostfwd=tcp:127.0.0.1:{p}-:{p}"))
            .collect();
        let mut qemu = Command::new("qemu-system-x86_64");
        qemu.args(["-machine", &format!("accel={accel}"), "-cpu", "max"])
            .args(["-m", &MEMORY_MIB.to_string()])
            .args(["-display", "none", "-no-reboot", "-monitor", "none"])
            .arg("-serial")
            .arg(format!("file:{}", console.display()))
            .arg("-kernel")
            .arg(&host.kernel)
            .arg("-initrd")
            .arg(ramdisk(host, dir, init))
            .args(["-append", "console=ttyS0 panic=-1 quiet"])
            .arg("-netdev")
            .arg(format!(
                "user,id=cable,hostfwd=tcp:127.0.0.1:{shell}-:23{forwards}"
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

    pub fn console(&self) -> String {
        String::from_utf8_lossy(&fs::read(&self.console).unwrap_or_default()).into_owned()
    }
}

impl Drop for Machine {
    /// The machine gone at once, as a phone that restarts: nothing of it is synced.
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// The machine's telnet shell as a plan's connection names it.
pub fn shell_of(port: u16) -> Live {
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

/// One line run in the machine that must end with status 0.
pub fn told(live: &mut Live, line: &str) {
    let said = live.shell(line, 60).expect("answers");
    assert_eq!(said.status, 0, "{line}: {}", said.shown());
}
