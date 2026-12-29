//! A stand-in for the image started from memory with its disks: it carries out the lines of a write on partitions
//! it holds the bytes of, so a test can say what each partition reads as after every step. A line it does not know
//! fails the test: a new line of the write is seen here. It is no kernel: that the lines do on a real one what they
//! do here is tests/partition_write_vm.rs's.

use image_install::install::{Device, Gone, Part, SendLimits, Shell, WayBack};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

const BLOCK: u64 = 4096;
const MIB: u64 = 1024 * 1024;

pub fn hex_sha256(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// One partition of the stand-in, its bytes kept by block: what was never written reads as zero.
#[derive(Clone)]
pub struct Disk {
    pub name: &'static str,
    pub node: &'static str,
    pub size: u64,
    blocks: BTreeMap<u64, Vec<u8>>,
}

impl Disk {
    pub fn new(name: &'static str, node: &'static str, size: u64) -> Disk {
        Disk {
            name,
            node,
            size,
            blocks: BTreeMap::new(),
        }
    }

    pub fn write(&mut self, at: u64, bytes: &[u8]) {
        assert!(
            at + bytes.len() as u64 <= self.size,
            "past the end of {}",
            self.name
        );
        for (i, b) in bytes.iter().enumerate() {
            let at = at + i as u64;
            self.blocks
                .entry(at / BLOCK)
                .or_insert_with(|| vec![0; BLOCK as usize])[(at % BLOCK) as usize] = *b;
        }
    }

    pub fn read(&self, at: u64, length: u64) -> Vec<u8> {
        let mut out = vec![0; length as usize];
        let mut done = 0;
        while done < length {
            let here = at + done;
            let within = here % BLOCK;
            let take = (BLOCK - within).min(length - done);
            if let Some(block) = self.blocks.get(&(here / BLOCK)) {
                out[done as usize..(done + take) as usize]
                    .copy_from_slice(&block[within as usize..(within + take) as usize]);
            }
            done += take;
        }
        out
    }

    fn zero(&mut self, at: u64, length: u64) {
        assert!(at + length <= self.size, "past the end of {}", self.name);
        let (first, last) = (at / BLOCK, (at + length).div_ceil(BLOCK));
        assert!(
            at.is_multiple_of(BLOCK) && length.is_multiple_of(BLOCK),
            "cleared by whole blocks"
        );
        let gone: Vec<u64> = self.blocks.range(first..last).map(|(n, _)| *n).collect();
        for n in gone {
            self.blocks.remove(&n);
        }
    }

    /// The label of the ext4 filesystem the partition holds, by its superblock.
    fn ext4_label(&self) -> Option<String> {
        if self.read(1080, 2) != [0x53, 0xef] {
            return None;
        }
        let label: Vec<u8> = self
            .read(1144, 16)
            .into_iter()
            .take_while(|b| *b != 0)
            .collect();
        Some(String::from_utf8_lossy(&label).into_owned())
    }
}

/// What a partition is watched against: the bytes it held, the image written to it, and what marks an image of its
/// kind at which byte (a boot image's magic at 0, an ext4 superblock's at 1080).
pub struct Watched {
    pub old: Vec<u8>,
    pub new: Vec<u8>,
    pub magic: (u64, Vec<u8>),
}

/// What a partition reads as.
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum Holds {
    Old,
    New,
    /// Nothing that reads as an image.
    Nothing,
}

/// Where what a receiver takes goes.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Sink {
    Staged,
    /// From the second MiB of the partition at this index on.
    Rest(usize),
}

