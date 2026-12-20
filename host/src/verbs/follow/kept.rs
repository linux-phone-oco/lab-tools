//! What follow keeps for its own next run, under ~/.cache/lpoco-host/follow: the release whose try failed last, with
//! when it began. (The second of its last success is follow_success.rs: `check` reads that.)

use std::fs;
use std::path::Path;

/// Where a failed try is kept: `RELEASE START-SECOND`.
pub(super) fn tried_file(home: &str) -> String {
    format!("{home}/.cache/lpoco-host/follow/tried")
}

pub(super) fn remember_failed_try(home: &str, release: &str, began: u64) {
    let file = tried_file(home);
    let _ = fs::create_dir_all(Path::new(&file).parent().unwrap_or(Path::new(".")));
    if let Err(e) = fs::write(&file, format!("{release} {began}\n")) {
        eprintln!("cannot keep the failed try of {release} ({file}): {e}; it is not rate limited");
    }
}
