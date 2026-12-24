//! text-tidy: tracked text holds only stand-ins. `check` refuses anything else and names file, line and kind,
//! never the value (CI logs are public); `mask` puts the stand-ins in.

use std::collections::{BTreeMap, HashSet};
use std::ffi::{OsStr, OsString};
use std::io::Write as _;
use std::os::unix::ffi::OsStringExt as _;
use std::os::unix::fs::{OpenOptionsExt as _, PermissionsExt as _};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use argenv_resolve::InputResolveExt;
use regex::Regex;
use text_tidy::standins::StandIns;
use text_tidy::{allow, find, Found, Value};

use cli::Contract as C;

mod cli;

fn main() -> ExitCode {
    let r = C::parse_and_lint(argenv_resolve::OnProblems::FailOnError);
    if C::HELP.get_from(&r).unwrap_or(false) {
        print!("{}", cli::usage());
        return ExitCode::SUCCESS;
    }
    if C::VERSION.get_from(&r).unwrap_or(false) {
        println!("text-tidy {}", env!("CARGO_PKG_VERSION"));
        return ExitCode::SUCCESS;
    }
    let repo = PathBuf::from(C::REPO.get_from(&r).unwrap_or_else(|| ".".into()));
    let done = match C::COMMAND.get_from(&r).as_deref() {
        Some("check") => check(&repo),
        Some("mask") => match C::MAP.get_from(&r) {
            Some(map) => mask(&repo, Path::new(&map)),
            None => Err("mask takes --map FILE".into()),
        },
        _ => Err(cli::usage()),
    };
    match done {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(why) => {
            eprintln!("text-tidy: {why}");
            ExitCode::from(2)
        }
    }
}

fn check(repo: &Path) -> Result<bool, String> {
    let allowed = allowed(repo)?;
    let mut counts = BTreeMap::new();
    let files = tracked(repo)?;
    for name in &files {
        let shown = shown(name);
        for found in refused(&name.to_string_lossy(), &allowed) {
            println!(
                "{shown}:0: {} in the file's name",
                found.value.kind().word()
            );
            *counts.entry(found.value.kind()).or_insert(0) += 1;
        }
        let path = repo.join(name);
        // a link's target is tracked text too
        let text = match std::fs::read_link(&path) {
            Ok(target) => Some(target.into_os_string().into_vec()),
            Err(_) => read(&path, &shown)?,
        };
        let Some(text) = text else { continue };
        for (number, line) in decoded(&text).lines().enumerate() {
            for found in refused(line, &allowed) {
                println!("{shown}:{}: {}", number + 1, found.value.kind().word());
                *counts.entry(found.value.kind()).or_insert(0) += 1;
            }
        }
    }
    let total: usize = counts.values().sum();
    let by_kind: Vec<String> = counts
        .iter()
        .map(|(kind, n)| format!("{} {n}", kind.word()))
        .collect();
    println!(
        "text-tidy: {} tracked files, {total} values that are no stand-in {}",
        files.len(),
        by_kind.join(", ")
    );
    Ok(total == 0)
}

/// Every tracked file with the stand-ins put in; bytes outside the values are kept as they are. A file holding NUL
/// bytes is never rewritten: it is named, and the run fails.
fn mask(repo: &Path, map_file: &Path) -> Result<bool, String> {
    refuse_inside(repo, map_file)?;
    let allowed = allowed(repo)?;
    let kept = optional(map_file, "the map")?;
    if kept.is_empty() {
        println!("text-tidy: a new map");
    }
    let mut map = StandIns::parse(&kept)?;
    let files = tracked(repo)?;
    // every file is read once first, so that an address written without separators in one file is known from another
    for name in &files {
        if let Some(text) = read(&repo.join(name), &shown(name))? {
            map.mask(&text, &allowed)?;
        }
    }
    save(map_file, &map.text())?;
    let (mut changed, mut left) = (0, 0);
    for name in &files {
        let path = repo.join(name);
        let shown = shown(name);
        let Some(before) = read(&path, &shown)? else {
            continue;
        };
        let masked = map.mask(&before, &allowed)?;
        if masked == before {
            continue;
        }
        if before.contains(&0) {
            println!("not rewritten, it holds NUL bytes: {shown}");
            left += 1;
            continue;
        }
        std::fs::write(&path, masked).map_err(|e| format!("{shown}: {e}"))?;
        println!("masked {shown}");
        changed += 1;
    }
    println!("text-tidy: {changed} files changed, {left} left");
    Ok(left == 0)
}

