//! The writing of one partition by the image started from memory (`[install.partition_write]`, `partition_write`).
//!
//! The procedure is one function (`procedure`) over a `Doer`: `Real` runs each line on the device, `Said` writes it
//! down, so a dry run lists the lines a run sends. One run writes one partition, asked for by its name, and only
//! where every partition declared before it already holds its image.
//!
//! **At every moment the partition holds a whole image or none.** The image's first MiB is staged in the writer's RAM
//! and checked there; the partition's first MiB is cleared, then it is discarded where declared and both its ends
//! cleared again; what follows the first MiB is streamed onto it, flushed to the medium and read back; only then the
//! first MiB is written, its first 4 KiB last of all. What names an image (a boot image's header, a filesystem's superblock and label, a partition table) is in
//! there, so a write ended anywhere leaves nothing that reads as an image.
//!
//! Until the clearing nothing on the storage has changed, and a failure takes the way back. From the clearing on a
//! failure is never that: nothing is undone and no restart is sent, the lease is still written, and the run holds the
//! device in the image from memory, where it can be repaired (`hold`).

use crate::install::{self, Device, HowFar, Install, Part, SendLimits};
use crate::lease::{Keeper, Lease};
use crate::partition_write::{
    self, PartitionImage, PartitionWrite, Target, BLOCK, HEAD, READ_BACK_PIECE_MS,
};
use crate::partlabel;
use std::time::{Duration, Instant};

/// Where the writer notes, in its RAM: a receiver's end, the bytes that arrived, the staged first MiB and the pipe
/// the rest goes through.
const STATUS: &str = "/tmp/image-install.write.status";
const COUNT: &str = "/tmp/image-install.write.count";
const STAGED: &str = "/tmp/image-install.write.head";
const PIPE: &str = "/tmp/image-install.write.fifo";
/// The standard error of the last receiver or read-back: the device's own words where one fails.
const ERRORS: &str = "/tmp/image-install.write.err";
/// How many of those words a failure says.
const SAID: usize = 300;
/// Seconds one short line (a look, a question) may take.
const LOOK_S: u32 = 15;
/// Seconds the receiver is waited for after a send that failed: it may still be listening, and would be for ever.
const AFTER_A_FAILED_SEND_S: u64 = 10;
/// The pieces a long read-back says itself in, MiB (`partition_write::READ_STALL_WAIT_S` is measured against it).
const PIECE_MIB: u64 = 16;

/// The one input of a line that writes, flushes or reads a partition: the node the device named for a declared
/// partlabel. Only a `Doer`'s `find` of this module makes one.
pub(crate) struct Node(String);

/// What one line receives over the network.
pub(crate) struct Receiving<'a> {
    /// Run before the receiver is started: what it left of an earlier one.
    clear: String,
    /// The line that starts it, in the background.
    start: String,
    /// The bytes of which file are sent to it.
    file: &'a str,
    part: Part,
    /// The receiver counts what arrives: it must be what was sent.
    counted: bool,
}

