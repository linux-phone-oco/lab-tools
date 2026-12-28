//! Running the plan: every test of the workspace is built, as `cargo test --workspace` builds them (the same
//! features, and a test that no longer compiles stops the check), then the chosen test binaries are run - each in
//! its package's folder, as cargo runs it - side by side, and those rules.toml names alone, one at a time after.
//! None runs for ever: each is ended at its limit and named (rules.toml [[limit]]).

use crate::bounded::{self, Ran};
use crate::graph::Graph;
use crate::plan::Plan;
use crate::rules::{Rules, DEFAULT_LIMIT, UNIT};
use serde::Deserialize;
use std::collections::BTreeMap;
use std::fs::File;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// One built test binary.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Binary {
    pub package: String,
    pub target: String,
    /// A test target of the package's tests folder, not the unit tests of its library or programs.
    pub integration: bool,
    pub program: PathBuf,
    /// The package's folder: where cargo runs it.
    pub dir: PathBuf,
    /// Its ignored tests run too (rules.toml [[include-ignored]]).
    pub include_ignored: bool,
    /// How long it may run (rules.toml [[limit]], else [`DEFAULT_LIMIT`]).
    pub limit: Duration,
}

#[derive(Deserialize)]
struct Message {
    reason: String,
    manifest_path: Option<PathBuf>,
    target: Option<Target>,
    profile: Option<Profile>,
    executable: Option<PathBuf>,
}

#[derive(Deserialize)]
struct Target {
    name: String,
    kind: Vec<String>,
}

#[derive(Deserialize)]
struct Profile {
    test: bool,
}

/// The test binary a line of cargo's messages names, when it names one.
pub fn binary(line: &str, root: &Path, graph: &Graph) -> Result<Option<Binary>, String> {
    let Ok(m) = serde_json::from_str::<Message>(line) else {
        return Ok(None);
    };
    let (Some(manifest), Some(target), Some(program)) = (m.manifest_path, m.target, m.executable)
    else {
        return Ok(None);
    };
    if m.reason != "compiler-artifact" || !m.profile.is_some_and(|p| p.test) {
        return Ok(None);
    }
    let dir = manifest.parent().map(Path::to_path_buf).unwrap_or_default();
    let member = graph
        .members
        .iter()
        .find(|member| root.join(&member.dir) == dir)
        .ok_or_else(|| {
            format!(
                "cargo built a test of {}, which is no member",
                manifest.display()
            )
        })?;
    Ok(Some(Binary {
        package: member.name.clone(),
        integration: target.kind.iter().any(|k| k == "test"),
        target: target.name,
        program,
        dir,
        include_ignored: false,
        limit: DEFAULT_LIMIT,
    }))
}

fn cargo() -> Command {
    Command::new(std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into()))
}

/// Builds every test of the workspace and says which binaries they are.
pub fn build(root: &Path, graph: &Graph) -> Result<Vec<Binary>, String> {
    let mut child = cargo()
        .args([
            "test",
            "--workspace",
            "--locked",
            "--no-run",
            "--message-format=json-render-diagnostics",
        ])
        .current_dir(root)
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|e| format!("cargo test --no-run did not start: {e}"))?;
    let out = child.stdout.take().ok_or("cargo gave no output")?;
    let mut built = Vec::new();
    for line in BufReader::new(out).lines() {
        let line = line.map_err(|e| format!("reading cargo: {e}"))?;
        built.extend(binary(&line, root, graph)?);
    }
    let status = child.wait().map_err(|e| format!("cargo: {e}"))?;
    if !status.success() {
        return Err(format!("cargo test --no-run failed: {status}"));
    }
    all_built(&built, graph)?;
    Ok(built)
}

/// Every package's test targets, counted against what cargo declares: a binary this program failed to see would
/// else be a test that silently never runs.
pub fn all_built(built: &[Binary], graph: &Graph) -> Result<(), String> {
    let wrong: Vec<String> = graph
        .members
        .iter()
        .filter_map(|m| {
            let seen = built.iter().filter(|b| b.package == m.name).count();
            (seen != m.binaries).then(|| {
                format!(
                    "{}: {seen} test binaries of {} test targets",
                    m.name, m.binaries
                )
            })
        })
        .collect();
    if wrong.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "what cargo built is not what it declares - {}",
            wrong.join("; ")
        ))
    }
}

