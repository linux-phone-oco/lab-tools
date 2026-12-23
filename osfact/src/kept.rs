//! The kept folder: the package files a root was installed from, each as the archive served it, with their
//! SHA256SUMS in sha256sum's own form (`sha256sum -c` reads it), and in a folder of their own the pinned build tools
//! the pack downloaded (they are not the root's packages), with a SHA256SUMS of the same form. A pack writes one beside
//! its images (OUT/kept); a later pack is given one (`pack now --pins FILE --kept DIR`). Either way it holds exactly the
//! files of the root's packages, and what its format installs them by (deb: the archive's signed indexes): what is
//! missing, what is extra, what is not the file listed and what is no regular file are each named, all at once. What it
//! holds may be the only copy of a version its archive dropped, so a folder that is there is never changed. Which files
//! those are, what each is named, and whether a key signed it, is its format's to say (pkgformat.rs).

use crate::digest::sha256;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

/// The kept folder's name in a pack's out folder.
pub const DIR: &str = "kept";
/// The file in a kept folder that lists the sha256 of each of its files.
pub const SUMS: &str = "SHA256SUMS";
/// The folder of a kept folder that holds the build tools' pinned downloads.
pub const TOOLS: &str = "tools";
/// In the tools folder, the list that names the files of a format's tool folder, where it has one.
pub const TOOL_LIST: &str = "tools.toml";
/// What a kept folder is written through, beside it: renamed to it once it is whole.
const PARTIAL: &str = ".partial";

/// Writes FOLDER: the file FOUND gives each name of WANTED, under that name, with their SHA256SUMS, and TOOLS' files
/// in its tools folder. A name wanted and not found, or found and not wanted, writes nothing. A FOLDER that is there is
/// left as it is: `false` when it holds these package files, refused when it holds others.
pub fn write(
    folder: &Path,
    wanted: &BTreeSet<String>,
    found: &BTreeMap<String, PathBuf>,
    tools: &BTreeMap<String, PathBuf>,
) -> Result<bool, String> {
    let have: BTreeSet<String> = found.keys().cloned().collect();
    none(exactly(
        wanted,
        &have,
        "the root's packages have no file",
        "files of no package of the root",
    ))?;
    if there(folder)? {
        stands(folder, Some(wanted), None)?;
        let sums = read_sums(folder)?;
        let mut other = Vec::new();
        for (name, file) in found {
            if sums.get(name) != Some(&sha256(file)?) {
                other.push(name.as_str());
            }
        }
        if other.is_empty() {
            return Ok(false);
        }
        return Err(left(
            folder,
            &format!("the root installed other bytes: {}", other.join(", ")),
        ));
    }
    let mut name = folder.file_name().unwrap_or_default().to_os_string();
    name.push(PARTIAL);
    let partial = folder.with_file_name(name);
    // a folder by this name is an interrupted write's, never a whole one
    if there(&partial)? {
        fs::remove_dir_all(&partial).map_err(|e| format!("{}: {e}", partial.display()))?;
    }
    fill(&partial, found)?;
    if !tools.is_empty() {
        fill(&partial.join(TOOLS), tools)?;
    }
    fs::rename(&partial, folder)
        .map_err(|e| format!("{} to {}: {e}", partial.display(), folder.display()))?;
    Ok(true)
}

/// Whether FOLDER, where a pack is to keep its files, may stay as it is: absent, or holding the files this pack is bound
/// to keep. WANTED is the files of the pack's pins, none for a pack that pins nothing; GIVEN is the kept folder it
/// installs from. Asked before anything is built.
pub fn stands(
    folder: &Path,
    wanted: Option<&BTreeSet<String>>,
    given: Option<&Path>,
) -> Result<(), String> {
    if !there(folder)? {
        return Ok(());
    }
    let at = folder.display();
    let Some(wanted) = wanted else {
        return Err(format!(
            "{at} keeps the package files of an earlier pack, and a build without pins may install others: it is left as it is; give another --out (osfact pack can install from it: --pins and --kept {at})"
        ));
    };
    check(folder, wanted).map_err(|why| left(folder, &why))?;
    if let Some(given) = given {
        if read_sums(given)? != read_sums(folder)? {
            return Err(left(
                folder,
                &format!("its {SUMS} is not that of {}", given.display()),
            ));
        }
    }
    Ok(())
}

