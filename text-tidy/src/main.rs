//! text-tidy: tracked text holds only stand-ins. `check` refuses anything else and names file, line and kind,
//! never the value (CI logs are public); `mask` puts the stand-ins in. Exit 0: nothing left; 1: something is;
//! 2: it could not be done.

use std::collections::{BTreeMap, HashSet};
use std::ffi::{OsStr, OsString};
use std::os::unix::ffi::OsStringExt as _;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use regex::Regex;
use text_tidy::allow::{self, Allow, Public};
use text_tidy::map::{self, Start};
use text_tidy::standins::StandIns;
use text_tidy::{find, Kind};

use cli::Command;

mod cli;

fn main() -> ExitCode {
    let done = cli::read(std::env::args().skip(1).collect()).and_then(|command| match command {
        Command::Say(text) => {
            print!("{text}");
            Ok(true)
        }
        Command::Check { repo, map } => check(&top_of(&repo)?, map.as_deref()),
        Command::Mask { repo, map, start } => mask(&top_of(&repo)?, &map, start),
    });
    match done {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(why) => {
            eprintln!("text-tidy: {why}");
            ExitCode::from(2)
        }
    }
}

/// One thing found in a file: the line (0: the name itself) and the kind.
struct At {
    line: usize,
    kind: Kind,
}

/// Every value in one text that is neither harmless nor declared public, and every name of the map.
fn refused(text: &str, names: Option<&StandIns>, first_line: usize, public: &Public) -> Vec<At> {
    let mut found = Vec::new();
    for (number, line) in text.lines().enumerate() {
        let line_number = number + first_line;
        found.extend(
            find(line)
                .into_iter()
                .filter(|f| !f.value.is_harmless() && !public.holds(&f.value))
                .map(|f| At {
                    line: line_number,
                    kind: f.value.kind(),
                }),
        );
        let names = names.map_or(0, |m| m.names_in(line));
        found.extend((0..names).map(|_| At {
            line: line_number,
            kind: Kind::Name,
        }));
    }
    found
}

/// A tracked file as the check reads it.
struct Tracked {
    name: OsString,
    path: String,
    shown: String,
    /// Its bytes; a link's target; none for what is no file here.
    bytes: Option<Vec<u8>>,
    link: bool,
}

fn files(repo: &Path) -> Result<Vec<Tracked>, String> {
    tracked(repo)?
        .into_iter()
        .map(|name| {
            let shown = shown(&name);
            let at = repo.join(&name);
            // a link's target is tracked text too
            let (bytes, link) = match std::fs::read_link(&at) {
                Ok(target) => (Some(target.into_os_string().into_vec()), true),
                Err(_) => (read(&at, &shown)?, false),
            };
            Ok(Tracked {
                path: name.to_string_lossy().into_owned(),
                name,
                shown,
                bytes,
                link,
            })
        })
        .collect()
}

/// What one file holds: in its name, then in its text.
fn held(file: &Tracked, names: Option<&StandIns>, public: &Public) -> Vec<At> {
    let mut found = refused(&file.path, names, 0, public);
    found.iter_mut().for_each(|at| at.line = 0);
    if let Some(bytes) = &file.bytes {
        found.extend(refused(&decoded(bytes), names, 1, public));
    }
    found
}

fn counted(found: &[At]) -> BTreeMap<Kind, usize> {
    let mut counts = BTreeMap::new();
    for at in found {
        *counts.entry(at.kind).or_insert(0) += 1;
    }
    counts
}

fn say(shown: &str, at: &At) {
    let where_ = if at.line == 0 {
        " in the file's name"
    } else {
        ""
    };
    println!("{shown}:{}: {}{where_}", at.line, at.kind.word());
}

