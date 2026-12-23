//! The petter is shared by every phone, so it knows none: no device's name in its usage, its defaults, its log
//! prefix or anywhere else in the built program (item lease-petter-shared; the words are the labs' lane and vendor
//! names that item's contract lists).

use std::path::Path;
use std::process::Command;

const DEVICES: [&str; 4] = ["walleye", "surya", "google", "xiaomi"];
const PETTER: &str = env!("CARGO_BIN_EXE_lpoco-lease-petter");

/// Every device's name found in `text`, whatever its case, each with the words around its first place.
fn named(text: &[u8]) -> Vec<String> {
    let text = text.to_ascii_lowercase();
    DEVICES
        .iter()
        .filter_map(|name| {
            let at = text
                .windows(name.len())
                .position(|w| w == name.as_bytes())?;
            let around = &text[at.saturating_sub(40)..(at + 60).min(text.len())];
            Some(format!("{name}: ...{}...", String::from_utf8_lossy(around)))
        })
        .collect()
}

#[test]
fn the_usage_names_no_device() {
    let out = Command::new(PETTER).arg("--help").output().unwrap();
    assert!(out.status.success(), "{out:?}");
    let usage = String::from_utf8(out.stdout).unwrap();
    assert!(usage.contains("--watchdog"), "not the usage: {usage}");
    assert_eq!(named(usage.as_bytes()), Vec::<String>::new(), "{usage}");
}

/// Every byte of the built program, its debug information too. The folder the checkout stands in is not the
/// program's own word (a worktree may be named after a device), so it is taken out first.
#[test]
fn the_built_program_names_no_device() {
    let program = std::fs::read(PETTER).unwrap();
    let checkout = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let checkout = checkout.to_str().unwrap().as_bytes();
    let mut kept = Vec::with_capacity(program.len());
    let mut rest = &program[..];
    while let Some(at) = rest.windows(checkout.len()).position(|w| w == checkout) {
        kept.extend_from_slice(&rest[..at]);
        rest = &rest[at + checkout.len()..];
    }
    kept.extend_from_slice(rest);
    assert_eq!(named(&kept), Vec::<String>::new());
}
