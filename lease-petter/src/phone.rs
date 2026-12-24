//! The petter's hands on the phone: its watchdog, the lease's places and the root it enters. What a restart needs
//! is the way back (way_back.rs), held from the start. Nothing here may block or end the process before the restart
//! is tried: no read without a bound.

use crate::klog::{Guarding, Stated};
use crate::way_back::{write_only, WayBack};
use crate::{watchdog, Guard};
use std::ffi::CString;
use std::fs::{File, OpenOptions};
use std::io::{Read, Write};
use std::os::fd::{AsRawFd, FromRawFd, RawFd};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

pub struct Phone {
    watchdog_at: PathBuf,
    /// The driver sysfs must name for the watchdog before it is opened.
    driver: String,
    sys: PathBuf,
    watchdog: Option<File>,
    /// The watchdog last found, as said: not said again while it stays so.
    found: Option<String>,
    /// What guards the boot, and when its line was last written.
    state: Option<Guarding>,
    stated: Stated,
    way_back: WayBack,
}

impl Phone {
    /// Open the watchdog (only one of the asked driver). One that is not opened is said and done without: the
    /// deadline still runs, and the restart is still tried by the way back.
    pub fn open(watchdog_at: PathBuf, driver: String, sys: PathBuf, way_back: WayBack) -> Phone {
        let mut phone = Phone {
            watchdog_at,
            driver,
            sys,
            watchdog: None,
            found: None,
            state: None,
            stated: Stated::default(),
            way_back,
        };
        phone.take_watchdog();
        phone
    }

    /// Open the watchdog, only when sysfs names the asked driver for it (watchdog::open_asked). Which it is, is
    /// said before the open; then the state's line: GUARDED, or UNGUARDED with why nothing is held.
    fn take_watchdog(&mut self) {
        let (found, way_back) = (&mut self.found, &self.way_back);
        let taken = watchdog::open_asked(
            &self.sys,
            &self.watchdog_at,
            &self.driver,
            |line| {
                if found.as_deref() != Some(line) {
                    way_back.say(format_args!("{line}"));
                    *found = Some(line.to_string());
                }
            },
            write_only,
        );
        self.state = Some(match taken {
            Ok((file, named)) => {
                self.watchdog = Some(file);
                let device = self.watchdog_at.display().to_string();
                self.say(&format!("holding the watchdog {device}"));
                Guarding::Guarded {
                    device,
                    driver: named.driver,
                    node: named.node,
                }
            }
            Err(why) => Guarding::Unguarded { why },
        });
        self.tell();
    }

    /// One line on the kernel log.
    pub fn say(&mut self, line: &str) {
        self.way_back.say(format_args!("{line}"));
    }

    /// Whether a watchdog guards the boot now. One not held yet (not there, of another driver so far, or another
    /// process still has it) is asked for again first, and checked again before it is opened. The line of the
    /// state is written when it is due.
    pub fn guard(&mut self) -> Guard {
        if self.watchdog.is_none() {
            self.take_watchdog();
        } else {
            self.tell();
        }
        match self.watchdog {
            Some(_) => Guard::Held,
            None => Guard::Unguarded,
        }
    }

    /// The GUARDED or UNGUARDED line, at a change of the state and once a minute of uptime while it stays.
    fn tell(&mut self) {
        let Some(state) = &self.state else {
            return;
        };
        // with no clock the petter falls back at this beat: a change is still said
        if let Some(line) = self.stated.due(state, self.uptime_s().unwrap_or(0)) {
            self.say(&line);
        }
    }

    /// Pet the watchdog held, if one is: any write is a pet (Documentation/watchdog/watchdog-api.rst); never the
    /// letter V, which would disarm it.
    pub fn pet(&mut self) {
        if let Some(watchdog) = &mut self.watchdog {
            let _ = watchdog.write_all(b"\n");
        }
    }

    /// Whole seconds since boot, suspend counted: the clock /proc/uptime shows, read without /proc. None when
    /// the kernel does not give it.
    pub fn uptime_s(&self) -> Option<u64> {
        let mut t = libc::timespec {
            tv_sec: 0,
            tv_nsec: 0,
        };
        // SAFETY: clock_gettime writes one timespec through a valid pointer.
        let rc = unsafe { libc::clock_gettime(libc::CLOCK_BOOTTIME, &mut t) };
        if rc == 0 {
            u64::try_from(t.tv_sec).ok()
        } else {
            None
        }
    }

    /// Restart the phone by the way back. Returning means it was not restarted: the caller ends, the watchdog is
    /// no longer petted and bites.
    pub fn fall_back(&self) {
        self.way_back.restart();
    }
}

/// Whether the petter still stands in the ramdisk or has entered the pushed root.
pub enum Standing {
    Ramdisk { root: PathBuf },
    Root,
}

