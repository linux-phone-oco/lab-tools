//! The verdict on captured bytes (tests/fixtures/SOURCES.md), over a tree in the shape of sysfs, with files standing for
//! the partitions' nodes behind the seam the program asks the kernel through.

use lpoco_root_finder::{
    look, written, Finding, Node, Nodes, Reason, Report, Sectors, Verdict, Wanted,
};
use std::cell::RefCell;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::rc::Rc;

const UEVENT: &str = include_str!("fixtures/uevent-partition.txt");
const ROOT_HEAD: &[u8] = include_bytes!("fixtures/superblock-osfact-root.bin");
const OLD_HEAD: &[u8] = include_bytes!("fixtures/head-old-userdata.bin");
/// The captured uevent's `MAJOR=259`, `MINOR=2`.
const NUMBER: (u32, u32) = (259, 2);
/// 1 GiB in sysfs' 512-byte sectors: room for the captured 512 MiB filesystem.
const SECTORS: &str = "2097152\n";

/// The kernel as far as a node is asked, and what was asked of it in order.
#[derive(Default)]
struct Kernel {
    asked: Rc<RefCell<Vec<&'static str>>>,
    refuses_read_only: bool,
    number: Option<(u32, u32)>,
}

impl Nodes for Kernel {
    fn open(&self, node: &Path) -> io::Result<Box<dyn Node>> {
        Ok(Box::new(Stand {
            bytes: fs::read(node)?,
            asked: self.asked.clone(),
            refuses_read_only: self.refuses_read_only,
            number: self.number.unwrap_or(NUMBER),
        }))
    }
}

struct Stand {
    bytes: Vec<u8>,
    asked: Rc<RefCell<Vec<&'static str>>>,
    refuses_read_only: bool,
    number: (u32, u32),
}

impl Node for Stand {
    fn number(&self) -> io::Result<(u32, u32)> {
        Ok(self.number)
    }
    fn set_read_only(&mut self) -> io::Result<()> {
        self.asked.borrow_mut().push("read-only");
        match self.refuses_read_only {
            true => Err(io::Error::other("the node did not become read-only")),
            false => Ok(()),
        }
    }
    fn head(&mut self, into: &mut [u8]) -> io::Result<()> {
        self.asked.borrow_mut().push("read");
        let from = self
            .bytes
            .get(..into.len())
            .ok_or(io::ErrorKind::UnexpectedEof)?;
        into.copy_from_slice(from);
        Ok(())
    }
}

/// A sysfs and a /dev of their own, gone when the test ends.
struct Phone {
    at: PathBuf,
}

impl Phone {
    fn new(name: &str) -> Phone {
        let at = std::env::temp_dir().join(format!("root-finder-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&at);
        fs::create_dir_all(at.join("sys/class/block")).unwrap();
        fs::create_dir_all(at.join("dev")).unwrap();
        Phone { at }
    }

    /// The captured partition (PARTNAME=root) under this kernel name, with these first bytes.
    fn partition(&self, dev: &str, head: &[u8]) -> &Phone {
        let sys = self.at.join("sys/class/block").join(dev);
        fs::create_dir_all(&sys).unwrap();
        fs::write(sys.join("uevent"), UEVENT.replace("nvme0n1p2", dev)).unwrap();
        fs::write(sys.join("partition"), "2\n").unwrap();
        fs::write(sys.join("size"), SECTORS).unwrap();
        fs::write(self.at.join("dev").join(dev), head).unwrap();
        self
    }

    fn disk(&self, dev: &str, stat: &str) -> &Phone {
        let sys = self.at.join("sys/class/block").join(dev);
        fs::create_dir_all(&sys).unwrap();
        fs::write(sys.join("uevent"), format!("DEVNAME={dev}\nDEVTYPE=disk\n")).unwrap();
        fs::write(sys.join("stat"), stat).unwrap();
        self
    }

    fn wanted(&self, partition: &str, label: &str) -> Wanted {
        Wanted {
            partition: partition.into(),
            label: label.into(),
            sys: self.at.join("sys"),
            dev: self.at.join("dev"),
        }
    }

    fn look(&self, partition: &str, label: &str) -> Verdict {
        look(&self.wanted(partition, label), &Kernel::default())
    }
}

impl Drop for Phone {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.at);
    }
}

/// What one head of the partition `root` is called, asked for the label.
fn on(name: &str, head: &[u8], label: &str) -> Verdict {
    let phone = Phone::new(name);
    phone.partition("sda16", head);
    phone.look("root", label)
}

/// The captured superblock with bytes of it changed (offsets within the superblock, at byte 1024).
fn changed(at: usize, bytes: &[u8]) -> Vec<u8> {
    let mut head = ROOT_HEAD.to_vec();
    head[1024 + at..1024 + at + bytes.len()].copy_from_slice(bytes);
    head
}

fn none(reason: Reason) -> Verdict {
    Verdict::NoRoot { reason }
}