fn check(repo: &Path, map_file: Option<&Path>) -> Result<bool, String> {
    let Allow {
        excused,
        public,
        declared,
    } = allow::load(repo)?;
    // what is published on purpose is said at every run, by where it stands and never by value
    for d in &declared {
        println!(
            "text-tidy: public {} declared at {} {}",
            d.kind.word(),
            shown(OsStr::new(&d.file)),
            d.key
        );
    }
    let names = match map_file {
        Some(path) => {
            let names = map::read(path)?;
            if names.is_none() {
                println!("text-tidy: no map here, names are not checked");
            }
            names
        }
        None => None,
    };
    let files = files(repo)?;
    let mut totals = BTreeMap::new();
    let mut used = HashSet::new();
    let mut stale = 0;
    for file in &files {
        let found = held(file, names.as_ref(), &public);
        let counts = counted(&found);
        for (&kind, &count) in &counts {
            let key = (file.path.clone(), kind);
            let allowed = excused.get(&key).copied();
            used.insert(key);
            if allowed == Some(count) {
                continue;
            }
            found
                .iter()
                .filter(|at| at.kind == kind)
                .for_each(|at| say(&file.shown, at));
            if let Some(allowed) = allowed {
                println!(
                    "{}: {}: {allowed} excused, {count} found",
                    file.shown,
                    kind.word()
                );
            }
            *totals.entry(kind).or_insert(0) += count;
        }
    }
    // without the map no name is seen, so an exception for one cannot be judged
    for (path, kind) in excused.keys() {
        if !used.contains(&(path.clone(), *kind)) && (*kind != Kind::Name || names.is_some()) {
            println!(
                "{}: an exception for {} {}, and none is there",
                allow::FILE,
                kind.word(),
                shown(OsStr::new(path))
            );
            stale += 1;
        }
    }
    let total: usize = totals.values().sum();
    let by_kind: Vec<String> = totals
        .iter()
        .map(|(kind, n)| format!("{} {n}", kind.word()))
        .collect();
    println!(
        "text-tidy: {} tracked files, {total} values that are no stand-in {}",
        files.len(),
        by_kind.join(", ")
    );
    Ok(total == 0 && stale == 0)
}

/// Every tracked file with the stand-ins put in; bytes outside the values are kept as they are. What cannot be
/// rewritten is named and fails the run: a file holding NUL bytes or in UTF-16, a link, a value in a file's name,
/// and a file whose exceptions no longer count what is there.
fn mask(repo: &Path, map_file: &Path, start: Start) -> Result<bool, String> {
    let Allow {
        excused, public, ..
    } = allow::load(repo)?;
    let files = files(repo)?;
    // which kinds of each file stay as they are
    let skips = |file: &Tracked, found: &BTreeMap<Kind, usize>| -> (HashSet<Kind>, Vec<Kind>) {
        let mut skip = HashSet::new();
        let mut off = Vec::new();
        for ((path, kind), count) in &excused {
            if path == &file.path {
                skip.insert(*kind);
                if found.get(kind) != Some(count) {
                    off.push(*kind);
                }
            }
        }
        (skip, off)
    };
    let utf16 = |bytes: &[u8]| matches!(bytes, [0xff, 0xfe, ..] | [0xfe, 0xff, ..]);
    // the map is written before any file: a stopped run leaves no stand-in without its value
    map::locked(map_file, start, |map| {
        for file in &files {
            if let Some(bytes) = file.bytes.as_ref().filter(|b| !utf16(b)) {
                let (skip, _) = skips(file, &BTreeMap::new());
                map.mask(bytes, &skip, &public)?;
            }
        }
        Ok(())
    })?;
    let (changed, left) = map::locked(map_file, Start::Existing, |map| {
        let (mut changed, mut left) = (0, 0);
        for file in &files {
            let found = held(file, Some(map), &public);
            let (skip, off) = skips(file, &counted(&found));
            for kind in &off {
                println!(
                    "not masked, its exception counts another number of {}: {}",
                    kind.word(),
                    file.shown
                );
            }
            left += off.len();
            let open: Vec<&At> = found.iter().filter(|at| !skip.contains(&at.kind)).collect();
            if open.iter().any(|at| at.line == 0) {
                println!("not renamed, a value is in the name: {}", file.shown);
                left += 1;
            }
            // every file is tried, one the check finds nothing in too: a known value may stand there bare
            let Some(before) = &file.bytes else { continue };
            if utf16(before) {
                if open.iter().any(|at| at.line > 0) {
                    println!("not rewritten, it is UTF-16: {}", file.shown);
                    left += 1;
                }
                continue;
            }
            let masked = map.mask(before, &skip, &public)?;
            if &masked == before {
                continue;
            }
            let cannot = if file.link {
                Some("it is a link")
            } else if before.contains(&0) {
                Some("it holds NUL bytes")
            } else {
                None
            };
            if let Some(why) = cannot {
                println!("not rewritten, {why}: {}", file.shown);
                left += 1;
                continue;
            }
            std::fs::write(repo.join(&file.name), masked)
                .map_err(|e| format!("{}: {e}", file.shown))?;
            println!("masked {}", file.shown);
            changed += 1;
        }
        Ok((changed, left))
    })?;
    println!("text-tidy: {changed} files changed, {left} left");
    Ok(left == 0)
}