fn left(folder: &Path, why: &str) -> String {
    format!(
        "{} keeps other files than this pack would, and is left as it is (pack into another folder): {why}",
        folder.display()
    )
}

/// FOLDER holds exactly the files WANTED, each a regular file and the one its SHA256SUMS lists, and its tools folder,
/// if it has one, the files its own SHA256SUMS lists; every other case is named, all at once.
pub fn check(folder: &Path, wanted: &BTreeSet<String>) -> Result<(), String> {
    let (present, mut problems) = listing(folder, Some(TOOLS))?;
    let at = folder.display();
    problems.extend(exactly(
        wanted,
        &present,
        &format!("{at} lacks the files of pinned packages"),
        &format!("{at} holds files of no pinned package"),
    ));
    against_sums(folder, &present, wanted, &mut problems);
    let tools = folder.join(TOOLS);
    if tools.symlink_metadata().is_ok_and(|m| m.is_dir()) {
        let (present, irregular) = listing(&tools, None)?;
        problems.extend(irregular);
        against_sums(&tools, &present, &BTreeSet::new(), &mut problems);
    }
    none(problems)
}

/// The files WANTED of a kept folder copied into INTO, each copy held to the folder's SHA256SUMS before anything reads
/// it. The folder is only read.
pub fn take(folder: &Path, wanted: &BTreeSet<String>, into: &Path) -> Result<(), String> {
    check(folder, wanted)?;
    fs::create_dir_all(into).map_err(|e| format!("{}: {e}", into.display()))?;
    for (name, sum) in &read_sums(folder)? {
        let taken = into.join(name);
        copy(&folder.join(name), &taken)?;
        held(&taken, sum)?;
    }
    Ok(())
}

/// The build tool's file NAME in a kept folder, when its tools folder holds it.
pub fn tool(folder: &Path, name: &str) -> Option<PathBuf> {
    let file = folder.join(TOOLS).join(name);
    file.symlink_metadata()
        .is_ok_and(|m| m.is_file())
        .then_some(file)
}

/// The names of the folder's regular files, SHA256SUMS aside.
pub fn files(folder: &Path) -> Result<BTreeSet<String>, String> {
    Ok(listing(folder, None)?.0)
}

/// The regular files of FOLDER, SHA256SUMS aside, and a line for each thing in it that is none (a link, a folder; the
/// folder SUBFOLDER aside).
fn listing(
    folder: &Path,
    subfolder: Option<&str>,
) -> Result<(BTreeSet<String>, Vec<String>), String> {
    let read = |e: std::io::Error| format!("{}: {e}", folder.display());
    let mut names = BTreeSet::new();
    let mut irregular = Vec::new();
    for entry in fs::read_dir(folder).map_err(read)? {
        let entry = entry.map_err(read)?;
        // of the entry itself: a link is not followed
        let kind = entry.file_type().map_err(read)?;
        let name = entry
            .file_name()
            .into_string()
            .map_err(|n| format!("{}: a file name is not text: {n:?}", folder.display()))?;
        if kind.is_dir() && subfolder == Some(name.as_str()) {
            continue;
        }
        if !kind.is_file() {
            irregular.push(format!(
                "{}: {name} is not a regular file",
                folder.display()
            ));
        } else if name != SUMS {
            names.insert(name);
        }
    }
    irregular.sort();
    Ok((names, irregular))
}

