#!/usr/bin/env rust-script
//! A procedure that reads its phone's device.toml, and a boot image of its header, with the readers
//! lpoco-attended is built with (`lpoco_attended::manifest`, `lpoco_attended::osfact`): the one dependency,
//! so a lab pins lpoco-attended alone and never a second release that reads the same file by other rules.
//! Run it from the lab's folder; it reaches no phone.
//! Copy it with the newest release's tag: the line below names an older one, which lacks what is read here.
//!
//! ```cargo
//! [dependencies]
//! lpoco-attended = { git = "https://github.com/linux-phone-oco/lab-tools", tag = "lpoco-attended-v0.47.55" }
//! ```

use lpoco_attended::manifest::Manifest;
use lpoco_attended::osfact::{android_bootimg, boot::Boot};
use lpoco_attended::prelude::*;

fn main() {
    let _run = procedure("read the boot declaration", "google-walleye");
    step("a boot image of the declared header reads back", || {
        let boot = declared_boot()?;
        println!("[boot] as read: {boot:?}");
        let image = android_bootimg::pack(&boot, b"stand-in kernel", b"stand-in ramdisk")?;
        let ramdisk = android_bootimg::read(&image)?.ramdisk;
        println!("ramdisk read back: {}", String::from_utf8_lossy(ramdisk));
        Ok::<(), String>(())
    });
}

/// `[boot]` of the device.toml here: by osfact's reader of that table, and the same as the whole manifest says.
fn declared_boot() -> Result<Boot, String> {
    let text = std::fs::read_to_string("device.toml").map_err(|e| format!("device.toml: {e}"))?;
    let boot = Boot::from_declaration(&text)?;
    if Manifest::parse(&text)?.boot.as_ref() != Some(&boot) {
        return Err("the manifest's [boot] is not the one read alone".into());
    }
    Ok(boot)
}
