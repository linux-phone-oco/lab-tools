// SPDX-License-Identifier: MIT OR Apache-2.0
//! What every test that runs an attended procedure shares: the run is never allowed to fall back to the author's
//! real notify file (~/.config/lpoco-attended/notify), which would publish a fixture's prompts to his phone
//! (the flood of 2026-11-28). A test that wants a notify file names it itself, after `quiet`.

use std::ffi::OsStr;
use std::process::Command;

/// A path no file is at: a run told to read its notify file here says there is none and publishes nowhere.
pub const NO_NOTIFY: &str = "/nonexistent/lpoco-attended-test-no-notify";

/// `Command::new(program)` with the notify file pinned to nowhere; a later `.env("LPOCO_ATTENDED_NOTIFY", ..)` wins.
pub fn quiet(program: impl AsRef<OsStr>) -> Command {
    let mut c = Command::new(program);
    c.env("LPOCO_ATTENDED_NOTIFY", NO_NOTIFY);
    c
}