/// What the procedure asks of the device, in order.
pub(crate) trait Doer {
    /// The image from memory's kernel log holds what `line` looks for.
    fn ready(&mut self, line: String) -> Result<(), String>;
    /// The one partition of the declared partlabel.
    fn find(&mut self, p: &PartitionImage) -> Result<Node, String>;
    /// A line that must end with status 0.
    fn must(&mut self, line: String) -> Result<(), String>;
    /// A line that must end with status 0, one short look of its own.
    fn quick(&mut self, line: String) -> Result<(), String>;
    /// The status a line ended with, one short look of its own; an error where it was not answered.
    fn status(&mut self, line: String) -> Result<i32, String>;
    /// The whole partition of `node` discarded, or said why not where the line ran and failed: what is cleared after
    /// is cleared either way. A line that did not answer may still be discarding: that fails the write.
    fn discard(&mut self, line: String) -> Result<(), String>;
    /// The line's answer holds this sha256.
    fn sum(&mut self, line: String, sha256: &str, of: &str) -> Result<(), String>;
    /// `sum` of a long read (`pieced_line`): no total holds it, only standing still, and what it takes is not taken
    /// from the phase's `wait`.
    fn read_back(&mut self, read: Pieced, sha256: &str, of: &str) -> Result<(), NotShown>;
    /// `blkid` of the node says one ext4 filesystem of this label.
    fn label(&mut self, node: &Node, label: &str) -> Result<(), String>;
    /// A receiver started, seen listening, fed and ended.
    fn receive(&mut self, receiving: Receiving) -> Result<(), String>;
    /// The image on the lab machine is still the one read at the run's start: a file made again since is not sent.
    fn unchanged(&mut self, target: &Target) -> Result<(), String>;
    /// The lease is being written and its hard limit leaves what the write is still held to from now: `lines`, every
    /// total limit of its lines, and the two read-backs, which have none.
    fn room(&mut self, room: Room) -> Result<(), String>;
    /// The lines from here to the next send, or the next such word, share one `wait`; a send starts another.
    fn phase(&mut self);
    /// What follows changes what the storage holds.
    fn begin(&mut self);
    /// What the lines from here are doing, as a failure names it.
    fn doing(&mut self, what: &'static str);
    /// How far the write got, as a failure says what the partition holds.
    fn reached(&mut self, reached: Reached);
    /// Whether the device answered the last line: a failure it said, not one not heard.
    fn answered(&self) -> bool;
}

/// Why a long read did not show the image asked for.
pub(crate) enum NotShown {
    /// The bytes were read whole, and their sum is another.
    Differs(String),
    /// They were not read whole: whether the partition holds the image is not known.
    Unread(String),
}

impl From<NotShown> for String {
    fn from(not: NotShown) -> String {
        match not {
            NotShown::Differs(why) | NotShown::Unread(why) => why,
        }
    }
}

/// How far a write got: what the partition can hold where it failed.
#[derive(Clone, PartialEq, Eq)]
pub(crate) enum Reached {
    /// The clearing of the first block was sent and not confirmed: what it held, or nothing.
    Clearing,
    /// The first block was not sent: nothing on the partition reads as an image.
    Nothing,
    /// The line that writes the first block was sent and its end not heard; `proof` reads the partition back.
    FirstBlockSent { proof: String },
    /// That line ended well, so the partition holds the image, and nothing has read it back.
    Written { proof: String },
    /// The device said the write of the first block, its flush or the read-back failed: that block was cleared again.
    Cleared,
    /// The same, and the clearing failed too.
    NotCleared,
    /// Read back equal to the image.
    Proven,
}

/// What a failed write of `label` leaves there, said as far as it is known and no further: never success, and never
/// that there is no image where there may be a whole one.
pub(crate) fn left_on(label: &str, reached: &Reached) -> String {
    match reached {
        Reached::Clearing => format!(
            "{label} is not proven: the clearing of its first block was sent and not confirmed, so it holds what it held or nothing that reads as an image"
        ),
        Reached::Nothing => format!("{label} is not proven: it holds no image or part of one"),
        Reached::FirstBlockSent { proof } => format!(
            "{label} is not proven: the line that writes its first block was sent and its end not heard, so it holds either nothing that reads as an image or the whole image. Before it counts, read it back on the device: {proof}"
        ),
        Reached::Written { proof } => format!(
            "{label} is written whole and not proven: the write completed, the read-back did not. Before it counts, read it back on the device: {proof}"
        ),
        Reached::Cleared => format!(
            "{label} is not proven: the device said its write, flush or read-back failed, so {label}'s header is cleared again: it holds no image (its first block zeroed and flushed; what a bootloader does with it then is not known)"
        ),
        Reached::NotCleared => format!(
            "{label} is not proven: the device said its write, flush or read-back failed, and clearing its first block failed too: it may hold a header over bytes that are not the image - repair it before the phone restarts"
        ),
        Reached::Proven => format!(
            "{label} holds the image, read back equal, and is not proven: a check after the read-back failed"
        ),
    }
}

/// One partition written: `target`, after those `earlier` in the declared order, each of which must hold its image.
pub(crate) fn procedure(
    d: &mut dyn Doer,
    w: &PartitionWrite,
    connect_wait: u32,
    earlier: &[Target],
    target: &Target,
) -> Result<(), String> {
    if let Some(text) = &w.ready_log {
        d.ready(ready_line(text)?)?;
    }
    if w.restart_word.is_some() {
        the_word_can_be_said(d)?;
    }
    let node = d.find(target.partition)?;
    // asked before a partition is read and before anything changes: what the reads and the write need is there
    d.quick(tools_line(target.partition))?;
    for before in earlier {
        holds(d, before).map_err(|e| {
            format!(
                "the partition named {}, declared before {}, {e}",
                before.partition.partlabel(),
                target.partition.partlabel()
            )
        })?;
    }
    stage(d, w, target)?;
    d.unchanged(target)?;
    d.room(Room::of(w, connect_wait, target))?;
    let again = d.find(target.partition)?;
    if again.0 != node.0 {
        return Err(format!(
            "the partition named {} was {} and is now {}: it moved while it was looked at",
            target.partition.partlabel(),
            node.0,
            again.0
        ));
    }
    // asked before anything changes: the node can be flushed
    d.quick(flush_line(&again))?;

    d.begin();
    d.phase();
    d.doing("clearing");
    clear(d, target, &node)?;
    d.doing("send");
    stream_rest(d, w, target, &node)?;
    d.doing("read-back");
    if target.rest() > 0 {
        d.must(flush_line(&node))?;
        d.read_back(
            pieced_line(&node, 1, target.rest()),
            &target.image.rest_sha256,
            "what follows the first MiB",
        )?;
    }
    // the first MiB but its first block, read back like all that follows it before that block is written
    d.must(write_head_line(&node))?;
    if target.image.head > BLOCK {
        d.must(flush_line(&node))?;
        d.sum(
            read_body_line(&node, target.image.head - BLOCK),
            &target.image.body_sha256,
            "the first MiB behind its first block",
        )?;
    }
    if let Err(why) = first_block(d, target, &node) {
        // a failure the device said, not one unheard: a header over bytes that are not proven is not left for a
        // restart to boot
        if d.answered() {
            // a `wait` of its own: what the lines before left of the last may be a second
            d.phase();
            let cleared = d
                .must(clear_first_block_line(&node))
                .and_then(|()| d.must(flush_line(&node)));
            d.reached(match cleared {
                Ok(()) => Reached::Cleared,
                Err(_) => Reached::NotCleared,
            });
        }
        return Err(why);
    }
    d.reached(Reached::Proven);
    if let Some(label) = target.partition.ext4_label() {
        d.label(&node, label)?;
    }
    Ok(())
}

/// The first block, the last written: with it the partition reads as the image. Flushed, and the whole read back.
fn first_block(d: &mut dyn Doer, target: &Target, node: &Node) -> Result<(), String> {
    let proof = format!(
        "`{} && {}` must say sha256 {} (the node is PARTNAME={}'s, {} now: another start may name it otherwise)",
        flush_line(node),
        read_by_hand_line(node, target.image.length),
        target.image.sha256,
        target.partition.partlabel(),
        node.0
    );
    d.reached(Reached::FirstBlockSent {
        proof: proof.clone(),
    });
    d.must(write_first_block_line(node))?;
    d.reached(Reached::Written { proof });
    d.must(flush_line(node))?;
    d.read_back(
        pieced_line(node, 0, target.image.length),
        &target.image.sha256,
        "the whole image",
    )
    .map_err(String::from)
}

/// The image from memory has `restart2`, which a plan's word restarts by; said to lack it only where it answered so.
fn the_word_can_be_said(d: &mut dyn Doer) -> Result<(), String> {
    let line = partition_write::RESTART_WORD_TOOL;
    match d.status(line.into()) {
        Ok(0) => Ok(()),
        Ok(status) => Err(format!(
            "the image from memory has no `restart2`, which `[install.partition_write] restart_word = \"bootloader\"` restarts by; the restart that follows cannot go by the word: it restarts plain 25 s later, into what the storage holds, and `fastboot` answers only if that is the bootloader: `{line}` ended with status {status}"
        )),
        Err(why) => Err(format!(
            "the image from memory could not be asked whether it has `restart2`, which `[install.partition_write] restart_word = \"bootloader\"` restarts by: {why}"
        )),
    }
}

/// The seconds one write is given, from the look at the device's uptime: each total a line is held to, summed -
/// seven looks (the partition's, the tools', the first flush, the port's two, the receiver's two lines), the receiver
/// waited for and the send's connect (`connect_wait` each), the send's declared time and one stall past it, and a
/// `wait` for the clearing, one for what follows the send and one for clearing the first block again. The long
/// read-backs have no total (`read_stall_wait`) and are not in it: the room they are held is `ReadRoom`'s, which
/// takes the image's length.
pub(crate) fn needed(w: &PartitionWrite, connect_wait: u32) -> u32 {
    [
        LOOK_S.saturating_mul(7),
        connect_wait.saturating_mul(2),
        w.send_wait,
        w.stall_wait,
        w.wait.saturating_mul(3),
    ]
    .into_iter()
    .fold(0, u32::saturating_add)
}

/// The room the two read-backs after the room check are held under the lease's hard limit, so that the device does
/// not restart under one into a storage half proven: what follows the first MiB, then the whole image.
pub(crate) struct ReadRoom {
    pieces: u64,
    /// Milliseconds each piece is reckoned to take: what the device's facts declare (`read_back_piece_ms`), else the
    /// default for a phone nobody has measured, or `read_stall_wait` where the plan gives a piece up sooner.
    each_ms: u32,
    declared: bool,
}

impl ReadRoom {
    fn of(w: &PartitionWrite, target: &Target) -> ReadRoom {
        let given_up_ms = w.read_stall_wait.saturating_mul(1000);
        ReadRoom {
            pieces: pieces(target.rest()) + pieces(target.image.length),
            each_ms: w
                .read_back_piece_ms
                .unwrap_or(READ_BACK_PIECE_MS.min(given_up_ms)),
            declared: w.read_back_piece_ms.is_some(),
        }
    }

    fn seconds(&self) -> u32 {
        self.time_of(self.pieces)
    }

    /// The seconds `pieces` of them are reckoned to take.
    fn time_of(&self, pieces: u64) -> u32 {
        let ms = pieces.saturating_mul(self.each_ms.into());
        u32::try_from(ms.div_ceil(1000)).unwrap_or(u32::MAX)
    }

    fn said(&self) -> String {
        format!(
            "{} s for its two read-backs, {} pieces of {PIECE_MIB} MiB at {} s each",
            self.seconds(),
            self.pieces,
            in_seconds(self.each_ms)
        )
    }