#[derive(Default)]
pub struct Faults {
    /// Its kernel log never holds the line the plan waits for.
    pub unready: bool,
    /// Its shell refuses the line that writes the lease.
    pub lease_refused: bool,
    /// The receiver of the rest takes this many bytes and ends.
    pub short: Option<u64>,
    /// What is read back of this partition is not what it holds.
    pub reads_otherwise: Option<&'static str>,
    /// The send of the rest fails after it began.
    pub send_fails: bool,
    pub fsync_fails: bool,
    /// Its busybox has no `blkdiscard`.
    pub no_blkdiscard: bool,
    /// `blkid` says this label.
    pub blkid_label: Option<&'static str>,
    /// Something listens on the port already.
    pub port_taken: bool,
    /// The receiver never listens.
    pub deaf: bool,
    /// The node of a partition that is in use, and how: the words after the sectors (mounts holders swaps loops).
    pub in_use: Option<(&'static str, &'static str)>,
    /// The node of a partition whose node is no block device.
    pub not_block: Option<&'static str>,
    /// What the lookup of this name answers from the second look on: another node for it.
    pub moves: Option<(&'static str, &'static str)>,
    /// A prompt stands before the first line of a lookup's answer.
    pub prompt: bool,
    /// `blkdiscard` does not answer within its time.
    pub blkdiscard_hangs: bool,
    /// `blkid` says this filesystem type.
    pub blkid_type: Option<&'static str>,
    /// The run's shell does not answer this many looks at the uptime after the first (a device busy with the line
    /// that failed).
    pub silent_looks: u32,
    /// The device leaves as the rest of an image is sent: no shell of it answers any more, the lease's neither.
    pub leaves: Option<Leaves>,
    /// The line that writes the first block is carried out and its answer lost.
    pub first_block_unheard: bool,
    /// The read-back of the whole of this node's image gets no answer.
    pub read_back_unheard: Option<&'static str>,
    /// The read-back of the whole of this node's image says another sum.
    pub read_back_differs: Option<&'static str>,
    /// The read-back of this node's first MiB behind its first block says another sum.
    pub body_reads_otherwise: Option<&'static str>,
    /// This many flushes fail once the first block was written.
    pub flush_fails_once_written: u32,
    /// A clearing of more than one block is cut short, once.
    pub clear_cut: bool,
    /// This many looks at the count of bytes get no answer in time.
    pub slow_count: u32,
    /// This tool is not there.
    pub missing_tool: Option<&'static str>,
    /// The receiver of the rest ends with status 1, and these are the words on its standard error.
    pub receiver_error: Option<&'static str>,
    /// The first block's clearing is refused by the device.
    pub clear_refused: bool,
    /// The first write of the lease is lost.
    pub first_lease_write_lost: bool,
    /// The image in memory does not start.
    pub boot_refused: bool,
    /// The question that confirms the way back gets no answer.
    pub bootloader_silent: bool,
    /// The stream's receiver never ends: no status and no count.
    pub receiver_never_ends: bool,
    /// The read-back that says another sum (`read_back_differs`) takes this long to.
    pub read_back_slow: Option<Duration>,
    /// Every read of a partition to a sum takes this long.
    pub reads_take: Option<Duration>,
    /// The device restarts under a read-back of this node: of what follows its first MiB (true), or of the whole.
    pub restarts_in_read_back: Option<(&'static str, bool)>,
    /// The first line holding these words is cut short: by its own limit (true), or because the shell closed.
    pub cut: Option<(&'static str, bool)>,
    /// A `dd` of a long read of this node fails at its first piece: the line says so, sums nothing and ends with
    /// status 1, as the line does in a shell (`a_read_that_fails_is_said_by_the_line_itself`).
    pub read_fails: Option<&'static str>,
    /// The loop of a long read of this node is killed: a sum of nothing, no word of it, status 137 (`pipefail`).
    pub read_killed: Option<&'static str>,
    /// The bootloader gives no answer to the battery's question.
    pub battery_silent: bool,
}

/// When a device leaves.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Leaves {
    /// The send stands: its bytes go nowhere.
    InTheSend,
    /// Every byte was taken, and the receiver's end is never heard.
    AfterTheSend,
}

/// What the lease's own connection does to the device, and whether the device is there at all.
#[derive(Default)]
pub struct LeaseSide {
    /// How often the lease was written.
    pub writes: AtomicUsize,
    /// The device has left: no shell of it answers.
    pub gone: AtomicBool,
}

pub struct Stand {
    pub disks: Vec<Disk>,
    pub faults: Faults,
    /// What `/proc/uptime` says, each look the next; the last stays.
    pub uptimes: Vec<u64>,
    pub ops: Vec<String>,
    /// Each line told, with the seconds it was waited for.
    pub waits: Vec<(String, u32)>,
    pub watched: BTreeMap<&'static str, Watched>,
    /// What each watched partition read as after the last step.
    pub seen: BTreeMap<&'static str, Vec<Holds>>,
    pub lease: Arc<LeaseSide>,
    uptime_looks: u32,
    first_block_written: bool,
    listening: Option<Sink>,
    staged: Vec<u8>,
    status: Option<i32>,
    count: Option<u64>,
    looks: BTreeMap<String, u32>,
    /// whether the last line was cut by its own limit
    timed_out: bool,
}

/// The word after `before` in a line.
pub fn after<'a>(line: &'a str, before: &str) -> &'a str {
    line.split(before)
        .nth(1)
        .and_then(|rest| rest.split_whitespace().next())
        .unwrap_or_else(|| panic!("no word after `{before}` in {line}"))
}

