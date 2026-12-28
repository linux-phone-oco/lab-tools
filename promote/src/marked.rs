//! What one run leaves for the next on this computer: the written slot's mark was read back, so that plan's
//! composition is the phone's default, and how its own restart ended was not seen. The next run of the same plan then
//! only looks ([`crate::slots`]). A record that is lost or cannot be kept costs no safety: the next run then begins
//! as any other, on the kept slot, and writes the composition again.

use crate::Promote;
use lpoco_attended::say;
use std::io::Write as _;
use std::path::PathBuf;

/// Where it is kept.
pub fn file(p: &Promote) -> PathBuf {
    let lane: String = p
        .phone
        .d
        .table
        .lane
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || "-_.".contains(c) {
                c
            } else {
                '_'
            }
        })
        .collect();
    p.phone
        .run
        .state_home
        .join("lpoco-promote")
        .join(format!("{lane}.marked"))
}

/// Keeps that the mark of the plan `sha256` was read back, and says whether it is kept. It never fails a run: the
/// phone is as far as it is.
pub fn keep(p: &Promote, sha256: &str) -> bool {
    let file = file(p);
    let written = || -> std::io::Result<()> {
        let dir = file.parent().unwrap_or(&file);
        std::fs::create_dir_all(dir)?;
        let part = file.with_extension("part");
        let mut out = std::fs::File::create(&part)?;
        out.write_all(sha256.as_bytes())?;
        out.sync_all()?;
        std::fs::rename(&part, &file)?;
        std::fs::File::open(dir)?.sync_all()
    };
    let written = written();
    if let Err(e) = &written {
        say!(
            "that the mark was read back could not be kept in {}: {e}. A run again would not only look: it would begin anew",
            file.display()
        );
    }
    written.is_ok()
}

/// Whether an earlier run left the mark of the plan `sha256` read back and its restart unseen.
pub fn is_of(p: &Promote, sha256: &str) -> bool {
    std::fs::read_to_string(file(p)).is_ok_and(|kept| kept == sha256)
}

/// Nothing is left for a next run to only look at.
pub fn forget(p: &Promote) {
    let file = file(p);
    match std::fs::remove_file(&file) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => say!(
            "{} could not be removed: {e}. A run again may only look",
            file.display()
        ),
    }
}
