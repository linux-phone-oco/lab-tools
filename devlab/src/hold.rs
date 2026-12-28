//! One change to the phone at a time, whoever asks - every session on the lab, the command line and the
//! MCP door alike: an exclusive lock on STATE/phone.lock, held until the command ends (the lock goes with
//! the process). A second change waits for the first, and says that it waits. Reading needs no hold.
//!
//! The hold is the phone's own: two phones on one host run side by side. They were held apart from 2026-12-24
//! (lpoco 0.66.0) to 2026-12-26 on no measured fault: the one overlap before (2026-12-24) and 122 USB logs show none.
//! A write beside the other phone's boot is not measured; image-install reads its writes back by sum, `flash`
//! (fastboot) does not.

use crate::device::Device;
use anyhow::Result;
use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::Path;

pub fn hold(device: &Device) -> Result<File> {
    hold_in(&device.state_dir())
}

/// The same hold on the lock file under DIR (the test gives it a folder of its own).
fn hold_in(dir: &Path) -> Result<File> {
    std::fs::create_dir_all(dir)?;
    let f = OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(dir.join("phone.lock"))?;
    if f.try_lock().is_err() {
        // said for who is watching; a standard error that takes nothing is no reason not to wait
        let _ = writeln!(
            std::io::stderr(),
            "devlab: another change to the phone is under way - waiting for it to end"
        );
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
