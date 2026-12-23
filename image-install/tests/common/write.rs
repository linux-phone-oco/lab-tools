//! A lab of a phone without slots, for the tests of a write to partitions by name: surya's own declaration, the
//! table it would add, the files of its way back, its writer, the set of its images and `image-install plan` of them.
//!
//! Where each value comes from:
//! - the declaration: tests/fixtures/surya-present/device.toml, surya-lab device.toml at 4bc665f, copied whole;
//! - the partitions' names: `/dev/block/by-name` of surya's read-off (2026-12-23, system.txt); their sizes: `boot`
//!   134217728 bytes (the read-off's report.txt) and `userdata` 109918092 blocks of 1024 (`/proc/partitions` in its
//!   system.txt, sda16);
//! - the table: what surya would add (surya-lab procedures/first-write.md: `boot` first, then `userdata`; the writer
//!   is the second small image, written nowhere), with its files standing in as small files of this folder;
//! - the root's label: osfact labels a root by its distribution's name (osfact/src/rootfs.rs `make_image`), surya's
//!   `debian`; where its superblock holds magic and label: the kernel's ext4 disk layout.

use image_set::digest::sha256;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

pub const SURYA: &str = include_str!("../fixtures/surya-present/device.toml");

/// The writer's lease, as surya's [install.lease] names it: also the name the tests' sets give their image.
pub const IMAGE: &str = "surya-root";

pub const USERDATA: u64 = 109918092 * 1024;
pub const BOOT: u64 = 134217728;
pub const MIB: usize = 1024 * 1024;

/// The files of the way back, by the names surya keeps them under.
pub const WAY_BACK: [&str; 2] = ["u-boot.img", "old-system.img"];

/// Bytes no partition holds by chance (xorshift64), so a read-back of what was not written differs.
pub fn pattern(seed: u64, length: usize) -> Vec<u8> {
    let mut x = seed;
    let mut bytes = Vec::with_capacity(length + 8);
    while bytes.len() < length {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        bytes.extend_from_slice(&x.to_le_bytes());
    }
    bytes.truncate(length);
    bytes
}

/// A boot image as far as these tests ask: it begins with an Android boot image's magic.
pub fn boot_image(seed: u64, length: usize) -> Vec<u8> {
    let mut bytes = pattern(seed, length);
    bytes[..8].copy_from_slice(b"ANDROID!");
    bytes
}

/// A root image as far as these tests ask: an ext4 superblock's magic and label where the kernel's layout has them.
pub fn root_image(seed: u64, length: usize, label: &str) -> Vec<u8> {
    let mut bytes = pattern(seed, length);
    bytes[1024 + 0x38..1024 + 0x3a].copy_from_slice(&[0x53, 0xef]);
    let held = &mut bytes[1024 + 0x78..1024 + 0x88];
    held.fill(0);
    held[..label.len()].copy_from_slice(label.as_bytes());
    bytes
}

pub struct Lab {
    pub dir: PathBuf,
}

impl Lab {
    /// An empty folder with the way back's files and the writer in it.
    pub fn new(name: &str) -> Lab {
        let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("write-{name}"));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        for file in WAY_BACK {
            fs::write(dir.join(file), format!("the way back's {file}")).unwrap();
        }
        fs::write(dir.join("writer.img"), boot_image(0x3717, 4096)).unwrap();
        Lab { dir }
    }

    pub fn file(&self, name: &str) -> String {
        self.dir.join(name).to_str().unwrap().to_string()
    }

    fn sum(&self, name: &str) -> String {
        sha256(&self.dir.join(name)).unwrap()
    }

    /// `[install.partition_write]` as surya would add it: images sent to `port`, this folder's files.
    pub fn table(&self, port: u16) -> String {
        let way_back: String = WAY_BACK
            .iter()
            .zip(["boot", "userdata"])
            .map(|(name, puts_back)| {
                format!(
                    "    {{ file = {:?}, sha256 = \"{}\", partlabel = \"{puts_back}\" }},\n",
                    self.file(name),
                    self.sum(name)
                )
            })
            .collect();
        let (writer, writer_sum) = (self.file("writer.img"), self.sum("writer.img"));
        format!(
            r#"
[install.partition_write]
allow = ["boot", "userdata"]
port = {port}
send_wait = 300
stall_wait = 60
wait = 300
ready_log = "lpoco-lease-petter: GUARDED: "
way_back_files = [
{way_back}]

[install.partition_write.writer]
file = {writer:?}
sha256 = "{writer_sum}"
lease = "{IMAGE}"

[[install.partition_write.partition]]
write = "boot"
partlabel = "boot"
size = {BOOT}

[[install.partition_write.partition]]
write = "rootfs"
partlabel = "userdata"
size = {USERDATA}
discard = true
ext4_label = "debian"
"#
        )
    }

    /// The image files and their set, beside the declaration.
    pub fn images(&self, rootfs: &[u8], boot: &[u8]) {
        let files: Vec<serde_json::Value> = [
            ("rootfs", "rootfs.img", "ext4", rootfs),
            ("boot", "boot.img", "android-bootimg", boot),
            ("root", "root.tar.gz", "tar+gzip", b"the root".as_slice()),
        ]
        .into_iter()
        .map(|(name, filename, format, bytes)| {
            fs::write(self.dir.join(filename), bytes).unwrap();
            serde_json::json!({
                "name": name, "filename": filename, "format": format, "size": bytes.len(),
                "sha256": self.sum(filename),
            })
        })
        .collect();
        let set = serde_json::json!({
            "version": 2,
            "compatible": "xiaomi-surya",
            "arch": "aarch64",
            "image": IMAGE,
            "made_by": "osfact",
            "may_not_be_passed_on": [],
            "files": files,
        });
        fs::write(self.dir.join("image-set.json"), set.to_string()).unwrap();
    }

    pub fn declare(&self, declaration: &str) {
        fs::write(self.dir.join("device.toml"), declaration).unwrap();
    }

    /// `image-install plan now` of the folder's declaration and set.
    pub fn plan(&self) -> Output {
        Command::new(env!("CARGO_BIN_EXE_image-install"))
            .args(["plan", "now", "--device", "device.toml"])
            .args(["--set", "image-set.json"])
            .current_dir(&self.dir)
            .output()
            .expect("image-install runs")
    }

    /// The text of the write plan `plan` made.
    pub fn write_plan(&self) -> String {
        let out = self.plan();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        let file = self.dir.join("install-write.toml");
        fs::read_to_string(&file).unwrap_or_else(|e| panic!("{}: {e}", file.display()))
    }
}
