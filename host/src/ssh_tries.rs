//! The tries at a way round the door that ssh itself refused (`devlab guard ssh-refuses`), one line a try - when,
//! which lab phone, which program ran ssh - in ~/.local/state/devlab/ssh-tries. devlab writes it, `check` says it.
//! A line holds no serial, no address and no key's path.

use crate::watch_status::{embedded, At};
use std::io::Write;
use std::path::{Path, PathBuf};

/// The most the file holds before its older half is dropped.
const HELD_BYTES: u64 = 64 * 1024;

/// Where the tries are kept on the lab machine.
pub fn path(home: &str) -> PathBuf {
    Path::new(home).join(".local/state/devlab/ssh-tries")
}

/// One try more: at `at`, on `phone` (its codename), by the program `caller`.
pub fn record(home: &str, at: At, phone: &str, caller: &str) -> std::io::Result<()> {
    let file = path(home);
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir)?;
    }
    if std::fs::metadata(&file).is_ok_and(|m| m.len() > HELD_BYTES) {
        let text = std::fs::read_to_string(&file)?;
        let lines: Vec<&str> = text.lines().collect();
        let newer = lines[lines.len() / 2..].join("\n");
        std::fs::write(&file, newer + "\n")?;
    }
    let mut out = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&file)?;
    // one write a line: two that refuse at once leave two whole lines
    out.write_all(format!("{} {phone} {caller}\n", String::from(at)).as_bytes())
}

/// `check`'s line on them, where there was one. It is never a failing line: a try was refused, and what follow
/// installs has nothing to do with it.
pub fn check_line(home: &str) -> Option<String> {
    let text = std::fs::read_to_string(path(home)).ok()?;
    let last = text.lines().last()?;
    Some(format!(
        "ssh round the door: ok, {} refused tries held, the last {}",
        text.lines().count(),
        embedded(last, home)
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn home(name: &str) -> String {
        let dir = std::env::temp_dir().join(format!("ssh-tries-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir.display().to_string()
    }

    #[test]
    fn a_try_is_one_line_and_check_says_how_many_and_the_last() {
        let home = home("line");
        assert_eq!(check_line(&home), None);
        record(&home, At(1_798_448_880), "google-walleye", "sh").unwrap();
        record(&home, At(1_798_448_881), "xiaomi-surya", "rsync").unwrap();
        assert_eq!(
            std::fs::read_to_string(path(&home)).unwrap(),
            "2026-12-28T09:08:00Z google-walleye sh\n2026-12-28T09:08:01Z xiaomi-surya rsync\n"
        );
        assert_eq!(
            check_line(&home).as_deref(),
            Some("ssh round the door: ok, 2 refused tries held, the last 2026-12-28T09:08:01Z xiaomi-surya rsync")
        );
        let _ = std::fs::remove_dir_all(&home);
    }

    /// follow tells a failing line by `: FAIL` (check_answer.rs): a program's name must not make one.
    #[test]
    fn a_callers_name_makes_no_failing_line() {
        let home = home("fail");
        record(&home, At(0), "google-walleye", "x: FAIL").unwrap();
        let line = check_line(&home).unwrap();
        assert!(!line.contains(": FAIL"), "{line}");
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn the_file_stays_bounded() {
        let home = home("bound");
        for _ in 0..3000 {
            record(&home, At(0), "google-walleye", "sh").unwrap();
        }
        assert!(std::fs::metadata(path(&home)).unwrap().len() < HELD_BYTES + 100);
        let _ = std::fs::remove_dir_all(&home);
    }
}
