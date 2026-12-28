//! Gathering: every report the phone keeps that the lab machine does not have yet, brought into devlab's state
//! (reports.rs), and every run not yet filed, filed into the tables of the device's own base (the lab repository, when it
//! has a devicebase.toml: test_results, a row per test, and test_runs, a row per run with its counts), else of
//! linux-phone-oco/docs, under the system that wrote it (which_system.rs). Nothing is retyped: the rows are the
//! report's lines. No report goes into a lab's repository; a lab that still keeps some under tests/results keeps
//! them as they are.

use crate::device::Device;
use crate::phone::Phone;
use crate::{reports, which_system};
use anyhow::{bail, Context, Result};
use lpoco_host::watch_status::{System, Waiting};
use lpoco_manifest::OwnSystem;

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::Command;

/// What files one run into the picture's tables: the picture's own named record, test-run (docs'
/// records/test-run.sql: every line of the report a test_results row, the run's test_runs row counted
/// from them, a failure in one of the phone's known gaps counted apart). devlab says only the run, the
/// report and the gaps (its manifest's [health] gaps); tad writes each as a literal of its type and
/// keeps the rows only if every rule of the tables holds. How a run is filed is the picture's to say.
pub fn filing(run: &str, report: &Path, gaps: &[String], system: Option<System>) -> Vec<String> {
    let mut args = vec![
        "record".into(),
        "test-run".into(),
        "--run".into(),
        run.into(),
        "--report".into(),
        report.to_string_lossy().into_owned(),
        "--gaps".into(),
        gaps.join(","),
    ];
    if let Some(system) = system {
        args.extend(["--system".into(), system.word().into()]);
    }
    args
}

/// Whether the picture's test-run record takes `--system`, as tad lists its parameters: a record written before
/// reports said their system has no way to hold it.
fn takes_system(docs: &Path) -> Result<bool> {
    let listed = tad(docs, &["statements"])?;
    Ok(listed.lines().any(|line| {
        line.trim_start()
            .strip_prefix("test-run ")
            .is_some_and(|rest| {
                let parameters = rest.split("  - ").next().unwrap_or_default();
                parameters.contains("--system ")
            })
    }))
}

fn filed(docs: &Path) -> BTreeSet<String> {
    std::fs::read_to_string(docs.join("data/test_runs.json"))
        .unwrap_or_default()
        .lines()
        .filter_map(|l| serde_json::from_str::<serde_json::Value>(l).ok())
        .filter_map(|v| v["id"].as_str().map(str::to_string))
        .collect()
}

fn tad(docs: &Path, args: &[&str]) -> Result<String> {
    let out = Command::new("tad")
        .args(args)
        .current_dir(docs)
        .output()
        .context("running tad (is it installed? linux-phone-oco/docs: bin/install-tad.sh)")?;
    if !out.status.success() {
        bail!(
            "tad {} refused: {}{}",
            args.first().unwrap_or(&""),
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// The picture makes again what follows from its tables, by its own target (what `land` runs after a rebase).
fn regen(docs: &Path) -> Result<()> {
    let out = Command::new("make")
        .arg("land-regen")
        .current_dir(docs)
        .output()
        .context("running make")?;
    if !out.status.success() {
        bail!(
            "make land-regen refused: {}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
    }
    Ok(())
}

/// The records the picture derives its tables by, in order: its named records derive-* (records/
/// derive-*.sql), run by name through tad. devlab knows none of them - what a part's status is, is the
/// picture's to say.
pub fn derivations(docs: &Path) -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(docs.join("records"))
        .map(|d| {
            d.filter_map(|e| e.ok())
                .filter_map(|e| {
                    let name = e.file_name().to_string_lossy().into_owned();
                    name.strip_suffix(".sql")
                        .filter(|n| n.starts_with("derive-"))
                        .map(str::to_string)
                })
                .collect()
        })
        .unwrap_or_default();
    v.sort();
    v
}

/// The reports in `results` whose run the picture's database does not hold yet, the oldest first.
fn pending(results: &Path, docs: &Path) -> Result<Vec<PathBuf>> {
    let have = filed(docs);
    let mut reports: Vec<PathBuf> = std::fs::read_dir(results)
        .with_context(|| format!("reading {}", results.display()))?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| reports::run_of(n).is_some())
        })
        .filter(|p| !have.contains(&run_name(p)))
        .collect();
    reports.sort();
    Ok(reports)
}

