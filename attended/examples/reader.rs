#!/usr/bin/env rust-script
//! A procedure that reads its phone's device.toml with the reader lpoco-attended is built with
//! (`lpoco_attended::manifest`, and `[boot]` by osfact's type in `lpoco_attended::osfact`): the one dependency,
//! so a lab pins lpoco-attended alone and never a second release that reads the same file by other rules.
//! Run it from the lab's folder; it reaches no phone.
//! Copy it with the tag of a release that has both: one after 0.47.55, which the line below names.
//!
//! ```cargo
//! [dependencies]
//! lpoco-attended = { git = "https://github.com/linux-phone-oco/lab-tools", tag = "lpoco-attended-v0.47.55" }
//! ```

use lpoco_attended::manifest::Manifest;
use lpoco_attended::osfact::boot::Boot;
use lpoco_attended::prelude::*;

fn main() {
    let _run = procedure("read the boot declaration", "google-walleye");
    step("[boot] reads, and its header words are known", || {
        let boot = declared_boot()?;
        println!("[boot] as read: {boot:?}");
        println!("header os word: {:#010x}", boot.os_word()?);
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
