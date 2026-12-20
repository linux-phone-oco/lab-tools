//! `clones [now]`: each shared clone under `[clones] folders` that is clean and on main is fast-forwarded to
//! origin/main; any other is left as it is and named with why. Without `now` it only says what it would do.

use crate::state::State;
use lpoco_host::{clones, expand_home};
use std::path::PathBuf;

pub(crate) fn run(st: &State, now: bool) -> Result<i32, String> {
    let Some(c) = &st.lab.clones else {
        println!("no [clones] declared in lab.toml: nothing to keep fresh");
        return Ok(0);
    };
    let (mut unreadable, mut fetched, mut fetch_failed) = (false, 0, 0);
    for folder in &c.folders {
        let folder = PathBuf::from(expand_home(folder, &st.home));
        let found = match clones::clones_in(&folder) {
            Ok(f) => f,
            Err(said) => {
                println!("{said}");
                unreadable = true;
                continue;
            }
        };
        if found.is_empty() {
            println!("{}: holds no clone", folder.display());
        }
        for dir in found {
            let name = dir.file_name().map_or_else(
                || dir.display().to_string(),
                |n| n.to_string_lossy().into_owned(),
            );
            let outcome = clones::freshen(&dir, now);
            match outcome {
                clones::Outcome::FetchFailed(_) => fetch_failed += 1,
                clones::Outcome::UpToDate | clones::Outcome::Behind(_) => fetched += 1,
                clones::Outcome::Left(_) | clones::Outcome::NotCommons => {}
            }
            println!("{}", clones::line(&name, &outcome, now));
        }
    }
    // a clone left alone is named, not a failed unit; a run that could reach nothing, or a folder that is not
    // there, is: the unit shows failed
    Ok(i32::from(unreadable || (fetch_failed > 0 && fetched == 0)))
}