/// What of the files PRESENT in FOLDER differs from its SHA256SUMS, into PROBLEMS; a file of ABSENT that is listed and
/// not there is named already.
fn against_sums(
    folder: &Path,
    present: &BTreeSet<String>,
    absent: &BTreeSet<String>,
    problems: &mut Vec<String>,
) {
    let sums = match read_sums(folder) {
        Ok(sums) => sums,
        Err(e) => return problems.push(e),
    };
    let at = folder.display();
    let listed: BTreeSet<String> = sums.keys().cloned().collect();
    let gone: BTreeSet<String> = listed
        .iter()
        .filter(|name| present.contains(*name) || !absent.contains(*name))
        .cloned()
        .collect();
    problems.extend(exactly(
        present,
        &gone,
        &format!("{at}: not listed in {SUMS}"),
        &format!("{at}: listed in {SUMS} and not there"),
    ));
    for (name, sum) in &sums {
        if present.contains(name) {
            held(&folder.join(name), sum).unwrap_or_else(|e| problems.push(e));
        }
    }
}

/// FOLDER, new, with the files of FILES under their names and their SHA256SUMS, written last: one with it is whole.
fn fill(folder: &Path, files: &BTreeMap<String, PathBuf>) -> Result<(), String> {
    fs::create_dir_all(folder).map_err(|e| format!("{}: {e}", folder.display()))?;
    let mut sums = String::new();
    for (name, file) in files {
        let kept = folder.join(name);
        copy(file, &kept)?;
        sums.push_str(&format!("{}  {name}\n", sha256(&kept)?));
    }
    let list = folder.join(SUMS);
    fs::write(&list, sums).map_err(|e| format!("{}: {e}", list.display()))
}

/// Whether anything is at PATH, a link that leads nowhere included.
fn there(path: &Path) -> Result<bool, String> {
    match path.symlink_metadata() {
        Ok(_) => Ok(true),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(format!("{}: {e}", path.display())),
    }
}

fn held(file: &Path, sum: &str) -> Result<(), String> {
    let got = sha256(file)?;
    if got == sum {
        return Ok(());
    }
    Err(format!(
        "{}: sha256 is {got}, {SUMS} says {sum}",
        file.display()
    ))
}

fn copy(from: &Path, to: &Path) -> Result<(), String> {
    fs::copy(from, to)
        .map(|_| ())
        .map_err(|e| format!("{} to {}: {e}", from.display(), to.display()))
}

/// Every name of WANTED and no other in HAVE: a line for what is lacking and one for what is beyond, all of each named.
fn exactly(
    wanted: &BTreeSet<String>,
    have: &BTreeSet<String>,
    lacking: &str,
    beyond: &str,
) -> Vec<String> {
    let list = |a: &BTreeSet<String>, b: &BTreeSet<String>| {
        a.difference(b).cloned().collect::<Vec<_>>().join(", ")
    };
    [(lacking, list(wanted, have)), (beyond, list(have, wanted))]
        .into_iter()
        .filter(|(_, names)| !names.is_empty())
        .map(|(what, names)| format!("{what}: {names}"))
        .collect()
}

fn none(problems: Vec<String>) -> Result<(), String> {
    if problems.is_empty() {
        Ok(())
    } else {
        Err(problems.join("; "))
    }
}

/// The lines of the folder's SHA256SUMS: a sum, two spaces (or a space and `*`), a plain file name (sha256sum(1)).
fn read_sums(folder: &Path) -> Result<BTreeMap<String, String>, String> {
    let file = folder.join(SUMS);
    let text = fs::read_to_string(&file).map_err(|e| format!("{}: {e}", file.display()))?;
    let mut sums = BTreeMap::new();
    for line in text.lines() {
        let refused = || format!("{}: not a line of sha256sum: {line:?}", file.display());
        let (sum, rest) = line.split_once(' ').ok_or_else(refused)?;
        let name = rest.strip_prefix([' ', '*']).ok_or_else(refused)?;
        let hex = sum.len() == 64 && sum.chars().all(|c| matches!(c, '0'..='9' | 'a'..='f'));
        if !hex || name.is_empty() || name.contains('/') || name.starts_with('.') || name == SUMS {
            return Err(refused());
        }
        if sums.insert(name.to_string(), sum.to_string()).is_some() {
            return Err(format!("{}: {name} is listed twice", file.display()));
        }
    }
    Ok(sums)
}