    /// Where the time of a piece is from, as a refusal says it.
    fn from(&self) -> String {
        match self.declared {
            true => format!(
                "`[install.partition_write] read_back_piece_ms` = {}, declared in the device's facts",
                self.each_ms
            ),
            false if self.each_ms < READ_BACK_PIECE_MS => {
                "`read_stall_wait`: `[install.partition_write] read_back_piece_ms` is not declared".into()
            }
            false => "the default for a phone nobody has measured: `[install.partition_write] read_back_piece_ms` is not declared".into(),
        }
    }
}

/// Milliseconds as seconds, with only the digits they need.
fn in_seconds(ms: u32) -> String {
    let said = format!("{}.{:03}", ms / 1000, ms % 1000);
    said.trim_end_matches('0').trim_end_matches('.').to_string()
}

/// The seconds one write is given under the lease's hard limit: its lines' own totals (`needed`), and the room of
/// the two read-backs after the room check, which have none.
pub(crate) struct Room {
    lines: u32,
    read_backs: ReadRoom,
}

impl Room {
    fn of(w: &PartitionWrite, connect_wait: u32, target: &Target) -> Room {
        Room {
            lines: needed(w, connect_wait),
            read_backs: ReadRoom::of(w, target),
        }
    }

    fn seconds(&self) -> u32 {
        self.lines.saturating_add(self.read_backs.seconds())
    }

