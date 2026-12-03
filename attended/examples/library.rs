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
        Ok("ask-in-window") => ask_in_window(),
        Ok("ask-before-boot") => ask_before_boot(),
        Ok("back" | "back-dry") => run_step(back_to_known_good()),
        Ok("boot-bounded") => {
            run_step(boot_once(&std::env::var("KERNEL").unwrap_or_default()).within(2))
        }
        Ok("back-bounded") => run_step(back_to_known_good().within(2)),
        Ok("back-owed-past-bound") => back_owed_past_bound(),
        Ok("boot-bounded-wide" | "boot-bounded-wide-dry") => {
            // the boot's own bound (600 s, over its gates and its ensure too) is not what its window counts
            run_step(boot_once(&std::env::var("KERNEL").unwrap_or_default()).within(600));
            run_step(Step::new(Kind::Do, "the display is read", || Ok::<(), String>(())).within(5));
        }
        Ok("probe-bad-name") => run_step(check_probe("x; reboot")),
        _ => run_step(wait_for_phone(3, 0)),
    }
}

/// A group whose step, bounded to 2 s, makes a call of 40 s: the step is cut at its bound, and the group's way back
/// (the device's `[kernels] way_back`) then runs, for as long as its commands take.
fn back_owed_past_bound() {
    run_group(
        group(
            "the bounded work",
            [Step::new(Kind::Do, "a bounded step", || phone().sh("sleep 40")).within(2)],
        )
        .way_back(back_to_known_good()),
    );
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

/// A boot from memory, then a person is asked and the test draws: the ask is inside the image's own window, so
/// the image's hold goes first, and neither the ask's own 200 s nor the 20 s of the last step is held to a window.
fn ask_in_window() {
    run_step(boot_once(&std::env::var("KERNEL").unwrap_or_default()));
    let ask = lpoco_attended::steps::confirm("stand at the phone / the words are on the glass");
    run_step(ask.within(200));
    run_step(Step::new(Kind::Do, "the test draws", || phone().sh("draw")).within(20));
}

/// The same, the person asked first: the ok is waited for with no phone to race, then the boot and the test,
/// inside the window.
fn ask_before_boot() {
    confirm("stand at the phone / it lies face up");
    run_step(boot_once(&std::env::var("KERNEL").unwrap_or_default()));
    run_step(Step::new(Kind::Do, "the test draws", || phone().sh("draw")).within(1));
}