/// The binaries the plan runs: the jobs run side by side (a job's binaries one after another), and those run alone
/// after them. A test target rules.toml names that was not built is an error: a renamed virtual-machine test must
/// not drop out of the check.
pub fn choose(
    built: &[Binary],
    plan: &Plan,
    rules: &Rules,
) -> Result<(Vec<Vec<Binary>>, Vec<Binary>), String> {
    let named = |b: &Binary, package: &str, target: &str| {
        b.package == package
            && match target {
                UNIT => !b.integration,
                target => b.integration && b.target == target,
            }
    };
    let missing: Vec<String> = rules
        .always
        .iter()
        .chain(&rules.alone)
        .map(|t| (&t.package, &t.targets))
        .chain(rules.limit.iter().map(|l| (&l.package, &l.targets)))
        .flat_map(|(package, targets)| targets.iter().map(move |name| (package, name)))
        .filter(|(package, name)| !built.iter().any(|b| named(b, package, name)))
        .map(|(package, name)| format!("{package} {name}"))
        .collect();
    if !missing.is_empty() {
        return Err(format!(
            "{} names test targets that were not built: {}",
            crate::rules::FILE,
            missing.join(", ")
        ));
    }
    let listed = |list: &[crate::rules::Targets], b: &Binary| {
        list.iter()
            .any(|t| t.targets.iter().any(|n| named(b, &t.package, n)))
    };
    let (side_by_side, alone): (Vec<Binary>, Vec<Binary>) = built
        .iter()
        .filter(|b| plan.runs(&b.package, &b.target, b.integration))
        .cloned()
        .map(|mut b| {
            b.include_ignored = listed(&rules.include_ignored, &b);
            if let Some(l) = rules
                .limit
                .iter()
                .find(|l| l.targets.iter().any(|n| named(&b, &l.package, n)))
            {
                b.limit = Duration::from_secs(l.seconds.get());
            }
            b
        })
        .partition(|b| !listed(&rules.alone, b));
    let folder = |b: &Binary| {
        rules
            .shared
            .iter()
            .find(|s| s.targets.iter().any(|n| named(b, &s.package, n)))
            .map(|s| s.folder.as_str())
    };
    let mut jobs: Vec<Vec<Binary>> = Vec::new();
    let mut folders: BTreeMap<&str, usize> = BTreeMap::new();
    for b in side_by_side {
        match folder(&b) {
            Some(f) => match folders.get(f) {
                Some(at) => jobs[*at].push(b),
                None => {
                    folders.insert(f, jobs.len());
                    jobs.push(vec![b]);
                }
            },
            None => jobs.push(vec![b]),
        }
    }
    // the longest first, so one of them is not what the others end up waiting for
    jobs.sort_by_key(|job| !job.iter().any(|b| listed(&rules.first, b)));
    Ok((jobs, alone))
}

/// How one binary ended.
#[derive(Debug)]
pub struct Outcome {
    pub name: String,
    pub end: End,
    pub took: Duration,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum End {
    Passed,
    Failed,
    /// It had not ended at its limit and was ended with all it had started; `last` is the end of what it had said.
    PastLimit {
        limit: Duration,
        last: Vec<String>,
    },
}

/// Runs one binary, its output kept together and said when it ends.
fn run_one(b: &Binary, said: &Mutex<()>) -> Outcome {
    let name = format!("{} {}", b.package, b.target);
    let kept = b.program.with_extension("land-check-out");
    let start = Instant::now();
    let ran = File::create(&kept).and_then(|out| {
        bounded::run(
            Command::new(&b.program)
                .args(b.include_ignored.then_some("--include-ignored"))
                .current_dir(&b.dir)
                .env("CARGO_MANIFEST_DIR", &b.dir)
                .env("CARGO_PKG_NAME", &b.package)
                .stdin(Stdio::null())
                .stdout(out.try_clone()?)
                .stderr(out),
            b.limit,
        )
    });
    let took = start.elapsed();
    let output = std::fs::read(&kept).unwrap_or_default();
    let _ = std::fs::remove_file(&kept);
    let (end, ended) = match ran {
        Ok(Ran::Ended(s)) if s.success() => (End::Passed, "passed".to_string()),
        Ok(Ran::Ended(s)) => (End::Failed, format!("FAILED, {s}")),
        Ok(Ran::PastLimit) => (
            End::PastLimit {
                limit: b.limit,
                last: last_lines(&output),
            },
            format!(
                "ENDED, still running at its limit of {} s",
                b.limit.as_secs()
            ),
        ),
        Err(e) => (End::Failed, format!("FAILED, could not be run: {e}")),
    };
    let _one_at_a_time = said.lock();
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "     Running {name} ({})", b.program.display());
    let _ = out.write_all(&output);
    let _ = writeln!(out, "     {name}: {ended} in {:.1}s", took.as_secs_f64());
    Outcome { name, end, took }
}