    fn said(&self) -> String {
        format!(
            "{} s of its lines' own limits; {} - {}",
            self.lines,
            self.read_backs.said(),
            self.read_backs.from()
        )
    }
}

/// Each write of the plan can be held under the lease's hard limit at all: what a run that writes it does before its
/// room check that has a reckoned time (the reading back of the partitions declared before it) and what that check
/// then asks for stay under the limit. To the limit is too much: the check adds the uptime, which is never nothing.
/// Asked before the writer is booted and of every partition of the plan. The uptime a phone has when its run starts is
/// not known here: the run's own check refuses then, before that partition's write.
pub(crate) fn the_lease_holds_each_write(i: &Install, all: &[Target]) -> Result<(), String> {
    let (Some(w), Some(c), Some(lease)) = (&i.partition_write, &i.connection, &i.lease) else {
        return Ok(());
    };
    let mut pieces_before = 0;
    for target in all {
        let room = Room::of(w, c.wait, target);
        let before = room.read_backs.time_of(pieces_before);
        let taken = room.seconds().saturating_add(before);
        if taken >= lease.hard_limit {
            let measure = match w.read_back_piece_ms {
                Some(_) => "",
                None => ", or declare `read_back_piece_ms` as a run's log measures it",
            };
            let with_before = match before {
                0 => String::new(),
                _ => format!(
                    " after {before} s of reading back what is declared before it, {taken} s,"
                ),
            };
            return Err(format!(
                "the write of {} is given {} s ({}),{with_before} not under `[install.lease] hard_limit` = {} s: no start of the image from memory holds it. Raise `hard_limit`, with the image's own, or write a smaller image{measure}",
                target.partition.partlabel(),
                room.seconds(),
                room.said(),
                lease.hard_limit
            ));
        }
        pieces_before += pieces(target.image.length);
    }
    Ok(())
}

/// The pieces a read of `length` bytes is made of.
fn pieces(length: u64) -> u64 {
    length.div_ceil(PIECE_MIB * HEAD)
}

/// A partition declared before the one to be written still reads as its image, read past the kernel's cache. Only a
/// whole read with another sum says it does not: where it was not read, whether it does is not known.
fn holds(d: &mut dyn Doer, before: &Target) -> Result<(), String> {
    let unread =
        |why| format!("was not read, so whether it holds the plan's image is not known: {why}");
    let node = d.find(before.partition).map_err(unread)?;
    d.must(flush_line(&node)).map_err(unread)?;
    d.read_back(
        pieced_line(&node, 0, before.image.length),
        &before.image.sha256,
        "the image",
    )
    .map_err(|not| match not {
        NotShown::Differs(why) => {
            format!("does not hold the plan's image (write it first, by its name): {why}")
        }
        NotShown::Unread(why) => unread(why),
    })
}

/// The first MiB, into the writer's RAM, and held to its sum there: it is written from there, at the end.
fn stage(d: &mut dyn Doer, w: &PartitionWrite, target: &Target) -> Result<(), String> {
    d.receive(Receiving {
        clear: format!("rm -f {STATUS} {STAGED}"),
        start: install::receiver_line(&format!("nc -l -p {}", w.port), STAGED, STATUS),
        file: target.file,
        part: Part {
            offset: 0,
            length: target.image.head,
        },
        counted: false,
    })?;
    d.sum(
        format!("sha256sum {STAGED}"),
        &target.image.head_sha256,
        "the first MiB, staged in the writer's RAM",
    )
}

fn clear(d: &mut dyn Doer, target: &Target, node: &Node) -> Result<(), String> {
    let p = target.partition;
    let Node(name) = node;
    // until its first line is confirmed, the partition holds what it held, or nothing
    d.reached(Reached::Clearing);
    clear_start(d, node)?;
    if p.discard() {
        // only now that nothing names an image: a discard ended half way leaves no old filesystem behind a good start
        d.discard(format!("blkdiscard {name}"))?;
        // what a discarded sector reads as is the storage's own
        clear_start(d, node)?;
        let sectors = HEAD / 512;
        d.must(format!(
            "dd if=/dev/zero of={name} bs=512 seek={} count={sectors} conv=notrunc,fsync",
            p.size() / 512 - sectors
        ))?;
    }
    Ok(())
}

/// The partition's first block cleared by itself, then the rest of its first MiB: a write cut short never leaves the
/// old header over blocks already cleared.
fn clear_start(d: &mut dyn Doer, node: &Node) -> Result<(), String> {
    d.must(clear_first_block_line(node))?;
    d.reached(Reached::Nothing);
    let Node(name) = node;
    let after = HEAD / BLOCK - 1;
    d.must(format!(
        "dd if=/dev/zero of={name} bs={BLOCK} seek=1 count={after} conv=notrunc,fsync"
    ))
}

fn clear_first_block_line(node: &Node) -> String {
    let Node(node) = node;
    format!("dd if=/dev/zero of={node} bs={BLOCK} count=1 conv=notrunc,fsync")
}

/// What the reads and the write need of the image from memory, each tool asked for by name, and its shell's
/// `pipefail`: asked before a partition is read in pieces and before anything is cleared. In a subshell, so a tool
/// that is not there ends the line and not the shell.
fn tools_line(p: &PartitionImage) -> String {
    let mut tools = vec![
        "dd",
        "fsync",
        "blockdev",
        "nc",
        "netstat",
        "tee",
        "wc",
        "head",
        "sha256sum",
        "mkfifo",
        "cat",
    ];
    if p.ext4_label().is_some() {
        tools.push("blkid");
    }
    let each: Vec<String> = tools
        .iter()
        .map(|t| format!("command -v {t} > /dev/null || {{ echo NO {t}; exit 1; }}; "))
        .collect();
    // and that `head` takes `-c` and `dd` the flags of the stream: found out here, not after the clearing
    format!(
        "( {}head -c 1 < /dev/null > /dev/null 2>&1 || {{ echo NO head with -c; exit 1; }}; dd if=/dev/null of=/dev/null bs=4096 count=0 conv=notrunc iflag=fullblock 2> /dev/null || {{ echo NO dd with iflag=fullblock; exit 1; }}; set -o pipefail )",
        each.concat()
    )
}

/// What follows the first MiB, streamed to its place: never staged, a root being larger than the writer's RAM.
fn stream_rest(
    d: &mut dyn Doer,
    w: &PartitionWrite,
    target: &Target,
    node: &Node,
) -> Result<(), String> {
    if target.rest() == 0 {
        return Ok(());
    }
    let Node(name) = node;
    let port = w.port;
    // `tee` counts what arrives through `wc` and hands it to `dd`, which writes it from the second MiB on. Only onto
    // a block device: where the node is none, `dd` would make a file in RAM that reads back equal.
    let start = format!(
        "( [ -b {name} ] || exit 1; dd if={PIPE} of={name} bs={HEAD} seek=1 conv=notrunc,fsync iflag=fullblock & d=$!; set -o pipefail; nc -l -p {port} | tee {PIPE} | wc -c > {COUNT}; a=$?; wait $d; echo $((a + $?)) > {STATUS} ) </dev/null > /dev/null 2> {ERRORS} &"
    );
    d.receive(Receiving {
        clear: format!("[ -b {name} ] && rm -f {PIPE} {STATUS} {COUNT} {ERRORS} && mkfifo {PIPE}"),
        start,
        file: target.file,
        part: Part {
            offset: target.image.head,
            length: target.rest(),
        },
        counted: true,
    })
}

/// The line that says whether the kernel log holds `text`, the text one quoted word.
fn ready_line(text: &str) -> Result<String, String> {
    Ok(format!("dmesg | grep -qF -- {}", install::word(text)?))
}

/// The line that says, of each block device of the declared partlabel: its node, whether that is a block device, its
/// size in 512-byte sectors (sysfs `size`), and how often it is in use: mounted (by its numbers or its name), held by
/// another device, a swap, or the file behind a loop device. Then how many there were. The words an answer starts
/// with are said in two halves, so the shell's echo of the line is not read as an answer.
fn lookup_line(p: &PartitionImage) -> String {
    let each = partlabel::each_line(
        "/sys/class/block",
        p.partlabel().as_str(),
        "c=$((c+1)); n=/dev/${d##*/}; [ -b $n ] && b=block || b=none; echo \"PART\"\"ITION $n $b $(cat $d/size) $(grep -c -e \" $(cat $d/dev) \" -e \" $n \" /proc/self/mountinfo) $(ls $d/holders | wc -l) $(grep -c \"^$n \" /proc/swaps) $(cat /sys/class/block/loop*/loop/backing_file 2>/dev/null | grep -cxF $n)\"",
    );
    format!("c=0; {each}; echo \"COUN\"\"TED $c\"")
}

/// Whether something listens on the port.
fn listening_line(port: u16) -> String {
    format!("netstat -tln | grep -q \":{port} \"")
}

const UPTIME: &str = "cut -d. -f1 /proc/uptime";

/// What was written is on the storage, and no copy of it is left in RAM for a read-back to be served from: `fsync` of
/// the node writes what is in the kernel's cache and has the storage write its own to the medium (a flush of the
/// drive's write cache, which `blockdev --flushbufs` does not send); `flushbufs` then drops the kernel's copy.
fn flush_line(node: &Node) -> String {
    let Node(node) = node;
    format!("fsync {node} && blockdev --flushbufs {node}")
}

/// The read-back a person types, where the run could not: one command, no pieces.
fn read_by_hand_line(node: &Node, length: u64) -> String {
    let Node(node) = node;
    format!("[ -b {node} ] && head -c {length} {node} 2> {ERRORS} | sha256sum")
}

/// A long read of a partition: its line, and the pieces of `PIECE_MIB` it says.
pub(crate) struct Pieced {
    line: String,
    pieces: u64,
}

/// `length` bytes of the partition from its MiB `from` on, to one sum, read in pieces of `PIECE_MIB`. Each piece read
/// is said on the shell's own output (descriptor 3, the sum's pipe taking the line's), the word in halves so the
/// shell's echo of the line is not one. A piece is counted in blocks, so each is read whole (`fullblock`): a short
/// read taken for a block would end the piece early. `ERRORS` holds the words of the last `dd`: one that fails ends
/// the pieces, says `UNREAD` and ends the line with status 1 (`pipefail`), so the sum of what was read before it is
/// not taken for the partition's. What `dd` reads past `length` is taken and dropped (`cat`): left unread, the pipe
/// would close under the last `dd` and fail it.
fn pieced_line(node: &Node, from: u64, length: u64) -> Pieced {
    let Node(node) = node;
    let pieces = pieces(length);
    let skip = match from {
        0 => format!("$((i*{PIECE_MIB}))"),
        from => format!("$((i*{PIECE_MIB}+{from}))"),
    };
    let line = format!(
        "[ -b {node} ] && ( set -o pipefail; {{ {{ i=0; while [ $i -lt {pieces} ]; do dd if={node} bs={HEAD} skip={skip} count={PIECE_MIB} iflag=fullblock 2> {ERRORS} || {{ echo \"UN\"\"READ\" >&3; exit 1; }}; echo \"PIE\"\"CE\" >&3; i=$((i+1)); done; }} | {{ head -c {length}; cat > /dev/null; }} | sha256sum; }} 3>&1 )"
    );
    Pieced { line, pieces }
}

/// The first MiB behind its first block.
fn read_body_line(node: &Node, length: u64) -> String {
    let Node(node) = node;
    let blocks = HEAD / BLOCK - 1;
    format!(
        "[ -b {node} ] && dd if={node} bs={BLOCK} skip=1 count={blocks} 2> {ERRORS} | head -c {length} | sha256sum"
    )
}

/// The staged first MiB but its first block.
fn write_head_line(node: &Node) -> String {
    let Node(node) = node;
    format!("dd if={STAGED} of={node} bs={BLOCK} skip=1 seek=1 conv=notrunc,fsync")
}

/// The first block of all: with it the partition reads as the image, without it as nothing.
fn write_first_block_line(node: &Node) -> String {
    let Node(node) = node;
    format!("dd if={STAGED} of={node} bs={BLOCK} count=1 conv=notrunc,fsync")
}

/// The writes of a plan as a dry run says them: of the partition `only` names, or of every one in order.
pub(crate) fn said(i: &Install, only: Option<&str>) -> Result<Vec<String>, String> {
    let (Some(w), Some(c)) = (&i.partition_write, &i.connection) else {
        return Ok(Vec::new());
    };
    let labels: Vec<&str> = match only {
        Some(label) => vec![label],
        None => w.partition.iter().map(|p| p.partlabel().as_str()).collect(),
    };
    let mut out = Vec::new();
    for label in labels {
        let (earlier, target) = partition_write::asked(partition_write::images(i, w)?, w, label)?;
        out.push(format!(
            "with --partition {label}: write {} to the partition named {label}, only when asked for by this name and only where those before it hold their images",
            target.partition.write()
        ));
        let mut said = Said {
            out: Vec::new(),
            address: &c.address,
            port: w.port,
            connect_wait: c.wait,
        };
        procedure(&mut said, w, c.wait, &earlier, &target)?;
        out.extend(said.out);
    }
    Ok(out)
}

/// The procedure written down, for a dry run: each line as the device would be told it, the node of each partition
/// shown by its partlabel in braces (it is read at the run), and what each answer must say.
pub(crate) struct Said<'a> {
    pub(crate) out: Vec<String>,
    /// The image from memory's address and the port images are sent to.
    pub(crate) address: &'a str,
    pub(crate) port: u16,
    pub(crate) connect_wait: u32,
}

impl Said<'_> {
    fn line(&mut self, line: &str) {
        self.out.push(format!("on the device: {line}"));
    }

    fn expects(&mut self, what: String) {
        self.out.push(format!("  which must say {what}"));
    }
}

