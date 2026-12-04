// SPDX-License-Identifier: MIT OR Apache-2.0
//! The previous forms of a declaration (device.toml): a form a breaking release replaced is read one breaking
//! release more, with a warning that names it, the form that replaced it and the release that refuses it (docs
//! decision 2026-12-04-a-breaking-device-toml-change-is-read-one-release-more-with-a-warning).
//!
//! Why: a lab follows two releases at once - the one its device.toml pins and the newest - and its check reads
//! the file with both. A release that reads only the new form while the pinned one reads only the old leaves no
//! form of the file both read, and every change of that lab is refused until both pins move by hand
//! (seen 2026-12-04, after lab-tools #771; the decision names the lab). With the old form still read, the lab moves its pin first
//! and its file after.
//!
//! A previous form ends by itself: each names the release that refuses it, and from that release on the reader
//! refuses it as a form it does not know. Its entry here and its reader are then taken out.

/// A form of a declaration's table that a breaking release replaced.
#[derive(Debug, PartialEq, Eq)]
pub struct PreviousForm {
    /// The form as it was written, in the words of the file.
    pub was: &'static str,
    /// The form that replaced it, and what to write.
    pub now: &'static str,
    /// The first release of osfact that refuses it, as (major, minor).
    pub refused_from: (u64, u64),
}

/// `[install.lease]` as one lease of the whole device (osfact 0.38); osfact 0.39 made it one table per image.
pub const LEASE_OF_THE_DEVICE: PreviousForm = PreviousForm {
    was: "[install.lease] as one lease of the whole device",
    now: "[install.lease.IMAGE], one table per image whose init reads the lease: rename the table to the image that reads it, and pack with --image IMAGE",
    refused_from: (0, 40),
};

impl PreviousForm {
    /// Whether this release of osfact still reads the form.
    pub fn is_read(&self) -> bool {
        self.is_read_by(this_release())
    }

    /// Whether the release `(major, minor)` of osfact still reads the form.
    pub fn is_read_by(&self, release: (u64, u64)) -> bool {
        release < self.refused_from
    }

    /// The warning a reader gives where it meets the form.
    pub fn warning(&self) -> String {
        let (major, minor) = self.refused_from;
        format!(
            "{} is the previous form, read until osfact {major}.{minor} refuses it (and the lpoco-lab release that carries it): it is now {}",
            self.was, self.now
        )
    }
}

/// This release of osfact, as (major, minor).
fn this_release() -> (u64, u64) {
    let number = |text: &str| text.parse().expect("cargo gives a version in numbers");
    (
        number(env!("CARGO_PKG_VERSION_MAJOR")),
        number(env!("CARGO_PKG_VERSION_MINOR")),
    )
}