/// The end of what a binary said, for the report of one that did not end: libtest names there the test that is
/// still running.
fn last_lines(output: &[u8]) -> Vec<String> {
    const LINES: usize = 15;
    const WIDE: usize = 300;
    let text = String::from_utf8_lossy(output);
    let said: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
    said[said.len().saturating_sub(LINES)..]
        .iter()
        .map(|l| l.chars().take(WIDE).collect())
        .collect()
}

/// The jobs `wide` at a time, then the ones alone, in order. Every binary is run, so one failure hides no other.
pub fn run(jobs: &[Vec<Binary>], alone: &[Binary], wide: usize) -> Vec<Outcome> {
    let said = Mutex::new(());
    let done = Mutex::new(Vec::new());
    let next = AtomicUsize::new(0);
    std::thread::scope(|scope| {
        for _ in 0..wide.max(1).min(jobs.len()) {
            scope.spawn(|| {
                while let Some(job) = jobs.get(next.fetch_add(1, Ordering::Relaxed)) {
                    for b in job {
                        let outcome = run_one(b, &said);
                        if let Ok(mut done) = done.lock() {
                            done.push(outcome);
                        }
                    }
                }
            });
        }
    });
    let mut outcomes = done.into_inner().unwrap_or_default();
    outcomes.extend(alone.iter().map(|b| run_one(b, &said)));
    outcomes
}

/// The documentation tests of the whole workspace: cargo test runs them, and no binary of the build holds them.
pub fn doc_tests(root: &Path) -> Result<(), String> {
    let ran = bounded::run(
        cargo()
            .args(["test", "--workspace", "--locked", "--doc"])
            .current_dir(root)
            .stdin(Stdio::null()),
        DEFAULT_LIMIT,
    )
    .map_err(|e| format!("cargo test --doc could not be run: {e}"))?;
    match ran {
        Ran::Ended(status) if status.success() => Ok(()),
        Ran::Ended(status) => Err(format!("cargo test --doc failed: {status}")),
        Ran::PastLimit => Err(format!(
            "cargo test --doc was ended, still running at its limit of {} s; what it said is above",
            DEFAULT_LIMIT.as_secs()
        )),
    }
}

/// How one binary that was ended at its limit is named in the verdict.
fn past_limit(o: &Outcome, limit: Duration, last: &[String]) -> String {
    let head = format!(
        "  {}: limit {} s, ended after {:.1} s",
        o.name,
        limit.as_secs(),
        o.took.as_secs_f64()
    );
    if last.is_empty() {
        return format!("{head}; it said nothing");
    }
    let last: String = last.iter().map(|l| format!("\n    | {l}")).collect();
    format!("{head}; its last output:{last}")
}

/// The failures and the binaries ended at their limit by name, else the slowest binaries for whoever tunes
/// rules.toml.
pub fn verdict(outcomes: &[Outcome]) -> Result<String, String> {
    let failed: Vec<&str> = outcomes
        .iter()
        .filter(|o| o.end == End::Failed)
        .map(|o| o.name.as_str())
        .collect();
    let hung: Vec<String> = outcomes
        .iter()
        .filter_map(|o| match &o.end {
            End::PastLimit { limit, last } => Some(past_limit(o, *limit, last)),
            _ => None,
        })
        .collect();
    let mut wrong = Vec::new();
    if !failed.is_empty() {
        wrong.push(format!(
            "{} test binaries failed: {}",
            failed.len(),
            failed.join(", ")
        ));
    }
    if !hung.is_empty() {
        wrong.push(format!(
            "{} test binaries did not end within their limit and were ended:\n{}",
            hung.len(),
            hung.join("\n")
        ));
    }
    if !wrong.is_empty() {
        return Err(wrong.join("\n"));
    }
    let mut slowest: Vec<&Outcome> = outcomes.iter().collect();
    slowest.sort_by_key(|o| std::cmp::Reverse(o.took));
    let slowest: Vec<String> = slowest
        .iter()
        .take(5)
        .map(|o| format!("{} {:.1}s", o.name, o.took.as_secs_f64()))
        .collect();
    Ok(format!(
        "{} test binaries passed; slowest: {}",
        outcomes.len(),
        slowest.join(", ")
    ))
}