fn said(status: i32, text: impl Into<String>) -> Result<Shell, String> {
    Ok(Shell {
        status,
        text: text.into().into_bytes(),
    })
}

impl Stand {
    /// surya's partitions of its read-off: `boot` sde46 and `userdata` sda16, each of its size there.
    pub fn surya() -> Stand {
        Stand {
            disks: vec![
                Disk::new("boot", "/dev/sde46", super::write::BOOT),
                Disk::new("userdata", "/dev/sda16", super::write::USERDATA),
            ],
            faults: Faults::default(),
            uptimes: vec![100],
            ops: Vec::new(),
            waits: Vec::new(),
            watched: BTreeMap::new(),
            seen: BTreeMap::new(),
            lease: Arc::default(),
            uptime_looks: 0,
            first_block_written: false,
            listening: None,
            staged: Vec::new(),
            status: None,
            count: None,
            looks: BTreeMap::new(),
            timed_out: false,
        }
    }

    pub fn disk(&mut self, name: &str) -> &mut Disk {
        self.disks
            .iter_mut()
            .find(|d| d.name == name)
            .unwrap_or_else(|| panic!("no partition {name}"))
    }

    fn index_of(&self, node: &str) -> usize {
        self.disks
            .iter()
            .position(|d| d.node == node)
            .unwrap_or_else(|| panic!("a line names the node {node}, which the stand-in has not"))
    }

    /// The partition watched: its old bytes written to it first.
    pub fn watch(&mut self, name: &'static str, old: Vec<u8>, new: Vec<u8>, magic: (u64, &[u8])) {
        self.disk(name).write(0, &old);
        self.watched.insert(
            name,
            Watched {
                old,
                new,
                magic: (magic.0, magic.1.to_vec()),
            },
        );
    }

    /// What the partition `name` reads as: the old content, the new image, or nothing that reads as one. Anything
    /// else fails the test: a partition is never half an image with a good start.
    fn judge(&mut self, name: &str) -> Holds {
        let w = &self.watched[name];
        let disk = self.disks.iter().find(|d| d.name == name).expect("watched");
        if disk.read(0, w.old.len() as u64) == w.old {
            Holds::Old
        } else if disk.read(0, w.new.len() as u64) == w.new {
            Holds::New
        } else if disk.read(w.magic.0, w.magic.1.len() as u64) != w.magic.1 {
            Holds::Nothing
        } else {
            panic!(
                "{name} holds part of an image behind a good start, after:\n{}",
                self.ops.join("\n")
            )
        }
    }

    fn judged(&mut self) {
        let names: Vec<&'static str> = self.watched.keys().copied().collect();
        for name in names {
            let now = self.judge(name);
            let seen = self.seen.entry(name).or_default();
            if seen.last() != Some(&now) {
                seen.push(now);
            }
        }
    }

    pub fn said(&self) -> String {
        self.ops.join("\n")
    }

    pub fn sent(&self) -> usize {
        self.ops.iter().filter(|o| o.starts_with("send ")).count()
    }

