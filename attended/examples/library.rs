#!/usr/bin/env rust-script
//! The library's own steps chained, as a lane does: `CASE` picks the chain (the tests run each against a stand-in phone).
//!
//! ```cargo
//! [dependencies]
//! lpoco-attended = { git = "https://github.com/linux-phone-oco/lab-tools", tag = "lpoco-attended-v0.29.0" }
//! ```
// SPDX-License-Identifier: MIT OR Apache-2.0

use lpoco_attended::prelude::*;
use lpoco_attended::steps::{
    back_to_known_good, boot_once, check_probe, dmesg_clean, read_dmesg, wait_for_gadget,
    wait_for_phone, wait_for_usb,
};

fn main() {
    let _run = procedure("library steps", "xiaomi-surya");
    match std::env::var("CASE").as_deref() {
        Ok("dmesg") => run_step(dmesg_clean()),
        Ok("probe-missing") => run_step(check_probe("absent_drv")),
        Ok("probe-bound") => run_step(check_probe("bound_drv")),
        Ok("dmesg-has") => run_step(read_dmesg("pmic_glink: probed")),
        Ok("usb-seen") => run_step(wait_for_usb("18d1:4ee0", 2, 0)),
        Ok("gadget-seen") => run_step(wait_for_gadget(2, 0)),
        Ok("dmesg-empty") => run_step(read_dmesg(" ")),
        Ok("usb-late") => run_step(wait_for_usb("18d1:4ee0", 6, 1)),
        Ok("usb-bad") => run_step(wait_for_usb("18d1:4ee", 3, 0)),
        Ok("boot-once" | "boot-once-dry") => {
            run_step(boot_once(&std::env::var("KERNEL").unwrap_or_default()))
        }
        Ok("window-past-dry" | "window-past") => window_run(20),
        Ok("window-inside-dry" | "window-inside") => window_run(5),
        Ok("window-check-past-dry") => window_check_run(130),
        Ok("window-check-inside-dry") => window_check_run(30),
        Ok("back" | "back-dry") => run_step(back_to_known_good()),
        Ok("probe-bad-name") => run_step(check_probe("x; reboot")),
        _ => run_step(wait_for_phone(3, 0)),
    }
}

/// A boot from memory, then two steps that say how long they may take: `last` is the bound of the second.
fn window_run(last: u32) {
    run_step(boot_once(&std::env::var("KERNEL").unwrap_or_default()));
    run_step(Step::new(Kind::Do, "the display is read", || Ok::<(), String>(())).within(5));
    run_step(Step::new(Kind::Do, "the nfc is read", || Ok::<(), String>(())).within(last));
}

/// A boot from memory, a step of 5 s, then a check that names its source and says how long it takes: `last` is its bound.
fn window_check_run(last: u32) {
    run_step(boot_once(&std::env::var("KERNEL").unwrap_or_default()));
    run_step(Step::new(Kind::Do, "the display is read", || Ok::<(), String>(())).within(5));
    check_from_within("the field is read", "docs/boot.md", last, || {
        Ok::<(), String>(())
    });
}
