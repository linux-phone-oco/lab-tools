//! `family`: the programs this release carries, one a line - what a follow asks the host it just installed.

use lpoco_host::FAMILY;

pub(crate) fn run() -> Result<i32, String> {
    for p in FAMILY {
        println!("{p}");
    }
    Ok(0)
}
