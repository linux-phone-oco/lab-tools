//! The restart word's program is there to be given (part boot/restart-word): `/usr/bin/restart2`, executable. It is
//! not run, and nothing is changed: only a phone shows that the word reaches its bootloader.

use crate::places::Places;
use std::os::unix::fs::PermissionsExt;

const PART: &str = "boot/restart-word";
const PROGRAM: &str = "usr/bin/restart2";
const TEST: &str = "restart-word";

/// The check's verdict and detail. A root that neither composes the part nor holds the program was not given the word:
/// not measured.
fn judge(places: &Places) -> (&'static str, String) {
    match std::fs::metadata(places.root.join(PROGRAM)) {
        Ok(m) if m.is_file() && m.permissions().mode() & 0o111 != 0 => {
            ("pass", format!("/{PROGRAM} is there and executable"))
        }
        Ok(_) => ("fail", format!("/{PROGRAM} is no executable file")),
        Err(e) if composed(places) => (
            "fail",
            format!("this root composes {PART}, and /{PROGRAM}: {e}"),
        ),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            ("skip", format!("this root has no /{PROGRAM}"))
        }
        Err(e) => ("fail", format!("/{PROGRAM}: {e}")),
    }
}

/// Whether the root's own composition names the part.
fn composed(places: &Places) -> bool {
    std::fs::read_to_string(places.root.join(osfact::pack::COMPOSITION_PATH))
        .is_ok_and(|text| osfact::brought_up::parts(&text).any(|(name, _)| name == PART))
}

/// `lpoco-health restart-word check`: the health check's one line.
pub fn check(places: &Places) {
    let (outcome, detail) = judge(places);
    println!("{outcome} {TEST} fastboot {detail}");
}
