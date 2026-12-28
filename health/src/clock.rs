//! What a report's clock rests on: a time somebody set or a network synchronised, else the floor alone - the
//! date the root started from, which no stamp may be read as a measured time.
//!
//! What is read, and the mark's form for whoever sets a clock: health/README.md, "What a report's clock rests
//! on" - the mark first, then systemd-timesyncd's own file.

use schemars::JsonSchema;
use serde::Serialize;
use std::io::ErrorKind;
use std::path::Path;
use std::time::UNIX_EPOCH;

/// The mark, under the phone's root.
const MARK: &str = "run/clock-measured";
/// What systemd-timesyncd touches once it has synchronised the clock.
const TIMESYNC: &str = "run/systemd/timesync/synchronized";

/// Every report line's `clock`, and for a measured one `clock_source` and `clock_set_at`.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
#[serde(tag = "clock", rename_all = "lowercase")]
pub enum Clock {
    Measured {
        #[serde(rename = "clock_source")]
        source: String,
        /// YYYY-MM-DDTHH:MM:SSZ
        #[serde(rename = "clock_set_at")]
        set_at: String,
    },
    Floor,
}

/// What the clock of the phone at `root` rests on now.
pub fn read(root: &Path) -> Clock {
    marked(&root.join(MARK))
        .or_else(|| synchronised(&root.join(TIMESYNC)))
        .unwrap_or(Clock::Floor)
}

fn marked(mark: &Path) -> Option<Clock> {
    let text = match std::fs::read_to_string(mark) {
        Ok(t) => t,
        Err(e) => {
            if e.kind() != ErrorKind::NotFound {
                eprintln!(
                    "lpoco-health: cannot read {}: {e}: not counted",
                    mark.display()
                );
            }
            return None;
        }
    };
    let source = text.lines().next().unwrap_or("").trim();
    if source.is_empty() {
        eprintln!(
            "lpoco-health: {} names no source: not counted",
            mark.display()
        );
        return None;
    }
    Some(Clock::Measured {
        source: source.to_string(),
        set_at: modified(mark)?,
    })
}

fn synchronised(file: &Path) -> Option<Clock> {
    Some(Clock::Measured {
        source: "systemd-timesyncd".to_string(),
        set_at: modified(file)?,
    })
}

/// When the file was last written, as a report says a time; None where there is no such file.
fn modified(file: &Path) -> Option<String> {
    let at = std::fs::metadata(file).ok()?.modified().ok()?;
    Some(crate::stamps(at.duration_since(UNIX_EPOCH).ok()?.as_secs()).1)
}