/// A file's text: UTF-16 by its byte order mark, else UTF-8 with what is not kept readable around it.
fn decoded(bytes: &[u8]) -> String {
    let utf16 = |rest: &[u8], unit: fn([u8; 2]) -> u16| {
        let units: Vec<u16> = rest.as_chunks::<2>().0.iter().map(|&c| unit(c)).collect();
        String::from_utf16_lossy(&units)
    };
    match bytes {
        [0xff, 0xfe, rest @ ..] => utf16(rest, u16::from_le_bytes),
        [0xfe, 0xff, rest @ ..] => utf16(rest, u16::from_be_bytes),
        _ => String::from_utf8_lossy(bytes).into_owned(),
    }
}

/// A file's name as it may be printed: all that has the shape of a value is covered, whatever stands around it.
fn shown(name: &OsStr) -> String {
    let shapes = Regex::new(
        r"[0-9A-Fa-f]{1,2}(?:[:_-][0-9A-Fa-f]{1,2}){5,}|[0-9A-Fa-f]{4}(?:\.[0-9A-Fa-f]{4}){2}|[0-9A-Fa-f]{12,}|[0-9]{1,3}(?:\.[0-9]{1,3}){3}|[0-9A-Fa-f]{0,4}(?::[0-9A-Fa-f]{0,4}){2,}",
    )
    .expect("a fixed pattern");
    let name = name.to_string_lossy();
    let mut covered = shapes.replace_all(&name, "***").into_owned();
    for found in find(&covered).into_iter().rev() {
        if !found.value.is_harmless() {
            covered.replace_range(found.start..found.end, "***");
        }
    }
    covered
}

/// A tracked file's bytes; none for what is no file here (a submodule, a file deleted and not yet staged).
fn read(path: &Path, called: &str) -> Result<Option<Vec<u8>>, String> {
    let fail = |e: std::io::Error| format!("{called}: {e}");
    match path.symlink_metadata() {
        Ok(m) if m.is_file() => std::fs::read(path).map(Some).map_err(fail),
        Ok(_) => Ok(None),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(fail(e)),
    }
}

fn git(repo: &Path, args: &[&str]) -> Result<Vec<u8>, String> {
    let out = std::process::Command::new("git")
        .arg("-C")
        .arg(repo)
        .args(args)
        .output()
        .map_err(|e| format!("git: {e}"))?;
    match out.status.success() {
        true => Ok(out.stdout),
        false => Err("git: the folder is no work tree of a repository".into()),
    }
}

/// The work tree's top, wherever inside it the run was asked for.
fn top_of(repo: &Path) -> Result<PathBuf, String> {
    let mut said = git(repo, &["rev-parse", "--show-toplevel"])?;
    if said.last() == Some(&b'\n') {
        said.pop();
    }
    Ok(PathBuf::from(OsString::from_vec(said)))
}

fn tracked(repo: &Path) -> Result<Vec<OsString>, String> {
    Ok(git(repo, &["ls-files", "-z"])?
        .split(|&b| b == 0)
        .filter(|name| !name.is_empty())
        .map(|name| OsString::from_vec(name.to_vec()))
        .collect())
}
