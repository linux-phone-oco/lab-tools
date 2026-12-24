//! The clock's floor a root carries: the date its distribution declares, as the mtime of the file its init reads one
//! from (`initsys`), so a device with no time of its own never starts its clock before the root's packages were taken.
//! A composition keeps nothing across starts, so the floor is in the image (docs decision
//! 2026-12-23-a-composition-depends-on-no-outer-state). The date is `[snapshot] date`, or the one a pack's pins say:
//! the same in every pack of the same root, never the time of packing, and the one date the root's packages file says
//! (`pinned`). The root build writes the file (`rootfs`); where there is no floor to write, it says why.

use crate::distro::Profile;
use crate::{initsys, pinned};

/// What a root's declared date does for its clock.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClockFloor {
    /// The init starts the clock no earlier than the mtime of `file` (relative to the root): `date`, as `[snapshot]`
    /// says one.
    Dated { file: &'static str, date: String },
    /// The root carries none, for this reason.
    NotCarried(String),
}

impl ClockFloor {
    /// The floor of the root PROFILE builds.
    pub fn of(profile: &Profile) -> Result<ClockFloor, String> {
        let init = &profile.distro.init;
        let Some(file) = initsys::for_init(init)?.clock_floor() else {
            return Ok(ClockFloor::NotCarried(format!(
                "{init} reads no file of the image as its floor"
            )));
        };
        let Some(snapshot) = &profile.snapshot else {
            return Ok(ClockFloor::NotCarried(
                "the distribution declares no date for its root ([snapshot] date)".into(),
            ));
        };
        pinned::check_date(&snapshot.date)?;
        Ok(ClockFloor::Dated {
            file,
            date: snapshot.date.clone(),
        })
    }

    /// What a root build says of it.
    pub fn said(&self) -> String {
        match self {
            ClockFloor::Dated { file, date } => {
                format!("clock floor: {file}, dated {date}: the clock never starts before it")
            }
            ClockFloor::NotCarried(why) => format!("clock floor: not carried: {why}"),
        }
    }
}

/// A date as `[snapshot]` says it (`YYYYMMDDTHHMMSSZ`, checked) in the extended form of ISO 8601, which `touch -d`
/// reads.
pub(crate) fn extended(date: &str) -> String {
    let part = |from: usize, to: usize| &date[from..to];
    format!(
        "{}-{}-{}T{}:{}:{}Z",
        part(0, 4),
        part(4, 6),
        part(6, 8),
        part(9, 11),
        part(11, 13),
        part(13, 15)
    )
}
