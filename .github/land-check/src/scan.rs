//! A read rules.toml does not declare: a path into another crate's folder, written in a crate's Rust source, that
//! neither cargo's graph nor a rule covers. Such a tree runs the whole workspace. It sees paths written as text
//! (`"health/suite/x"`, `"../health/build.sh"`), and in a source that climbs out of its crate the folder named on
//! its own (`join("..").join("tone")`). A path a source takes from data or a variable it cannot see.

use crate::graph::{Graph, Member};
use crate::rules::{Reader, Rules};
use std::fmt;
use std::path::Path;
use std::process::Command;

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Undeclared {
    pub package: String,
    /// The source file that names the path.
    pub file: String,
    pub path: String,
}

impl fmt::Display for Undeclared {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{} names {}, a read rules.toml does not declare for {}",
            self.file, self.path, self.package
        )
    }
}

/// The paths into another member's folder `text` names, each with that member: the folder and a slash, at the start
/// of a string or after `../`, up to the string's end; and the folder on its own where the text climbs out to it
/// (`"../X"`, `join("..").join("X")`, `.parent().unwrap().join("X")`).
pub fn named_paths(text: &str, others: &[&Member]) -> Vec<(String, String)> {
    // one chain of calls, however rustfmt broke it over lines
    let chained: String = text.chars().filter(|c| !c.is_whitespace()).collect();
    let mut found = Vec::new();
    for other in others {
        let climbing = [
            format!("join(\"..\").join(\"{}\")", other.dir),
            format!(".parent().unwrap().join(\"{}\")", other.dir),
            format!("../{}\"", other.dir),
        ];
        if climbing.iter().any(|c| chained.contains(c.as_str())) {
            found.push((other.dir.clone(), other.name.clone()));
        }
        let needle = format!("{}/", other.dir);
        for (at, _) in text.match_indices(&needle) {
            let before = &text[..at];
            if !(before.ends_with('"') || before.ends_with("../")) {
                continue;
            }
            let rest = &text[at..];
            let end = rest
                .find(|c: char| c.is_whitespace() || "\"'{}()<>,;`\\".contains(c))
                .unwrap_or(rest.len());
            let path = rest[..end].trim_end_matches(['.', ':']);
            found.push((path.to_string(), other.name.clone()));
        }
    }
    found
}

/// The test target a source file of `dir` is the root of, when it is one; a file of the src folder is the crate's
/// code; anything else (a test's shared module) may be read by every test.
fn read_by(reader: Reader, package: &str, dir: &str, file: &str) -> bool {
    let inside = file
        .strip_prefix(dir)
        .and_then(|f| f.strip_prefix('/'))
        .unwrap_or(file);
    let target = inside
        .strip_prefix("tests/")
        .and_then(|f| f.strip_suffix("/main.rs").or_else(|| f.strip_suffix(".rs")))
        .filter(|t| !t.contains('/'));
    let code = inside.starts_with("src/") || inside == "build.rs";
    reader.package() == package
        && match reader {
            Reader::Crate(_) => true,
            // a test-only rule does not cover the crate's code: what depends on the crate would read it too
            Reader::Tests(_) => !code,
            Reader::Target(_, t) => target == Some(t),
        }
}

fn covered(
    rules: &Rules,
    graph: &Graph,
    member: &Member,
    file: &str,
    named: &(String, String),
) -> bool {
    let (path, owner) = (named.0.as_str(), named.1.as_str());
    let name = path.rsplit('/').next().unwrap_or(path);
    let by = |readers: &[String]| {
        readers
            .iter()
            .any(|w| read_by(Reader::of(w), &member.name, &member.dir, file))
    };
    rules.whole_names.iter().any(|n| n == name)
        || graph.closure(&member.name).contains(owner)
        || rules
            .reads
            .iter()
            .any(|r| r.matches(path) && by(&r.readers))
        || rules.runs.iter().any(|r| r.names(owner) && by(&r.readers))
        || rules
            .not_a_read
            .iter()
            .any(|n| n.package == member.name && n.path == path)
}

/// The Rust sources of `dir` git knows or would add.
fn sources(root: &Path, dir: &str) -> Result<Vec<String>, String> {
    let out = Command::new("git")
        .args([
            "ls-files",
            "-z",
            "--cached",
            "--others",
            "--exclude-standard",
            "--",
            dir,
        ])
        .current_dir(root)
        .output()
        .map_err(|e| format!("git did not start: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "git ls-files failed: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    Ok(String::from_utf8_lossy(&out.stdout)
        .split('\0')
        .filter(|f| f.ends_with(".rs"))
        .map(str::to_string)
        .collect())
}

/// Every undeclared read in the workspace's sources. Only a path that is there counts: a string like it in a
/// fixture of another meaning names nothing.
pub fn undeclared(root: &Path, graph: &Graph, rules: &Rules) -> Result<Vec<Undeclared>, String> {
    let mut found = Vec::new();
    for member in &graph.members {
        let others: Vec<&Member> = graph
            .members
            .iter()
            .filter(|m| m.name != member.name)
            .collect();
        for file in sources(root, &member.dir)? {
            // a file deleted and not yet staged is still listed
            let Ok(text) = std::fs::read_to_string(root.join(&file)) else {
                continue;
            };
            for named in named_paths(&text, &others) {
                if root.join(&named.0).exists() && !covered(rules, graph, member, &file, &named) {
                    found.push(Undeclared {
                        package: member.name.clone(),
                        file: file.clone(),
                        path: named.0,
                    });
                }
            }
        }
    }
    found.sort();
    found.dedup();
    Ok(found)
}
