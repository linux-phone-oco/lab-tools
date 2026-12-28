//! What every test that runs an attended procedure shares: the run is never allowed to fall back to the author's
//! real notify file (~/.config/lpoco-attended/notify), which would publish a fixture's prompts to his phone
//! (the flood of 2026-11-28), and what rust-script builds for it stays in this checkout's own cache. A test that
//! wants a notify file names it itself, after `quiet`.

use std::ffi::OsStr;
use std::path::PathBuf;
use std::process::Command;

/// The last net under a wait for a run's first sign (its prompt, its first publish): rust-script builds the
/// procedure before it runs, and on a busy lab machine that build alone took more than 120 s (lab-tools' landing
/// checks at load 56, 2026-12-24: docs sign attended-ask-in-window-leans-on-time). The wait ends by what it waits
/// on; this only ends a run that never gets there.
#[allow(dead_code)]
pub const FIRST_SIGN: std::time::Duration = std::time::Duration::from_secs(1200);

/// A path no file is at: a run told to read its notify file here says there is none and publishes nowhere.
pub const NO_NOTIFY: &str = "/nonexistent/lpoco-attended-test-no-notify";

/// The cache home of what the checks run (XDG_CACHE_HOME): this target folder's own, so rust-script builds a
/// test's script in `tmp/cache/rust-script` under it and two checkouts checked together never build one entry
/// (backlog rust-script-cache-owned; proof: tests/rust_script_cache.rs). `make land-check` starts it empty.
pub fn checks_cache_home() -> PathBuf {
    PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("cache")
}

/// The program `name` as PATH finds it, for a stand-in that hands on to the real one under its own name: a test
/// that needs a program this machine lacks fails, saying so.
#[allow(dead_code)]
pub fn which(name: &str) -> PathBuf {
    std::env::var_os("PATH")
        .and_then(|path| {
            std::env::split_paths(&path)
                .map(|d| d.join(name))
                .find(|f| f.is_file())
        })
        .unwrap_or_else(|| panic!("needs {name} on PATH"))
}

/// `Command::new(program)` with the notify file pinned to nowhere and the cache home this checkout's own; a
/// later `.env("LPOCO_ATTENDED_NOTIFY", ..)` wins.
pub fn quiet(program: impl AsRef<OsStr>) -> Command {
    let mut c = Command::new(program);
    c.env("LPOCO_ATTENDED_NOTIFY", NO_NOTIFY)
        .env("XDG_CACHE_HOME", checks_cache_home());
    c
}