fn unread(verdict: &Verdict, saying: &str) {
    let Verdict::Unread { why } = verdict else {
        panic!("read all the same: {verdict:?}");
    };
    assert!(why.contains(saying), "{why}");
}

/// The captured root: its checksum holds, so the sum is the kernel's.
#[test]
fn a_root_of_ours_is_found_by_partition_name_and_label() {
    let root = Verdict::Root {
        device: "sda16".into(),
    };
    assert_eq!(on("ours", ROOT_HEAD, "debian"), root);
    assert_eq!(root.exit_code(), 0);
}

#[test]
fn the_node_is_set_read_only_before_it_is_read_and_never_read_without() {
    let phone = Phone::new("order");
    phone.partition("sda16", ROOT_HEAD);
    let kernel = Kernel::default();
    look(&phone.wanted("root", "debian"), &kernel);
    assert_eq!(*kernel.asked.borrow(), ["read-only", "read"]);

    let kernel = Kernel {
        refuses_read_only: true,
        ..Kernel::default()
    };
    let verdict = look(&phone.wanted("root", "debian"), &kernel);
    unread(&verdict, "read-only");
    assert_eq!(*kernel.asked.borrow(), ["read-only"]);
}

#[test]
fn a_node_that_is_not_the_listed_partitions_is_not_read() {
    let phone = Phone::new("number");
    phone.partition("sda16", ROOT_HEAD);
    let kernel = Kernel {
        number: Some((8, 0)),
        ..Kernel::default()
    };
    let verdict = look(&phone.wanted("root", "debian"), &kernel);
    unread(&verdict, "sysfs lists 259:2");
    assert!(kernel.asked.borrow().is_empty());
}

#[test]
fn the_old_systems_userdata_and_empty_storage_are_no_root_of_ours() {
    for head in [OLD_HEAD, &[0; 2048], &[0xff; 2048]] {
        assert_eq!(on("old", head, "debian"), none(Reason::NoExtFilesystem {}));
    }
}

#[test]
fn a_label_is_matched_whole() {
    let other = |label: &str| {
        none(Reason::OtherLabel {
            label: label.into(),
        })
    };
    assert_eq!(on("label", ROOT_HEAD, "other"), other("debian"));
    assert_eq!(on("shorter", ROOT_HEAD, "debia"), other("debian"));
    assert_eq!(on("longer", ROOT_HEAD, "debian-2"), other("debian"));
    // all 16 bytes are the label: matched, and only then is the changed superblock's checksum looked at
    let sixteen = changed(0x78, b"abcdefghijklmnop");
    assert_eq!(
        on("sixteen", &sixteen, "abcdefghijklmnop"),
        none(Reason::BadChecksum {})
    );
}

/// Somebody wrote to our root: the journal was left to replay (fs/ext4/ext4.h, `EXT4_FEATURE_INCOMPAT_RECOVER`),
/// or the kernel marked errors in it (`EXT4_ERROR_FS` in `s_state`).
#[test]
fn a_root_of_ours_that_was_written_to_is_unclean_and_says_how() {
    let incompat = ROOT_HEAD[1024 + 0x60] | 0x4;
    for (head, found) in [
        (changed(0x60, &[incompat]), Finding::NeedsRecovery),
        (changed(0x3a, &[0x3]), Finding::ErrorsFound),
    ] {
        let verdict = on("unclean", &head, "debian");
        assert_eq!(verdict, Verdict::Unclean { found });
        assert_eq!(verdict.exit_code(), 3);
    }
}

#[test]
fn what_is_not_a_whole_filesystem_is_no_root() {
    // the journal of another filesystem, with the label (`EXT4_FEATURE_INCOMPAT_JOURNAL_DEV`)
    let journal = changed(0x60, &[ROOT_HEAD[1024 + 0x60] | 0x8]);
    assert_eq!(
        on("journal", &journal, "debian"),
        none(Reason::JournalDevice {})
    );
    // one more byte of the superblock than its checksum was made of
    let summed = changed(0x2c, &[ROOT_HEAD[1024 + 0x2c] ^ 1]);
    assert_eq!(
        on("summed", &summed, "debian"),
        none(Reason::BadChecksum {})
    );
    // sizes no filesystem has: blocks of `1024 << 54`, which shifts to nothing, `1024 << 7`, and no block at all
    for (at, value) in [(0x18, 54u32), (0x18, 7), (0x4, 0)] {
        assert_eq!(
            on("geometry", &changed(at, &value.to_le_bytes()), "debian"),
            none(Reason::LargerThanPartition {}),
            "{at:#x} = {value}"
        );
    }
    // without metadata_csum the superblock has no checksum to hold: a zero there is no fault
    let mut unsummed = changed(0x3fc, &[0; 4]);
    unsummed[1024 + 0x65] &= !0x4;
    assert_eq!(
        on("unsummed", &unsummed, "debian"),
        Verdict::Root {
            device: "sda16".into()
        }
    );
    // a partition of 1000 sectors holds no filesystem of 512 MiB
    let phone = Phone::new("small");
    phone.partition("sda16", ROOT_HEAD);
    fs::write(phone.at.join("sys/class/block/sda16/size"), "1000\n").unwrap();
    assert_eq!(
        phone.look("root", "debian"),
        none(Reason::LargerThanPartition {})
    );
}

