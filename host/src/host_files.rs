//! The host's files as the verbs read and write them: a file read under the test root, the record of the root files
//! the host installed (what a root-only folder hides from the lab user), a file put in place whole, a mode checked.

use crate::state::State;
use lpoco_host::{content_hash, FileChange, Seen};
use std::fs;
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::Path;

pub(crate) fn stage_dir(home: &str) -> String {
    format!("{home}/.cache/lpoco-host/stage")
}

/// Where the host keeps the hash of each root file it installed: a folder that hides a file from the lab user
/// (polkit rules, NetworkManager keyfiles) cannot be read back, so the record stands for it.
fn record_path(home: &str) -> String {
    format!("{home}/.local/state/lpoco-host/installed")
}

/// The record: one `HASH DST` a line.
fn records(home: &str) -> Vec<(String, String)> {
    fs::read_to_string(record_path(home))
        .unwrap_or_default()
        .lines()
        .filter_map(|l| l.split_once(' '))
        .map(|(h, d)| (h.to_string(), d.to_string()))
        .collect()
}

pub(crate) fn record_installed(home: &str, files: &[FileChange]) -> Result<(), String> {
    let mut all = records(home);
    for f in files.iter().filter(|f| f.changed()) {
        all.retain(|(_, d)| *d != f.dst);
        all.push((content_hash(&f.content), f.dst.clone()));
    }
    let path = record_path(home);
    if let Some(d) = Path::new(&path).parent() {
        fs::create_dir_all(d).map_err(|e| format!("cannot make {}: {e}", d.display()))?;
    }
    let text: String = all.iter().map(|(h, d)| format!("{h} {d}\n")).collect();
    replace_file(&path, text.as_bytes(), 0o644).map_err(|e| format!("cannot write {path}: {e}"))
}

/// A file of the host as plain text, None when it cannot be read.
pub(crate) fn read_text(fs_root: &str, p: &str) -> Option<String> {
    fs::read_to_string(format!("{fs_root}{p}")).ok()
}

pub(crate) fn read_file(st: &State, p: &str) -> Seen {
    match fs::read_to_string(format!("{}{p}", st.fs_root)) {
        Ok(t) => Seen::Text(t),
        Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => Seen::Unreadable {
            recorded: records(&st.home)
                .into_iter()
                .find(|(_, d)| d == p)
                .map(|(h, _)| h),
        },
        Err(_) => Seen::Absent,
    }
}

/// Puts `bytes` at `to` by writing a new file beside it and renaming it over the old one, so a program running
/// or reading the old file keeps the old inode and finishes with its old text.
pub(crate) fn replace_file(to: &str, bytes: &[u8], mode: u32) -> std::io::Result<()> {
    use std::io::Write;
    let path = Path::new(to);
    let dir = path.parent().unwrap_or(Path::new("."));
    let base = path
        .file_name()
        .map(|b| b.to_string_lossy().into_owned())
        .unwrap_or_default();
    let tmp = dir.join(format!(".{base}.new-{}", std::process::id()));
    let _ = fs::remove_file(&tmp);
    let written = (|| {
        let mut f = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(mode)
            .open(&tmp)?;
        f.write_all(bytes)?;
        f.set_permissions(fs::Permissions::from_mode(mode))?;
        f.sync_all()?;
        fs::rename(&tmp, path)?;
        // the rename itself reaches the disk
        fs::File::open(dir)?.sync_all()
    })();
    if written.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    written
}

/// A file that is there with another mode than it is declared in.
pub(crate) fn wrong_mode(dst: &str, mode: u32) -> bool {
    fs::metadata(dst).is_ok_and(|m| m.permissions().mode() & 0o777 != mode)
}