    pub fn was_taken_back(&self) -> bool {
        self.ops.iter().any(|o| o.starts_with("way back"))
    }

    /// Whether a line that changes a partition was told.
    pub fn touched(&self) -> bool {
        // `of=/dev/null` is the probe of `dd`'s flags, no partition
        self.ops.iter().any(|o| {
            o.match_indices("of=/dev/")
                .any(|(at, _)| !o[at..].starts_with("of=/dev/null "))
                || o.contains("blkdiscard /dev/")
        })
    }

    fn lookup(&mut self, line: &str) -> Result<Shell, String> {
        let name = after(line, "PARTNAME=").to_string();
        let look = self.looks.entry(name.clone()).or_default();
        *look += 1;
        let moved = self.faults.moves.filter(|m| m.0 == name && *look > 1);
        let found: Vec<String> = self
            .disks
            .iter()
            .filter(|d| d.name == name)
            .map(|d| {
                let node = moved.map_or(d.node, |m| m.1);
                let kind = if self.faults.not_block == Some(d.node) {
                    "none"
                } else {
                    "block"
                };
                let uses = match self.faults.in_use {
                    Some((of, uses)) if of == d.node => uses,
                    _ => "0 0 0 0",
                };
                format!("PARTITION {node} {kind} {} {uses}", d.size / 512)
            })
            .collect();
        let prompt = if self.faults.prompt { "~ # " } else { "" };
        said(
            0,
            format!("{prompt}{}\nCOUNTED {}\n", found.join("\n"), found.len()),
        )
    }

