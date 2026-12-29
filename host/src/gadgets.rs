//! The USB gadgets the kernel log says are enumerated with a serial, and the ones no device declares.

use sha2::{Digest, Sha256};

/// A USB gadget (vendor 1d6b) the kernel log says is enumerated with a serial.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SeenGadget {
    /// the kernel's name for the USB device, e.g. `usb 1-2`
    pub device: String,
    pub serial: String,
    /// the log's time stamp of the serial line, when the line has one
    pub when: Option<String>,
}

/// The enumerated gadgets whose serial none of `declared` names.
pub fn undeclared_gadgets(log: &str, declared: &[String]) -> Vec<SeenGadget> {
    gadgets_seen(log)
        .into_iter()
        .filter(|g| !declared.contains(&g.serial))
        .collect()
}

const UNDECLARED: &str = "kernel log: FAIL, undeclared gadget serial: ";

/// A serial as a line says it: a serial is a phone's own and is never printed, a short sum of it tells two apart
/// and lets follow say the same one was seen before (`journalctl -k` holds the serial itself).
fn mark(serial: &str) -> String {
    let sum: String = Sha256::digest(serial.as_bytes())
        .iter()
        .take(4)
        .map(|b| format!("{b:02x}"))
        .collect();
    format!("#{sum}")
}

/// The line `check` prints for an enumerated gadget none of `declared` names. Follow reads it back to tell an old
/// fault from a new one, so its two readers below stand beside it.
pub fn undeclared_line(g: &SeenGadget, declared: &[String]) -> String {
    let declared: Vec<String> = declared.iter().map(|s| mark(s)).collect();
    format!(
        "{UNDECLARED}{} enumerated with serial {} at {}; declared: {}",
        g.device,
        mark(&g.serial),
        g.when.as_deref().unwrap_or("time not known"),
        declared.join(", ")
    )
}

/// The serial's mark such a line calls undeclared; None for any other line.
pub(crate) fn serial_called_undeclared(line: &str) -> Option<&str> {
    let (_, rest) = line
        .strip_prefix(UNDECLARED)?
        .split_once(" enumerated with serial ")?;
    Some(rest.split_once(" at ")?.0)
}

/// Whether such a line names the serial of `mark` among those declared.
pub(crate) fn says_declared(line: &str, mark: &str) -> bool {
    line.strip_prefix(UNDECLARED)
        .and_then(|rest| rest.rsplit_once("; declared: "))
        .is_some_and(|(_, declared)| declared.split(", ").any(|d| d == mark))
}

/// The gadgets (vendor 1d6b, the Linux Foundation's) a kernel log (`journalctl -k` lines) says are enumerated
/// with a serial now: the latest serial of each `usb B-P` device, dropped at its `USB disconnect`. A root hub
/// (`usb usbN`, which also carries 1d6b) is not a gadget.
pub fn gadgets_seen(log: &str) -> Vec<SeenGadget> {
    let mut gadget: Vec<String> = Vec::new();
    let mut now: Vec<SeenGadget> = Vec::new();
    for line in log.lines() {
        let (when, msg) = match line.split_once(" kernel: ") {
            Some((h, m)) => (
                Some(h.split_whitespace().take(3).collect::<Vec<_>>().join(" ")),
                m,
            ),
            None => (None, line),
        };
        let Some((dev, rest)) = msg.split_once(": ") else {
            continue;
        };
        if !dev.starts_with("usb ") || dev.starts_with("usb usb") {
            continue;
        }
        if rest.starts_with("New USB device found") {
            gadget.retain(|d| d != dev);
            now.retain(|g| g.device != dev);
            if rest.contains("idVendor=1d6b,") {
                gadget.push(dev.to_string());
            }
        } else if rest.starts_with("USB disconnect") {
            gadget.retain(|d| d != dev);
            now.retain(|g| g.device != dev);
        } else if let Some(serial) = rest.strip_prefix("SerialNumber: ") {
            if gadget.iter().any(|d| d == dev) {
                now.retain(|g| g.device != dev);
                now.push(SeenGadget {
                    device: dev.to_string(),
                    serial: serial.trim().to_string(),
                    when,
                });
            }
        }
    }
    now
}

#[cfg(test)]
mod tests {
    use super::*;

    const HUB: &str = "Nov 18 09:00:01 lab kernel: usb usb1: New USB device found, idVendor=1d6b, idProduct=0002, bcdDevice= 7.03\nNov 18 09:00:01 lab kernel: usb usb1: SerialNumber: 0000:02:00.0\n";

    #[test]
    fn a_root_hub_is_not_a_gadget() {
        assert!(gadgets_seen(HUB).is_empty());
    }

    #[test]
    fn a_serial_fixed_or_unplugged_is_no_longer_seen() {
        let log = format!(
            "{HUB}Nov 18 10:00:00 lab kernel: usb 1-2: New USB device found, idVendor=1d6b, idProduct=0104\nNov 18 10:00:00 lab kernel: usb 1-2: SerialNumber: bad\nNov 18 10:01:00 lab kernel: usb 1-2: USB disconnect, device number 7\n"
        );
        assert!(gadgets_seen(&log).is_empty());
        let log = format!(
            "{log}Nov 18 10:02:00 lab kernel: usb 1-2: New USB device found, idVendor=1d6b, idProduct=0104\nNov 18 10:02:00 lab kernel: usb 1-2: SerialNumber: good\n"
        );
        let g = gadgets_seen(&log);
        assert_eq!(g.len(), 1);
        assert_eq!(g[0].serial, "good");
        assert_eq!(g[0].when.as_deref(), Some("Nov 18 10:02:00"));
    }

    #[test]
    fn the_line_check_prints_is_read_back_for_its_serial_and_its_declared_ones() {
        let g = SeenGadget {
            device: "usb 1-2".into(),
            serial: "standin-foreign".into(),
            when: None,
        };
        let line = undeclared_line(&g, &["standin-a".into(), "standin-b".into()]);
        // each mark is the first 8 hex of `printf %s NAME | sha256sum`
        assert_eq!(
            line,
            "kernel log: FAIL, undeclared gadget serial: usb 1-2 enumerated with serial #12cd5768 at time not known; declared: #c62c998b, #090264ce"
        );
        assert!(!line.contains("standin"), "no serial is printed: {line}");
        assert_eq!(serial_called_undeclared(&line), Some("#12cd5768"));
        assert!(says_declared(&line, "#090264ce"));
        assert!(!says_declared(&line, "#12cd5768"));
        assert_eq!(serial_called_undeclared("share: FAIL, x"), None);
    }

    #[test]
    fn a_line_without_a_stamp_has_no_time() {
        let g = gadgets_seen("usb 1-2: New USB device found, idVendor=1d6b, idProduct=0104\nusb 1-2: SerialNumber: x\n");
        assert_eq!(g[0].when, None);
    }
}