impl Standing {
    /// Enter the root as soon as it is mounted: chroot into it, so that after switch_root moves it to `/` the
    /// lease is read where the root's own shell writes it. The install mounts the root long before it enters it
    /// (the push and the unpack lie between), so a beat's delay is enough; a petter that did miss it stays in
    /// the ramdisk, takes no lease of the root and falls back at the window's end by its held handles. The
    /// entered root is held by this process until the restart: the mount cannot be taken away under it.
    pub fn entered_once_mounted(self) -> Result<Standing, (Standing, std::io::Error)> {
        let Standing::Ramdisk { root } = self else {
            return Ok(self);
        };
        if !is_a_mount(&root) {
            return Ok(Standing::Ramdisk { root });
        }
        // the folder first, the root last: when the second fails nothing has changed but where relative paths start
        match std::env::set_current_dir(&root).and_then(|()| std::os::unix::fs::chroot(".")) {
            Ok(()) => Ok(Standing::Root),
            Err(e) => Err((Standing::Ramdisk { root }, e)),
        }
    }
}

fn is_a_mount(folder: &Path) -> bool {
    match (
        std::fs::metadata(folder),
        std::fs::metadata(folder.join("..")),
    ) {
        (Ok(inside), Ok(above)) => inside.is_dir() && inside.dev() != above.dev(),
        _ => false,
    }
}

/// The furthest a lease's text is read: a deadline has at most 20 digits.
const LEASE_READ: u64 = 32;

/// The lease's two places. The host writes one path with whatever shell it has: over telnet that is the
/// ramdisk's file, over ssh the root's. The petter enters the root while the install still talks to the
/// ramdisk, so it keeps the ramdisk's folder by a handle and reads both until the ramdisk is gone.
pub struct LeaseFiles {
    path: PathBuf,
    ramdisk_folder: Option<File>,
    /// that a place holds something else than a file has been said
    told: bool,
}

/// What is at a lease's place is no regular file: it is not opened.
struct NotAFile;

impl LeaseFiles {
    /// Make the lease's folder and keep it: called once, in the ramdisk, before anything is entered. Only a folder
    /// is opened (O_DIRECTORY refuses anything else before a driver is asked).
    pub fn at(path: PathBuf) -> LeaseFiles {
        let ramdisk_folder = path.parent().and_then(|folder| {
            std::fs::create_dir_all(folder).ok()?;
            OpenOptions::new()
                .read(true)
                .custom_flags(libc::O_DIRECTORY)
                .open(folder)
                .ok()
        });
        LeaseFiles {
            path,
            ramdisk_folder,
            told: false,
        }
    }

    /// What each place says now, the ramdisk's first; none where it cannot be read. With them, the first time a
    /// place holds something that is no regular file, the line that says so.
    pub fn texts(&mut self) -> ([Option<String>; 2], Option<String>) {
        let ramdisk = self.ramdisk_folder.as_ref().and_then(|folder| {
            lease_text(folder.as_raw_fd(), Path::new(self.path.file_name()?)).transpose()
        });
        let here = lease_text(libc::AT_FDCWD, &self.path).transpose();
        let mut not_a_file = false;
        let texts = [ramdisk, here].map(|found| {
            found.and_then(|found| {
                not_a_file |= found.is_err();
                found.ok()
            })
        });
        let line = (not_a_file && !self.told).then(|| {
            format!(
                "no lease at {}: it is no regular file, and it is not opened",
                self.path.display()
            )
        });
        self.told |= not_a_file;
        (texts, line)
    }
}

/// The text of the lease at `path` from `folder` (AT_FDCWD: from where the petter stands), only when it is a
/// regular file. Opening a watchdog's node arms it, even to read, so the kind is asked first, by a stat that opens
/// nothing, and a link is not followed. None: nothing to read there.
fn lease_text(folder: RawFd, path: &Path) -> Result<Option<String>, NotAFile> {
    let Ok(path) = CString::new(path.as_os_str().as_bytes()) else {
        return Ok(None);
    };
    let mut stat = std::mem::MaybeUninit::<libc::stat>::uninit();
    // SAFETY: fstatat reads a valid C string and writes one stat through a valid pointer.
    let found = unsafe {
        libc::fstatat(
            folder,
            path.as_ptr(),
            stat.as_mut_ptr(),
            libc::AT_SYMLINK_NOFOLLOW,
        )
    };
    if found != 0 {
        return Ok(None);
    }
    // SAFETY: fstatat returned 0, so it filled the stat.
    if unsafe { stat.assume_init() }.st_mode & libc::S_IFMT != libc::S_IFREG {
        return Err(NotAFile);
    }
    // SAFETY: openat reads a valid C string and returns a new descriptor or -1.
    let fd = unsafe {
        libc::openat(
            folder,
            path.as_ptr(),
            libc::O_RDONLY | libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_NOCTTY | libc::O_CLOEXEC,
        )
    };
    // SAFETY: a descriptor openat just returned is owned by no one else.
    let file = (fd >= 0).then(|| unsafe { File::from_raw_fd(fd) });
    Ok(file.and_then(bounded))
}

fn bounded(file: File) -> Option<String> {
    let mut text = Vec::new();
    file.take(LEASE_READ).read_to_end(&mut text).ok()?;
    Some(String::from_utf8_lossy(&text).into_owned())
}