    /// The lines of the write, carried out.
    fn carry_out(&mut self, line: &str) -> Result<Shell, String> {
        if self.lease.gone.load(Ordering::SeqCst) {
            return Err("the shell closed the connection".into());
        }
        if line.starts_with("dmesg ") {
            return said(i32::from(self.faults.unready), "");
        }
        if line.starts_with("mkdir -p /run/surya ") {
            if std::mem::take(&mut self.faults.first_lease_write_lost) {
                return Err("the shell closed the connection".into());
            }
            self.lease.writes.fetch_add(1, Ordering::SeqCst);
            return said(i32::from(self.faults.lease_refused), "");
        }

        if line == "cut -d. -f1 /proc/uptime" {
            self.uptime_looks += 1;
            if (2..2 + self.faults.silent_looks).contains(&self.uptime_looks) {
                return Err("the shell did not answer".into());
            }
            let uptime = match self.uptimes.len() {
                1 => self.uptimes[0],
                _ => self.uptimes.remove(0),
            };
            return said(0, format!("{uptime}\n"));
        }
        if line.contains("PARTNAME=") {
            return self.lookup(line);
        }
        if line.starts_with("netstat ") {
            return said(
                i32::from(!(self.faults.port_taken || self.listening.is_some())),
                "",
            );
        }
        if line.starts_with("rm -f ") || line.contains("&& rm -f ") {
            (self.status, self.count) = (None, None);
            return said(0, "");
        }
        if line.starts_with("( nc -l -p ") {
            assert!(line.contains("> /tmp/image-install.write.head"), "{line}");
            self.staged.clear();
            self.listening = (!self.faults.deaf).then_some(Sink::Staged);
            return said(0, "");
        }
        if line.starts_with("( [ -b ") && line.contains("| tee ") {
            let at = self.index_of(after(line, "of="));
            assert!(line.contains(" bs=1048576 seek=1 "), "{line}");
            self.listening = (!self.faults.deaf).then_some(Sink::Rest(at));
            return said(0, "");
        }
        if line.starts_with("cat ") && line.ends_with(".status") {
            return said(0, self.status.map_or(String::new(), |s| format!("{s}\n")));
        }
        if line.starts_with("cat ") && line.ends_with(".count") {
            if self.faults.slow_count > 0 {
                self.faults.slow_count -= 1;
                return Err("the command did not end in time".into());
            }
            return said(0, self.count.map_or(String::new(), |c| format!("{c}\n")));
        }
        // what the last receiver or read-back said on its standard error
        if line.starts_with("echo \"ER\"\"R<\"") {
            let words = self.faults.receiver_error.unwrap_or_default();
            return said(0, format!("ERR<\n{words}\n>ERR\n"));
        }
        if line == "command -v restart2 > /dev/null" {
            return said(i32::from(self.faults.missing_tool == Some("restart2")), "");
        }
        if line.starts_with("( command -v ") {
            let missing = self.faults.missing_tool.filter(|t| {
                line.contains(&format!("command -v {t} "))
                    || (*t == "dd with iflag=fullblock" && line.contains("iflag=fullblock"))
                    || (*t == "head with -c" && line.contains("head -c 1 "))
            });
            return match missing {
                Some(tool) => said(1, format!("NO {tool}\n")),
                None => said(0, ""),
            };
        }

        if line == "sha256sum /tmp/image-install.write.head" {
            return said(0, format!("{}  head\n", hex_sha256(&self.staged)));
        }
        if let Some(node) = line.strip_prefix("blkdiscard ") {
            if self.faults.blkdiscard_hangs {
                return Err("the command did not end in time".into());
            }
            if self.faults.no_blkdiscard {
                return said(127, "sh: blkdiscard: not found");
            }
            let at = self.index_of(node);
            self.disks[at].blocks.clear();
            return said(0, "");
        }
        if line.starts_with("dd if=/dev/zero ") {
            if self.faults.clear_refused {
                return said(1, "dd: can't open '/dev/sde46': Read-only file system");
            }
            let at = self.index_of(after(line, "of="));
            let size: u64 = after(line, "bs=").parse().unwrap();
            let count: u64 = after(line, "count=").parse().unwrap();
            let seek: u64 = if line.contains("seek=") {
                after(line, "seek=").parse().unwrap()
            } else {
                0
            };
            // a clearing of more than one block cut short: its first block stays, the rest of it is zero
            if self.faults.clear_cut && count * size > BLOCK {
                self.faults.clear_cut = false;
                self.disks[at].zero(seek * size + BLOCK, count * size - BLOCK);
                return Err("the command did not end in time".into());
            }
            self.disks[at].zero(seek * size, count * size);
            return said(0, "");
        }

        if line.starts_with("dd if=/tmp/image-install.write.head ") {
            let at = self.index_of(after(line, "of="));
            let block = BLOCK as usize;
            if line.contains(" skip=1 seek=1 ") {
                if self.staged.len() > block {
                    let body = self.staged[block..].to_vec();
                    self.disks[at].write(BLOCK, &body);
                }
            } else {
                assert!(line.contains(" count=1 "), "{line}");
                let first = self.staged[..block.min(self.staged.len())].to_vec();
                self.disks[at].write(0, &first);
                self.first_block_written = true;
                if self.faults.first_block_unheard {
                    return Err("the command did not end in time".into());
                }
            }

            return said(0, "");
        }
        if line.starts_with("fsync ") {
            let failed = self.faults.fsync_fails
                || (self.faults.flush_fails_once_written > 0 && self.first_block_written);
            if failed && self.first_block_written {
                self.faults.flush_fails_once_written =
                    self.faults.flush_fails_once_written.saturating_sub(1);
            }
            return said(i32::from(failed), "");
        }

        if line.starts_with("[ -b ") && line.contains("| sha256sum") {
            let at = self.index_of(after(line, "[ -b "));
            let length: u64 = after(line, "head -c ")
                .trim_end_matches(';')
                .parse()
                .unwrap();
            // what follows the first MiB, the first MiB behind its first block, or the whole
            let rest = line.contains(" skip=$((i*16+1)) ");
            let body = line.contains(" bs=4096 skip=1 count=255 ");
            if !body && self.faults.read_fails == Some(self.disks[at].node) {
                return said(1, format!("UNREAD\n{}  -\n", hex_sha256(&[])));
            }
            if !body && self.faults.read_killed == Some(self.disks[at].node) {
                return said(137, format!("{}  -\n", hex_sha256(&[])));
            }
            // the long reads go in pieces of 16 MiB, each said: enough of them for every byte asked
            if !body {
                assert!(line.contains(" bs=1048576 "), "{line}");
                assert!(line.contains(" count=16 "), "{line}");
                let pieces: u64 = after(line, "-lt ").parse().unwrap();
                assert!(pieces * 16 * MIB >= length, "{pieces} pieces: {line}");
                assert!((pieces - 1) * 16 * MIB < length, "{pieces} pieces: {line}");
            }
            if let Some(takes) = self.faults.reads_take {
                std::thread::sleep(takes);
            }
            let from = match (rest, body) {
                (true, _) => MIB,
                (_, true) => BLOCK,
                _ => 0,
            };
            let mut bytes = self.disks[at].read(from, length);
            if self.faults.reads_otherwise == Some(self.disks[at].name) {
                bytes[0] ^= 1;
            }
            let node = self.disks[at].node;
            if body && self.faults.body_reads_otherwise == Some(node) {
                bytes[0] ^= 1;
            }
            // the read of the whole, once written: not an earlier partition's
            let whole = !rest && !body;
            if !body && self.faults.restarts_in_read_back == Some((node, rest)) {
                self.lease.gone.store(true, Ordering::SeqCst);
                return Err("the shell closed the connection".into());
            }
            if whole && self.faults.read_back_unheard == Some(node) {
                return Err("the command did not end in time".into());
            }
            if whole && self.faults.read_back_differs == Some(node) {
                if let Some(slow) = self.faults.read_back_slow {
                    std::thread::sleep(slow);
                }
                bytes[0] ^= 1;
            }
            return said(0, format!("{}  -\n", hex_sha256(&bytes)));
        }

        if let Some(node) = line.strip_prefix("blkid ") {
            let at = self.index_of(node);
            let label = self
                .faults
                .blkid_label
                .map(str::to_string)
                .or_else(|| self.disks[at].ext4_label());
            return match label {
                Some(label) => said(
                    0,
                    format!(
                        "{node}: LABEL=\"{label}\" UUID=\"0\" TYPE=\"{}\"\n",
                        self.faults.blkid_type.unwrap_or("ext4")
                    ),
                ),
                None => said(2, ""),
            };
        }
        panic!("the stand-in knows no line `{line}`")
    }

