#!/usr/bin/env rust-script
//! A lab's promote procedure, as its procedures/promote.rs says it: the device, and nothing else. What it writes,
//! and how, is `[procedures.promote]` of the lab's device.toml (lab-tools promote/README.md). The one pin is
//! lpoco-promote, which carries the lpoco-attended and the manifest reader it is built with.
//!
//! ```cargo
//! [dependencies]
//! lpoco-promote = { git = "https://github.com/linux-phone-oco/lab-tools", tag = "lpoco-promote-v0.1.0" }
//! ```

fn main() {
    lpoco_promote::run("google-walleye");
}
