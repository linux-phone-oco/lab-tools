//! The token a change of the phone takes: a row of the table ([`crate::rows`]), said and logged. It is made here and
//! nowhere else, so no call that changes the phone can be written without a row entered first. That it is the right
//! row the token does not say: the tests on the stand-in hold each change to its row.

use crate::rows::{Names, Row};
use lpoco_attended::{record, say};

/// A step of the table that was entered. The calls of [`crate::phone::Phone`] that change the phone take one.
pub struct Entered(());

/// Says the row as a person reads it and logs it as data, before anything of its step is done. `mask` takes the
/// phone's serial out of a lab's pointer.
pub fn enter(row: &Row, names: &Names, mask: impl Fn(&str) -> String) -> Result<Entered, String> {
    say!("{}", mask(&names.row(row)));
    let json = serde_json::to_string(row).map_err(|e| {
        format!(
            "the row of the step {} cannot be logged ({e}): the step is not taken",
            row.id()
        )
    })?;
    record("row", &row.id(), &mask(&json));
    Ok(Entered(()))
}