    /// What a receiver takes of what was sent to it.
    pub fn take(&mut self, mut bytes: Vec<u8>) {
        let sink = self.listening.take().expect("a receiver listens");
        match sink {
            Sink::Staged => self.staged = bytes,
            Sink::Rest(at) => {
                if let Some(short) = self.faults.short {
                    bytes.truncate(short as usize);
                }
                self.disks[at].write(MIB, &bytes);
                self.count = Some(bytes.len() as u64);
            }
        }
        let rest = matches!(sink, Sink::Rest(_));
        let failed = rest && self.faults.receiver_error.is_some();
        self.status = Some(i32::from(failed));
        if rest && self.faults.receiver_never_ends {
            (self.status, self.count) = (None, None);
        }
        self.judged();
    }
}

impl Device for Stand {
    fn boot(&mut self, file: &str) -> Result<(), String> {
        self.ops.push(format!("boot {file}"));
        if self.faults.boot_refused {
            return Err("the bootloader refused the image".into());
        }
        Ok(())
    }

    fn booted(&self) -> bool {
        !self.faults.boot_refused
    }

    /// Of a phone's host commands, a plan of writes without `[install.from_android]` sends the battery's questions:
    /// the voltage, answered as walleye's bootloader did, and `battery-soc-ok`, whose answer is made (SOURCES.md of
    /// the fixtures).
    fn said(&mut self, argv: &[String], _limit_s: u32) -> Result<Shell, String> {
        self.ops.push(argv.join(" "));
        let answer = match argv.last().map(String::as_str) {
            Some("battery-voltage") => {
                include_str!("../fixtures/slot/fastboot-battery-voltage.txt")
            }
            Some("battery-soc-ok") => include_str!("../fixtures/slot/fastboot-battery-soc-ok.txt"),
            _ => return Err(format!("the stand-in runs no host command {argv:?}")),
        };
        if self.faults.battery_silent {
            return Err("the command did not end in time".into());
        }
        said(0, answer)
    }

