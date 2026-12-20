//! The phone-side pieces that are off what origin/main declares: read from the phone's report, named in lines.

use crate::declaration::Device;
use crate::plan::pin_matches;
use std::path::Path;

/// A phone-side piece found off what main declares.
#[derive(Debug, Clone, PartialEq)]
pub enum Stale {
    /// A file on the phone whose blob is not the one at origin/main.
    File {
        path: String,
        found: String,
        main: String,
    },
    /// A declared file or a lab-tools package the phone does not hold.
    Missing { what: String },
    /// A declared user config whose blob is not the one it is declared against: `expected` is the blob of the
    /// package default (or of the base's copy at origin/main), `against` says which, in words.
    Config {
        path: String,
        found: String,
        expected: String,
        against: String,
    },
    /// A lab-tools package on the phone off the `[tools] lpoco` pin.
    Package {
        name: String,
        found: String,
        pin: String,
    },
}

/// The lines that name what `report` (the phone's rows, read back from `per`) holds off origin/main of the device's
/// repository (the folder of its manifest): one line a stale piece, with the commit the phone's copy came from, or
/// one line saying none is. `Err` when the report is no report; the caller says "not measured". Never touches the phone.
pub fn stale_lines(d: &Device, report: &str, per: &str) -> Result<Vec<String>, String> {
    let git = |args: &[&str]| {
        let dir = d.path.parent().filter(|p| !p.as_os_str().is_empty());
        std::process::Command::new("git")
            .arg("-C")
            .arg(dir.unwrap_or(Path::new(".")))
            .args(args)
            .output()
            .ok()
            .filter(|o| o.status.success())
    };
    let main = |from: &str| git(&["show", &format!("origin/main:{from}")]).map(|o| o.stdout);
    let stale = stale_pieces(d, report, main)?;
    if stale.is_empty() {
        return Ok(vec![format!(
            "{} phone pieces: ok, as main per {per}",
            d.codename
        )]);
    }
    Ok(stale
        .into_iter()
        .map(|s| match s {
            Stale::File { path, found, main } => {
                let from = d
                    .pieces
                    .iter()
                    .find(|p| p.to == path)
                    .map(|p| p.from.clone())
                    .unwrap_or_default();
                let came = git(&[
                    "log",
                    "--format=%h %s",
                    &format!("--find-object={found}"),
                    "origin/main",
                    "--",
                    &from,
                ])
                // the oldest commit that holds the blob: where the phone's copy came from, not what replaced it
                .and_then(|o| String::from_utf8_lossy(&o.stdout).lines().last().map(str::to_string))
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| "a commit not found".into());
                format!("{} phone piece {path}: STALE, runs {found} ({came}), main has {main} (per {per})", d.codename)
            }
            Stale::Missing { what } => format!(
                "{} phone piece {what}: STALE, missing on the phone (per {per})",
                d.codename
            ),
            Stale::Config {
                path,
                found,
                expected,
                against,
            } => format!(
                "{} phone config {path}: DRIFTED, runs {found}, {against} is {expected} (per {per})",
                d.codename
            ),
            Stale::Package { name, found, pin } => format!(
                "{} phone package {name}: STALE, {found} is off the pin {pin} (per {per})",
                d.codename
            ),
        })
        .collect())
}

/// What the phone's last gathered report (jsonl, one result a line; the rows of health's 94-lab-pieces.sh) says is
/// off main. A row `test = "piece-file:PATH"` has detail `PATH BLOBID|missing`; `test = "piece-package-NAME"` has
/// `NAME VERSION|missing`; `test = "config-file:PATH"` has `PATH BLOB DEFAULT` (a declared user config). `main` gives the bytes origin/main holds for a declared `from` (None: not judged).
/// Rows the report lacks are not judged: not measured is not stale. A line that is not a row is an error.
pub fn stale_pieces(
    d: &Device,
    report: &str,
    main: impl Fn(&str) -> Option<Vec<u8>>,
) -> Result<Vec<Stale>, String> {
    let mut out: Vec<Stale> = Vec::new();
    for line in report.lines().filter(|l| !l.trim().is_empty()) {
        let v: serde_json::Value =
            serde_json::from_str(line).map_err(|e| format!("report line {line:?}: {e}"))?;
        let (Some(test), Some(detail)) = (v["test"].as_str(), v["detail"].as_str()) else {
            return Err(format!("report line {line:?}: no test or detail"));
        };
        let mut w = detail.split_whitespace();
        let (Some(what), Some(found)) = (w.next(), w.next()) else {
            continue;
        };
        let s = if test.starts_with("config-file:") {
            // detail `PATH BLOB DEFAULT`: only a declared path is read. A file the phone lacks has no edit to lose
            // against a package default, but is drift against the base's copy; a default or copy that cannot be
            // found is named, never passed.
            let Some(c) = d.user_configs.iter().find(|c| c.path == what) else {
                continue;
            };
            let (expected, against) = match (&c.expect, &c.from) {
                (Some(_), _) if found == "missing" => continue,
                (Some(e), _) => match w.next() {
                    Some("-") | None => continue, // not reported: not measured is not stale
                    Some("missing") => {
                        let what = format!("{what}'s package default {e}");
                        let s = Stale::Missing { what };
                        if !out.contains(&s) {
                            out.push(s);
                        }
                        continue;
                    }
                    Some(blob) => (blob.to_string(), format!("the package default {e}")),
                },
                (None, Some(f)) => {
                    let Some(bytes) = main(f) else {
                        let s = Stale::Missing {
                            what: format!("{what}'s base copy {f} at origin/main"),
                        };
                        if !out.contains(&s) {
                            out.push(s);
                        }
                        continue;
                    };
                    if found == "missing" {
                        out.push(Stale::Missing { what: what.into() });
                        continue;
                    }
                    (blob_id(&bytes), format!("the base's copy {f}"))
                }
                (None, None) => continue,
            };
            if expected == found {
                continue;
            }
            Stale::Config {
                path: what.into(),
                found: found.into(),
                expected,
                against,
            }
        } else if test.starts_with("piece-file:") {
            let Some(p) = d.pieces.iter().find(|p| p.to == what) else {
                continue;
            };
            let Some(bytes) = main(&p.from) else { continue };
            let m = blob_id(&bytes);
            if found == "missing" {
                Stale::Missing { what: what.into() }
            } else if m != found {
                Stale::File {
                    path: what.into(),
                    found: found.into(),
                    main: m,
                }
            } else {
                continue;
            }
        } else if test.starts_with("piece-package-") {
            let Some(pin) = d.lpoco_pin.as_deref() else {
                continue;
            };
            if found == "missing" {
                Stale::Missing { what: what.into() }
            } else if !pin_matches(pin, found.split("-r").next().unwrap_or(found)) {
                let found = found.split("-r").next().unwrap_or(found);
                Stale::Package {
                    name: what.into(),
                    found: found.into(),
                    pin: pin.into(),
                }
            } else {
                continue;
            }
        } else {
            continue;
        };
        if !out.contains(&s) {
            out.push(s);
        }
    }
    Ok(out)
}

/// Git's blob id of `bytes`: sha1 of `blob LEN\0` and the bytes (the phone computes the same with busybox).
pub fn blob_id(bytes: &[u8]) -> String {
    use sha1::{Digest, Sha1};
    let mut h = Sha1::new();
    h.update(format!("blob {}\0", bytes.len()).as_bytes());
    h.update(bytes);
    h.finalize().iter().map(|b| format!("{b:02x}")).collect()
}
