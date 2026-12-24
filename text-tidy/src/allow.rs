//! A repository's exceptions, never a value in them. Two forms, a line each, each with its reason:
//!
//! - `KIND COUNT PATH  # reason`: exactly COUNT values of that kind in that file pass; one more or one fewer fails,
//!   so the list only says what is there.
//! - `public KIND FILE KEY  # reason`: the value declared at KEY of the TOML file FILE is public. It passes
//!   everywhere in the repository and is never masked; a file or key that is not there is an error.

use std::collections::BTreeMap;
#[cfg(feature = "allow")]
use std::path::{Component, Path};

use crate::{Kind, Value};

/// The file read from a repository's root.
pub const FILE: &str = "text-tidy-allow.txt";

/// Path and kind to the count excused.
pub type Exceptions = BTreeMap<(String, Kind), usize>;

/// Where a public value is declared.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Declared {
    pub kind: Kind,
    pub file: String,
    pub key: String,
    line: usize,
}

/// The values a repository declares public.
#[derive(Debug, Default)]
pub struct Public(Vec<Value>);

impl Public {
    /// A serial number is the same in either case.
    pub fn holds(&self, value: &Value) -> bool {
        self.0.iter().any(|v| match (v, value) {
            (Value::Serial(a), Value::Serial(b)) => a.eq_ignore_ascii_case(b),
            _ => v == value,
        })
    }
}

/// What a repository excuses.
#[derive(Debug, Default)]
pub struct Allow {
    pub excused: Exceptions,
    pub public: Public,
    /// Where each public value is declared: what a run says it publishes.
    pub declared: Vec<Declared>,
}

fn bad(line: usize, why: &str) -> String {
    format!("{FILE}:{line}: {why}")
}

/// The exceptions and the declarations a list holds. A line without a reason or a part is refused by its number.
pub fn parse(text: &str) -> Result<(Exceptions, Vec<Declared>), String> {
    let mut excused = Exceptions::new();
    let mut declared = Vec::new();
    for (number, line) in (1..).zip(text.lines()) {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let bad = |why: &str| bad(number, why);
        let (entry, reason) = line.split_once("  #").ok_or_else(|| bad("no reason"))?;
        if reason.trim().is_empty() {
            return Err(bad("no reason"));
        }
        let entry = entry.trim();
        if let Some(rest) = entry.strip_prefix("public ") {
            let words: Vec<&str> = rest.split_whitespace().collect();
            let [kind, file, key] = words[..] else {
                return Err(bad("not public KIND FILE KEY"));
            };
            // an address says where someone is: only a serial number is ever declared public
            let kind = Kind::of_word(kind)
                .filter(|&k| k == Kind::Serial)
                .ok_or_else(|| bad("only a serial can be public"))?;
            declared.push(Declared {
                kind,
                file: file.into(),
                key: key.into(),
                line: number,
            });
            continue;
        }
        let mut words = entry.splitn(3, ' ');
        let (Some(kind), Some(count), Some(path)) = (words.next(), words.next(), words.next())
        else {
            return Err(bad("not KIND COUNT PATH"));
        };
        let kind = Kind::of_word(kind).ok_or_else(|| bad("no such kind"))?;
        let count = count
            .parse()
            .ok()
            .filter(|&n| n > 0)
            .ok_or_else(|| bad("no count"))?;
        if excused
            .insert((path.trim().to_string(), kind), count)
            .is_some()
        {
            return Err(bad("this path and kind stand already"));
        }
    }
    Ok((excused, declared))
}

/// Whether the file is one git tracks in the repository, and a regular one: what is declared public is in the
/// repository for all to read, not beside it.
#[cfg(feature = "allow")]
fn tracked_file(root: &Path, file: &str) -> bool {
    let regular = root
        .join(file)
        .symlink_metadata()
        .is_ok_and(|m| m.is_file());
    regular
        && std::process::Command::new("git")
            .arg("-C")
            .arg(root)
            .args(["ls-files", "--error-unmatch", "--", file])
            .output()
            .is_ok_and(|o| o.status.success())
}

/// The value at a declaration's file and key, in the repository at `root`.
#[cfg(feature = "allow")]
fn value_of(root: &Path, d: &Declared) -> Result<Value, String> {
    let bad = |why: &str| bad(d.line, why);
    let inside = Path::new(&d.file)
        .components()
        .all(|c| matches!(c, Component::Normal(_)));
    if !inside {
        return Err(bad("the file is not a path inside the repository"));
    }
    if !tracked_file(root, &d.file) {
        return Err(bad("the declaring file is not a tracked regular file"));
    }
    let text = std::fs::read_to_string(root.join(&d.file))
        .map_err(|e| bad(&format!("the declaring file: {e}")))?;
    // the parser's message quotes the line it stopped at: it is not passed on
    let table: toml::Table = text
        .parse()
        .map_err(|_| bad("the declaring file is not TOML"))?;
    let mut keys = d.key.split('.');
    let first = keys.next().and_then(|k| table.get(k));
    let at = keys.fold(first, |at, k| at.and_then(|v| v.get(k)));
    let said = at
        .and_then(toml::Value::as_str)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| bad("no text at that key"))?;
    Ok(Value::Serial(said.into()))
}

/// What the repository at `root` excuses; nothing when it has no list.
#[cfg(feature = "allow")]
pub fn load(root: &Path) -> Result<Allow, String> {
    let text = match std::fs::read_to_string(root.join(FILE)) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Allow::default()),
        Err(e) => return Err(format!("{FILE}: {e}")),
    };
    let (excused, declared) = parse(&text)?;
    let public = declared
        .iter()
        .map(|d| value_of(root, d))
        .collect::<Result<_, _>>()?;
    Ok(Allow {
        excused,
        public: Public(public),
        declared,
    })
}
