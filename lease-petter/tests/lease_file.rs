//! The lease is read only from a regular file. Opening a watchdog's node arms it, even to read, so what `--lease`
//! names is asked its kind first, and anything else is never opened: it is no lease, said once. No test can make a
//! watchdog's node; a FIFO and a character device stand in, and an open of the FIFO is seen by inotify.

use lpoco_lease_petter::phone::LeaseFiles;
use std::ffi::CString;
use std::fs;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};

fn folder(name: &str) -> PathBuf {
    let at = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("lease-petter-lease-{name}"));
    let _ = fs::remove_dir_all(&at);
    fs::create_dir_all(&at).unwrap();
    at
}

fn c(path: &Path) -> CString {
    CString::new(path.as_os_str().as_bytes()).unwrap()
}

fn fifo(at: &Path) {
    // SAFETY: mkfifo reads a valid C string.
    assert_eq!(unsafe { libc::mkfifo(c(at).as_ptr(), 0o600) }, 0);
}

/// The opens of one file from here on, as inotify counts them.
struct Opens(i32);

impl Opens {
    fn of(at: &Path) -> Opens {
        // SAFETY: inotify_init1 takes flags; inotify_add_watch reads a valid C string.
        unsafe {
            let queue = libc::inotify_init1(libc::IN_NONBLOCK);
            assert!(queue >= 0);
            assert!(libc::inotify_add_watch(queue, c(at).as_ptr(), libc::IN_OPEN) >= 0);
            Opens(queue)
        }
    }

    fn seen(&self) -> bool {
        let mut events = [0u8; 512];
        // SAFETY: read writes at most the buffer's length into it.
        unsafe { libc::read(self.0, events.as_mut_ptr().cast(), events.len()) > 0 }
    }
}

impl Drop for Opens {
    fn drop(&mut self) {
        // SAFETY: the descriptor is this value's own.
        unsafe { libc::close(self.0) };
    }
}

#[test]
fn a_regular_file_is_read() {
    let at = folder("regular").join("lease");
    fs::write(&at, "450\n").unwrap();
    let mut lease = LeaseFiles::at(at.clone());
    let opens = Opens::of(&at);
    let texts = lease.texts();
    assert_eq!(texts, ([Some("450\n".into()), Some("450\n".into())], None));
    assert!(opens.seen(), "the observation itself sees an open");
}

#[test]
fn a_fifo_is_never_opened_and_is_said_once() {
    let at = folder("fifo").join("lease");
    fifo(&at);
    let mut lease = LeaseFiles::at(at.clone());
    let opens = Opens::of(&at);
    let said = format!(
        "no lease at {}: it is no regular file, and it is not opened",
        at.display()
    );
    assert_eq!(lease.texts(), ([None, None], Some(said)));
    assert_eq!(lease.texts(), ([None, None], None));
    assert!(!opens.seen(), "the FIFO was opened");
}

#[test]
fn a_link_to_something_else_is_not_followed() {
    let at = folder("link");
    fifo(&at.join("node"));
    symlink("node", at.join("lease")).unwrap();
    let mut lease = LeaseFiles::at(at.join("lease"));
    let opens = Opens::of(&at.join("node"));
    assert_eq!(lease.texts().0, [None, None]);
    assert!(!opens.seen(), "the link's target was opened");
}

#[test]
fn a_device_or_a_folder_is_no_lease_and_nothing_there_is_none() {
    let at = folder("others");
    fs::create_dir(at.join("lease")).unwrap();
    for path in [PathBuf::from("/dev/null"), at.join("lease")] {
        let (texts, said) = LeaseFiles::at(path).texts();
        assert_eq!(texts, [None, None]);
        assert!(said.is_some_and(|line| line.contains("no regular file")));
    }
    assert_eq!(
        LeaseFiles::at(at.join("none")).texts(),
        ([None, None], None)
    );
}
