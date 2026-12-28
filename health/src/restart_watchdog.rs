//! The watchdog leg of a shutdown that ends in time (part shutdown-ends/watchdog): a drop-in asks systemd to hold the
//! hardware watchdog through a restart (RebootWatchdogSec), so a restart that hangs is ended by the watchdog's bite.
//! Not a poweroff: the manager disarms the watchdog there. Here the health line: what systemd holds, against the most
//! the driver takes, since a time above it is refused and leaves no watchdog at all. Whether the bite resets the phone
//! is not checked: only a hang on purpose shows that.
//!
//! What was read for this: README.md, "A shutdown that ends in time".

use crate::places::Places;
use std::fs;
use std::io::ErrorKind;
use std::process::Command;

/// The drop-in the part places.
const DROP_IN: &str = "etc/systemd/system.conf.d/surya-hung-restart-ends.conf";
const SETTING: &str = "RebootWatchdogSec=";
const TEST: &str = "hung-restart-ends";
const BUSCTL: &str = "usr/bin/busctl";
/// The driver's maximum, where the kernel tells it (CONFIG_WATCHDOG_SYSFS): systemd opens watchdog0.
const MAX: &str = "sys/class/watchdog/watchdog0/max_timeout";
/// The maximum as the phone's lab states it, for a kernel that does not tell.
const LAB_MAX: &str = "etc/lpoco-health/watchdog-max";

/// The watchdog leg as a root takes it.
pub struct Leg {
    /// What the drop-in asks, in seconds, where it says a number of them.
    asks_s: Option<u64>,
    /// What systemd holds for a restart, in seconds, or why it is not known.
    holds_s: Result<u64, String>,
}

impl Leg {
    /// None where the root takes no watchdog leg.
    pub fn of(places: &Places) -> Option<Leg> {
        Some(Leg {
            asks_s: drop_in(places)?,
            holds_s: held(places),
        })
    }

    /// The bite's time, where the leg is sound: none where its own line fails, since no bite is then to be had (none
    /// asked, or a time the driver refuses).
    pub fn bite_s(&self, places: &Places) -> Option<u64> {
        self.judged(places).ok()?;
        self.holds_s.clone().ok()
    }

    fn judged(&self, places: &Places) -> Result<String, String> {
        let holds = self.holds_s.clone()?;
        if holds == 0 {
            return Err(
                "systemd holds no watchdog through a restart: RebootWatchdogSec is off".into(),
            );
        }
        let max = maximum(places)?;
        match max {
            Some(max) if holds > max => Err(format!(
                "systemd asks for {holds} s, more than the driver's {max} s: refused, the watchdog is disarmed, and a \
                 restart that hangs then hangs for good"
            )),
            None if self.asks_s != Some(holds) => Err(format!(
                "systemd asks for {holds} s, not what /{DROP_IN} says, and neither the kernel nor /{LAB_MAX} tells the \
                 driver's maximum"
            )),
            _ => {
                let max = max.map_or("not told".to_string(), |max| format!("{max} s"));
                Ok(format!(
                    "a restart that hangs is ended by the watchdog after {holds} s, a poweroff is not (systemd \
                     disarms it there); driver's maximum {max}"
                ))
            }
        }
    }
}

/// What the drop-in asks for a restart, in seconds: none where the root takes no watchdog leg or says no number of
/// them. Read from the file alone, so it can be asked while the manager is gone.
pub fn asks(places: &Places) -> Option<u64> {
    drop_in(places).flatten()
}

/// None where there is no drop-in; inside, the seconds it asks.
fn drop_in(places: &Places) -> Option<Option<u64>> {
    let text = match fs::read_to_string(places.root.join(DROP_IN)) {
        Err(e) if e.kind() == ErrorKind::NotFound => return None,
        found => found.unwrap_or_default(),
    };
    Some(
        text.lines()
            .filter_map(|line| line.trim().strip_prefix(SETTING))
            .next_back()
            .and_then(|said| said.strip_suffix('s').unwrap_or(said).parse().ok()),
    )
}

/// Prints the health check's line of the watchdog leg.
pub fn check(places: &Places) {
    let (outcome, detail) = match Leg::of(places).map(|leg| leg.judged(places)) {
        None => (
            "skip",
            format!("this root asks no watchdog time for a restart (no /{DROP_IN})"),
        ),
        Some(Ok(detail)) => ("pass", detail),
        Some(Err(why)) => ("fail", why),
    };
    println!("{outcome} {TEST} power {detail}");
}

/// RebootWatchdogUSec as the manager says it, in whole seconds.
fn held(places: &Places) -> Result<u64, String> {
    let not_told = |why: String| format!("systemd does not say RebootWatchdogUSec: {why}");
    let out = Command::new(places.root.join(BUSCTL))
        .args([
            "get-property",
            "org.freedesktop.systemd1",
            "/org/freedesktop/systemd1",
            "org.freedesktop.systemd1.Manager",
            "RebootWatchdogUSec",
        ])
        .output()
        .map_err(|e| not_told(format!("/{BUSCTL}: {e}")))?;
    if !out.status.success() {
        return Err(not_told(format!("/{BUSCTL} {}", out.status)));
    }
    let said = String::from_utf8_lossy(&out.stdout);
    // the form of a property of type t: `t 30000000`
    let usec: u64 = said
        .trim()
        .strip_prefix("t ")
        .and_then(|n| n.parse().ok())
        .ok_or_else(|| not_told(format!("'{}' is no time", said.trim())))?;
    Ok(usec / 1_000_000)
}

/// The most the driver takes, in seconds: the kernel's word, else the lab's; None where neither says.
fn maximum(places: &Places) -> Result<Option<u64>, String> {
    for at in [MAX, LAB_MAX] {
        match fs::read_to_string(places.root.join(at)) {
            Ok(text) => {
                let seconds = text
                    .trim()
                    .parse()
                    .map_err(|_| format!("/{at} holds no number of seconds"))?;
                // the kernel's 0 is a driver that states no maximum
                if !(at == MAX && seconds == 0) {
                    return Ok(Some(seconds));
                }
            }
            Err(e) if e.kind() == ErrorKind::NotFound => {}
            Err(e) => return Err(format!("/{at} cannot be read: {e}")),
        }
    }
    Ok(None)
}
