//! `osfact pack now` of google-walleye's declaration, as the tests of pins and of kept packages run it.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use super::manifest;

pub fn fixtures() -> PathBuf {
    manifest().join("tests/fixtures")
}

pub fn scratch(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("osfact-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).expect("scratch");
    d
}

pub fn device() -> PathBuf {
    fixtures().join("google-walleye/device.toml")
}

/// A built folder as `pack now --built` reads it (the files tests/pack_walleye.rs uses).
pub fn built(dir: &Path) -> PathBuf {
    let p = dir.join("built");
    fs::create_dir_all(p.join("qcom")).expect("built");
    for (from, to) in [
        ("boot/kernel", "kernel"),
        ("boot/ramdisk", "ramdisk"),
        ("boot/appended.dtb", "qcom/msm8998-google-walleye.dtb"),
    ] {
        fs::copy(fixtures().join(from), p.join(to)).expect(to);
    }
    p
}

pub fn pack_now(out: &Path, dir: &Path, distro: &Path, extra: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_osfact"))
        .args(["pack", "now", "--device"])
        .arg(device())
        .arg("--distro")
        .arg(distro)
        .arg("--built")
        .arg(built(dir))
        .arg("--out")
        .arg(out)
        .args(extra)
        .output()
        .expect("osfact runs")
}

/// The folder a pack that passed says its files are in: its last line, `pack folder: DIR` (src/pack.rs).
pub fn pack_folder(run: &Output) -> PathBuf {
    let said = String::from_utf8_lossy(&run.stdout);
    let last = said.lines().last().expect("a pack says something");
    PathBuf::from(
        last.strip_prefix("pack folder: ")
            .unwrap_or_else(|| panic!("no pack folder said: {last}")),
    )
}

/// A dry run's LISTING with the folder a pack is built in said as the OUT it is in: its name carries the run's process.
pub fn as_in_out(listing: &str) -> String {
    let mut parts = listing.split("/.packing-");
    let first = parts.next().unwrap_or_default().to_string();
    parts.fold(first, |said, part| {
        said + part.trim_start_matches(|c: char| c.is_ascii_digit())
    })
}

pub fn sha256(file: &Path) -> String {
    let out = Command::new("sha256sum")
        .arg(file)
        .output()
        .expect("sha256sum runs");
    assert!(out.status.success(), "sha256sum {}", file.display());
    String::from_utf8_lossy(&out.stdout)
        .split_whitespace()
        .next()
        .expect("a sum")
        .to_string()
}
