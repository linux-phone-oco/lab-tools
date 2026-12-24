//! Which tests a change can break. Pure: the changed paths, cargo's graph and the declared rules in; the plan
//! out. Anything not known means the whole workspace.

use crate::changed::Changed;
use crate::graph::Graph;
use crate::rules::{Reader, Rules};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fmt;

/// Why a crate's tests are run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Why {
    /// A file of its own folder changed.
    Touched(String),
    /// It reads a changed file of another crate's folder.
    Reads(String),
    /// Its tests run this changed crate's program.
    Runs(String),
    /// It depends on this changed crate.
    DependsOn(String),
}

impl fmt::Display for Why {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Why::Touched(file) => write!(f, "touched {file}"),
            Why::Reads(file) => write!(f, "reads {file}"),
            Why::Runs(program) => write!(f, "runs {program}'s program"),
            Why::DependsOn(on) => write!(f, "depends on {on}"),
        }
    }
}

/// What of one crate is run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Tested {
    pub why: Why,
    /// The test targets run; none named means every test of the crate.
    pub only: Option<BTreeSet<String>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Scope {
    /// Every crate, for this reason.
    Whole(String),
    /// These crates, each with what of it and why.
    Part(BTreeMap<String, Tested>),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Plan {
    pub scope: Scope,
    /// Test targets run whatever changed (the virtual-machine tests).
    pub always: Vec<(String, Vec<String>)>,
    /// Test targets not run here, whatever the scope, and where each runs instead.
    pub elsewhere: Vec<(String, String, String)>,
    /// How many crates the workspace has.
    pub crates: usize,
}

/// Adds all of `package`, or only `target` of it; says whether all of it is new.
fn add(hit: &mut BTreeMap<String, Tested>, package: &str, target: Option<&str>, why: Why) -> bool {
    match (hit.get_mut(package), target) {
        (None, _) => {
            let only = target.map(|t| BTreeSet::from([t.to_string()]));
            hit.insert(package.to_string(), Tested { why, only });
            target.is_none()
        }
        (Some(t), None) if t.only.is_some() => {
            *t = Tested { why, only: None };
            true
        }
        (Some(t), Some(target)) => {
            if let Some(only) = &mut t.only {
                only.insert(target.to_string());
            }
            false
        }
        (Some(_), None) => false,
    }
}

/// The crates the changed files can break, or why it is the whole.
fn affected(
    files: &BTreeSet<String>,
    graph: &Graph,
    rules: &Rules,
) -> Result<BTreeMap<String, Tested>, String> {
    let mut hit = BTreeMap::new();
    // the crates whose own behaviour may differ: what depends on them and what runs their programs follows
    let mut changed: VecDeque<String> = VecDeque::new();
    for file in files {
        let name = file.rsplit('/').next().unwrap_or(file);
        if rules.whole_names.iter().any(|n| n == name) {
            return Err(format!("{file} changed"));
        }
        let owner = graph
            .owner(file)
            .ok_or_else(|| format!("{file} changed, which is in no crate's folder"))?;
        if add(&mut hit, &owner.name, None, Why::Touched(file.clone())) {
            changed.push_back(owner.name.clone());
        }
    }
    for file in files {
        for read in rules.reads.iter().filter(|r| r.matches(file)) {
            for reader in &read.readers {
                let why = Why::Reads(file.clone());
                match Reader::of(reader) {
                    // compiled in, or read by the crate's own code: its behaviour may differ, also when a
                    // test-only read already had it in (the queue passes each crate once)
                    Reader::Crate(c) => {
                        add(&mut hit, c, None, why);
                        changed.push_back(c.to_string());
                    }
                    // read by its tests only: nothing that depends on it can see a difference
                    Reader::Tests(c) => {
                        add(&mut hit, c, None, why);
                    }
                    Reader::Target(c, t) => {
                        add(&mut hit, c, Some(t), why);
                    }
                }
            }
        }
    }
    let mut spread = BTreeSet::new();
    while let Some(on) = changed.pop_front() {
        if !spread.insert(on.clone()) {
            continue;
        }
        for m in graph.members.iter().filter(|m| m.deps.contains(&on)) {
            add(&mut hit, &m.name, None, Why::DependsOn(on.clone()));
            // also when its own tests were already in by a test-only read: now its behaviour may differ
            changed.push_back(m.name.clone());
        }
        for runs in rules.runs.iter().filter(|r| r.names(&on)) {
            for reader in &runs.readers {
                let why = Why::Runs(on.clone());
                match Reader::of(reader) {
                    Reader::Crate(c) | Reader::Tests(c) => add(&mut hit, c, None, why),
                    Reader::Target(c, t) => add(&mut hit, c, Some(t), why),
                };
            }
        }
    }
    Ok(hit)
}

pub fn plan(changed: &Changed, graph: &Graph, rules: &Rules) -> Plan {
    let scope = match changed {
        Changed::Unknown(why) => Scope::Whole(why.clone()),
        Changed::Files(files) => match affected(files, graph, rules) {
            Ok(hit) => Scope::Part(hit),
            Err(why) => Scope::Whole(why),
        },
    };
    Plan {
        scope,
        always: rules
            .always
            .iter()
            .map(|t| (t.package.clone(), t.targets.clone()))
            .collect(),
        elsewhere: elsewhere(changed, rules),
        crates: graph.members.len(),
    }
}

/// The moved tests whose paths did not change. When the change is not known, none is left out.
fn elsewhere(changed: &Changed, rules: &Rules) -> Vec<(String, String, String)> {
    let Changed::Files(files) = changed else {
        return Vec::new();
    };
    rules
        .elsewhere
        .iter()
        .filter(|e| !files.iter().any(|f| e.brought_back_by(f)))
        .flat_map(|e| {
            e.targets
                .iter()
                .map(|t| (e.package.clone(), t.clone(), e.runs.clone()))
        })
        .collect()
}

impl Plan {
    /// The whole, when there is a reason the graph and the rules could not see.
    pub fn or_whole(mut self, why: Option<String>) -> Plan {
        if let (Some(why), Scope::Part(_)) = (why, &self.scope) {
            self.scope = Scope::Whole(why);
        }
        self
    }

    fn always_runs(&self, package: &str, target: &str) -> bool {
        self.always
            .iter()
            .any(|(p, t)| p == package && t.iter().any(|t| t == target))
    }

    /// Whether the tests of a binary are run: `integration` is a test target, else the unit tests of a library or
    /// a program.
    pub fn runs(&self, package: &str, target: &str, integration: bool) -> bool {
        let moved = integration
            && self
                .elsewhere
                .iter()
                .any(|(p, t, _)| p == package && t == target);
        if moved {
            return false;
        }
        match &self.scope {
            Scope::Whole(_) => true,
            Scope::Part(crates) => {
                let planned = crates.get(package).is_some_and(|t| match &t.only {
                    None => true,
                    Some(only) => integration && only.contains(target),
                });
                planned || (integration && self.always_runs(package, target))
            }
        }
    }

    /// What the check says it ran: the crates tested and why, or why the whole.
    pub fn statement(&self) -> String {
        let mut said = self.ran();
        for (package, target, runs) in &self.elsewhere {
            said.push_str(&format!("; not run here: {package} {target} (runs {runs})"));
        }
        said
    }

    fn ran(&self) -> String {
        match &self.scope {
            Scope::Whole(why) => format!(
                "land-check: ran the tests of the whole workspace ({} crates) because {why}",
                self.crates
            ),
            Scope::Part(crates) => {
                let named: Vec<String> = crates
                    .iter()
                    .map(|(name, t)| match &t.only {
                        None => format!("{name} ({})", t.why),
                        Some(only) => {
                            let only: Vec<&str> = only.iter().map(String::as_str).collect();
                            format!("{name} only {} ({})", only.join(" "), t.why)
                        }
                    })
                    .collect();
                let always: Vec<String> = self
                    .always
                    .iter()
                    .filter(|(p, _)| crates.get(p).is_none_or(|t| t.only.is_some()))
                    .map(|(p, t)| format!("{p} {}", t.join(" ")))
                    .collect();
                let all = crates.values().filter(|t| t.only.is_none()).count();
                let mut said = format!(
                    "land-check: ran every test of {all} of {} crates and the named tests of {} more - {}",
                    self.crates,
                    crates.len() - all,
                    named.join(", ")
                );
                if !always.is_empty() {
                    said.push_str(&format!(
                        "; virtual-machine tests, always: {}",
                        always.join(", ")
                    ));
                }
                said.push_str(
                    "; the other crates' tests were built and not run; documentation tests of all",
                );
                said
            }
        }
    }
}