#[test]
fn a_name_no_partition_has_or_two_have_is_no_root() {
    let phone = Phone::new("names");
    phone.partition("sda16", ROOT_HEAD);
    assert_eq!(
        phone.look("userdata", "debian"),
        none(Reason::NoPartition {})
    );
    // a name is the whole name: `roo` is no `root`
    assert_eq!(phone.look("roo", "debian"), none(Reason::NoPartition {}));
    phone.partition("sdb1", ROOT_HEAD);
    assert_eq!(
        phone.look("root", "debian"),
        none(Reason::SeveralPartitions { count: 2 })
    );
}

#[test]
fn what_cannot_be_read_is_not_said_to_be_no_root() {
    // only memory devices listed, no partition has a name: the storage driver is not there
    let phone = Phone::new("nothing");
    phone
        .disk("loop0", "0 0 0 0 0 0 0 0\n")
        .disk("ram0", "0 0 0 0 0 0 0 0\n");
    unread(&phone.look("root", "debian"), "no partition with a name");
    assert_eq!(written(&phone.at.join("sys")), None);
    // the partition is listed and cannot be opened
    phone.partition("sda16", ROOT_HEAD);
    fs::remove_file(phone.at.join("dev/sda16")).unwrap();
    unread(&phone.look("root", "debian"), "open");
    // and too short to hold a superblock
    fs::write(phone.at.join("dev/sda16"), [0u8; 100]).unwrap();
    unread(&phone.look("root", "debian"), "read");
    // a label that is not text is an error, not a label with marks in it
    unread(&on("utf8", &changed(0x78, &[0xff]), "debian"), "not UTF-8");
}

#[test]
fn the_sectors_written_and_discarded_are_the_disks_own() {
    let phone = Phone::new("counters");
    let stat = include_str!("fixtures/stat-lab-disk.txt");
    phone
        .disk("sda", stat)
        .disk("sdb", stat)
        .disk("loop0", stat)
        .partition("sda16", ROOT_HEAD);
    let got = written(&phone.at.join("sys")).unwrap();
    assert_eq!((got.written, got.discarded), (2 * 2_597_560_544, 0));
}

fn schema() -> serde_json::Value {
    let schema = schemars::generate::SchemaSettings::draft07()
        .into_generator()
        .into_root_schema_for::<Report>();
    serde_json::to_value(schema).unwrap()
}

/// Every kind of line the program can say is one line, holds to the schema, and reads back.
#[test]
fn every_line_holds_to_the_schema() {
    let schema = jsonschema::validator_for(&schema()).unwrap();
    let verdicts = [
        Verdict::Root {
            device: "sda16".into(),
        },
        none(Reason::NoPartition {}),
        none(Reason::SeveralPartitions { count: 2 }),
        none(Reason::OtherLabel { label: "x".into() }),
        none(Reason::NoExtFilesystem {}),
        none(Reason::JournalDevice {}),
        none(Reason::LargerThanPartition {}),
        none(Reason::BadChecksum {}),
        Verdict::Unclean {
            found: Finding::NeedsRecovery,
        },
        Verdict::Unclean {
            found: Finding::ErrorsFound,
        },
        Verdict::Unread { why: "why".into() },
    ];
    let counted = Some(Sectors {
        written: 0,
        discarded: 0,
    });
    for (verdict, sectors) in verdicts
        .into_iter()
        .zip([counted, None].into_iter().cycle())
    {
        let report = Report {
            partition: "userdata".into(),
            verdict,
            sectors,
        };
        let line = report.line();
        assert!(!line.contains('\n'), "{line}");
        let value: serde_json::Value = serde_json::from_str(&line).unwrap();
        assert!(schema.is_valid(&value), "{line}");
        assert_eq!(serde_json::from_str::<Report>(&line).unwrap(), report);
    }
    // the counters are always written, so a line without them is not the program's
    let without = serde_json::json!({"partition":"userdata","verdict":"unread","why":"x"});
    assert!(!schema.is_valid(&without));
}

#[test]
fn the_committed_schema_is_the_types() {
    let made = serde_json::to_string_pretty(&schema()).unwrap() + "\n";
    let kept = concat!(env!("CARGO_MANIFEST_DIR"), "/schema/report.schema.json");
    if std::env::var_os("ROOT_FINDER_WRITE_SCHEMA").is_some() {
        fs::write(kept, &made).unwrap();
    }
    // compared as JSON, not as text: the order of an object's keys is serde_json's `preserve_order`, which another
    // crate of the workspace switches on for every crate built with it, and off again when this one is built alone
    let kept: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(kept).unwrap_or_default()).unwrap_or_default();
    assert_eq!(kept, schema());
}
