//! The lab machine's map on disk, the key back to the values: mode 600, outside every git work tree, read and
//! written under one lock, so that gather, the capture steps and a person's mask never lose each other's entries.

use std::fs::{File, OpenOptions};
use std::io::{ErrorKind, Write as _};
use std::os::unix::fs::{OpenOptionsExt as _, PermissionsExt as _};
use std::path::{Path, PathBuf};

use crate::standins::StandIns;

/// Whether the map is there already. A wrong path must not start a second map, where the same value would get
/// another stand-in: a new one is asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Start {
    Existing,
    New,
}

/// The map's folder, resolved; refused inside any git work tree.
fn folder(path: &Path) -> Result<PathBuf, String> {
    let folder = match path.parent() {
        Some(p) if !p.as_os_str().is_empty() => p,
        _ => Path::new("."),
    };
    let real = folder
        .canonicalize()
        .map_err(|e| format!("the map's folder: {e}"))?;
    match real.ancestors().any(|a| a.join(".git").exists()) {
        true => Err("the map is inside a git work tree; keep it outside every one".into()),
        false => Ok(real),
    }
}

fn load(path: &Path, start: Start) -> Result<StandIns, String> {
    private(path)?;
    match (std::fs::read_to_string(path), start) {
        (Ok(_), Start::New) => Err("the map is there already: leave out --new-map".into()),
        (Ok(text), Start::Existing) if text.trim().is_empty() => Err("the map is empty".into()),
        (Ok(text), Start::Existing) => StandIns::parse(&text),
        (Err(e), Start::New) if e.kind() == ErrorKind::NotFound => Ok(StandIns::default()),
        (Err(e), _) if e.kind() == ErrorKind::NotFound => {
            Err("no map at that path: --new-map starts one".into())
        }
        (Err(e), _) => Err(format!("the map: {e}")),
    }
}

/// A map others could read is refused: it is the key back to the values.
fn private(path: &Path) -> Result<(), String> {
    match std::fs::metadata(path) {
        Ok(m) if m.permissions().mode() & 0o077 != 0 => {
            Err("the map may be read or written by others: set its mode to 600".into())
        }
        _ => Ok(()),
    }
}

/// The map's names and values for reading only; none when no file is there. Refused inside a work tree, and when
/// others may read it.
pub fn read(path: &Path) -> Result<Option<StandIns>, String> {
    if !path.exists() {
        return Ok(None);
    }
    folder(path)?;
    private(path)?;
    match std::fs::read_to_string(path) {
        Ok(text) if text.trim().is_empty() => Err("the map is empty".into()),
        Ok(text) => StandIns::parse(&text).map(Some),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("the map: {e}")),
    }
}

/// Written beside, new, mode 600, and renamed over: a stopped run loses no stand-in.
fn save(path: &Path, text: &str) -> Result<(), String> {
    let fail = |e: std::io::Error| format!("the map: {e}");
    let mut beside = path.as_os_str().to_owned();
    beside.push(format!(".new.{}", std::process::id()));
    let beside = PathBuf::from(beside);
    let _ = std::fs::remove_file(&beside);
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&beside)
        .map_err(fail)?;
    file.write_all(text.as_bytes()).map_err(fail)?;
    file.sync_all().map_err(fail)?;
    std::fs::rename(&beside, path).map_err(fail)
}

/// Read, change and write the map while no other holder of it does: what `change` added is saved before this
/// returns. Nothing is saved when `change` fails.
pub fn locked<T>(
    path: &Path,
    start: Start,
    change: impl FnOnce(&mut StandIns) -> Result<T, String>,
) -> Result<T, String> {
    let name = path.file_name().ok_or("the map's path names no file")?;
    let path = folder(path)?.join(name);
    let mut lock_name = path.as_os_str().to_owned();
    lock_name.push(".lock");
    let lock: File = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .mode(0o600)
        .open(&lock_name)
        .map_err(|e| format!("the map's lock: {e}"))?;
    lock.lock().map_err(|e| format!("the map's lock: {e}"))?;
    let mut map = load(&path, start)?;
    let before = map.text();
    let done = change(&mut map)?;
    let after = map.text();
    if start == Start::New || after != before {
        save(&path, &after)?;
    }
    Ok(done)
}
