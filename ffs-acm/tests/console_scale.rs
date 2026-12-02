// SPDX-License-Identifier: MIT OR Apache-2.0
//! console-scale, the phone-side step that sets the console's font from the panel's own physical size (backlog item
//! console-scale-step; docs decision 2026-12-01-console-scale-from-the-panels-own-size-at-boot). The rule is phoc's
//! phoc_utils_compute_scale (phoc main 5180895, src/utils.c, source `phoc-compute-scale`): ceil(dpi/180), at least 1,
//! capped so the logical screen stays >= 360x540, a hard-coded aspect ratio (160x90) taken for no size.
//! The panel's numbers are given on the command line here (--panel-mm, --mode), in place of the framebuffer ioctl;
//! `--setfont echo` stands in for kbd's setfont, so the test sees exactly what would be handed to it.

use std::process::{Command, Output};

fn console_scale(args: &[&str]) -> Output {
    let mut c = Command::new(env!("CARGO_BIN_EXE_console-scale"));
    c.args(args);
    for v in [
        "CONSOLE_SCALE_FB",
        "CONSOLE_SCALE_PANEL_MM",
        "CONSOLE_SCALE_MODE",
        "CONSOLE_SCALE_VTS",
        "CONSOLE_SCALE_SETFONT",
    ] {
        c.env_remove(v);
    }
    // no fonts of the host: the name the rule chose stays (the host's /usr/share/consolefonts is not the test's business)
    c.env("CONSOLE_SCALE_FONTS_DIR", "/nonexistent");
    c.output().unwrap()
}

fn said(o: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    )
}

/// What a run says it hands to setfont for tty1 (the line `-C /dev/tty1 ...` echo prints).
fn tty1_font(panel: &str, mode: &str) -> String {
    let o = console_scale(&[
        "--panel-mm",
        panel,
        "--mode",
        mode,
        "--vts",
        "1",
        "--setfont",
        "echo",
    ]);
    assert_eq!(o.status.code(), Some(0), "{panel} {mode}: {}", said(&o));
    said(&o)
        .lines()
        .find(|l| l.starts_with("-C /dev/tty1"))
        .unwrap_or_else(|| panic!("{panel} {mode}: no setfont line in {}", said(&o)))
        .to_string()
}

#[test]
fn the_pixel_2_panel_gives_scale_3_and_a_doubled_24_pixel_terminus() {
    // 62x110 mm: the panel driver's width_mm/height_mm (source walleye-panel-driver-size); 1080x1920 its mode
    let o = console_scale(&[
        "--panel-mm",
        "62x110",
        "--mode",
        "1080x1920",
        "--vts",
        "1",
        "--setfont",
        "echo",
        "--dry-run",
    ]);
    assert_eq!(o.status.code(), Some(0), "{}", said(&o));
    assert!(said(&o).contains("scale 3"), "{}", said(&o));
    assert!(
        said(&o).contains("setfont -C /dev/tty1 -d ter-v24n"),
        "{}",
        said(&o)
    );
    assert_eq!(tty1_font("62x110", "1080x1920"), "-C /dev/tty1 -d ter-v24n");
}

#[test]
fn no_size_and_an_aspect_ratio_for_a_size_both_give_scale_1() {
    for panel in ["0x0", "160x90", "160x100", "16x9", "1600x900"] {
        assert_eq!(
            tty1_font(panel, "1080x1920"),
            "-C /dev/tty1 ter-v16n",
            "{panel}"
        );
    }
    let o = console_scale(&[
        "--panel-mm",
        "0x0",
        "--mode",
        "1080x1920",
        "--vts",
        "1",
        "--setfont",
        "echo",
    ]);
    assert!(said(&o).contains("not known yet"), "{}", said(&o));
}

#[test]
fn a_denser_panel_gives_the_next_scales() {
    // 62x110 mm at 1440x2560: 591 dpi, ceil(591/180) = 4, room for 4 (2560/540 = 4.7, 1440/360 = 4)
    assert_eq!(tty1_font("62x110", "1440x2560"), "-C /dev/tty1 -d ter-v32n");
    // 62x110 mm at 720x1280: 295 dpi, scale 2 is Terminus 32 not doubled
    assert_eq!(tty1_font("62x110", "720x1280"), "-C /dev/tty1 ter-v32n");
}

#[test]
fn the_logical_screen_keeps_360x540_so_a_small_mode_caps_the_scale() {
    // a 1080x1920 mode on 31x55 mm would want scale 5; 1080/360 = 3 caps it
    assert_eq!(tty1_font("31x55", "1080x1920"), "-C /dev/tty1 -d ter-v24n");
    // a 480x800 mode: 480/360 = 1.33, 800/540 = 1.48: 1.25 floors to scale 1 even on a dense panel
    assert_eq!(tty1_font("40x66", "480x800"), "-C /dev/tty1 ter-v16n");
}

#[test]
fn every_vt_asked_for_gets_the_font() {
    let o = console_scale(&[
        "--panel-mm",
        "62x110",
        "--mode",
        "1080x1920",
        "--vts",
        "3",
        "--setfont",
        "echo",
    ]);
    assert_eq!(o.status.code(), Some(0), "{}", said(&o));
    for n in 1..=3 {
        assert!(
            said(&o).contains(&format!("-C /dev/tty{n} -d ter-v24n")),
            "tty{n}: {}",
            said(&o)
        );
    }
    assert!(!said(&o).contains("tty4"), "{}", said(&o));
}