impl Doer for Said<'_> {
    fn ready(&mut self, line: String) -> Result<(), String> {
        self.line(&line);
        self.expects(format!(
            "so, tried every second for {} s",
            self.connect_wait
        ));
        Ok(())
    }

    fn find(&mut self, p: &PartitionImage) -> Result<Node, String> {
        self.line(&lookup_line(p));
        self.expects(format!("one block device of {} bytes, in no use", p.size()));
        Ok(Node(format!("{{{}}}", p.partlabel())))
    }

    fn must(&mut self, line: String) -> Result<(), String> {
        self.line(&line);
        Ok(())
    }

    fn quick(&mut self, line: String) -> Result<(), String> {
        self.must(line)
    }

    fn status(&mut self, line: String) -> Result<i32, String> {
        self.line(&line);
        Ok(0)
    }

    fn discard(&mut self, line: String) -> Result<(), String> {
        self.line(&line);
        Ok(())
    }

    fn sum(&mut self, line: String, sha256: &str, of: &str) -> Result<(), String> {
        self.line(&line);
        self.expects(format!("sha256 {sha256} ({of})"));
        Ok(())
    }

    fn read_back(&mut self, read: Pieced, sha256: &str, of: &str) -> Result<(), NotShown> {
        self.sum(read.line, sha256, of).map_err(NotShown::Differs)
    }

    fn label(&mut self, node: &Node, label: &str) -> Result<(), String> {
        let Node(node) = node;
        self.line(&format!("blkid {node}"));
        self.expects(format!("one ext4 filesystem labelled {label:?}"));
        Ok(())
    }

    fn receive(&mut self, r: Receiving) -> Result<(), String> {
        let idle = listening_line(self.port);
        self.line(&idle);
        self.expects("that nothing listens there yet".into());
        self.line(&r.clear);
        self.line(&r.start);
        self.line(&idle);
        self.expects("that the receiver listens: only then is anything sent".into());
        self.out.push(format!(
            "send bytes {}..{} of {} to {}:{}",
            r.part.offset,
            r.part.offset + r.part.length,
            r.file,
            self.address,
            self.port
        ));
        self.line(&format!("cat {STATUS}"));
        self.expects("0".into());
        if r.counted {
            self.line(&format!("cat {COUNT}"));
            self.expects(format!("{} bytes arrived", r.part.length));
        }
        Ok(())
    }

    fn unchanged(&mut self, _target: &Target) -> Result<(), String> {
        Ok(())
    }

    fn room(&mut self, room: Room) -> Result<(), String> {
        self.line(UPTIME);
        self.expects(format!(
            "an uptime {} s short of the lease's hard limit ({} - {}), the lease being written",
            room.seconds(),
            room.read_backs.said(),
            room.read_backs.from()
        ));
        Ok(())
    }

    fn phase(&mut self) {}

    fn begin(&mut self) {
        self.out.push(
            "from here on the storage changes: no failure takes the device back or restarts it"
                .into(),
        );
    }

    fn doing(&mut self, _what: &'static str) {}

    fn reached(&mut self, _reached: Reached) {}

    fn answered(&self) -> bool {
        false
    }
}

/// The procedure run on the device.
pub(crate) struct Real<'a> {
    pub(crate) device: &'a mut dyn Device,
    pub(crate) write: &'a PartitionWrite,
    pub(crate) lease: &'a Keeper,
    pub(crate) limit: &'a Lease,
    pub(crate) connect_wait: u32,
    pub(crate) say: &'a mut dyn FnMut(&str),
    /// Whether anything that changes the storage was asked.
    pub(crate) began: bool,
    /// Until when the lines of this phase may take.
    pub(crate) until: Instant,
    /// The lines of this phase that took a second or more of it, and how long each.
    pub(crate) used: Vec<(String, u64)>,
    /// The uptime the device said before the write began, and when it said it.
    pub(crate) seen: Option<(u64, Instant)>,
    /// What the lines are doing, and since when.
    pub(crate) doing: (&'static str, Instant),
    pub(crate) reached: Reached,
    /// Whether the device answered the last line.
    pub(crate) answered: bool,
}

/// How long the lease may go without a write taken before the device is taken to be gone: the send's declared
/// `stall_wait`, and never less than the lease's own longest quiet.
fn gone_after(w: &PartitionWrite, lease: &Lease) -> Duration {
    Duration::from_secs(w.stall_wait.into()).max(Keeper::longest_quiet(lease.period))
}

/// Whether the uptime the device said before the write (`seen`) and the time since are past the lease's hard limit:
/// the device has restarted by then.
fn past_hard_limit(seen: Option<(u64, Instant)>, hard_limit: u32, now: Instant) -> bool {
    seen.is_some_and(|(uptime, at)| {
        let since = now.saturating_duration_since(at).as_secs();
        uptime.saturating_add(since) >= u64::from(hard_limit)
    })
}

/// Why the device is gone, where its lease says so: the lease's own connection writes beside every wait.
fn silent(lease: &Keeper, after: Duration) -> Option<String> {
    let silent = lease.silent_for();
    (silent > after).then(|| format!("its lease has not been taken for {} s", silent.as_secs()))
}

