//! A partition's node, and what is asked of the kernel about it: behind a seam, so that the order - read-only
//! first, then the read - and each refusal are tested without a block device.

use std::fs::File;
use std::io::{self, Read};
use std::os::fd::AsRawFd;
use std::os::linux::fs::MetadataExt;
use std::os::unix::fs::FileTypeExt;
use std::path::Path;

/// linux include/uapi/linux/fs.h: `_IO(0x12, 93)` and `_IO(0x12, 94)`.
const BLKROSET: u32 = 0x125d;
const BLKROGET: u32 = 0x125e;

/// Opens nodes, for reading only.
pub trait Nodes {
    fn open(&self, node: &Path) -> io::Result<Box<dyn Node>>;
}

/// One open node.
pub trait Node {
    /// Its device number, major and minor; only a block device has one.
    fn number(&self) -> io::Result<(u32, u32)>;
    /// `blockdev --setro`, and asked back.
    fn set_read_only(&mut self) -> io::Result<()>;
    /// Its first bytes.
    fn head(&mut self, into: &mut [u8]) -> io::Result<()>;
}

/// The kernel's nodes.
pub struct BlockNodes;

impl Nodes for BlockNodes {
    fn open(&self, node: &Path) -> io::Result<Box<dyn Node>> {
        Ok(Box::new(Block(File::open(node)?)))
    }
}

struct Block(File);

impl Node for Block {
    fn number(&self) -> io::Result<(u32, u32)> {
        let found = self.0.metadata()?;
        if !found.file_type().is_block_device() {
            return Err(io::Error::other("it is no block device"));
        }
        let number = found.st_rdev();
        Ok((libc::major(number), libc::minor(number)))
    }

    /// A node that stays writable is not read.
    fn set_read_only(&mut self) -> io::Result<()> {
        let one: libc::c_int = 1;
        let mut now: libc::c_int = 0;
        // SAFETY: both ioctls take a pointer to one int, which lives over the call, on an open descriptor.
        let done = unsafe {
            libc::ioctl(self.0.as_raw_fd(), BLKROSET as _, &one) == 0
                && libc::ioctl(self.0.as_raw_fd(), BLKROGET as _, &mut now) == 0
        };
        if !done {
            return Err(io::Error::last_os_error());
        }
        if now != 1 {
            return Err(io::Error::other("the node did not become read-only"));
        }
        Ok(())
    }

    fn head(&mut self, into: &mut [u8]) -> io::Result<()> {
        self.0.read_exact(into)
    }
}
