//! What cargo's graph does not know, declared as data (rules.toml beside this crate's manifest): who reads
//! another crate's files, who runs another crate's program, which tests always run and which run alone.

use crate::graph::Graph;
use serde::Deserialize;
use std::collections::BTreeSet;
use std::num::NonZeroU64;
use std::path::Path;
use std::time::Duration;

pub const FILE: &str = ".github/land-check/rules.toml";

/// In [[alone]] and [[limit]], the unit tests of a package's library and programs, which have no test target's name.
pub const UNIT: &str = "(unit)";

/// How long a test target may run where no [[limit]] says otherwise: past it the target is taken to hang. It is
/// over four times the slowest such target seen on the lab machine under load (272 s, lpoco-attended's `attended`,
/// land-check's own lines of 2026-12), so that load alone refuses nothing.
pub const DEFAULT_LIMIT: Duration = Duration::from_secs(20 * 60);

#[derive(Debug, Clone, Default, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
pub struct Rules {
    /// File names whose change runs the whole workspace, in any folder.
    pub whole_names: Vec<String>,
    #[serde(default)]
    pub reads: Vec<Read>,
    #[serde(default)]
    pub runs: Vec<Runs>,
    #[serde(default)]
    pub always: Vec<Targets>,
    #[serde(default)]
    pub alone: Vec<Targets>,
    /// The longest to run, started first among those side by side. It orders, and leaves nothing out.
    #[serde(default)]
    pub first: Vec<Targets>,
    /// Tests that use one folder: run one after another, beside the others.
    #[serde(default)]
    pub shared: Vec<Shared>,
    /// Tests whose ignored tests run here too: the lab machine has what the tests' shell does not give. It adds no
    /// binary to the check, it says how one that runs is run.
    #[serde(default)]
    pub include_ignored: Vec<Targets>,
    /// Tests whose place is not the check of the change in hand: they run where `runs` says, and here when a
    /// path of theirs changed.
    #[serde(default)]
    pub elsewhere: Vec<Elsewhere>,
    #[serde(default)]
    pub not_a_read: Vec<NotARead>,
    /// Tests that may run for another time than [`DEFAULT_LIMIT`].
    #[serde(default)]
    pub limit: Vec<Limit>,
}

/// Test targets of one package and how long each may run.
#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Limit {
    pub package: String,
    pub targets: Vec<String>,
    /// Of each target by itself, from its start.
    pub seconds: NonZeroU64,
    pub why: String,
}

/// Who reads or runs, as rules.toml writes it: `crate` (its code, or what is compiled into it: what depends on it
/// follows), `crate:tests` (its tests only) or `crate:TARGET` (one test target of it).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reader<'a> {
    Crate(&'a str),
    Tests(&'a str),
    Target(&'a str, &'a str),
}

impl<'a> Reader<'a> {
    pub fn of(written: &'a str) -> Reader<'a> {
        match written.split_once(':') {
            None => Reader::Crate(written),
            Some((c, "tests")) => Reader::Tests(c),
            Some((c, target)) => Reader::Target(c, target),
        }
    }

    /// A target as [[alone]] and [[limit]] name it: a test target's name, or [`UNIT`].
    fn of_target(package: &'a str, target: &'a str) -> Reader<'a> {
        match target {
            UNIT => Reader::Crate(package),
            target => Reader::Target(package, target),
        }
    }

    pub fn package(&self) -> &'a str {
        match self {
            Reader::Crate(c) | Reader::Tests(c) | Reader::Target(c, _) => c,
        }
    }
}

/// Crates whose tests or code read files of another crate's folder.
#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Read {
    /// A file, or a folder with a slash at the end, from the workspace's root.
    pub path: Option<String>,
    /// Or every file of this name.
    pub name: Option<String>,
    pub readers: Vec<String>,
    /// Where the reading is: the file that does it.
    pub by: String,
}

impl Read {
    pub fn matches(&self, path: &str) -> bool {
        match (&self.path, &self.name) {
            (Some(p), _) => under(p, path),
            (None, Some(n)) => path.rsplit('/').next() == Some(n.as_str()),
            (None, None) => false,
        }
    }
}

/// Crates whose tests build and run programs of crates they do not depend on.
#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Runs {
    /// Crates by name, or every crate whose name starts so, written with a `*` at the end (`lpoco*`): a new member
    /// of a family is in without being listed.
    pub programs: Vec<String>,
    pub readers: Vec<String>,
    pub by: String,
}

impl Runs {
    pub fn names(&self, package: &str) -> bool {
        self.programs.iter().any(|p| named(p, package))
    }
}

