//! The host's files as the verbs read and write them: a file read under the test root, the record the versions before
//! the package kept of the root files they installed, a file put in place whole, a mode checked.

use std::fs;
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::Path;

/// The files a version before the package recorded as installed, one `HASH DST` a line: what says a file in a folder
/// root closes (polkit rules) is there. Read only; nothing writes the record any more.
pub(crate) fn recorded_files(home: &str) -> Vec<String> {
    fs::read_to_string(format!("{home}/.local/state/lpoco-host/installed"))
        .unwrap_or_default()
        .lines()
        .filter_map(|l| l.split_once(' '))
        .map(|(_, d)| d.to_string())
        .collect()
}

/// A file of the host as plain text, None when it cannot be read.
pub(crate) fn read_text(fs_root: &str, p: &str) -> Option<String> {
    fs::read_to_string(format!("{fs_root}{p}")).ok()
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
