//! The workspace as cargo knows it: each member, its folder, and the members it depends on by path - normal,
//! build and dev dependencies alike (`cargo metadata` lists all three).

use serde::Deserialize;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::Command;

/// One member of the workspace.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Member {
    pub name: String,
    /// Its folder from the workspace's root, without a slash at the end (`health`).
    pub dir: String,
    /// The members it depends on, any kind.
    pub deps: BTreeSet<String>,
    /// The test targets of its tests folder.
    pub tests: BTreeSet<String>,
    /// How many of its targets `cargo test` builds a test binary of.
    pub binaries: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Graph {
    pub members: Vec<Member>,
}

#[derive(Deserialize)]
struct Metadata {
    packages: Vec<Package>,
    workspace_root: PathBuf,
}

#[derive(Deserialize)]
struct Package {
    name: String,
    manifest_path: PathBuf,
    dependencies: Vec<Dependency>,
    #[serde(default)]
    targets: Vec<Target>,
}

#[derive(Deserialize)]
struct Target {
    name: String,
    kind: Vec<String>,
    /// Whether cargo test tests it.
    #[serde(default)]
    test: bool,
}

#[derive(Deserialize)]
struct Dependency {
    path: Option<PathBuf>,
}

impl Graph {
    /// Asks `cargo metadata` about the workspace at `root`.
    pub fn read(root: &Path) -> Result<Graph, String> {
        let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
        let out = Command::new(cargo)
            .args(["metadata", "--format-version", "1", "--no-deps", "--locked"])
            .current_dir(root)
            .output()
            .map_err(|e| format!("cargo metadata did not start: {e}"))?;
        if !out.status.success() {
            return Err(format!(
                "cargo metadata failed: {}",
                String::from_utf8_lossy(&out.stderr)
            ));
        }
        Graph::parse(&out.stdout)
    }

    pub fn parse(json: &[u8]) -> Result<Graph, String> {
        let said: Metadata =
            serde_json::from_slice(json).map_err(|e| format!("cargo metadata: {e}"))?;
        let dir_of = |manifest: &Path| -> Result<String, String> {
            manifest
                .parent()
                .and_then(|d| d.strip_prefix(&said.workspace_root).ok())
                .and_then(Path::to_str)
                .filter(|d| !d.is_empty())
                .map(str::to_string)
                .ok_or_else(|| {
                    format!(
                        "{} is in no folder of its own under {}",
                        manifest.display(),
                        said.workspace_root.display()
                    )
                })
        };
        let mut folders = Vec::new();
        for p in &said.packages {
            folders.push((
                said.workspace_root.join(dir_of(&p.manifest_path)?),
                p.name.clone(),
            ));
        }
        let mut members = Vec::new();
        for p in &said.packages {
            members.push(Member {
                name: p.name.clone(),
                dir: dir_of(&p.manifest_path)?,
                deps: p
                    .dependencies
                    .iter()
                    .filter_map(|d| d.path.as_ref())
                    .filter_map(|at| folders.iter().find(|(f, _)| f == at))
                    .map(|(_, name)| name.clone())
                    .collect(),
                tests: p
                    .targets
                    .iter()
                    .filter(|t| t.kind.iter().any(|k| k == "test"))
                    .map(|t| t.name.clone())
                    .collect(),
                binaries: p
                    .targets
                    .iter()
                    .filter(|t| t.test && !t.kind.iter().any(|k| k == "custom-build"))
                    .count(),
            });
        }
        Ok(Graph { members })
    }

    pub fn member(&self, name: &str) -> Option<&Member> {
        self.members.iter().find(|m| m.name == name)
    }

    /// The member whose folder holds `path` (from the root), the innermost when folders nest.
    pub fn owner(&self, path: &str) -> Option<&Member> {
        self.members
            .iter()
            .filter(|m| {
                path.strip_prefix(&m.dir)
                    .is_some_and(|rest| rest.starts_with('/'))
            })
            .max_by_key(|m| m.dir.len())
    }

    /// `name` and every member it depends on, however far.
    pub fn closure(&self, name: &str) -> BTreeSet<String> {
        let mut seen = BTreeSet::new();
        let mut next = vec![name.to_string()];
        while let Some(n) = next.pop() {
            if !seen.insert(n.clone()) {
                continue;
            }
            if let Some(m) = self.member(&n) {
                next.extend(m.deps.iter().cloned());
            }
        }
        seen
    }
}
