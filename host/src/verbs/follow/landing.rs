//! Landing the pin follow moved: lab.toml with the pin moved is staged where the new host reads it, the landing is
//! proved possible before a program is touched, and after the check the pin is landed by `land`.

use crate::measure::on_path;
use crate::state::{declared_lab_text, State};
use lpoco_host::follow;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command as Proc;

/// lab.toml with the pin moved, written where the new host reads it from.
pub(super) fn stage_lab(st: &State, pinned: &str, newest: &str) -> Result<String, String> {
    let text = declared_lab_text(st)?;
    let bumped = follow::bump_pin(&text, pinned, newest)
        .ok_or_else(|| format!("{} has no line `lpoco = \"{pinned}\"` to move", st.lab_path))?;
    let staged = format!("{}/.cache/lpoco-host/follow/lab.toml", st.home);
    fs::write(&staged, &bumped).map_err(|e| format!("cannot write {staged}: {e}"))?;
    Ok(staged)
}

/// The landing is possible before a program is touched: lab.toml lies in a clone that has an origin, and `land` is found.
pub(super) fn preflight_landing(st: &State) -> Result<(), String> {
    let lab = Path::new(&st.lab_path);
    let dir = lab.parent().unwrap_or(Path::new("."));
    let origin = Proc::new("git")
        .arg("-C")
        .arg(dir)
        .args(["remote", "get-url", "origin"])
        .output();
    if !origin.is_ok_and(|o| o.status.success()) {
        return Err(format!(
            "{} is not in a clone with an origin: the pin could not be landed, nothing is changed",
            st.lab_path
        ));
    }
    if on_path(&st.path, "land").is_none() {
        return Err(
            "`land` is not on PATH: the pin could not be landed, nothing is changed".into(),
        );
    }
    Ok(())
}

/// Lands the pin: a fresh clone of the lab's repository, one commit on a branch of its own signed lab-host-follow,
/// and `land` (which checks it, merges it and reads main back).
pub(super) fn land_pin(st: &State, pinned: &str, newest: &str) -> Result<(), String> {
    let lab = Path::new(&st.lab_path);
    let dir = lab.parent().unwrap_or(Path::new("."));
    let git = |dir: &Path, args: &[&str]| -> Result<String, String> {
        let o = Proc::new("git")
            .arg("-C")
            .arg(dir)
            .args([
                "-c",
                &format!("user.name={}", follow::SIGNER),
                "-c",
                &format!("user.email={}@localhost", follow::SIGNER),
            ])
            .args(args)
            .output()
            .map_err(|e| format!("cannot run git: {e}"))?;
        if o.status.success() {
            // a path and an address handed on to the next git command
            let said = String::from_utf8(o.stdout)
                .map_err(|_| format!("git {}: its output is not text (UTF-8)", args.join(" ")))?;
            Ok(said.trim().to_string())
        } else {
            Err(format!(
                "git {}: {}",
                args.join(" "),
                String::from_utf8_lossy(&o.stderr).trim()
            ))
        }
    };
    let top = PathBuf::from(git(dir, &["rev-parse", "--show-toplevel"])?);
    let rel = lab
        .canonicalize()
        .map_err(|e| format!("{}: {e}", lab.display()))?;
    let rel = rel
        .strip_prefix(top.canonicalize().map_err(|e| e.to_string())?)
        .map_err(|_| "lab.toml is outside its repository".to_string())?
        .to_path_buf();
    let origin = git(&top, &["remote", "get-url", "origin"])?;
    let work = PathBuf::from(format!("{}/.cache/lpoco-host/follow/pin", st.home));
    let _ = fs::remove_dir_all(&work);
    git(
        Path::new("."),
        &["clone", "--quiet", &origin, &work.to_string_lossy()],
    )?;
    let branch = format!("lab-host-follow-{newest}");
    git(&work, &["checkout", "-q", "-b", &branch])?;
    let file = work.join(&rel);
    let text =
        fs::read_to_string(&file).map_err(|e| format!("cannot read {}: {e}", file.display()))?;
    let bumped = follow::bump_pin(&text, pinned, newest).ok_or_else(|| {
        format!(
            "main's {} has no line `lpoco = \"{pinned}\"`: someone moved the pin",
            rel.display()
        )
    })?;
    fs::write(&file, bumped).map_err(|e| format!("cannot write {}: {e}", file.display()))?;
    git(
        &work,
        &[
            "commit",
            "-q",
            "-am",
            &format!("chore(lab): follow the family to lpoco {newest}"),
        ],
    )?;
    let status = Proc::new("land")
        .current_dir(&work)
        .status()
        .map_err(|e| format!("cannot run land: {e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("land failed ({status})"))
    }
}
