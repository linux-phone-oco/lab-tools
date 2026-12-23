//! Which watchdog a --watchdog device is, asked of sysfs before it is opened: a phone may have more than one (a
//! SoC's and a PMIC's), which is watchdog0 differs between kernels, and opening one arms it, which cannot be
//! undone. So a watchdog is opened only when sysfs names the asked driver for it ([`open_asked`]).
//!
//! What an open reaches is the node's device number, so the node is found by it, not by its name: the class device
//! /sys/class/watchdog/watchdogN whose `dev` says that number, or watchdog0 for the legacy misc device's
//! (/sys/class/misc/watchdog, linux drivers/watchdog/watchdog_dev.c). The driver is the one bound to the
//! watchdog's parent device (the last name of its device/driver link), never the free-text identity: identity is
//! there only with CONFIG_WATCHDOG_SYSFS, so it is printed when it happens to be there and nothing depends on it.
//! Nothing here opens a watchdog's device: the node is held by an O_PATH handle, which asks no driver, and each
//! sysfs file is read up to a bound.

use std::fmt;
use std::fs::{File, OpenOptions};
use std::io::{self, Read};
use std::os::fd::AsRawFd;
use std::os::unix::fs::{FileTypeExt, MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

/// Where sysfs is mounted on a phone.
pub const SYS: &str = "/sys";

/// The furthest a sysfs file is read: the longest asked here is the identity, 32 bytes in struct watchdog_info.
const SYSFS_READ: u64 = 64;

/// What sysfs says of one watchdog; none of a part it does not give.
#[derive(Debug)]
struct Watchdog {
    node: String,
    driver: Option<String>,
    device: Option<String>,
    identity: Option<String>,
}

impl fmt::Display for Watchdog {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let known = |part: &Option<String>| part.as_deref().unwrap_or("not known").to_string();
        write!(
            f,
            "{}, driver {}, device {}, identity {}",
            self.node,
            known(&self.driver),
            known(&self.device),
            known(&self.identity)
        )
    }
}

/// The driver and node of a watchdog of the asked driver, as the kernel log's GUARDED line names them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Named {
    /// where its device/driver link ends
    pub driver: String,
    /// where its device link ends
    pub node: String,
}

/// Open the watchdog at `at` by `open`, only when the sysfs at `sys` names `driver` for it, the name compared whole
/// and exactly. What it is, is said by `say` before the open. `open` is given the very node that was checked,
/// through /proc (which the init mounts), so a name that leads elsewhere by then changes nothing. An error is why
/// nothing is held: nothing was opened, or the open itself failed.
pub fn open_asked<T>(
    sys: &Path,
    at: &Path,
    driver: &str,
    say: impl FnOnce(&str),
    open: impl FnOnce(&Path) -> io::Result<T>,
) -> Result<(T, Named), String> {
    let (node, watchdog, named) = asked(sys, at, driver)?;
    say(&format!(
        "found the watchdog {}: {watchdog} - opening it",
        at.display()
    ));
    let checked = PathBuf::from(format!("/proc/self/fd/{}", node.as_raw_fd()));
    match open(&checked) {
        Ok(opened) => Ok((opened, named)),
        Err(e) => Err(format!(
            "the watchdog {} did not open through /proc: {e}",
            at.display()
        )),
    }
}

/// A handle of the node itself, which opens no device (O_PATH: the driver is not asked, so nothing is armed): what
/// it is can be looked at, and it is this node that is opened later.
fn handle(at: &Path) -> io::Result<File> {
    OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_PATH)
        .open(at)
}

/// The watchdog at `at`, its driver and node, and the handle of its node when its driver is `driver`; else why it
/// is not to be opened.
fn asked(sys: &Path, at: &Path, driver: &str) -> Result<(File, Watchdog, Named), String> {
    let not = |why: String| {
        format!(
            "not opening the watchdog {}: {why}; the driver asked for is {driver}",
            at.display()
        )
    };
    let cannot = |e: io::Error| not(format!("it cannot be looked at ({e})"));
    let handle = match handle(at) {
        Ok(handle) => handle,
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            return Err(format!(
                "no watchdog at {}: there is no such device",
                at.display()
            ))
        }
        Err(e) => return Err(cannot(e)),
    };
    let kind = handle.metadata().map_err(cannot)?;
    if !kind.file_type().is_char_device() {
        return Err(not("it is no character device".into()));
    }
    let number = format!("{}:{}", libc::major(kind.rdev()), libc::minor(kind.rdev()));
    let Some(watchdog) = numbered(sys, &number) else {
        return Err(not(format!(
            "sysfs knows no watchdog of its device number {number}"
        )));
    };
    // the driver is read through the device link, so a watchdog with a driver has a node to name
    match (&watchdog.driver, &watchdog.device) {
        (Some(bound), Some(device)) if bound == driver => {
            let named = Named {
                driver: bound.clone(),
                node: device.clone(),
            };
            Ok((handle, watchdog, named))
        }
        _ => Err(not(format!("sysfs says {watchdog}"))),
    }
}

/// The watchdog of the device number `number` in the sysfs at `sys`.
fn numbered(sys: &Path, number: &str) -> Option<Watchdog> {
    let classes = sys.join("class/watchdog");
    let is_it = |class: &Path| said(&class.join("dev")).as_deref() == Some(number);
    let node = if is_it(&sys.join("class/misc/watchdog")) {
        "watchdog0".to_string()
    } else {
        std::fs::read_dir(&classes)
            .ok()?
            .flatten()
            .find(|class| is_it(&class.path()))?
            .file_name()
            .to_string_lossy()
            .into_owned()
    };
    let class = classes.join(&node);
    Some(Watchdog {
        node,
        driver: linked(&class.join("device/driver")),
        device: linked(&class.join("device")),
        identity: said(&class.join("identity")),
    })
}

/// The last name of where a link leads.
fn linked(link: &Path) -> Option<String> {
    let to = std::fs::canonicalize(link).ok()?;
    Some(to.file_name()?.to_string_lossy().into_owned())
}

/// The one line a sysfs file says.
fn said(file: &Path) -> Option<String> {
    let mut text = Vec::new();
    File::open(file)
        .ok()?
        .take(SYSFS_READ)
        .read_to_end(&mut text)
        .ok()?;
    let text = String::from_utf8_lossy(&text).trim().to_string();
    (!text.is_empty()).then_some(text)
}
