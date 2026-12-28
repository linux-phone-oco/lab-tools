//! The way back: what each family program held before an install (kept in memory and, before the first program is
//! touched, on disk as a journal), put back when the install or its check fails, or when a follow was killed
//! half way and the next run finds the journal.

use crate::host_files::replace_file;
use lpoco_host::{FAMILY, OLD_NAMES};
use std::fs;
use std::path::Path;

/// Each program's path and what it held (None: it was not there).
pub(super) type Saved = Vec<(String, Option<Vec<u8>>)>;

/// A follow that was killed after it began to install left programs of two versions: they are put back first, unless
/// its pin had already landed, when the programs are the new release's and the journal is only dropped.
pub(super) fn step_back_a_killed_follow(home: &str, pinned: &str) -> Result<(), String> {
    let Some((target, previous)) = read_journal(home)? else {
        return Ok(());
    };
    if target == pinned {
        println!("a follow was killed after its pin landed: lpoco {target} stays installed");
    } else {
        println!("a follow was killed mid-install: the programs it was replacing are put back");
        restore_programs(&previous).map_err(|e| {
            format!("cannot put back the programs of a killed follow ({e}): the journal is kept")
        })?;
    }
    clear_journal(home);
    Ok(())
}

/// What each program in ~/.local/bin held before, kept to step back to; a program that was not there is None.
pub(super) fn save_programs(home: &str) -> Result<Saved, String> {
    program_names()
        .into_iter()
        .map(|n| {
            let to = format!("{home}/.local/bin/{n}");
            match fs::read(&to) {
                Ok(b) => Ok((to, Some(b))),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok((to, None)),
                Err(e) => Err(format!("cannot keep {to} to step back to: {e}")),
            }
        })
        .collect()
}

/// The names the family's programs are installed under: each program and the second names of lpoco-lab and lpoco-tone.
pub(super) fn program_names() -> Vec<&'static str> {
    FAMILY
        .iter()
        .copied()
        .chain(OLD_NAMES.iter().map(|(old, _)| *old))
        .collect()
}

/// Puts each program back; every one is tried, and what could not be put back is named.
pub(super) fn restore_programs(previous: &Saved) -> Result<(), String> {
    let failed: Vec<String> = previous
        .iter()
        .filter_map(|(to, bytes)| match bytes {
            Some(b) => replace_file(to, b, 0o755)
                .err()
                .map(|e| format!("{to}: {e}")),
            None => match fs::remove_file(to) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => Some(format!("{to}: {e}")),
                _ => None,
            },
        })
        .collect();
    if failed.is_empty() {
        Ok(())
    } else {
        Err(failed.join("; "))
    }
}

/// Where the programs to step back to are kept while an install runs: a folder with each program's bytes under its
/// name (`NAME.absent`, empty, for one that was not there) and `TARGET`, the release being installed. It stands from
/// before the first program is touched until the follow has put them back or has landed: a run that finds it is a
/// follow that was killed in between.
fn journal_dir(home: &str) -> String {
    format!("{home}/.cache/lpoco-host/follow/journal")
}

const JOURNAL_TARGET: &str = "TARGET";

fn sync_dir(dir: &str) -> std::io::Result<()> {
    fs::File::open(dir)?.sync_all()
}

/// Writes the journal whole or not at all, and to disk before the first program is touched: built beside, synced,
/// then moved into place.
pub(super) fn write_journal(home: &str, previous: &Saved, target: &str) -> Result<(), String> {
    use std::io::Write;
    let dir = journal_dir(home);
    let building = format!("{dir}.new");
    let _ = fs::remove_dir_all(&building);
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&building).map_err(|e| format!("cannot make {building}: {e}"))?;
    let mut entries: Vec<(String, Vec<u8>)> = previous
        .iter()
        .map(|(to, bytes)| {
            let name = Path::new(to)
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned();
            match bytes {
                Some(b) => (name, b.clone()),
                None => (format!("{name}.absent"), Vec::new()),
            }
        })
        .collect();
    entries.push((JOURNAL_TARGET.into(), target.as_bytes().to_vec()));
    for (file, body) in &entries {
        fs::File::create(format!("{building}/{file}"))
            .and_then(|mut f| f.write_all(body).and_then(|_| f.sync_all()))
            .map_err(|e| format!("cannot keep {file} in the journal: {e}"))?;
    }
    sync_dir(&building).map_err(|e| format!("cannot sync {building}: {e}"))?;
    fs::rename(&building, &dir).map_err(|e| format!("cannot place the journal {dir}: {e}"))?;
    let parent = format!("{home}/.cache/lpoco-host/follow");
    sync_dir(&parent).map_err(|e| format!("cannot sync {parent}: {e}"))
}

/// What a killed follow was going to step back to: None when no follow was cut short; else the release it was
/// installing and the programs it replaced, read from what the journal holds. A journal without its TARGET was not
/// written whole: an error, and nothing is put back from it.
fn read_journal(home: &str) -> Result<Option<(String, Saved)>, String> {
    let dir = journal_dir(home);
    if !Path::new(&dir).is_dir() {
        return Ok(None);
    }
    let torn = |why: String| {
        format!("the journal {dir} is not whole ({why}): nothing is put back from it; remove it with `rm -r {dir}` once the programs are known good")
    };
    let target = fs::read_to_string(format!("{dir}/{JOURNAL_TARGET}"))
        .map_err(|e| torn(format!("{JOURNAL_TARGET}: {e}")))?;
    let mut saved = Saved::new();
    let listing = fs::read_dir(&dir).map_err(|e| torn(e.to_string()))?;
    for entry in listing {
        let name = entry
            .map_err(|e| torn(e.to_string()))?
            .file_name()
            .to_string_lossy()
            .into_owned();
        if name == JOURNAL_TARGET {
            continue;
        }
        match name.strip_suffix(".absent") {
            Some(program) => saved.push((format!("{home}/.local/bin/{program}"), None)),
            None => {
                let bytes =
                    fs::read(format!("{dir}/{name}")).map_err(|e| torn(format!("{name}: {e}")))?;
                saved.push((format!("{home}/.local/bin/{name}"), Some(bytes)));
            }
        }
    }
    if saved.is_empty() {
        return Err(torn("it names no program".into()));
    }
    Ok(Some((target.trim().to_string(), saved)))
}

pub(super) fn clear_journal(home: &str) {
    let _ = fs::remove_dir_all(journal_dir(home));
}
