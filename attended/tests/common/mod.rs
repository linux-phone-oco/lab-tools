//! What every test that runs an attended procedure shares: the run is never allowed to fall back to the author's
//! real notify file (~/.config/lpoco-attended/notify), which would publish a fixture's prompts to his phone
//! (the flood of 2026-11-28), and what rust-script builds for it stays in this checkout's own cache. A test that
//! wants a notify file names it itself, after `quiet`.

use std::ffi::OsStr;
use std::path::PathBuf;
use std::process::Command;

/// A path no file is at: a run told to read its notify file here says there is none and publishes nowhere.
pub const NO_NOTIFY: &str = "/nonexistent/lpoco-attended-test-no-notify";

/// The cache home of what the checks run (XDG_CACHE_HOME): this target folder's own, so rust-script builds a
/// test's script in `tmp/cache/rust-script` under it and two checkouts checked together never build one entry
/// (backlog rust-script-cache-owned; proof: tests/rust_script_cache.rs). `make land-check` starts it empty.
pub fn checks_cache_home() -> PathBuf {
    PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("cache")
}

/// `Command::new(program)` with the notify file pinned to nowhere and the cache home this checkout's own; a
/// later `.env("LPOCO_ATTENDED_NOTIFY", ..)` wins.
pub fn quiet(program: impl AsRef<OsStr>) -> Command {
    let mut c = Command::new(program);
    c.env("LPOCO_ATTENDED_NOTIFY", NO_NOTIFY)
        .env("XDG_CACHE_HOME", checks_cache_home());
    c
}