impl Real<'_> {
    /// The seconds left of the phase, at least one.
    fn left(&self) -> u32 {
        let left = self
            .until
            .saturating_duration_since(Instant::now())
            .as_secs();
        u32::try_from(left).unwrap_or(u32::MAX).max(1)
    }

    /// What a failure adds where the phone is gone: by name, how far in, and the sign.
    pub(crate) fn stopped(&self, label: &str) -> Option<String> {
        let why = silent(self.lease, gone_after(self.write, self.limit)).or_else(|| {
            self.device
                .lost()
                .then(|| "its shell's connection ended".to_string())
        })?;
        let (what, since) = self.doing;
        let limit = self.limit.hard_limit;
        let over = match past_hard_limit(self.seen, limit, Instant::now()) {
            true => format!(
                "; its lease holds no boot past {limit} s of uptime, and that time has passed"
            ),
            false => String::new(),
        };
        Some(format!(
            "the phone stopped answering {} s into the {what} of {label} ({why}{over})",
            since.elapsed().as_secs()
        ))
    }

    /// One line, waited on only while the phone is there.
    fn line(&mut self, line: &str, wait: u32) -> Result<install::Shell, String> {
        let (lease, after) = (self.lease, gone_after(self.write, self.limit));
        let said = self
            .device
            .shell_unless(line, wait, &mut || silent(lease, after));
        self.answered = said.is_ok();
        said
    }

    /// What the device's own tools said on standard error of the last receiver or read-back, as one line of at most
    /// `SAID` characters, or nothing where they said nothing or the device answers no more. Whether the failed line
    /// was answered stays as it was: this look is not that line.
    fn device_words(&mut self) -> String {
        let answered = self.answered;
        // the marks said in halves, so the shell's echo of the line is not read as the words
        let look = format!("echo \"ER\"\"R<\"; head -c 1000 {ERRORS}; echo \">ER\"\"R\"");
        let said = self.line(&look, LOOK_S);
        self.answered = answered;
        let Ok(said) = said else {
            return String::new();
        };
        let shown = said.shown();
        let words = shown
            .split_once("ERR<")
            .and_then(|(_, rest)| rest.split_once(">ERR"))
            .map_or(String::new(), |(words, _)| {
                words.split_whitespace().collect::<Vec<_>>().join(" ")
            });
        match words.is_empty() {
            true => words,
            false => format!(
                "; the device said: \"{}\"",
                words.chars().take(SAID).collect::<String>()
            ),
        }
    }

    /// What a line that was not answered failed with, naming `limit` only where that limit is what cut it: a shell
    /// that closed or a phone that left is not blamed on one.
    fn cut_by_limit(&self, why: String, limit: &str) -> String {
        match self.device.timed_out() {
            true => format!("{why} ({limit})"),
            false => why,
        }
    }

    fn short_look(&self, why: String) -> String {
        self.cut_by_limit(why, &format!("a short look's own limit: {LOOK_S} s"))
    }

    /// A short look that must end with status 0.
    fn held(&mut self, line: &str) -> Result<(), String> {
        let said = self
            .line(line, LOOK_S)
            .map_err(|why| self.short_look(why))?;
        ended_well(line, &said)
    }

    /// One line of the phase, held to what is left of its `wait`; a failure names that limit whole, and what used it.
    fn shared(&mut self, line: &str) -> Result<install::Shell, String> {
        let left = self.left();
        let started = Instant::now();
        let said = self.line(line, left);
        let said = said.map_err(|why| self.cut_by_limit(why, &self.had(left)));
        let took = started.elapsed().as_secs();
        if took > 0 {
            self.used.push((line.to_string(), took));
        }
        said
    }

    fn had(&self, left: u32) -> String {
        let wait = self.write.wait;
        let used: Vec<String> = self
            .used
            .iter()
            .map(|(line, seconds)| format!("`{line}` {seconds} s"))
            .collect();
        let before = match used.is_empty() {
            true => String::new(),
            false => format!("; used before it: {}", used.join(", ")),
        };
        format!(
            "it had {left} s, what was left of `[install.partition_write] wait` = {wait} s, which the lines of this stage share{before}"
        )
    }

    /// The sha256 a line said is the one `of` has.
    fn says_sum(
        &mut self,
        line: &str,
        said: &install::Shell,
        sha256: &str,
        of: &str,
    ) -> Result<(), String> {
        match install::digest_in(&said.shown()) {
            Some(there) if there == sha256 => Ok(()),
            Some(there) => Err(format!(
                "`{line}` says sha256 {there}, {of} has {sha256}{}",
                self.device_words()
            )),
            None => Err(format!(
                "`{line}` ended with status {} and said no sha256: {}{}",
                said.status,
                said.shown().trim(),
                self.device_words()
            )),
        }
    }

    fn listening(&mut self) -> Result<bool, String> {
        let said = self
            .device
            .shell(&listening_line(self.write.port), LOOK_S)
            .map_err(|why| self.short_look(why))?;
        Ok(said.status == 0)
    }

    /// The number a file of the device holds, asked every second until there is one, `until` passed or the phone is
    /// gone. A look that is not answered (a device busy writing) is asked again, like one that finds no number yet;
    /// each look has `LOOK_S`, so an answer some seconds late is heard and not asked for ever again.
    fn number_by(&mut self, path: &str, until: Instant) -> Option<u64> {
        loop {
            let number = self
                .line(&format!("cat {path}"), LOOK_S)
                .ok()
                .and_then(|said| said.shown().lines().find_map(|l| l.trim().parse().ok()));
            if number.is_some() || Instant::now() >= until || self.stopped("").is_some() {
                return number;
            }
            std::thread::sleep(Duration::from_secs(1));
        }
    }
}

