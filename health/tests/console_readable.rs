// SPDX-License-Identifier: MIT OR Apache-2.0
//! The suite check console-readable (docs backlog console-readable-on-any-device): one row of tty1 is at least
//! 2.2 mm tall on the glass, from the panel's own physical size and tty1's rows. Run here with a made-up phone:
//! `modetest` and `stty` are stand-ins on PATH printing what the phone would.
//!
//! Where each expected value comes from (a check names its source):
//! - the Pixel 2's panel, 62x110 mm at 1080x1920: linux-phone-oco/linux topic/walleye-panel-s6e3fa5,
//!   drivers/gpu/drm/panel/panel-samsung-s6e3fa5.c (.width_mm = 62, .height_mm = 110), which the panel copies
//!   into its connector's display_info;
//! - the rows: 120 is what the author saw on walleye's glass with the kernel's 8x16 font (docs research
//!   walleye-display-defconfig-glass-witnessed, 135x120); 60 is Terminus 16x32 (1920/32), the font walleye's lab
//!   part sets; 40 is 24x48 (1920/48), Terminus 12x24 doubled by setfont -d, what the decided rule gives;
//! - the modetest -c line: libdrm tests/modetest/modetest.c dump_connectors, columns
//!   id encoder status name size(mm) modes encoders, the size printed as WxH;
//! - 2.2 mm: docs decision 2026-12-01-console-scale-from-the-panels-own-size-at-boot (phoc's rule at its loosest);
//! - the output line: suite/lib.sh `say`: `RESULT TEST COMPONENT DETAIL`.

use std::fs;
use std::os::unix::fs::{symlink, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::Command;

const CHECK: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/suite/checks/base/81-console-readable.sh"
);
const LIB: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/suite/lib.sh");

fn connectors(size: &str) -> String {
    format!(
        "Connectors:\nid\tencoder\tstatus\t\tname\t\tsize (mm)\tmodes\tencoders\n32\t31\tconnected\tDSI-1          \t{size}\t\t1\t31\n"
    )
}

fn script(dir: &Path, name: &str, out: &str) {
    let p = dir.join(name);
    fs::write(&p, format!("#!/bin/sh\ncat <<'EOF'\n{out}EOF\n")).unwrap();
    fs::set_permissions(&p, fs::Permissions::from_mode(0o755)).unwrap();
}

/// A made-up phone: its health.env, what modetest -c says (none: no modetest), tty1's `stty size`, fbcon's rotate.
fn phone(name: &str, env: &str, modetest: Option<&str>, stty: &str, rotate: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!("console-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let bin = root.join("bin");
    fs::create_dir_all(&bin).unwrap();
    fs::create_dir_all(root.join("etc/lpoco-health")).unwrap();
    fs::create_dir_all(root.join("sys/class/graphics/fbcon")).unwrap();
    fs::write(root.join("etc/lpoco-health/health.env"), env).unwrap();
    fs::write(root.join("sys/class/graphics/fbcon/rotate"), rotate).unwrap();
    for tool in ["timeout", "sh", "awk", "cut", "cat", "tr"] {
        let path = std::env::split_paths(&std::env::var_os("PATH").unwrap())
            .map(|d| d.join(tool))
            .find(|p| p.is_file())
            .unwrap_or_else(|| panic!("{tool} is not on the host's PATH"));
        symlink(path, bin.join(tool)).unwrap();
    }
    if let Some(m) = modetest {
        script(&bin, "modetest", m);
    }
    script(&bin, "stty", stty);
    root
}

/// The check's one line.
fn run(root: &Path) -> String {
    let o = Command::new("timeout")
        .args(["20", "sh", CHECK])
        .env("PATH", root.join("bin"))
        .env("LPOCO_HEALTH_ROOT", root)
        .env("LPOCO_HEALTH_LIB", LIB)
        .output()
        .unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    String::from_utf8_lossy(&o.stdout).trim().to_string()
}

#[test]
fn the_kernels_8x16_font_on_the_pixel_2_fails() {
    let root = phone("vga", "", Some(&connectors("62x110")), "120 135\n", "0\n");
    let said = run(&root);
    assert!(
        said.starts_with("fail console-readable display-panel") && said.contains("0.9 mm"),
        "{said}"
    );
}

#[test]
fn terminus_16x32_on_the_pixel_2_still_fails() {
    let root = phone("ter32", "", Some(&connectors("62x110")), "60 67\n", "0\n");
    let said = run(&root);
    assert!(
        said.starts_with("fail console-readable display-panel") && said.contains("1.8 mm"),
        "{said}"
    );
}

#[test]
fn the_decided_scale_on_the_pixel_2_passes() {
    let root = phone("ter48", "", Some(&connectors("62x110")), "40 45\n", "0\n");
    let said = run(&root);
    assert!(
        said.starts_with("pass console-readable display-panel") && said.contains("2.7 mm"),
        "{said}"
    );
}

#[test]
fn a_quarter_turned_console_counts_its_rows_along_the_width() {
    // 62 mm / 40 rows = 1.5 mm: the same rows on the short side fail
    let root = phone("rot", "", Some(&connectors("62x110")), "40 80\n", "1\n");
    let said = run(&root);
    assert!(
        said.starts_with("fail console-readable") && said.contains("on 62 mm"),
        "{said}"
    );
}

#[test]
fn a_panel_with_no_physical_size_is_not_known_yet() {
    let root = phone("nosize", "", Some(&connectors("0x0")), "120 135\n", "0\n");
    let said = run(&root);
    assert!(
        said.starts_with("skip console-readable") && said.contains("0x0 mm"),
        "{said}"
    );
}

#[test]
fn no_modetest_is_not_known_yet() {
    let root = phone("nomodetest", "", None, "120 135\n", "0\n");
    let said = run(&root);
    assert!(
        said.starts_with("skip console-readable") && said.contains("libdrm-tests"),
        "{said}"
    );
}

#[test]
fn no_text_console_is_not_known_yet() {
    let root = phone("notty", "", Some(&connectors("62x110")), "", "0\n");
    let said = run(&root);
    assert!(said.starts_with("skip console-readable"), "{said}");
}

#[test]
fn a_phone_with_no_panel_skips() {
    let root = phone("nopanel", "ABSENT='display'\n", None, "", "0\n");
    let said = run(&root);
    assert!(
        said.starts_with("skip console-readable") && said.contains("no panel"),
        "{said}"
    );
}
