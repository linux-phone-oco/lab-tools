//! What the first 2 KiB of a partition say: the ext superblock at byte 1024, judged. The offsets and bits: linux
//! fs/ext4/ext4.h, `struct ext4_super_block`; the checksum: fs/ext4/super.c, `ext4_superblock_csum` (crc32c from
//! all ones, not inverted at the end, over everything before `s_checksum`).

/// The bytes a judgement reads.
pub const HEAD: usize = AT + 1024;
const AT: usize = 1024;

const BLOCKS_COUNT_LO: usize = 0x4;
const LOG_BLOCK_SIZE: usize = 0x18;
const MAGIC: usize = 0x38;
const STATE: usize = 0x3a;
const STATE_ERRORS: u16 = 0x2;
const FEATURE_INCOMPAT: usize = 0x60;
const INCOMPAT_RECOVER: u32 = 0x4;
const INCOMPAT_JOURNAL_DEV: u32 = 0x8;
const INCOMPAT_64BIT: u32 = 0x80;
const FEATURE_RO_COMPAT: usize = 0x64;
const RO_COMPAT_METADATA_CSUM: u32 = 0x400;
const VOLUME_NAME: std::ops::Range<usize> = 0x78..0x88;
const BLOCKS_COUNT_HI: usize = 0x150;
const CHECKSUM: usize = 0x3fc;

/// What the head of a partition is, to one who looks for a root of this label.
#[derive(Debug, PartialEq, Eq)]
pub enum Judged {
    /// a whole filesystem of our label
    Whole,
    NoFilesystem,
    /// the journal of another filesystem, which carries a label too
    JournalDevice,
    OtherLabel(String),
    /// our label, and somebody wrote to it: the journal holds what the filesystem does not
    NeedsRecovery,
    /// our label, and the kernel marked errors in it
    ErrorsFound,
    /// it says it is larger than its partition
    LargerThanPartition,
    BadChecksum,
}

/// An error: the head could not be judged (a label that is not text).
pub fn judge(head: &[u8; HEAD], label: &str, partition_bytes: u64) -> Result<Judged, String> {
    let superblock = &head[AT..];
    if le16(superblock, MAGIC) != 0xef53 {
        return Ok(Judged::NoFilesystem);
    }
    let incompat = le32(superblock, FEATURE_INCOMPAT);
    if incompat & INCOMPAT_JOURNAL_DEV != 0 {
        return Ok(Judged::JournalDevice);
    }
    let name: Vec<u8> = superblock[VOLUME_NAME]
        .iter()
        .copied()
        .take_while(|b| *b != 0)
        .collect();
    let name =
        String::from_utf8(name).map_err(|e| format!("the volume label is not UTF-8: {e}"))?;
    if name != label {
        return Ok(Judged::OtherLabel(name));
    }
    if incompat & INCOMPAT_RECOVER != 0 {
        return Ok(Judged::NeedsRecovery);
    }
    if le16(superblock, STATE) & STATE_ERRORS != 0 {
        return Ok(Judged::ErrorsFound);
    }
    if bytes_of(superblock, incompat).is_none_or(|bytes| bytes > partition_bytes) {
        return Ok(Judged::LargerThanPartition);
    }
    let summed = le32(superblock, FEATURE_RO_COMPAT) & RO_COMPAT_METADATA_CSUM != 0;
    if summed && crc32c(&superblock[..CHECKSUM]) != le32(superblock, CHECKSUM) {
        return Ok(Judged::BadChecksum);
    }
    Ok(Judged::Whole)
}

/// The kernel refuses blocks past 64 KiB: `s_log_block_size` above 6 (fs/ext4/super.c).
const LARGEST_LOG: u32 = 6;

/// The filesystem's size as its superblock says it; none where it says no size a filesystem can have.
fn bytes_of(superblock: &[u8], incompat: u32) -> Option<u64> {
    let mut blocks = u64::from(le32(superblock, BLOCKS_COUNT_LO));
    if incompat & INCOMPAT_64BIT != 0 {
        blocks |= u64::from(le32(superblock, BLOCKS_COUNT_HI)) << 32;
    }
    let log = le32(superblock, LOG_BLOCK_SIZE);
    if log > LARGEST_LOG || blocks == 0 {
        return None;
    }
    blocks.checked_mul(1024 << log)
}

fn crc32c(bytes: &[u8]) -> u32 {
    bytes.iter().fold(!0, |crc, byte| {
        (0..8).fold(crc ^ u32::from(*byte), |crc, _| {
            (crc >> 1) ^ (0x82f6_3b78 & 0u32.wrapping_sub(crc & 1))
        })
    })
}

fn le16(bytes: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([bytes[at], bytes[at + 1]])
}

fn le32(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
}
