// SPDX-License-Identifier: MIT OR Apache-2.0
//! console-scale: at boot, set the console's font from the panel's own physical size (docs decision
//! 2026-12-01-console-scale-from-the-panels-own-size-at-boot). Reads the panel, chooses by phoc's rule, sets each VT's font.

mod cli;
mod fbdev;
mod fontfile;
mod rule;

use argenv_resolve::InputResolveExt;
use cli::Contract as C;
use rule::{Choice, Panel};
use std::process::Command;

const DEFAULT_FB: &str = "/dev/fb0";
const DEFAULT_VTS: u32 = 6;
const DEFAULT_FONTS: &str = "/usr/share/consolefonts";

fn main() {
    let r = C::parse_and_lint(argenv_resolve::OnProblems::FailOnError);
    if C::HELP.get_from(&r).unwrap_or(false) {
        print!("{}", cli::usage());
        return;
    }
    let dry = C::DRY_RUN.get_from(&r).unwrap_or(false);
    let setfont = C::SETFONT.get_from(&r).unwrap_or_else(|| "setfont".into());
    let vts = C::VTS.get_from(&r).unwrap_or(DEFAULT_VTS as u64) as u32;
    if vts == 0 {
        usage_error("--vts 0 would set no terminal");
    }
    let panel = match panel_given(&r) {
        Some(p) => Some(p),
        None => read_framebuffer(&C::FB.get_from(&r).unwrap_or_else(|| DEFAULT_FB.into())),
    };
    let Some(panel) = panel else {
        println!("console-scale: no framebuffer, so no panel: not known yet; the console font is left as it is");
        return;
    };
    let choice = rule::choose(panel);
    println!("{}", describe(panel, &choice));
    let fonts = C::FONTS_DIR
        .get_from(&r)
        .unwrap_or_else(|| DEFAULT_FONTS.into());
    let font = fontfile::resolve(std::path::Path::new(&fonts), &choice.font);
    if !set_fonts(&setfont, vts, &choice, &font, dry) {
        std::process::exit(1);
    }
}

/// The panel from --panel-mm and --mode, when both are given.
fn panel_given(r: &argenv_resolve::Resolution) -> Option<Panel> {
    let mm = C::PANEL_MM.get_from(r);
    let mode = C::MODE.get_from(r);
    match (mm, mode) {
        (None, None) => None,
        (Some(mm), Some(mode)) => {
            let (mm_w, mm_h) =
                size(&mm).unwrap_or_else(|e| usage_error(&format!("--panel-mm: {e}")));
            let (px_w, px_h) = size(&mode).unwrap_or_else(|e| usage_error(&format!("--mode: {e}")));
            Some(Panel {
                mm_w,
                mm_h,
                px_w,
                px_h,
            })
        }
        _ => usage_error("--panel-mm and --mode come together"),
    }
}

fn read_framebuffer(path: &str) -> Option<Panel> {
    match fbdev::read_panel(path) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("console-scale: {e}");
            std::process::exit(1);
        }
    }
}

/// `WxH` as two numbers.
fn size(s: &str) -> Result<(u32, u32), String> {
    let bad = || format!("{s:?} is not WIDTHxHEIGHT");
    let (w, h) = s.split_once('x').ok_or_else(bad)?;
    Ok((w.parse().map_err(|_| bad())?, h.parse().map_err(|_| bad())?))
}

fn usage_error(why: &str) -> ! {
    eprintln!("console-scale: {why}\n\n{}", cli::usage());
    std::process::exit(2);
}

/// What was read and what was chosen, in one line.
fn describe(p: Panel, c: &Choice) -> String {
    let read = format!("panel {}x{} mm, mode {}x{}", p.mm_w, p.mm_h, p.px_w, p.px_h);
    match c.not_known {
        Some(why) => format!(
            "console-scale: {read}: {why}: not known yet; scale 1, {}",
            c.font
        ),
        None => format!(
            "console-scale: {read}: scale {}, {}{} ({} px rows)",
            c.scale,
            c.font,
            if c.double { " doubled" } else { "" },
            c.cell_height()
        ),
    }
}

/// Set the font on tty1..ttyN: every VT is tried; false if any setfont failed.
fn set_fonts(setfont: &str, vts: u32, c: &Choice, font: &str, dry: bool) -> bool {
    let mut ok = true;
    for n in 1..=vts {
        let tty = format!("/dev/tty{n}");
        let mut args = vec!["-C".to_string(), tty.clone()];
        if c.double {
            args.push("-d".into());
        }
        args.push(font.to_string());
        if dry {
            println!("console-scale: dry run: setfont {}", args.join(" "));
            continue;
        }
        match Command::new(setfont).args(&args).status() {
            Ok(s) if s.success() => {}
            Ok(s) => {
                eprintln!("console-scale: tty{n}: {setfont} {s}");
                ok = false;
            }
            Err(e) => {
                eprintln!("console-scale: tty{n}: {setfont}: {e}");
                ok = false;
            }
        }
    }
    ok
}