/// The name a kept report is filed under.
fn run_name(report: &Path) -> String {
    report
        .file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

/// Files the reports in `results` that the picture's database does not hold yet, through tad, each under the system
/// it was judged to be of when it was brought;then what the picture derives from them is made again. Where the picture's record cannot
/// name a system, only the phone's own is filed - a candidate's health filed unnamed would read as the phone's - and
/// the rest wait, counted in `waiting`. The runs filed.
pub fn file(
    results: &Path,
    docs: &Path,
    gaps: &[String],
    own: Option<&OwnSystem>,
    waiting: &mut Waiting,
) -> Result<Vec<String>> {
    let reports = pending(results, docs)?;
    waiting.unfiled = reports.len() as u32;
    waiting.base_cannot_name = 0;
    if reports.is_empty() {
        return Ok(Vec::new());
    }
    let named = takes_system(docs)?;
    let mut done = Vec::new();
    for p in reports {
        let run = run_name(&p);
        let system = which_system::of_kept(&p, own)?;
        let p = p.canonicalize()?;
        if !named && system != System::Own {
            waiting.base_cannot_name += 1;
            continue;
        }
        let args = filing(&run, &p, gaps, named.then_some(system));
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        tad(docs, &args).with_context(|| format!("filing {run}"))?;
        done.push(run);
    }
    if !done.is_empty() {
        // what the picture derives from its runs - each record it names derive-* - follows them
        for rule in derivations(docs) {
            tad(docs, &["record", &rule]).with_context(|| format!("deriving by {rule}"))?;
        }
        regen(docs)?;
    }
    Ok(done)
}

/// What the lab at `dir` declares as the phone's own system, as it is there now; where no manifest is there, as the
/// device was read.
fn own_system(dir: &Path, device: &Device) -> Result<Option<OwnSystem>> {
    let manifest = dir.join(crate::device::MANIFEST);
    if !manifest.is_file() {
        return Ok(device.own_system.clone());
    }
    Ok(Device::load(Some(&manifest), dir)?.0.own_system)
}

/// Where the runs are filed: the device's own base, or docs' database.
#[derive(Debug, PartialEq)]
pub enum Target {
    /// The lab repository is the device's tad base (it has a devicebase.toml): runs, rows and reports
    /// are one change in the lab.
    OwnBase,
    /// docs' database, at this place - the old way, and what `--docs` asks for.
    Docs(PathBuf),
}

/// Chooses the target: `--docs` says docs, whatever the lab has; else the lab's own base when it has a
/// devicebase.toml; else docs beside the lab (../docs).
pub fn target(here: &Path, docs: Option<PathBuf>) -> Target {
    match docs {
        Some(d) => Target::Docs(d),
        None if here.join("devicebase.toml").is_file() => Target::OwnBase,
        None => Target::Docs(here.join("../docs")),
    }
}

/// What one gathering did.
pub struct Gathered {
    /// In words.
    pub said: String,
    /// The runs it filed.
    pub filed: Vec<String>,
}

/// Gathering, whole: the phone's reports brought into the lab machine's state, every unfiled run of them filed through
/// tad - into the lab's own base when it is one, else into docs. With `land`, in devlab's own clone(s) - the lab for a
/// base, docs otherwise - each through `land`. `waiting` is left at what the records do not hold, whether it went
/// through or not.
pub fn gather(
    device: &Device,
    here: &Path,
    docs: Option<PathBuf>,
    land: bool,
    waiting: &mut Waiting,
) -> Result<Gathered> {
    let target = target(here, docs);
    let under = device.state_dir().join("places");
    let lab = if land {
        Some(Place::at_main(here, &under)?)
    } else {
        None
    };
    let lab_dir = lab.as_ref().map_or(here.to_path_buf(), |p| p.dir.clone());
    // the picture's place (a clone of docs for the old way); the lab itself when it is the base
    let (picture, picture_dir) = match &target {
        Target::OwnBase => (None, lab_dir.clone()),
        Target::Docs(d) if land => {
            let p = Place::at_main(d, &under)?;
            let dir = p.dir.clone();
            (Some(p), dir)
        }
        Target::Docs(d) => (None, d.clone()),
    };
    let kept = reports::dir(device);
    std::fs::create_dir_all(&kept)?;
    let own = own_system(&lab_dir, device)?;
    let (mut said, brought) = match Phone::find(device) {
        // what a lab that has not moved its reports still holds in git keeps its name
        Ok(p) => {
            let in_git = lab_dir.join("tests/results");
            let brought = reports::fetch(&p, &kept, &in_git, own.as_ref())?;
            (
                format!("brought from the phone: {}", brought.len()),
                brought,
            )
        }
        Err(e) => (
            format!("the phone is not reachable ({e:#}): filing what is kept here"),
            Vec::new(),
        ),
    };
    // the base files a run by its name and holds no boot id: a report whose name is filed already is kept, not filed,
    // though it may be another start's - so it is said
    let new: Vec<String> = pending(&kept, &picture_dir)?
        .iter()
        .map(|p| run_name(p))
        .collect();
    let taken: Vec<&str> = brought
        .iter()
        .filter_map(|name| name.strip_suffix(".jsonl"))
        .filter(|run| !new.iter().any(|n| n == run))
        .collect();
    if !taken.is_empty() {
        said += &format!(
            "; not filed, their run is filed already: {}",
            taken.join(" ")
        );
    }
    let filed = file(
        &kept,
        &picture_dir,
        &device.health.gaps.components(),
        own.as_ref(),
        waiting,
    )?;
    if waiting.base_cannot_name > 0 {
        said += &format!(
            "; {} wait: the record test-run takes no --system",
            waiting.base_cannot_name
        );
    }
    let into = match &target {
        Target::OwnBase => format!("the device's own base ({})", picture_dir.display()),
        Target::Docs(_) => format!("docs ({})", picture_dir.display()),
    };
    said += &format!(
        "; filed through tad into {into}: {} runs {}",
        filed.len(),
        filed.join(" ")
    );
    if let Some(lab) = lab {
        let codename = &device.device.codename;
        let stamp = filed.last().cloned().unwrap_or_else(|| "reports".into());
        // with docs the lab itself has nothing to take: its reports stay on this machine
        if lab.land(
            &format!("gathered/{stamp}"),
            &format!(
                "{} runs of {codename}'s own health reports filed into its base",
                filed.len()
            ),
        )? {
            said += "; landed in the lab";
        }
        if let Some(picture) = picture {
            if picture.land(
                &format!("filed/{codename}-{stamp}"),
                &format!(
                    "{} runs of {codename} filed by devlab, from the phone's own reports",
                    filed.len()
                ),
            )? {
                said += "; landed in docs - its face is drawn again by itself";
            }
        }
    }
    // only now are they the records': a filing whose landing failed leaves them waiting
    waiting.unfiled -= filed.len() as u32;
    Ok(Gathered { said, filed })
}

/// A place devlab lands into: its own clone, never one a person or an agent works in - two hands in one
/// clone once merged each other's changes under one commit.
pub struct Place {
    pub dir: PathBuf,
}

fn git(dir: &Path, args: &[&str]) -> Result<String> {
    let out = Command::new("git").args(args).current_dir(dir).output()?;
    if !out.status.success() {
        bail!(
            "git {} in {}: {}",
            args.join(" "),
            dir.display(),
            String::from_utf8_lossy(&out.stderr)
        );
    }
    // its answer is a URL handed to the next git command
    let said = String::from_utf8(out.stdout).map_err(|_| {
        anyhow::anyhow!(
            "git {} in {}: its output is not text (UTF-8)",
            args.join(" "),
            dir.display()
        )
    })?;
    Ok(said.trim().to_string())
}

impl Place {
    /// devlab's own clone of the repository `of` is a clone of, at its main as GitHub has it now.
    pub fn at_main(of: &Path, under: &Path) -> Result<Place> {
        let url = git(of, &["remote", "get-url", "origin"])?;
        let name = url
            .trim_end_matches(".git")
            .rsplit('/')
            .next()
            .unwrap_or("place")
            .to_string();
        let dir = under.join(name);
        if !dir.join(".git").exists() {
            std::fs::create_dir_all(under)?;
            git(under, &["clone", "-q", &url, &dir.to_string_lossy()])?;
        }
        git(&dir, &["fetch", "-q", "origin"])?;
        git(&dir, &["checkout", "-q", "-f", "main"])?;
        git(&dir, &["reset", "-q", "--hard", "origin/main"])?;
        git(&dir, &["clean", "-q", "-fd"])?;
        Ok(Place { dir })
    }

    /// Lands what changed here: its own branch, one commit signed by devlab - the record of the work - and
    /// `land`, which waits for every check. No ocoeco: linux-phone keeps no glimpses since 2026-11-17, and
    /// depends on ocoeco for nothing (docs decision 2026-11-17-the-face-from-docs-own-data). Nothing changed,
    /// nothing landed.
    pub fn land(&self, branch: &str, summary: &str) -> Result<bool> {
        if git(&self.dir, &["status", "--porcelain"])?.is_empty() {
            return Ok(false);
        }
        git(&self.dir, &["checkout", "-q", "-B", branch])?;
        // the record says who did it: devlab, by itself
        // what a step says goes to the journal and, where it fails, into the error the watcher records
        let run = |c: &mut Command| -> Result<()> {
            let program = c.get_program().to_string_lossy().into_owned();
            let out = c
                .env("GIT_AUTHOR_NAME", "devlab")
                .env("GIT_COMMITTER_NAME", "devlab")
                .env("GIT_AUTHOR_EMAIL", "agent@creation-guidelines")
                .env("GIT_COMMITTER_EMAIL", "agent@creation-guidelines")
                .env("OCOECO_BY", "devlab")
                .current_dir(&self.dir)
                .output()
                .with_context(|| format!("running {program}"))?;
            let said = format!(
                "{}{}",
                String::from_utf8_lossy(&out.stdout),
                String::from_utf8_lossy(&out.stderr)
            );
            eprint!("{said}");
            if !out.status.success() {
                bail!("{program}: {}", said.trim());
            }
            Ok(())
        };
        let message = format!("docs: {summary}");
        let landed = run(Command::new("git").args(["add", "-A"]))
            .and_then(|()| run(Command::new("git").args(["commit", "-q", "-m", &message])))
            .and_then(|()| {
                run(Command::new("land")
                    .arg("--no-manual")
                    .env("LAND_RELEASE", "0"))
            });
        if let Err(e) = landed {
            // a landing that did not go through leaves nothing behind: its pull request is closed and
            // its branch deleted, so that the next try - from main as it then is - starts clean
            let _ = Command::new("gh")
                .args(["pr", "close", branch, "--delete-branch"])
                .current_dir(&self.dir)
                .output();
            let _ = git(&self.dir, &["checkout", "-q", "-f", "main"]);
            return Err(e.context(format!("landing {} did not go through", self.dir.display())));
        }
        let _ = git(&self.dir, &["checkout", "-q", "-f", "main"]);
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_git_answer_that_is_not_text_is_an_error_naming_the_command() {
        use std::os::unix::ffi::OsStrExt;
        let dir = std::env::temp_dir().join(format!("lpoco-gather-bytes-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        git(&dir, &["init", "-q"]).unwrap();
        // a remote URL as git keeps it: any bytes
        let added = Command::new("git")
            .args(["remote", "add", "origin"])
            .arg(std::ffi::OsStr::from_bytes(b"/srv/\x80"))
            .current_dir(&dir)
            .status()
            .unwrap();
        assert!(added.success());
        let why = git(&dir, &["remote", "get-url", "origin"])
            .expect_err("0x80 is no UTF-8")
            .to_string();
        let _ = std::fs::remove_dir_all(&dir);
        assert!(
            why.contains("remote get-url") && why.contains("not text"),
            "{why}"
        );
    }

    #[test]
    fn the_picture_says_what_it_derives() {
        let d = std::env::temp_dir().join(format!("devlab-derive-{}", std::process::id()));
        std::fs::create_dir_all(d.join("records")).unwrap();
        for f in [
            "derive-b.sql",
            "derive-a.sql",
            "test-run.sql",
            "derive-notes.md",
        ] {
            std::fs::write(d.join("records").join(f), "").unwrap();
        }
        assert_eq!(derivations(&d), ["derive-a", "derive-b"]);
        assert!(
            derivations(&d.join("none")).is_empty(),
            "a picture with nothing to derive"
        );
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn the_lab_files_into_its_own_base_when_it_is_one() {
        let d = std::env::temp_dir().join(format!("devlab-target-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        assert_eq!(
            target(&d, None),
            Target::Docs(d.join("../docs")),
            "no devicebase.toml: docs beside the lab, as before"
        );
        std::fs::write(d.join("devicebase.toml"), "parts = 1\n").unwrap();
        assert_eq!(target(&d, None), Target::OwnBase);
        assert_eq!(
            target(&d, Some("/x/docs".into())),
            Target::Docs("/x/docs".into()),
            "--docs asks for the old path, whatever the lab has"
        );
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_run_is_filed_by_the_pictures_own_record() {
        let gaps = ["camera-rear".to_string(), "o'gap".to_string()];
        let report = Path::new("/r/it's.jsonl");
        let named = filing("20261117-010000", report, &gaps, Some(System::NotKnown));
        assert_eq!(named[8..], ["--system", "not_known"]);
        let a = filing("20261117-010000", report, &gaps, None);
        assert_eq!(
            a,
            [
                "record",
                "test-run",
                "--run",
                "20261117-010000",
                "--report",
                "/r/it's.jsonl",
                "--gaps",
                "camera-rear,o'gap"
            ],
            "devlab says the values; tad writes them as literals"
        );
    }
}