#[test]
fn a_setfont_that_fails_is_a_failed_run_after_every_vt_was_tried() {
    let o = console_scale(&[
        "--panel-mm",
        "62x110",
        "--mode",
        "1080x1920",
        "--vts",
        "2",
        "--setfont",
        "false",
    ]);
    assert_eq!(o.status.code(), Some(1), "{}", said(&o));
    assert!(
        said(&o).contains("tty1") && said(&o).contains("tty2"),
        "{}",
        said(&o)
    );
}

#[test]
fn no_framebuffer_is_not_known_yet_and_changes_nothing() {
    let o = console_scale(&["--fb", "/nonexistent/fb0", "--setfont", "false"]);
    assert_eq!(o.status.code(), Some(0), "{}", said(&o));
    assert!(said(&o).contains("not known yet"), "{}", said(&o));
}

#[test]
fn a_misspelled_flag_and_a_malformed_size_stop_the_step() {
    let o = console_scale(&["--dryrun"]);
    assert_eq!(o.status.code(), Some(1), "{}", said(&o));
    assert!(said(&o).contains("not a declared flag"), "{}", said(&o));
    for bad in ["62", "62x", "axb", "62x110x1"] {
        let o = console_scale(&["--panel-mm", bad, "--mode", "1080x1920", "--dry-run"]);
        assert_eq!(o.status.code(), Some(2), "{bad:?}: {}", said(&o));
    }
}

#[test]
fn the_panel_may_come_from_the_declared_environment() {
    let o = Command::new(env!("CARGO_BIN_EXE_console-scale"))
        .args(["--vts", "1", "--setfont", "echo"])
        .env("CONSOLE_SCALE_PANEL_MM", "62x110")
        .env("CONSOLE_SCALE_MODE", "1080x1920")
        .env("CONSOLE_SCALE_FONTS_DIR", "/nonexistent")
        .output()
        .unwrap();
    assert!(
        said(&o).contains("-C /dev/tty1 -d ter-v24n"),
        "{}",
        said(&o)
    );
}

#[test]
fn a_dry_run_runs_no_setfont_and_a_zero_vts_is_refused() {
    let o = console_scale(&[
        "--panel-mm",
        "62x110",
        "--mode",
        "1080x1920",
        "--setfont",
        "false",
        "--dry-run",
    ]);
    assert_eq!(o.status.code(), Some(0), "{}", said(&o));
    let o = console_scale(&[
        "--panel-mm",
        "62x110",
        "--mode",
        "1080x1920",
        "--vts",
        "0",
        "--dry-run",
    ]);
    assert_eq!(o.status.code(), Some(2), "{}", said(&o));
    let o = console_scale(&["--help"]);
    assert!(said(&o).contains("--vts N"), "{}", said(&o));
}

#[test]
fn the_font_is_found_by_its_height_under_debians_names_when_the_alpine_name_is_not_there() {
    // Source: the Debian package contents search, suite trixie, read 2026-12-02 (packages.debian.org, "Uni3-Terminus"):
    // console-setup-linux ships /usr/share/consolefonts/Uni3-Terminus{16,18x10,20x10,22x11,24x12,28x14,32x16}.psf.gz and
    // Uni3-TerminusBold{...}.psf.gz; Alpine's font-terminus ships ter-v16n ... ter-v32n (the other tests here).
    let dir = std::env::temp_dir().join(format!("console-scale-fonts-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for f in [
        "Uni3-Terminus16.psf.gz",
        "Uni3-Terminus24x12.psf.gz",
        "Uni3-Terminus32x16.psf.gz",
        "Uni3-TerminusBold24x12.psf.gz",
        "Lat15-Fixed16.psf.gz",
    ] {
        std::fs::write(dir.join(f), "").unwrap();
    }
    let run = |panel: &str, mode: &str, fonts: &std::path::Path| {
        let o = console_scale(&[
            "--panel-mm",
            panel,
            "--mode",
            mode,
            "--vts",
            "1",
            "--setfont",
            "echo",
            "--fonts-dir",
            fonts.to_str().unwrap(),
            "--dry-run",
        ]);
        assert_eq!(o.status.code(), Some(0), "{}", said(&o));
        said(&o)
    };
    // scale 3 is ter-v24n doubled: Terminus 24 (not Bold, not Lat15) of the directory
    assert!(
        run("62x110", "1080x1920", &dir).contains(&format!(
            "-C /dev/tty1 -d {}/Uni3-Terminus24x12.psf.gz",
            dir.display()
        )),
        "doubled 24"
    );
    // scale 1 is Terminus 16, whose Debian name has no width
    assert!(
        run("0x0", "1080x1920", &dir).contains(&format!(
            "-C /dev/tty1 {}/Uni3-Terminus16.psf.gz",
            dir.display()
        )),
        "16"
    );
    // a directory with neither family leaves the name as it is (setfont looks it up itself)
    let empty = dir.join("none");
    std::fs::create_dir_all(&empty).unwrap();
    assert!(
        run("62x110", "1080x1920", &empty).contains("-C /dev/tty1 -d ter-v24n"),
        "name left"
    );
    let _ = std::fs::remove_dir_all(&dir);
}