/// The map is the key back to the values: never a file of the repository it masks.
fn refuse_inside(repo: &Path, map_file: &Path) -> Result<(), String> {
    let folder = match map_file.parent() {
        Some(p) if !p.as_os_str().is_empty() => p,
        _ => Path::new("."),
    };
    let real = |p: &Path| {
        p.canonicalize()
            .map_err(|e| format!("the map's or the repository's folder: {e}"))
    };
    match real(folder)?.starts_with(real(repo)?) {
        true => Err("the map is inside the repository; keep it outside".into()),
        false => Ok(()),
    }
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

fn refused(line: &str, allowed: &HashSet<Value>) -> Vec<Found> {
    find(line)
        .into_iter()
        .filter(|f| !f.value.is_harmless() && !allowed.contains(&f.value))
        .collect()
}

/// A file's name as it may be printed: all that has the shape of a value is covered, whatever stands around it.
fn shown(name: &OsStr) -> String {
    let shapes = Regex::new(
        r"[0-9A-Fa-f]{2}(?:[:_-][0-9A-Fa-f]{2}){5,}|[0-9A-Fa-f]{12,}|[0-9]{1,3}(?:\.[0-9]{1,3}){3}|[0-9A-Fa-f]{0,4}(?::[0-9A-Fa-f]{0,4}){2,}",
    )
    .expect("a fixed pattern");
    shapes
        .replace_all(&name.to_string_lossy(), "***")
        .into_owned()
}

fn allowed(repo: &Path) -> Result<HashSet<Value>, String> {
    allow::parse(&optional(&repo.join(allow::FILE), allow::FILE)?)
}

fn optional(path: &Path, called: &str) -> Result<String, String> {
    match std::fs::read_to_string(path) {
        Ok(text) => Ok(text),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
        Err(e) => Err(format!("{called}: {e}")),
    }
}

/// A tracked file's bytes; none for what is no file here (a link, a submodule, a file deleted and not yet staged).
fn read(path: &Path, called: &str) -> Result<Option<Vec<u8>>, String> {
    let fail = |e: std::io::Error| format!("{called}: {e}");
    match path.symlink_metadata() {
        Ok(m) if m.is_file() => std::fs::read(path).map(Some).map_err(fail),
        Ok(_) => Ok(None),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(fail(e)),
    }
}

fn tracked(repo: &Path) -> Result<Vec<OsString>, String> {
    let out = std::process::Command::new("git")
        .arg("-C")
        .arg(repo)
        .args(["ls-files", "-z"])
        .output()
        .map_err(|e| format!("git: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "git ls-files: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    Ok(out
        .stdout
        .split(|&b| b == 0)
        .filter(|name| !name.is_empty())
        .map(|name| OsString::from_vec(name.to_vec()))
        .collect())
}

/// Written beside and renamed over: a stopped run loses no stand-in.
fn save(path: &Path, text: &str) -> Result<(), String> {
    let fail = |e: std::io::Error| format!("the map: {e}");
    let mut beside = path.as_os_str().to_owned();
    beside.push(".new");
    let beside = PathBuf::from(beside);
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(&beside)
        .map_err(fail)?;
    file.set_permissions(std::fs::Permissions::from_mode(0o600))
        .map_err(fail)?;
    file.write_all(text.as_bytes()).map_err(fail)?;
    file.sync_all().map_err(fail)?;
    std::fs::rename(&beside, path).map_err(fail)
}
