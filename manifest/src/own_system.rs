//! `[own_system]`: what the phone's own system is, in the words a health report says of what it was written on
//! (lpoco-health, health/README.md "What a report was written on"). A reader that asks "is this report the phone's
//! own?" compares the two; without the table no report is.

use image_set::digest::Sha256Word;
use schemars::JsonSchema;
use serde::Deserialize;

/// The phone's own system. Every value declared here must be the report's, or the report is not of it.
#[derive(Debug, Clone, Deserialize, PartialEq, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct OwnSystem {
    /// sha256 of /usr/share/osfact/composition on the phone's own root
    pub composition_sha256: Sha256Word,
    /// sha256 of /usr/share/osfact/packages on the phone's own root
    pub packages_sha256: Sha256Word,
    /// the release of its kernel (`uname -r`)
    pub kernel_release: String,
    /// the version string of its kernel (`uname -v`): the build number and stamp
    pub kernel_version: String,
    /// the GNU build id of its kernel, lowercase hex (`readelf -n vmlinux`; `kernel_build_id` in a report): tells two
    /// builds apart where release and stamp are the same
    pub kernel_build_id: String,
}

impl OwnSystem {
    pub(crate) fn validate(&self) -> Result<(), String> {
        for (name, value) in [
            ("kernel_release", &self.kernel_release),
            ("kernel_version", &self.kernel_version),
        ] {
            if value.trim().is_empty() {
                return Err(format!("own_system.{name} is empty"));
            }
        }
        let id = &self.kernel_build_id;
        if id.is_empty() || !id.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')) {
            return Err(format!(
                "own_system.kernel_build_id {id:?} is not lowercase hex"
            ));
        }
        Ok(())
    }
}