impl Doer for Real<'_> {
    fn ready(&mut self, line: String) -> Result<(), String> {
        (self.say)("wait until the image from memory is ready");
        let until = Instant::now() + Duration::from_secs(self.connect_wait.into());
        while self
            .device
            .shell(&line, 10)
            .map_err(|why| self.cut_by_limit(why, "a look's own limit: 10 s"))?
            .status
            != 0
        {
            if Instant::now() >= until {
                return Err(format!(
                    "the image from memory was not ready: `{line}` did not hold within {} s (`[install.connection] wait`)",
                    self.connect_wait
                ));
            }
            std::thread::sleep(Duration::from_secs(1));
        }
        Ok(())
    }

    fn find(&mut self, p: &PartitionImage) -> Result<Node, String> {
        let said = self
            .device
            .shell(&lookup_line(p), LOOK_S)
            .map_err(|why| self.short_look(why))?;
        one_partition(p, &said.shown())
    }

    fn must(&mut self, line: String) -> Result<(), String> {
        let said = self.shared(&line)?;
        ended_well(&line, &said)
    }

    fn quick(&mut self, line: String) -> Result<(), String> {
        self.held(&line)
    }

    fn status(&mut self, line: String) -> Result<i32, String> {
        let said = self
            .line(&line, LOOK_S)
            .map_err(|why| self.short_look(why))?;
        Ok(said.status)
    }

    fn discard(&mut self, line: String) -> Result<(), String> {
        let said = self.shared(&line).map_err(|why| {
            format!("`{line}` was not answered and may still be discarding: {why}")
        })?;
        if said.status != 0 {
            (self.say)(&format!(
                "the partition could not be discarded (`{line}` ended with status {}: {}): its first and last MiB are cleared all the same",
                said.status,
                said.shown().trim()
            ));
        }
        Ok(())
    }

    fn sum(&mut self, line: String, sha256: &str, of: &str) -> Result<(), String> {
        let said = self.shared(&line)?;
        self.says_sum(&line, &said, sha256, of)
    }

    fn read_back(&mut self, read: Pieced, sha256: &str, of: &str) -> Result<(), NotShown> {
        let Pieced { line, pieces } = read;
        let (lease, after) = (self.lease, gone_after(self.write, self.limit));
        let still = self.write.read_stall_wait;
        let started = Instant::now();
        let mut far = HowFar::of(&format!("read-back of {of}"), pieces, started);
        let say = &mut self.say;
        let said =
            self.device
                .shell_moving(&line, still, &mut || silent(lease, after), &mut |done| {
                    if let Some(words) = far.heard(done, Instant::now()) {
                        say(&words);
                    }
                });
        self.answered = said.is_ok();
        self.until += started.elapsed();
        let said = said.map_err(|why| {
            NotShown::Unread(self.cut_by_limit(
                why,
                &format!(
                    "its limit: `[install.partition_write] read_stall_wait` = {still} s without a further piece of {PIECE_MIB} MiB, of {pieces}; a read-back has no total; it ran {} s",
                    started.elapsed().as_secs()
                ),
            ))
        })?;
        if said.shown().contains("UNREAD") {
            return Err(NotShown::Unread(format!(
                "`{line}` was not read whole: a `dd` failed{}",
                self.device_words()
            )));
        }
        // no word of it, and yet not whole: the loop or `sha256sum` killed leaves the sum of a part (`pipefail`)
        if said.status != 0 {
            return Err(NotShown::Unread(format!(
                "`{line}` was not read whole: it ended with status {}{}",
                said.status,
                self.device_words()
            )));
        }
        self.says_sum(&line, &said, sha256, of).map_err(|why| {
            match install::digest_in(&said.shown()) {
                Some(_) => NotShown::Differs(why),
                None => NotShown::Unread(why),
            }
        })
    }

    fn label(&mut self, node: &Node, label: &str) -> Result<(), String> {
        let Node(node) = node;
        let said = self.shared(&format!("blkid {node}"))?;
        let shown = said.shown();
        let about: Vec<&str> = shown
            .lines()
            .filter_map(|l| l.find(&format!("{node}: ")).map(|at| l[at..].trim()))
            .collect();
        match about[..] {
            [one]
                if one.contains(&format!("LABEL=\"{label}\"")) && one.contains("TYPE=\"ext4\"") =>
            {
                Ok(())
            }
            _ => Err(format!(
                "`blkid {node}` does not say one ext4 filesystem labelled {label:?}: {:?}",
                about
            )),
        }
    }

    fn receive(&mut self, r: Receiving) -> Result<(), String> {
        let port = self.write.port;
        if self.listening()? {
            return Err(format!(
                "something already listens on port {port} of the image from memory: nothing is sent to it"
            ));
        }
        self.held(&r.clear)?;
        self.held(&r.start)?;
        let until = Instant::now() + Duration::from_secs(self.connect_wait.into());
        while !self.listening()? {
            if Instant::now() >= until {
                return Err(format!(
                    "the receiver does not listen on port {port} after {} s (`[install.connection] wait`): nothing is sent",
                    self.connect_wait
                ));
            }
            std::thread::sleep(Duration::from_millis(200));
        }
        let limits = SendLimits {
            connect_s: self.connect_wait,
            stall_s: self.write.stall_wait,
            total_s: self.write.send_wait,
        };
        let (lease, after) = (self.lease, gone_after(self.write, self.limit));
        let sent = self
            .device
            .send_part(port, r.file, r.part, limits, &mut || silent(lease, after));
        // what follows a send - the receiver's end, and every line until the next send - shares one `wait`
        self.phase();
        let until = match sent {
            Ok(_) => self.until,
            Err(_) => {
                Instant::now()
                    + Duration::from_secs(AFTER_A_FAILED_SEND_S.min(self.write.wait.into()))
            }
        };
        let ended = self.number_by(STATUS, until);
        let send_failed = sent.err().map(|e| format!("the send ended: {e}"));
        let with_send = |why: String| match &send_failed {
            Some(f) => format!("{why} ({f})"),
            None => why,
        };
        // a look not answered in time is asked again, as the status's is: one slow answer fails no good write
        let short = r
            .counted
            .then(|| self.number_by(COUNT, until))
            .filter(|arrived| *arrived != Some(r.part.length))
            .map(|arrived| {
                let arrived = arrived.map_or("an unknown number".into(), |n| n.to_string());
                with_send(format!(
                    "short write: {arrived} of {} bytes arrived",
                    r.part.length
                ))
            });
        // a phone that left is not one whose receiver ran out of time, and nothing was counted of what arrived
        let unheard = (ended.is_none() && send_failed.is_none() && self.stopped("").is_some())
            .then(|| "the receiver's end was not heard".to_string());
        let failed = unheard
            .or(short)
            .or_else(|| send_failed.clone())
            .or_else(|| match ended {
                Some(0) => None,
                Some(status) => Some(format!("the receiver ended with status {status}")),
                None => Some(format!(
                    "the receiver did not end within {} s of the send's end (`[install.partition_write] wait`)",
                    self.write.wait
                )),
            });
        match failed {
            None => Ok(()),
            // the stream's receiver writes the partition: what its tools said is part of why it failed, and one that
            // has not ended may still write over what is put there now
            Some(why) if r.counted => {
                let still = if ended.is_none() {
                    ". The receiver has not ended and may still be writing the partition: end it before anything else is written there"
                } else {
                    ""
                };
                Err(format!("{why}{}{still}", self.device_words()))
            }
            Some(why) => Err(why),
        }
    }

    fn unchanged(&mut self, target: &Target) -> Result<(), String> {
        let now = image_set::digest::sha256(std::path::Path::new(target.file))?;
        if now != target.image.sha256 {
            return Err(format!(
                "{} was made again during the run: it is not the image the plan names",
                target.file
            ));
        }
        Ok(())
    }

    fn room(&mut self, room: Room) -> Result<(), String> {
        // one write of the lease that was not taken is followed by the next: waited for as long as a lease may be quiet
        let until = Instant::now() + Keeper::longest_quiet(self.limit.period);
        while let Err(why) = self.lease.holds() {
            if Instant::now() >= until {
                return Err(why);
            }
            std::thread::sleep(Duration::from_millis(500));
        }
        let uptime = uptime_of(self.device)
            .map_err(|why| format!("the image from memory did not say its uptime: {why}"))?;
        let limit = u64::from(self.limit.hard_limit);
        let seconds = room.seconds();
        if uptime.saturating_add(seconds.into()) > limit {
            return Err(format!(
                "the image from memory is {uptime} s up and its lease holds no boot past {limit} s: a write is given {seconds} s ({}), so it could restart under it; start the image from memory again",
                room.said()
            ));
        }
        self.seen = Some((uptime, Instant::now()));
        Ok(())
    }

    fn phase(&mut self) {
        self.until = Instant::now() + Duration::from_secs(self.write.wait.into());
        self.used.clear();
    }

    fn begin(&mut self) {
        self.began = true;
    }

    fn doing(&mut self, what: &'static str) {
        self.doing = (what, Instant::now());
    }

    fn reached(&mut self, reached: Reached) {
        self.reached = reached;
    }

    fn answered(&self) -> bool {
        self.answered
    }
}

fn ended_well(line: &str, said: &install::Shell) -> Result<(), String> {
    match said.status {
        0 => Ok(()),
        status => Err(format!(
            "`{line}` ended with status {status}: {}",
            said.shown().trim()
        )),
    }
}

/// The seconds the device has been up, as it says now; or why it did not say them.
fn uptime_of(d: &mut dyn Device) -> Result<u64, String> {
    let said = d.shell(UPTIME, LOOK_S).map_err(|why| match d.timed_out() {
        true => format!("{why} (a short look's own limit: {LOOK_S} s)"),
        false => why,
    })?;
    said.shown()
        .lines()
        .find_map(|l| l.trim().parse().ok())
        .ok_or_else(|| format!("`{UPTIME}` said no number: {:?}", said.shown().trim()))
}

/// The one partition a lookup's answer names: exactly one, as many as the device counted, a block device of the
/// declared size, in no use.
fn one_partition(p: &PartitionImage, answer: &str) -> Result<Node, String> {
    let label = p.partlabel();
    // an answer's line may follow a prompt on it: it is found anywhere in a line
    let found: Vec<&str> = answer
        .lines()
        .filter_map(|l| l.find("PARTITION ").map(|at| l[at + 10..].trim()))
        .collect();
    let counted: Option<usize> = answer.lines().find_map(|l| {
        l.find("COUNTED ")
            .and_then(|at| l[at + 8..].trim().parse().ok())
    });
    let Some(counted) = counted else {
        return Err(format!(
            "the device did not say how many partitions are named {label}: {answer:?}"
        ));
    };
    if counted == 0 {
        return Err(format!("no partition is named {label}"));
    }
    if counted > 1 {
        let nodes: Vec<&str> = found
            .iter()
            .filter_map(|l| l.split_whitespace().next())
            .collect();
        return Err(format!(
            "{counted} partitions are named {label} ({}): a write goes to one only",
            nodes.join(" ")
        ));
    }
    let not_read =
        || format!("what the device said of the partition named {label} is not read: {answer:?}");
    let [one] = found[..] else {
        return Err(not_read());
    };
    let words: Vec<&str> = one.split_whitespace().collect();
    let [node, kind, sectors, mounts, holders, swaps, loops] = words[..] else {
        return Err(not_read());
    };
    let named = node
        .strip_prefix("/dev/")
        .is_some_and(|name| !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric()));
    if !named {
        return Err(format!("{node:?} is not a device node's name"));
    }
    if kind != "block" {
        return Err(format!(
            "the partition named {label}: {node} is no block device"
        ));
    }
    let number = |word: &str| word.parse::<u64>().map_err(|_| not_read());
    let bytes = number(sectors)?.saturating_mul(512);
    if bytes != p.size() {
        return Err(format!(
            "the partition named {label} ({node}) holds {bytes} bytes, the plan says {}",
            p.size()
        ));
    }
    for (count, how) in [
        (mounts, "mounted"),
        (holders, "held by another device"),
        (swaps, "a swap"),
        (loops, "behind a loop device"),
    ] {
        if number(count)? != 0 {
            return Err(format!(
                "the partition named {label} ({node}) is {how}: what uses it would write over the image"
            ));
        }
    }
    Ok(Node(node.to_string()))
}

