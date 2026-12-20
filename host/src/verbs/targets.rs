//! `targets`: the Rust targets the declarations name, once, one a line - what health/build.sh builds for.

use crate::state::State;
use lpoco_host::targets_of;

pub(crate) fn run(st: &State) -> Result<i32, String> {
    for (t, _) in targets_of(&st.devices) {
        println!("{t}");
    }
    Ok(0)
}