    fn connect(&mut self, _wait_s: u32) -> Result<(), String> {
        self.ops.push("connect".into());
        Ok(())
    }

    fn shell(&mut self, command: &str, wait_s: u32) -> Result<Shell, String> {
        self.ops.push(format!("shell {command}"));
        self.waits.push((command.to_string(), wait_s));
        let cut = self.faults.cut.filter(|(words, _)| command.contains(words));
        let answer = match cut {
            Some((_, by_limit)) => {
                self.faults.cut = None;
                Err(match by_limit {
                    true => "the command did not end in time",
                    false => "the shell closed the connection",
                }
                .to_string())
            }
            None => self.carry_out(command),
        };
        // every line the stand-in gives no answer to in time was cut by its limit
        self.timed_out = matches!(&answer, Err(e) if e == "the command did not end in time");
        self.judged();
        answer
    }

    fn timed_out(&self) -> bool {
        self.timed_out
    }

    /// As the real shell, which asks after the device while it waits for the answer.
    fn shell_unless(&mut self, command: &str, wait_s: u32, gone: Gone) -> Result<Shell, String> {
        if let Some(why) = gone() {
            return Err(format!("`{command}` was given up: {why}"));
        }
        self.shell(command, wait_s)
    }

    fn send(&mut self, _port: u16, _file: &str, _wait_s: u32) -> Result<u64, String> {
        Err("a write sends parts".into())
    }

    fn send_part(
        &mut self,
        port: u16,
        file: &str,
        part: Part,
        _limits: SendLimits,
        gone: Gone,
    ) -> Result<u64, String> {
        self.ops.push(format!(
            "send bytes {}..{} of {file} to 172.16.44.1:{port}",
            part.offset,
            part.offset + part.length
        ));
        let mut bytes = std::fs::read(file).map_err(|e| e.to_string())?;
        bytes = bytes[part.offset as usize..(part.offset + part.length) as usize].to_vec();
        let rest = matches!(self.listening, Some(Sink::Rest(_)));
        if rest && self.faults.send_fails {
            bytes.truncate(bytes.len() / 2);
            self.take(bytes);
            return Err("the connection was reset".into());
        }
        if rest && self.faults.leaves == Some(Leaves::InTheSend) {
            bytes.truncate(bytes.len() / 2);
            self.take(bytes);
            self.lease.gone.store(true, Ordering::SeqCst);
            // the send stands: given up only where the run asks after the device meanwhile
            let until = Instant::now() + Duration::from_secs(60);
            while Instant::now() < until {
                if let Some(why) = gone() {
                    return Err(format!("the send was given up: {why}"));
                }
                std::thread::sleep(Duration::from_millis(500));
            }
            return Err("the send stood for 60 s and the run never asked after the device".into());
        }
        self.take(bytes);
        if rest && self.faults.leaves == Some(Leaves::AfterTheSend) {
            self.lease.gone.store(true, Ordering::SeqCst);
        }
        Ok(part.length)
    }

    fn way_back(&mut self, back: &WayBack) -> Result<(), String> {
        self.ops.push(format!(
            "way back {}",
            back.command.as_deref().unwrap_or_default()
        ));
        Ok(())
    }

    fn back_on(&mut self, _argv: &[String], _wait_s: u32) -> Result<(), String> {
        self.ops.push("back on".into());
        match self.faults.bootloader_silent {
            true => Err("no device answers".into()),
            false => Ok(()),
        }
    }

    /// The lease's connection: a second shell of the same device, which refuses the write where it is said to.
    fn second(&mut self) -> Result<Box<dyn Device + Send>, String> {
        let mut own = Stand::surya();
        own.faults.lease_refused = self.faults.lease_refused;
        own.faults.first_lease_write_lost = self.faults.first_lease_write_lost;
        own.lease = self.lease.clone();
        Ok(Box::new(own))
    }
}