fn named(pattern: &str, package: &str) -> bool {
    match pattern.strip_suffix('*') {
        Some(start) => package.starts_with(start),
        None => package == pattern,
    }
}

/// Test targets of one package.
#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Targets {
    pub package: String,
    pub targets: Vec<String>,
    pub why: String,
}

/// Test targets of one package that use one folder.
#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Shared {
    pub folder: String,
    pub package: String,
    pub targets: Vec<String>,
}

/// Test targets moved out of the per-change check.
#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Elsewhere {
    pub package: String,
    pub targets: Vec<String>,
    /// Where and when they run instead, and what says so loudly when they fail.
    pub runs: String,
    /// The paths whose change brings them back into the check, as [[reads]] writes a path.
    pub paths: Vec<String>,
}

impl Elsewhere {
    pub fn brought_back_by(&self, file: &str) -> bool {
        self.paths.iter().any(|p| under(p, file))
    }
}

/// Whether `path` is `rule`'s: the file itself, or anything of a folder written with a slash at the end.
fn under(rule: &str, path: &str) -> bool {
    match rule.strip_suffix('/') {
        // a folder's rule covers the folder's own name too, as a source writes it (`"health/suite"`)
        Some(folder) => path == folder || path.starts_with(rule),
        None => path == rule,
    }
}

/// A path in a source that names another crate's folder and reads nothing of it.
#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
pub struct NotARead {
    pub package: String,
    pub path: String,
    pub why: String,
}

impl Rules {
    pub fn parse(text: &str) -> Result<Rules, String> {
        toml::from_str(text).map_err(|e| format!("{FILE}: {e}"))
    }

    pub fn read(root: &Path) -> Result<Rules, String> {
        let text = std::fs::read_to_string(root.join(FILE)).map_err(|e| format!("{FILE}: {e}"))?;
        Rules::parse(&text)
    }

    /// Fails on a rule that names a crate, a test target or a path that is not there: a rename would else make it
    /// match nothing and quietly run less.
    pub fn check(&self, root: &Path, graph: &Graph) -> Result<(), String> {
        let mut wrong = Vec::new();
        let mut readers: Vec<Reader> = Vec::new();
        for r in &self.reads {
            readers.extend(r.readers.iter().map(|w| Reader::of(w)));
            match (&r.path, &r.name) {
                (Some(p), None) if !root.join(p).exists() => {
                    wrong.push(format!("no such path: {p}"))
                }
                (Some(_), None) | (None, Some(_)) => {}
                _ => wrong.push(format!("a [[reads]] names a path or a name: {}", r.by)),
            }
        }
        for r in &self.runs {
            wrong.extend(
                r.programs
                    .iter()
                    .filter(|p| !graph.members.iter().any(|m| named(p, &m.name)))
                    .map(|p| format!("no such crate: {p}")),
            );
            readers.extend(r.readers.iter().map(|w| Reader::of(w)));
        }
        for t in self.alone.iter() {
            readers.extend(t.targets.iter().map(|n| Reader::of_target(&t.package, n)));
        }
        let mut limited = BTreeSet::new();
        for l in &self.limit {
            for n in &l.targets {
                readers.push(Reader::of_target(&l.package, n));
                if !limited.insert((&l.package, n)) {
                    wrong.push(format!("two limits: {} {n}", l.package));
                }
            }
        }
        for t in self
            .always
            .iter()
            .chain(&self.first)
            .chain(&self.include_ignored)
        {
            readers.extend(t.targets.iter().map(|n| Reader::Target(&t.package, n)));
        }
        for t in &self.shared {
            readers.extend(t.targets.iter().map(|n| Reader::Target(&t.package, n)));
        }
        for t in &self.elsewhere {
            readers.extend(t.targets.iter().map(|n| Reader::Target(&t.package, n)));
            wrong.extend(
                t.paths
                    .iter()
                    .filter(|p| !root.join(p).exists())
                    .map(|p| format!("no such path: {p}")),
            );
        }
        readers.extend(self.not_a_read.iter().map(|n| Reader::Crate(&n.package)));
        for r in readers {
            match (graph.member(r.package()), r) {
                (None, _) => wrong.push(format!("no such crate: {}", r.package())),
                (Some(m), Reader::Target(c, t)) if !m.tests.contains(t) => {
                    wrong.push(format!("no such test target: {c} {t}"))
                }
                _ => {}
            }
        }
        if wrong.is_empty() {
            Ok(())
        } else {
            Err(format!("{FILE}: {}", wrong.join("; ")))
        }
    }
}
