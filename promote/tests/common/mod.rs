//! A lab of a stand-in phone for the procedure's tests: its device.toml, the plan image-install's own library makes of
//! its declaration and images, the judge's answers, the records the gate reads and the programs of
//! `examples/stand-in-phone.rs` on its PATH. The root image is a real ext4 (`mke2fs -d`) holding the programs the
//! lab's lines name, and the boot images are real ones of lpoco-bringup's packer; every other byte is made up.

#![allow(dead_code)]

use image_install::plan::Images;
use lpoco_promote::rows::{At, Cell, Content, Current, Row, Starts};
use serde_json::{json, Value};
use std::io::Write as _;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

pub const SERIAL: &str = "SERIAL0001";
/// The lab's name of the stand-in phone.
pub const LANE: &str = "walleye";

/// The runs the gate asks for: the record's file under research/, the run's log under vm/, and the kind.
pub const RUNS: [(&str, &str); 6] = [
    ("write", "write"),
    ("good", "good-root"),
    ("failing", "failing-root"),
    ("hanging", "hanging-root"),
    ("lapse", "lapse"),
    ("killed", "killed-petter"),
];

/// The day it is, as a record says it.
pub fn today() -> String {
    chrono::Local::now().format("%Y-%m-%d").to_string()
}

pub fn sha256(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// The built example `name`, from wherever cargo put this test's binary. `cargo test --test NAME` builds no
/// example, so one older than a source it was made of (cargo's `NAME.d` lists them) is refused: a test of an old
/// program would pass over a broken guard.
fn example(name: &str) -> PathBuf {
    let here = std::env::current_exe().unwrap();
    let built = here
        .ancestors()
        .map(|d| d.join("examples").join(name))
        .find(|f| f.is_file())
        .unwrap_or_else(|| panic!("examples/{name} is not built beside {}", here.display()));
    let changed = |f: &Path| std::fs::metadata(f).and_then(|m| m.modified()).ok();
    let made = changed(&built);
    let of = std::fs::read_to_string(built.with_extension("d"))
        .unwrap_or_else(|e| panic!("what examples/{name} was made of is not known: {e}"));
    if let Some(newer) = of
        .split_whitespace()
        .skip(1)
        .find(|source| changed(Path::new(source)) > made)
    {
        panic!("examples/{name} is older than {newer}: `cargo build -p lpoco-promote --examples` first");
    }
    built
}

/// A newc cpio of the files, gzipped, as a ramdisk is.
pub fn ramdisk(files: &[(&str, &str)]) -> Vec<u8> {
    let mut cpio = Vec::new();
    let mut entry = |name: &str, mode: u32, data: &[u8]| {
        let fields = [
            1,
            mode,
            0,
            0,
            1,
            0,
            data.len() as u32,
            0,
            0,
            0,
            0,
            name.len() as u32 + 1,
            0,
        ];
        cpio.extend_from_slice(b"070701");
        for field in fields {
            cpio.extend_from_slice(format!("{field:08x}").as_bytes());
        }
        cpio.extend_from_slice(name.as_bytes());
        cpio.push(0);
        cpio.resize(cpio.len().next_multiple_of(4), 0);
        cpio.extend_from_slice(data);
        cpio.resize(cpio.len().next_multiple_of(4), 0);
    };
    for (name, text) in files {
        entry(name, 0o100755, text.as_bytes());
    }
    entry("TRAILER!!!", 0, b"");
    let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    gz.write_all(&cpio).unwrap();
    gz.finish().unwrap()
}

/// A boot image of this kernel and ramdisk, by lpoco-bringup's packer.
pub fn boot_image(kernel: &str, files: &[(&str, &str)]) -> Vec<u8> {
    let manifest = lpoco_manifest::Manifest::parse(
        "[boot]\nheader_version = 0\nbase = 0x0\nkernel_offset = 0x8000\nramdisk_offset = 0x1000000\n\
         tags_offset = 0x100\npagesize = 4096\ncmdline = \"panic=5\"\n",
    )
    .unwrap();
    let boot = manifest.boot.unwrap();
    lpoco_bringup::image::pack(&boot, kernel.as_bytes(), &ramdisk(files)).unwrap()
}

/// The judged sibling's ramdisk, and the written image's where it differs from it.
pub const SIBLING: [(&str, &str); 3] = [
    ("bin/lpoco-lease-petter", "petter"),
    ("init", "wait for the lab's root"),
    ("lib/modules/qcom-wdt.ko", "module"),
];
pub const WRITTEN: [(&str, &str); 3] = [
    ("bin/lpoco-lease-petter", "petter"),
    ("init", "enter the root on the partition"),
    ("lib/modules/qcom-wdt.ko", "module"),
];

/// An ext4 root holding these programs, `/bin` a link to `/usr/bin` as the distributions have it.
fn root_image(dir: &Path, programs: &[&str]) -> Vec<u8> {
    let staged = dir.join("staged");
    let _ = std::fs::remove_dir_all(&staged);
    std::fs::create_dir_all(staged.join("usr/bin")).unwrap();
    std::os::unix::fs::symlink("usr/bin", staged.join("bin")).unwrap();
    for program in programs {
        std::fs::write(staged.join("usr/bin").join(program), "a program").unwrap();
    }
    let image = dir.join("rootfs.img");
    let _ = std::fs::remove_file(&image);
    let out = Command::new("mke2fs")
        .args(["-q", "-t", "ext4", "-L", "debian", "-d"])
        .arg(&staged)
        .arg(&image)
        .arg("4M")
        .output()
        .expect("mke2fs (e2fsprogs) makes the test's root");
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    std::fs::read(image).unwrap()
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Kind {
    Slots,
    /// no slots: the boot partition and the root's written
    Partitions,
    /// no slots: the root's partition alone, the boot partition kept
    RootOnly,
}

/// A report's lines of these checks, all passing.
fn report(checks: &[&str]) -> String {
    checks
        .iter()
        .map(|c| {
            json!({"boot": "boot-from-memory", "component": "kernel", "test": c, "outcome": "pass", "detail": "counted 3"})
                .to_string()
                + "\n"
        })
        .collect()
}

pub struct Lab {
    pub dir: PathBuf,
    pub kind: Kind,
    /// the keys of [procedures.promote], in order
    pub table: Vec<(String, String)>,
    /// the reading as [`Lab::read_again`] last wrote it: both readers read again where device.toml then changes
    pub reading: std::cell::RefCell<String>,
}

pub struct Run {
    pub code: i32,
    pub said: String,
}

/// A run under way ([`Lab::spawn`]).
pub struct Spawned {
    child: Child,
    said: PathBuf,
}

impl Spawned {
    fn words(&self) -> String {
        std::fs::read_to_string(&self.said).unwrap_or_default()
    }

    /// `signal` to the run's process group, as a terminal sends it; then time for the run to take it.
    pub fn signal(&self, signal: &str) {
        let sent = Command::new("kill")
            .args([
                &format!("-{signal}"),
                "--",
                &format!("-{}", self.child.id()),
            ])
            .status()
            .unwrap();
        assert!(sent.success(), "kill -{signal}");
        std::thread::sleep(Duration::from_millis(300));
    }

    /// How it ended, waited for no longer than a run of the stand-in takes.
    pub fn end(mut self) -> Run {
        let until = Instant::now() + Duration::from_secs(120);
        let status = loop {
            if let Some(status) = self.child.try_wait().unwrap() {
                break status;
            }
            if Instant::now() > until {
                let _ = self.child.kill();
                panic!("the run did not end:\n{}", self.words());
            }
            std::thread::sleep(Duration::from_millis(20));
        };
        Run {
            code: status.code().unwrap_or(-1),
            said: self.words(),
        }
    }
}

impl Run {
    pub fn assert_passed(&self) {
        assert_eq!(self.code, 0, "{}", self.said);
    }

    pub fn assert_failed_saying(&self, words: &str) {
        assert_ne!(self.code, 0, "{}", self.said);
        assert!(self.said.contains(words), "no {words:?} in:\n{}", self.said);
    }
}

impl Lab {
    pub fn new(name: &str, kind: Kind) -> Lab {
        // named by the test binary too: every binary has the one CARGO_TARGET_TMPDIR, the landing check runs them
        // side by side, and each new lab clears its folder first
        let dir = Path::new(env!("CARGO_TARGET_TMPDIR"))
            .join(format!("promote-{}-{name}", env!("CARGO_CRATE_NAME")));
        let _ = std::fs::remove_dir_all(&dir);
        for sub in [
            "bin",
            "lab/set",
            "lab/images",
            "lab/research",
            "lab/vm",
            "lab/procedures",
            "stand/parts",
            "home",
        ] {
            std::fs::create_dir_all(dir.join(sub)).unwrap();
        }
        for program in ["devlab", "image-install", "adb"] {
            std::os::unix::fs::symlink(example("stand-in-phone"), dir.join("bin").join(program))
                .unwrap();
        }
        let mut lab = Lab {
            dir,
            kind,
            table: Vec::new(),
            reading: Default::default(),
        };
        lab.stand_phone();
        lab.make(kind);
        lab
    }

    pub fn file(&self, name: &str) -> PathBuf {
        self.dir.join("lab").join(name)
    }

    pub fn write(&self, name: &str, text: impl AsRef<[u8]>) -> PathBuf {
        let file = self.file(name);
        std::fs::write(&file, text).unwrap();
        file
    }

    pub fn stand(&self, name: &str) -> PathBuf {
        self.dir.join("stand").join(name)
    }

    /// The stand-in phone as it stands before the run.
    pub fn stand_phone(&self) {
        // a phone stood anew has no run behind it
        let _ = std::fs::remove_dir_all(self.dir.join("state"));
        let slots = self.kind == Kind::Slots;
        let phone = json!({
            "at": match self.kind {
                Kind::Slots => "android",
                Kind::Partitions => "fastboot",
                // a root answers: the kept boot partition's sum is read by it
                Kind::RootOnly => "root",
            },
            "slots": slots,
            "current": "b",
            "tries": {"a": 0, "b": 1},
            "successful": {"a": false, "b": true},
            "unbootable": {"a": false, "b": false},
            "old_root": self.kind == Kind::RootOnly,
            "partitions": match self.kind {
                Kind::Slots => {
                    json!({"boot_a": "before", "system_a": "before", "boot_b": "android", "system_b": "android"})
                }
                Kind::Partitions => json!({"boot": "before", "userdata": "before"}),
                // the kept boot partition holds a boot image of ours
                Kind::RootOnly => json!({"boot": "candidate", "userdata": "before"}),
            },
        });
        std::fs::write(self.stand("phone.json"), phone.to_string()).unwrap();
        // the kept boot partition's bytes, which the root reads
        if self.kind == Kind::RootOnly && self.file("set/boot.img").is_file() {
            std::fs::copy(self.file("set/boot.img"), self.stand("parts/boot")).unwrap();
        }
        self.faults(json!({}));
    }

    pub fn phone(&self) -> Value {
        serde_json::from_str(&std::fs::read_to_string(self.stand("phone.json")).unwrap()).unwrap()
    }

    pub fn set_phone(&self, change: impl FnOnce(&mut Value)) {
        let mut phone = self.phone();
        change(&mut phone);
        // renamed in whole: the stand-in reads the phone while a test changes it
        let new = self.stand("phone.json.test");
        std::fs::write(&new, phone.to_string()).unwrap();
        std::fs::rename(&new, self.stand("phone.json")).unwrap();
    }

    pub fn faults(&self, faults: Value) {
        std::fs::write(self.stand("faults.json"), faults.to_string()).unwrap();
    }

    /// The images, the plan of them by image-install's own library, the judge's answers and the records.
    fn make(&mut self, kind: Kind) {
        let programs: &[&str] = match kind {
            Kind::Slots => &["lpoco-health", "qbootctl", "restart2"],
            Kind::Partitions | Kind::RootOnly => &["lpoco-health", "restart2"],
        };
        root_image(&self.dir.join("lab/set"), programs);
        let sibling = boot_image("kernel", &SIBLING);
        let written = match kind {
            Kind::Slots => sibling.clone(),
            Kind::Partitions | Kind::RootOnly => boot_image("kernel", &WRITTEN),
        };
        self.write("set/boot.img", &written);
        self.write("set/root.tar.gz", "the root");
        self.write("images/cand.img", &sibling);
        self.write("images/word.img", &written);
        if kind == Kind::RootOnly {
            std::fs::copy(self.file("set/boot.img"), self.stand("parts/boot")).unwrap();
        }
        self.plan(kind);
        if kind == Kind::Slots {
            self.previous_pack();
        }
        self.write(
            "memory.jsonl",
            report(&["boot-warnings", "composed-base", "root-fills-its-partition"]),
        );
        self.defaults(kind);
        self.judged(kind, None);
        self.declare();
        self.records();
    }

    /// The pack of the composition slot a holds before the run, which writes it back.
    fn previous_pack(&self) {
        std::fs::create_dir_all(self.file("previous")).unwrap();
        std::fs::copy(
            self.file("set/rootfs.img"),
            self.file("previous/rootfs.img"),
        )
        .unwrap();
        self.write(
            "previous/boot.img",
            boot_image("the previous kernel", &SIBLING),
        );
        self.write("previous/root.tar.gz", "the previous root");
        self.previous_plan_made();
    }

    /// The plan of the previous pack, of its files as they are now.
    pub fn previous_plan_made(&self) {
        let text = self.declaration(Kind::Slots);
        let file = self.write("previous/plan-device.toml", &text);
        image_install::plan::write_plan(
            &self.file("previous"),
            &file,
            &text,
            &self.images_of("previous"),
            None,
            false,
        )
        .unwrap();
    }

    /// A slot lab whose declaration has image-install ask the bootloader for the battery: the write's plan, and
    /// the previous pack's put-back plan (`plan --put-back`) as `previous_plan`.
    pub fn held_to_the_battery(&mut self) {
        let text = self.battery_declaration();
        self.plan_of(&text);
        let file = self.write("previous/plan-device.toml", &text);
        image_install::plan::write_put_back_plans(
            &self.file("previous"),
            &file,
            &text,
            &self.images_of("previous"),
            None,
            false,
        )
        .unwrap();
        self.set("previous_plan", "previous/install-steps-put-back.toml");
        self.declare();
        self.records();
    }

    /// The plan's declaration with the floor and the bootloader's question.
    pub fn battery_declaration(&self) -> String {
        self.declaration(Kind::Slots)
            + "[health]\nbattery_floor_mv = 3700\n[install.battery]\nvariable = \"battery-voltage\"\n"
    }

    /// The put-back plan of the write's own set, beside the write's plan.
    pub fn put_back_plan_of_the_set(&self) {
        let text = self.battery_declaration();
        image_install::plan::write_put_back_plans(
            &self.file("set"),
            &self.file("set/plan-device.toml"),
            &text,
            &self.images(),
            None,
            false,
        )
        .unwrap();
    }

    fn images(&self) -> Images {
        self.images_of("set")
    }

    pub fn images_of(&self, folder: &str) -> Images {
        let measured = |name: &str| {
            let file = self.file(&format!("{folder}/{name}"));
            let sum = sha256(&std::fs::read(&file).unwrap());
            (file.display().to_string(), sum)
        };
        Images {
            rootfs: measured("rootfs.img"),
            boot: measured("boot.img"),
            root: measured("root.tar.gz"),
        }
    }

    /// The declaration of the plan alone, and the plan image-install makes of it.
    pub fn declaration(&self, kind: Kind) -> String {
        let head = "[device]\ncodename = \"google-walleye\"\n[boot]\nback_wait = 60\n";
        let fastboot = "[\"fastboot\", \"-s\", \"{serial}\", \"getvar\", \"product\"]";
        match kind {
            Kind::Slots => format!(
                "{head}[install]\nafter = \"stay\"\ntarget_slot = \"a\"\n\
                 [install.android]\nstage = \"/data/local/tmp\"\nby_name = \"/dev/block/by-name\"\nwait = 60\nwrite_wait = 60\n\
                 [install.from_android]\nprobe = [\"adb\", \"-s\", \"{{serial}}\", \"get-state\"]\n\
                 reboot = [\"adb\", \"-s\", \"{{serial}}\", \"reboot\", \"bootloader\"]\n\
                 fastboot = [\"fastboot\", \"-s\", \"{{serial}}\", \"getvar\", \"product\"]\nwait = 60\n\
                 [install.way_back]\nback_on = [\"adb\", \"-s\", \"{{serial}}\", \"get-state\"]\n\
                 [[install.step]]\nwrite = \"rootfs\"\nto = \"system_{{other}}\"\nvia = \"android-dd\"\n\
                 [[install.step]]\nwrite = \"boot\"\nto = \"boot_{{other}}\"\nvia = \"fastboot\"\n"
            ),
            Kind::Partitions | Kind::RootOnly => {
                let root_only = kind == Kind::RootOnly;
                let labels: &[(&str, &str)] = if root_only {
                    &[("old.img", "userdata")]
                } else {
                    &[("u-boot.img", "boot"), ("old.img", "userdata")]
                };
                if root_only {
                    self.write("u-boot.img", "the way back's u-boot.img");
                }
                let way_back: String = labels
                    .iter()
                    .map(|(name, label)| {
                        let file = self.write(name, format!("the way back's {name}"));
                        format!(
                            "{{ file = {file:?}, sha256 = \"{}\", partlabel = \"{label}\" }},",
                            sha256(&std::fs::read(&file).unwrap())
                        )
                    })
                    .collect();
                let writer = self.write("writer.img", boot_image("writer", &SIBLING));
                format!(
                    "{head}[install]\nafter = \"stay\"\n\
                     [install.connection]\naddress = \"172.16.44.1\"\nshell_port = 23\nwait = 60\n\
                     [install.root]\nport = 9001\nreceive = \"nc -l -p 9001\"\nto = \"/tmp/root.tar.gz\"\nwait = 180\npath = \"/mm\"\nsize_mib = 1024\ncommand = \"/sbin/init\"\n\
                     [install.way_back]\ncommand = \"sync; echo b > /proc/sysrq-trigger\"\nback_on = {fastboot}\n\
                     [install.lease.writer]\npath = \"/run/surya/lease\"\nreach = 13\nperiod = 1\nhard_limit = 4500\n\
                     [install.partition_write]\nallow = [{allow}]\nport = 9004\nsend_wait = 300\nstall_wait = 60\nwait = 300\n\
                     way_back_files = [{way_back}]\n\
                     [install.partition_write.writer]\nfile = {writer:?}\nsha256 = \"{}\"\nlease = \"writer\"\n\
                     {boot}\
                     [[install.partition_write.partition]]\nwrite = \"rootfs\"\npartlabel = \"userdata\"\nsize = 1073741824\ndiscard = true\next4_label = \"debian\"\n",
                    sha256(&std::fs::read(&writer).unwrap()),
                    allow = if root_only { "\"userdata\"" } else { "\"boot\", \"userdata\"" },
                    boot = if root_only {
                        ""
                    } else {
                        "[[install.partition_write.partition]]\nwrite = \"boot\"\npartlabel = \"boot\"\nsize = 134217728\n"
                    },
                )
            }
        }
    }

    pub fn plan(&self, kind: Kind) {
        let text = self.declaration(kind);
        self.plan_of(&text);
    }

    pub fn plan_of(&self, declaration: &str) {
        let file = self.write("set/plan-device.toml", declaration);
        // the set's image name is the one whose lease the writer reads
        let name = (self.kind != Kind::Slots).then_some("writer");
        image_install::plan::write_plan(
            &self.file("set"),
            &file,
            declaration,
            &self.images(),
            name,
            false,
        )
        .unwrap();
    }

    pub fn plan_file(&self) -> PathBuf {
        self.file(match self.kind {
            Kind::Slots => "set/install-steps.toml",
            Kind::Partitions | Kind::RootOnly => "set/install-write.toml",
        })
    }

    fn defaults(&mut self, kind: Kind) {
        let (writes, plan) = match kind {
            Kind::Slots => ("boot_{other} system_{other}", "set/install-steps.toml"),
            Kind::Partitions => ("boot userdata", "set/install-write.toml"),
            Kind::RootOnly => ("userdata", "set/install-write.toml"),
        };
        for (key, value) in [
            ("lane", LANE),
            ("candidate", "cand"),
            ("plan", plan),
            ("writes", writes),
            ("product", "standin"),
            ("root", "root"),
            ("to_bootloader", "restart2 --command bootloader"),
            (
                "hands",
                "hold volume down and power until the screen says FASTBOOT",
            ),
            ("shown_write", "research/write.toml"),
            ("shown_good_root", "research/good.toml"),
            ("shown_failing_root", "research/failing.toml"),
            ("shown_hanging_root", "research/hanging.toml"),
            ("read_by", "research/read.toml"),
        ] {
            self.set(key, value);
        }
        // without slots the waits are past the writer's lease reach (13 s) and the word's seconds
        let (root_wait, fastboot_wait) = match kind {
            Kind::Slots => ("4", "4"),
            Kind::Partitions | Kind::RootOnly => ("18", "18"),
        };
        for (key, seconds) in [
            ("root_wait", root_wait),
            ("verdict_wait", "4"),
            ("fastboot_wait", fastboot_wait),
        ] {
            self.table.push((key.into(), seconds.into()));
        }
        match kind {
            Kind::Slots => {
                self.set("kept_slot", "b");
                self.set("mark", "qbootctl -m");
                self.set(
                    "mark_kept",
                    "adb -s {serial} shell bootctl mark-boot-successful",
                );
                self.set("previous_plan", "previous/install-steps.toml");
            }
            Kind::Partitions | Kind::RootOnly => {
                if kind == Kind::RootOnly {
                    self.set("kept_boot", "boot");
                }
                self.set("word", "word");
                self.set("join_differs", "init");
                self.set("shown_lapse", "research/lapse.toml");
                self.set("shown_killed_petter", "research/killed.toml");
                self.set("way_back", "way-back.toml");
                self.set("put_back", "procedures/put-back.rs --stage put-back");
                self.write("procedures/put-back.rs", "the lab's put back");
                self.way_back(2);
            }
        }
    }

    /// A word value of the table.
    pub fn set(&mut self, key: &str, value: &str) {
        self.unset(key);
        self.table.push((key.into(), format!("{value:?}")));
    }

    pub fn unset(&mut self, key: &str) {
        self.table.retain(|(k, _)| k != key);
    }

    /// device.toml as the table now stands.
    pub fn declare(&self) {
        let sum = |name: &str| sha256(&std::fs::read(self.file(name)).unwrap());
        let root = sum("set/rootfs.img");
        let table: String = self
            .table
            .iter()
            .map(|(k, v)| format!("{k} = {v}\n"))
            .collect();
        let before = std::fs::read(self.file("device.toml")).ok();
        self.write(
            "device.toml",
            format!(
                "# the lab\n[device]\ncodename = \"google-walleye\"\n[fastboot]\nserial = \"{SERIAL}\"\nslot_switch = true\n\
                 [health]\nbattery_floor_mv = 3700\nbattery_source = \"fastboot-getvar\"\n\
                 [images]\ndir = \"images\"\n\
                 [images.cand]\npath = \"cand.img\"\nsha256 = \"{}\"\nroot_sha256 = \"{root}\"\n\
                 [images.word]\npath = \"word.img\"\nsha256 = \"{}\"\n\
                 [procedures.promote]\n{table}",
                sum("images/cand.img"),
                sum("images/word.img"),
            ),
        );
        let read = std::fs::read_to_string(self.file("research/read.toml"));
        if before != std::fs::read(self.file("device.toml")).ok()
            && read.is_ok_and(|r| r == *self.reading.borrow())
        {
            self.read_again();
        }
    }

    /// The judge's answers: the candidate held to `against`, and the written image's own.
    pub fn judged(&self, kind: Kind, against: Option<&str>) {
        let sum = |name: &str| sha256(&std::fs::read(self.file(name)).unwrap());
        let mut all = json!({"cand": {
            "composition": "cand", "kind": "root", "sha256": sum("images/cand.img"),
            "root_sha256": sum("set/rootfs.img"), "against": against,
            "report": self.file("memory.jsonl"),
        }});
        if kind != Kind::Slots {
            all["word"] = json!({
                "composition": "word", "kind": "word", "sha256": sum("images/word.img"),
                "root_sha256": null, "against": null, "within": 4, "report": null,
            });
        }
        std::fs::write(self.stand("judge.json"), all.to_string()).unwrap();
    }

    /// The sum of a file of the lab.
    pub fn sum(&self, name: &str) -> String {
        sha256(&std::fs::read(self.file(name)).unwrap())
    }

    /// The head every record has; a run's names its log, where one stands.
    pub fn record(&self, kind: &str, plan_sha256: &str) -> String {
        let images = self.images();
        let mut record = format!(
            "kind = \"{kind}\"\nlane = \"{LANE}\"\nplan_sha256 = \"{plan_sha256}\"\n\
             write_tool = \"image-install 0.2.0\"\nimages = {{ boot = \"{}\", rootfs = \"{}\" }}\n",
            images.boot.1, images.rootfs.1
        );
        if let Some((name, _)) = RUNS.iter().find(|(_, k)| *k == kind) {
            let log = format!("vm/{name}.log");
            record += &format!(
                "report = {{ file = \"{log}\", sha256 = \"{}\" }}\n",
                self.sum(&log)
            );
        }
        record
    }

    /// A real run of lpoco-attended whose log stands at `vm/NAME.log` (examples/stand-in-run.rs).
    pub fn stand_run(&self, name: &str, env: &[(&str, &str)], args: &[&str]) {
        let device = self.write(
            "vm/device.toml",
            "[device]\ncodename = \"google-walleye\"\n",
        );
        let log = self.file(&format!("vm/{name}.log"));
        let _ = std::fs::remove_file(&log);
        let out = Command::new(example("stand-in-run"))
            .arg("--device")
            .arg(device)
            .arg("--log")
            .arg(&log)
            .args(args)
            .current_dir(self.file(""))
            .env("HOME", self.dir.join("home"))
            .env("LPOCO_ATTENDED_NOTIFY", "/nonexistent/no-notify")
            .envs(env.iter().copied())
            .stdin(Stdio::null())
            .output()
            .unwrap();
        let failed = env.iter().any(|(k, _)| *k == "STAND_FAILS");
        assert_eq!(
            out.status.success(),
            !failed,
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
    }

    /// The virtual machine's run that shows `kind`, and the record of it.
    pub fn shown(&self, name: &str, kind: &str, more: &[(&str, &str)], args: &[&str]) {
        let plan_file = self.plan_file().display().to_string();
        let mut env = vec![("STAND_SHOWN", kind), ("STAND_PLAN", plan_file.as_str())];
        env.extend_from_slice(more);
        self.stand_run(name, &env, args);
        let plan = sha256(&std::fs::read(self.plan_file()).unwrap());
        self.write(&format!("research/{name}.toml"), self.record(kind, &plan));
    }

    /// Every record the gate reads, of the plan in hand.
    pub fn records(&self) {
        for (name, kind) in RUNS {
            self.shown(name, kind, &[], &[]);
        }
        self.read_again();
    }

    /// The files of the lab a reader reads, those that stand.
    fn evidence(&self) -> Vec<String> {
        let plan = self.plan_file();
        let plan = plan.strip_prefix(self.file("")).unwrap().display();
        let mut files = vec![
            "device.toml".into(),
            plan.to_string(),
            "set/boot.img".into(),
            "set/rootfs.img".into(),
            "memory.jsonl".into(),
            "way-back.toml".into(),
            "vm/put-back-dry.log".into(),
            "research/pixel.md".into(),
        ];
        for (name, _) in RUNS {
            files.push(format!("research/{name}.toml"));
            files.push(format!("vm/{name}.log"));
        }
        // a write of the root alone keeps the lab's own boot image: the plan's boot is that file
        if self.kind == Kind::RootOnly {
            files.push("images/word.img".into());
        }
        if self.kind == Kind::Slots {
            files.extend(
                [
                    "install-steps.toml",
                    "install-steps-put-back.toml",
                    "boot.img",
                    "rootfs.img",
                ]
                .map(|f| format!("previous/{f}")),
            );
        }
        files.retain(|f| self.file(f).is_file());
        files
    }

    /// Both readers, having read every file as it is now.
    pub fn read_again(&self) {
        self.read_by(&[
            ("lane-coordinator", "local_lane", &self.evidence()),
            ("top-coordinator", "local_top", &self.evidence()),
        ]);
        *self.reading.borrow_mut() =
            std::fs::read_to_string(self.file("research/read.toml")).unwrap();
    }

    /// The record of a reading: each reader's role, session and the files it read, by their sums now.
    pub fn read_by(&self, readers: &[(&str, &str, &[String])]) {
        let plan = sha256(&std::fs::read(self.plan_file()).unwrap());
        let mut text = self.record("read", &plan);
        for (role, session, files) in readers {
            let read: Vec<String> = files
                .iter()
                .map(|f| format!("{{ file = \"{f}\", sha256 = \"{}\" }}", self.sum(f)))
                .collect();
            text += &format!(
                "[[reader]]\nrole = \"{role}\"\nsession = \"{session}\"\nat = \"2026-12-24T10:00:00+01:00\"\nread = [{}]\n",
                read.join(", ")
            );
        }
        self.write("research/read.toml", text);
    }

    /// The way back's archive (the files the plan puts back), with `copies` copies of it: the one on this machine,
    /// then the dated record of the other's, and today's dry run of the put back.
    pub fn way_back(&self, copies: usize) {
        let mut archive = tar::Builder::new(Vec::new());
        for name in ["u-boot.img", "old.img"] {
            archive
                .append_path_with_name(self.file(name), name)
                .unwrap();
        }
        self.write("way-back.tar", archive.into_inner().unwrap());
        let sum = self.sum("way-back.tar");
        let day = today();
        self.write(
            "research/pixel.md",
            format!("read on the Pixel 2 on {day}: {sum}\n"),
        );
        // a write of the root alone is put back by the root alone
        let (puts, held) = if self.kind == Kind::RootOnly {
            ("userdata:old.img", format!("\"{}\"", self.sum("old.img")))
        } else {
            (
                "boot:u-boot.img userdata:old.img",
                format!(
                    "\"{}\", \"{}\"",
                    self.sum("u-boot.img"),
                    self.sum("old.img")
                ),
            )
        };
        self.put_back_dry_run(puts);
        let mut text =
            format!("lane = \"{LANE}\"\n[[file]]\nsha256 = \"{sum}\"\nholds = [{held}]\n");
        let all = [
            "[[file.copy]]\nplace = \"the lab machine\"\nfile = \"way-back.tar\"\n".to_string(),
            format!(
                "[[file.copy]]\nplace = \"the Pixel 2\"\nrecord = \"research/pixel.md\"\non = \"{day}\"\nsha256 = \"{sum}\"\n"
            ),
        ];
        text.extend(all.iter().take(copies).cloned());
        text += &format!(
            "[dry_run]\nfile = \"vm/put-back-dry.log\"\nsha256 = \"{}\"\n",
            self.sum("vm/put-back-dry.log")
        );
        self.write("way-back.toml", text);
    }

    /// The put back's dry run, saying it writes these files to these partitions.
    pub fn put_back_dry_run(&self, puts: &str) {
        self.stand_run("put-back-dry", &[("STAND_PUTS", puts)], &["--dry-run"]);
    }

    /// What a run of this lab starts from: an empty log, what each partition held as it began, nothing written down.
    pub fn prepare(&self) {
        let _ = std::fs::remove_file(self.dir.join("run.log"));
        // the phone as this run began: a cell's "as before" and "as found" are measured against it
        let mut began = self.phone();
        let current = began["current"].as_str().unwrap_or("").to_string();
        began["marked"] = began["successful"][&current].clone();
        std::fs::write(self.stand("start.json"), began.to_string()).unwrap();
        for left in [
            "calls",
            "trace.jsonl",
            "scripts",
            "lose-output",
            "output-lost",
            "writing",
            "go",
            "wrote",
            "holding",
            "go-on",
            "armed",
            "child-pid",
        ] {
            let _ = std::fs::remove_file(self.stand(left));
        }
    }

    /// The procedure as the lab runs it, logging to `log`, somebody at the phone.
    pub fn command_logged(&self, log: &Path) -> Command {
        let mut command = self.command_alone(log);
        command.arg("--hands");
        command
    }

    /// As [`Lab::command_logged`] with nobody at the phone: no `--hands`.
    pub fn command_alone(&self, log: &Path) -> Command {
        let path = format!(
            "{}:{}",
            self.dir.join("bin").display(),
            std::env::var("PATH").unwrap()
        );
        let mut command = Command::new(example("promote"));
        command
            .arg("--device")
            .arg(self.file("device.toml"))
            .arg("--log")
            .arg(log)
            .current_dir(self.file(""))
            .env("PATH", path)
            .env("HOME", self.dir.join("home"))
            .env("STAND_IN", self.dir.join("stand"))
            .env("STAND_IN_LOG", log)
            .env("LPOCO_ATTENDED_NOTIFY", "/nonexistent/no-notify")
            .env("XDG_STATE_HOME", self.dir.join("state"))
            .env_remove("LPOCO_ATTENDED_DEVLAB")
            .stdin(Stdio::null());
        command
    }

    /// The run held at the row and point `stop` names (`faults` what else goes wrong in it), `signal` sent to its
    /// process group there, and let on: how it ended.
    pub fn run_cut(&self, faults: Value, signal: &str) -> Run {
        self.faults(faults);
        self.prepare();
        let mut run = self.spawn();
        self.wait_for(&mut run, "holding");
        run.signal(signal);
        std::fs::write(self.stand("go-on"), "").unwrap();
        run.end()
    }

    /// The run started in its own process group, its words kept in a file: a pipe nobody drains would hold it.
    pub fn spawn(&self) -> Spawned {
        let said = self.dir.join("said");
        let out = std::fs::File::create(&said).unwrap();
        let child = self
            .command()
            .stdout(out.try_clone().unwrap())
            .stderr(out)
            .process_group(0)
            .spawn()
            .unwrap();
        Spawned { child, said }
    }

    /// Waits until the stand-in says `said` ("holding", "writing"): the run is in that call.
    pub fn wait_for(&self, run: &mut Spawned, said: &str) {
        let until = Instant::now() + Duration::from_secs(90);
        while !self.stand(said).exists() {
            assert!(
                run.child.try_wait().unwrap().is_none(),
                "the run ended before {said}:\n{}",
                run.words()
            );
            assert!(Instant::now() < until, "no {said}:\n{}", run.words());
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    /// The procedure as the lab runs it, its log in the lab's folder.
    pub fn command(&self) -> Command {
        self.command_logged(&self.dir.join("run.log"))
    }

    pub fn run_with(&self, args: &[&str]) -> Run {
        self.prepare();
        let out = self.command().args(args).output().unwrap();
        Run {
            code: out.status.code().unwrap_or(-1),
            said: format!(
                "{}{}",
                String::from_utf8_lossy(&out.stdout),
                String::from_utf8_lossy(&out.stderr)
            ),
        }
    }

    pub fn run(&self) -> Run {
        self.declare();
        self.run_with(&[])
    }

    fn lines(&self, file: &str) -> Vec<String> {
        std::fs::read_to_string(self.stand(file))
            .unwrap_or_default()
            .lines()
            .map(str::to_string)
            .collect()
    }

    pub fn calls(&self) -> Vec<String> {
        self.lines("calls")
    }

    /// No call that reaches the phone or changes it: the judge's answers and the tool's version are of this machine.
    pub fn untouched(&self) -> bool {
        self.calls().iter().all(|c| {
            c.contains(" judge accepted ")
                || c == "image-install --version"
                || c.starts_with("image-install run now") && c.ends_with("--dry-run")
        })
    }

    /// The calls that change the phone, in order.
    pub fn changes(&self) -> Vec<String> {
        self.calls()
            .iter()
            .filter(|c| {
                c.contains("set-active")
                    || c.contains("run now") && !c.ends_with("--dry-run")
                    || c.contains("mark-boot-successful")
                    || c.contains("fastboot boot")
            })
            .map(|c| c.replace(&self.file("").display().to_string(), ""))
            .collect()
    }

    pub fn scripts(&self) -> String {
        self.lines("scripts").join("\n")
    }

    pub fn rows(&self) -> Vec<Row> {
        std::fs::read_to_string(self.dir.join("run.log"))
            .unwrap_or_default()
            .lines()
            .filter_map(|l| {
                let (_, rest) = l.split_once(' ')?;
                let rest = rest.strip_prefix("row ")?;
                let (_, json) = rest.split_once(": ")?;
                Some(serde_json::from_str(json).expect("a logged row"))
            })
            .collect()
    }

    /// The row ids the run logged, in order.
    pub fn row_ids(&self) -> Vec<String> {
        self.rows().iter().map(Row::id).collect()
    }

    /// The phone's partitions and its flags as the run began.
    pub fn start(&self) -> Value {
        serde_json::from_str(&std::fs::read_to_string(self.stand("start.json")).unwrap()).unwrap()
    }

    pub fn trace(&self) -> Vec<Value> {
        self.lines("trace.jsonl")
            .iter()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect()
    }

    /// Every call that changes the phone was made under a row of that change, and what the phone held after each
    /// call of a row is what one of the row's three moments says.
    pub fn rows_hold(&self) {
        let rows = self.rows();
        let start = self.start();
        let mut held = 0;
        for snap in self.trace() {
            let after = snap["after"].as_str().unwrap_or("");
            if let Some(may) = may_change(after) {
                let moment = snap["moment"].as_str().unwrap_or("no row");
                assert!(
                    may.contains(&moment),
                    "{after} changes the phone under {moment}"
                );
            }
            let Some(id) = snap["moment"].as_str() else {
                continue;
            };
            // a phone whose cable is gone is nowhere a cell names: what it holds is checked once it is reached again
            if snap["at"] == "gone" {
                continue;
            }
            let row = rows
                .iter()
                .rev()
                .find(|r| r.id() == id)
                .expect("the moment's row was logged");
            let why: Vec<String> = row
                .cells
                .iter()
                .filter_map(|c| holds(c, &snap, self.kind, &start).err())
                .collect();
            assert!(why.len() < 3, "step {id} does not hold: {why:?}\n{snap}");
            held += 1;
        }
        assert!(held > 0, "no call was made under a row");
    }
}

/// The rows a call that changes the phone may be made under: `None` where the call changes nothing.
pub fn may_change(call: &str) -> Option<&'static [&'static str]> {
    if let Some(script) = call.strip_prefix("root: ") {
        return may_change_root(script);
    }
    let has = |word: &str| call.contains(word);
    if call.starts_with("image-install run now") && !has("--dry-run") {
        Some(&["write", "previous-write", "write-boot", "write-root"])
    } else if has("fastboot set-active") {
        Some(&[
            "kept-active",
            "written-active",
            "back-active",
            "previous-active",
        ])
    } else if has("fastboot reboot now") {
        Some(&[
            "kept-start",
            "kept-restart",
            "found-restart",
            "written-start",
            "marked-restart",
            "back-start",
            "back-restart",
            "previous-start",
            "previous-restart",
            "restart-unwritten",
        ])
    } else if has("fastboot boot now") {
        Some(&["from-memory"])
    } else if has("mark-boot-successful") {
        Some(&["kept-mark", "back-mark"])
    } else if has("reboot bootloader") {
        Some(&[
            "to-bootloader",
            "kept-to-bootloader",
            "written-to-bootloader",
            "back-to-bootloader",
            "back-kept-to-bootloader",
            "previous-to-bootloader",
        ])
    } else {
        None
    }
}

/// The rows a line sent to the written root may be sent under, where it changes the phone.
fn may_change_root(script: &str) -> Option<&'static [&'static str]> {
    match script {
        "restart2 --command bootloader" => Some(&[
            "to-bootloader",
            "marked-to-bootloader",
            "previous-marked-to-bootloader",
            "back-to-bootloader",
            "boot-to-bootloader",
            "memory-to-bootloader",
            "unhealthy-to-bootloader",
        ]),
        "qbootctl -m" => Some(&["written-mark", "previous-mark"]),
        _ => None,
    }
}

/// What a slot or partition holds, against what a cell says of it.
fn content_holds(want: Content, names: &[&str], snap: &Value, start: &Value) -> Result<(), String> {
    let is: Vec<&str> = names
        .iter()
        .map(|n| snap["partitions"][n].as_str().unwrap_or(""))
        .collect();
    let before = |i: usize| start["partitions"][names[i]].as_str().unwrap_or("");
    let written = ["partial", "candidate", "refused"];
    let ok = match want {
        Content::Before => is.iter().enumerate().all(|(i, is)| *is == before(i)),
        // some of it reached: one of them in part, or one written and another not yet
        Content::Partial => {
            let each = is
                .iter()
                .enumerate()
                .all(|(i, is)| *is == before(i) || written.contains(is) || *is == "previous");
            let untouched = is.iter().enumerate().all(|(i, is)| *is == before(i));
            let whole = |w: &str| is.iter().all(|is| *is == w);
            each && (is.contains(&"partial")
                || !(untouched || whole("candidate") || whole("previous")))
        }
        Content::Candidate => is.iter().all(|is| *is == "candidate" || *is == "refused"),
        Content::Touched => is
            .iter()
            .enumerate()
            .all(|(i, is)| *is == before(i) || written.contains(is)),
        Content::Previous => is.iter().all(|is| *is == "previous"),
    };
    ok.then_some(())
        .ok_or(format!("{names:?} hold {is:?}, the cell says {want:?}"))
}

/// One cell against one snapshot of the stand-in phone, and against the phone as the run began (`start`).
pub fn holds(cell: &Cell, snap: &Value, kind: Kind, start: &Value) -> Result<(), String> {
    let text = |v: &Value| v.as_str().unwrap_or("").to_string();
    let (at, began_at) = (text(&snap["at"]), text(&start["at"]));
    let at_holds = match cell.at {
        At::Bootloader | At::Writer => at == "fastboot",
        At::System if kind == Kind::Slots => at == "android",
        At::System => at == "old" || at == "root",
        At::Root => at == "root",
        At::BootloaderOrRoot => at == "fastboot" || at == "root" || at == "old",
        At::Answering => at == "android" || at == "root",
        At::Starting => true,
        At::AsFound => at == began_at,
    };
    if !at_holds {
        return Err(format!("the phone is at {at}, the cell says {:?}", cell.at));
    }
    if kind == Kind::Slots {
        content_holds(cell.target, &["system_a", "boot_a"], snap, start)?;
        holds_slots(cell, snap, start)
    } else {
        content_holds(cell.target, &["boot"], snap, start)?;
        if let Some(root) = cell.root {
            content_holds(root, &["userdata"], snap, start)?;
        }
        holds_starts(cell, snap, start)
    }
}

fn holds_slots(cell: &Cell, snap: &Value, start: &Value) -> Result<(), String> {
    let current = snap["current"].as_str().unwrap_or("");
    let marked = snap["marked"] == json!(true);
    // a slot the bootloader gave up is a phone that has already done what the cell says a restart does
    let given_up = snap["given_up"]
        .as_array()
        .is_some_and(|g| g.iter().any(|s| s == "a"));
    let want = cell
        .current
        .ok_or("a cell of a phone with slots names no current slot")?;
    let current_holds = given_up
        || match want {
            Current::AsFound => {
                snap["current"] == start["current"] && snap["marked"] == start["marked"]
            }
            Current::Kept => current == "b" && marked,
            Current::KeptUnmarked => current == "b" && !marked,
            Current::KeptEitherMark => current == "b",
            Current::Written => current == "a" && !marked,
            Current::WrittenMarkUnread => current == "a",
            Current::WrittenMarked => current == "a" && marked,
            Current::Either => true,
        };
    if !current_holds {
        return Err(format!(
            "the current slot is {current}, marked {marked}, the cell says {want:?}"
        ));
    }
    let starts: Vec<&str> = snap["if_it_died"]["slots"]
        .as_array()
        .ok_or("no starts")?
        .iter()
        .filter_map(Value::as_str)
        .collect();
    let of_written = starts.iter().take_while(|s| **s == "a").count();
    let then_kept = starts[of_written..].iter().all(|s| *s == "b");
    let began = start["current"].as_str().unwrap_or("");
    let ok = match cell.restart {
        Starts::Before => starts.iter().all(|s| *s == began),
        Starts::Kept => starts.iter().all(|s| *s == "b"),
        // the kept slot while it has a try, else at once the other; where neither slot is marked, then the
        // bootloader (`-`)
        Starts::KeptWhileTries => {
            ["b", "a", "-", "ba", "b-", "a-", "ba-"].contains(&changes(&starts).as_str())
        }
        Starts::Written => of_written < starts.len() && then_kept,
        Starts::WrittenForGood => of_written == starts.len(),
        Starts::WrittenIfMarked => then_kept,
        // the one made current for its tries, then the other; neither marked, then the bootloader
        Starts::Either => changes(&starts).len() <= 3,
        _ => false,
    };
    ok.then_some(()).ok_or(format!(
        "it would start {starts:?}, the cell says {:?}",
        cell.restart
    ))
}

/// The slots in the order restarts would start them, each said once where it repeats.
fn changes(starts: &[&str]) -> String {
    let mut out: Vec<&str> = starts.to_vec();
    out.dedup();
    out.concat()
}

fn holds_starts(cell: &Cell, snap: &Value, start: &Value) -> Result<(), String> {
    let starts = snap["if_it_died"]["starts"].as_str().unwrap_or("");
    let root = snap["partitions"]["userdata"].as_str().unwrap_or("");
    let old_root = start["old_root"] == json!(true);
    let ok = match cell.restart {
        // the old system, or the earlier default of ours
        Starts::Before => starts == "old" || starts == "root",
        Starts::WrittenBoot => {
            starts
                == match root {
                    "candidate" => "root",
                    "before" if old_root => "root",
                    _ => "fastboot",
                }
        }
        Starts::NewRoot => starts == "root",
        Starts::KeptBootNoRoot | Starts::NoValidBoot => starts == "fastboot",
        _ => false,
    };
    ok.then_some(()).ok_or(format!(
        "it would start {starts}, the cell says {:?}",
        cell.restart
    ))
}
