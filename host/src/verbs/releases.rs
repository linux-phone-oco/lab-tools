//! `releases [now]`: the release PR waiting in each `[releases] repos` clone is landed with `land --release`; any
//! repository that is not clean on main is left and named. Without `now` it only says what it would do. A failed
//! listing or a land that refuses fails the unit; the other repositories still run.

use crate::state::State;
use lpoco_host::{expand_home, releases};
use std::fs;
use std::path::PathBuf;

pub(crate) fn run(st: &State, now: bool) -> Result<i32, String> {
    let Some(r) = &st.lab.releases else {
        println!("no [releases] declared in lab.toml: no release PR to land");
        return Ok(0);
    };
    let token = fs::read_to_string(format!("{}/.config/ideal-agent/token", st.home))
        .ok()
        .map(|t| t.trim().to_string());
    let mut failed = false;
    for repo in &r.repos {
        let dir = PathBuf::from(expand_home(repo, &st.home));
        let name = dir.file_name().map_or_else(
            || dir.display().to_string(),
            |n| n.to_string_lossy().into_owned(),
        );
        let outcome = releases::land_waiting(&dir, now, token.as_deref());
        failed |= matches!(outcome, releases::Outcome::Failed(_));
        println!("{}", releases::line(&name, &outcome));
    }
    Ok(i32::from(failed))
}