/// The device after a write that failed: its lease is still written and, unless it left (`gone`: it stopped
/// answering, and where it is is not known), it stays in the image from memory, where the partition can still be
/// repaired. The run's shell may be busy with the line that failed, or gone, while the device
/// and the lease's own connection are fine: what ends the hold is the lease's hard limit, or a lease that has not
/// been taken for its reach (the device has restarted by itself then, whatever a shell says). `seen` is the uptime
/// the device said before the write and when: where it says none now, that and the time since stand for it. A run
/// that is stopped ends the hold too, and the device restarts within the reach. Returns how the hold ended.
pub(crate) fn hold(
    lease: &Lease,
    keeper: &Keeper,
    d: &mut dyn Device,
    seen: (u64, Instant),
    gone: bool,
    say: &mut dyn FnMut(&str),
) -> String {
    let (limit, reach) = (u64::from(lease.hard_limit), u64::from(lease.reach));
    let there = match gone {
        false => "the device stays in the image from memory and its lease is still written - repair the partition from a shell of your own, or restart the device",
        true => "whether the device is still in the image from memory is not known (it stopped answering); its lease is still written, so one still there can be repaired from a shell of your own, or restarted",
    };
    say(&format!(
        "holding: {there}. This run ends at the lease's hard limit of {limit} s of uptime, or once the lease has not been taken for {reach} s; stopping image-install ends the lease, and the image restarts within {reach} s"
    ));
    let mut said_at: Option<Instant> = None;
    loop {
        let uptime = uptime_of(d).unwrap_or_else(|_| seen.0 + seen.1.elapsed().as_secs());
        let left = limit.saturating_sub(uptime.saturating_add(reach));
        if left == 0 {
            return format!(
                "the hold ended at the lease's hard limit ({uptime} s up of {limit} s): the image restarts by itself within {reach} s"
            );
        }
        let silent = keeper.silent_for();
        if silent > Duration::from_secs(reach) {
            return format!(
                "the hold ended: the lease has not been taken for {} s: the device has restarted by itself, or is out of reach",
                silent.as_secs()
            );
        }
        if said_at.is_none_or(|at| at.elapsed() >= Duration::from_secs(60)) {
            say(&format!(
                "holding: {left} s left before the lease's hard limit"
            ));
            said_at = Some(Instant::now());
        }
        std::thread::sleep(Duration::from_secs(lease.period.into()));
    }
}

#[cfg(test)]
mod tests {
    use super::{past_hard_limit, Reached, Real, Room};
    use crate::install::{self, Device, WayBack};
    use crate::lease::{Keeper, Lease};
    use crate::partition_write::{ImageRead, PartitionImage, PartitionWrite, Target};
    use std::time::{Duration, Instant};

    /// surya's waits, as its `[install.partition_write]` declares them.
    fn surya_write() -> PartitionWrite {
        toml::from_str(
            "allow = []\nport = 9001\nsend_wait = 300\nstall_wait = 60\nwait = 300\nway_back_files = []\npartition = []\n[writer]\nfile = \"writer.img\"\nsha256 = \"0000000000000000000000000000000000000000000000000000000000000000\"\nlease = \"writer\"\n",
        )
        .unwrap()
    }

    /// A root of 3 GiB is 384 pieces over its two read-backs: with surya's 1485 s of line limits and its lease's 4500,
    /// refused at the 11 s a piece of a phone nobody has measured, and held at the 2 s its facts are to declare.
    #[test]
    fn three_gib_fit_surya_s_lease_only_at_a_declared_read_back_time() {
        let partition: PartitionImage =
            toml::from_str("write = \"rootfs\"\npartlabel = \"userdata\"\nsize = 4294967296\n")
                .unwrap();
        let target = Target {
            partition: &partition,
            file: "root.img",
            image: ImageRead {
                length: 3 << 30,
                head: 1 << 20,
                head_sha256: String::new(),
                body_sha256: String::new(),
                rest_sha256: String::new(),
                sha256: String::new(),
            },
        };
        let given = |declared| {
            let mut write = surya_write();
            write.read_back_piece_ms = declared;
            Room::of(&write, 60, &target).seconds()
        };
        assert_eq!(given(None), 5709);
        assert_eq!(given(Some(2000)), 2253);
    }

    /// A phone whose shell's connection ended: nothing else is asked of it.
    struct Left;

    impl Device for Left {
        fn boot(&mut self, _: &str) -> Result<(), String> {
            unreachable!("nothing is asked of a phone that left")
        }
        fn connect(&mut self, _: u32) -> Result<(), String> {
            unreachable!("nothing is asked of a phone that left")
        }
        fn shell(&mut self, _: &str, _: u32) -> Result<install::Shell, String> {
            unreachable!("nothing is asked of a phone that left")
        }
        fn send(&mut self, _: u16, _: &str, _: u32) -> Result<u64, String> {
            unreachable!("nothing is asked of a phone that left")
        }
        fn way_back(&mut self, _: &WayBack) -> Result<(), String> {
            unreachable!("nothing is asked of a phone that left")
        }
        fn back_on(&mut self, _: &[String], _: u32) -> Result<(), String> {
            unreachable!("nothing is asked of a phone that left")
        }
        fn lost(&self) -> bool {
            true
        }
    }

    /// What a run says of a phone that left 2 s after it said it was `uptime` s up, under a lease that holds no boot
    /// past 4500.
    fn said_of_a_phone_up(uptime: u64) -> String {
        let write: PartitionWrite = toml::from_str(
            "allow = []\nport = 9001\nsend_wait = 1\nstall_wait = 1\nwait = 1\nway_back_files = []\npartition = []\n[writer]\nfile = \"writer.img\"\nsha256 = \"0000000000000000000000000000000000000000000000000000000000000000\"\nlease = \"writer\"\n",
        )
        .unwrap();
        let limit = Lease {
            path: "/run/lab/lease".into(),
            reach: 115,
            period: 10,
            hard_limit: 4500,
        };
        let mut phone = Left;
        let lease = Keeper::of(None, &mut phone).unwrap();
        let real = Real {
            device: &mut phone,
            write: &write,
            lease: &lease,
            limit: &limit,
            connect_wait: 1,
            say: &mut |_| {},
            began: true,
            until: Instant::now(),
            used: Vec::new(),
            seen: Some((uptime, Instant::now() - Duration::from_secs(2))),
            doing: ("send", Instant::now()),
            reached: Reached::Nothing,
            answered: false,
        };
        real.stopped("userdata").expect("it left")
    }

    #[test]
    fn a_phone_that_left_is_said_past_its_lease_s_hard_limit_once_that_time_has_passed() {
        const PASSED: &str =
            "its lease holds no boot past 4500 s of uptime, and that time has passed";
        assert!(said_of_a_phone_up(4499).contains(PASSED));
        assert!(!said_of_a_phone_up(4000).contains(PASSED));
    }

    #[test]
    fn the_hard_limit_is_past_once_the_uptime_and_the_time_since_reach_it() {
        let at = Instant::now();
        let later = |s| at + Duration::from_secs(s);
        assert!(!past_hard_limit(None, 4500, later(9000)));
        assert!(!past_hard_limit(Some((4000, at)), 4500, later(499)));
        assert!(past_hard_limit(Some((4000, at)), 4500, later(500)));
    }
}
