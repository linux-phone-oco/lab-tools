//! One change to the phone at a time, whoever asks - every session on the lab, the command line and the
//! MCP door alike: an exclusive lock on STATE/phone.lock, held until the command ends (the lock goes with
//! the process). A second change waits for the first, and says that it waits. Reading needs no hold.
//! A step that boots the phone or changes it through its bootloader ([`boot_step`]) also takes the lab
//! machine's USB, one for all its phones: it waits for another phone's step under way (STATE/usb.lock), and is
//! refused while another phone's keeper has the USB (keeper.rs).

use crate::device::Device;
use anyhow::Result;
use std::fs::{File, OpenOptions};
use std::path::Path;

/// What a command holds until it ends.
pub struct Held {
    _phone: File,
    _usb: Option<File>,
}

pub fn hold(device: &Device) -> Result<Held> {
    Ok(Held {
        _phone: hold_in(&device.state_dir())?,
        _usb: None,
    })
}

/// The hold of a boot or fastboot step: the phone, then the lab machine's USB.
pub fn boot_step(device: &Device) -> Result<Held> {
    let mut held = hold(device)?;
    held._usb = Some(lock(
        &crate::device::state_root(),
        "usb.lock",
        "another phone's boot or fastboot step is under way",
    )?);
    crate::keeper::usb_free_for(device)?;
    Ok(held)
}

/// The phone's lock under DIR (the test gives it a folder of its own).
fn hold_in(dir: &Path) -> Result<File> {
    lock(
        dir,
        "phone.lock",
        "another change to the phone is under way",
    )
}

/// The exclusive lock on DIR/FILE, waited for, saying what is waited on.
fn lock(dir: &Path, file: &str, busy: &str) -> Result<File> {
    std::fs::create_dir_all(dir)?;
    let f = OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(dir.join(file))?;
    if f.try_lock().is_err() {
        eprintln!("devlab: {busy} - waiting for it to end");
        f.lock()?;
    }
    Ok(f)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_phone_is_held_by_one_change_at_a_time() {
        // a folder of its own: the lab user's real state folder may be held by another run of these tests
        let dir = std::env::temp_dir().join(format!("devlab-hold-guard-{}", std::process::id()));
        let first = hold_in(&dir).unwrap();
        let second = OpenOptions::new()
            .write(true)
            .open(dir.join("phone.lock"))
            .unwrap();
        assert!(
            second.try_lock().is_err(),
            "held while the first change runs"
        );
        drop(first);
        // the lock is the open file's: a process another test of this binary has just forked, and that has not
        // yet replaced itself, still holds a copy of it for an instant - so the lock is waited for, to a bound
        let until = std::time::Instant::now() + std::time::Duration::from_secs(60);
        while second.try_lock().is_err() {
            assert!(std::time::Instant::now() < until, "free once it ends");
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
