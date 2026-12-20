//! The second of follow's last success: follow writes it (a run that installed and checked, or found nothing to do)
//! and `check` reads it, so it stands beside both, not in either.

use crate::state::State;
use lpoco_host::follow;
use std::fs;
use std::path::Path;

/// Where the second of follow's last success is kept (a run that installed and checked, or found nothing to do).
fn ok_file(home: &str) -> String {
    format!("{home}/.cache/lpoco-host/follow/ok")
}

pub(crate) fn keep_success(home: &str) {
    let file = ok_file(home);
    let at = match epoch_now() {
        Ok(at) => at,
        Err(e) => {
            return eprintln!("cannot keep follow's success: {e}; `check` will not know it ran")
        }
    };
    let _ = fs::create_dir_all(Path::new(&file).parent().unwrap_or(Path::new(".")));
    if let Err(e) = fs::write(&file, format!("{at}\n")) {
        eprintln!("cannot keep follow's success ({file}): {e}; `check` will not know it ran");
    }
}

/// `check`'s line on follow's last success, only for a lab that declares `[follow]`: (fails, whether a line was said).
pub(crate) fn print_follow_age(st: &State) -> bool {
    let Some(f) = &st.lab.follow else {
        return false;
    };
    let at = fs::read_to_string(ok_file(&st.home))
        .ok()
        .and_then(|t| t.trim().parse::<u64>().ok());
    let Some((fails, line)) = follow::judge_last_success(&f.every, at, epoch_now().unwrap_or(0))
    else {
        return false;
    };
    println!("{line}");
    fails
}

pub(crate) fn epoch_now() -> Result<u64, String> {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .map_err(|e| format!("cannot read the time: {e}"))
}
