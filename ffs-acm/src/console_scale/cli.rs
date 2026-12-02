// SPDX-License-Identifier: MIT OR Apache-2.0
//! console-scale's invocation surface, declared once with argenv.
//!   console-scale [--fb PATH | --panel-mm WxH --mode WxH] [--vts N] [--setfont PATH] [--fonts-dir DIR] [--dry-run]

use argenv_resolve::*;

contract! {
    FB: String = Input {
        key: "fb",
        ty: Type::String,
        arg: Some(Arg { value_name: "PATH", ..Arg::long("fb") }),
        env: Some(Env::new("CONSOLE_SCALE_FB")),
        summary: "The framebuffer device whose size the kernel took from the panel's DRM connector (default /dev/fb0).",
        ..Input::EMPTY
    };

    PANEL_MM: String = Input {
        key: "panel_mm",
        ty: Type::String,
        arg: Some(Arg { value_name: "WxH", ..Arg::long("panel-mm") }),
        env: Some(Env::new("CONSOLE_SCALE_PANEL_MM")),
        summary: "The panel's physical size in mm, in place of the framebuffer's (needs --mode).",
        ..Input::EMPTY
    };

    MODE: String = Input {
        key: "mode",
        ty: Type::String,
        arg: Some(Arg { value_name: "WxH", ..Arg::long("mode") }),
        env: Some(Env::new("CONSOLE_SCALE_MODE")),
        summary: "The panel's mode in pixels, in place of the framebuffer's (needs --panel-mm).",
        ..Input::EMPTY
    };

    VTS: u64 = Input {
        key: "vts",
        ty: Type::Uint,
        arg: Some(Arg { value_name: "N", ..Arg::long("vts") }),
        env: Some(Env::new("CONSOLE_SCALE_VTS")),
        summary: "How many virtual terminals get the font: tty1 to ttyN (default 6).",
        ..Input::EMPTY
    };

    SETFONT: String = Input {
        key: "setfont",
        ty: Type::String,
        arg: Some(Arg { value_name: "PATH", ..Arg::long("setfont") }),
        env: Some(Env::new("CONSOLE_SCALE_SETFONT")),
        summary: "kbd's setfont (default: setfont, found on PATH).",
        ..Input::EMPTY
    };

    FONTS_DIR: String = Input {
        key: "fonts_dir",
        ty: Type::String,
        arg: Some(Arg { value_name: "DIR", ..Arg::long("fonts-dir") }),
        env: Some(Env::new("CONSOLE_SCALE_FONTS_DIR")),
        summary: "Where the console fonts are (default /usr/share/consolefonts): a Terminus font of the chosen height is found there under Alpine's or Debian's file names.",
        ..Input::EMPTY
    };

    DRY_RUN: bool = Input {
        key: "dry_run",
        ty: Type::Bool,
        arg: Some(Arg::long("dry-run")),
        summary: "Say what would be read and set, and stop: no font is changed.",
        ..Input::EMPTY
    };

    HELP: bool = Input {
        key: "help",
        ty: Type::Bool,
        arg: Some(Arg { short: Some('h'), ..Arg::long("help") }),
        summary: "Print this usage and stop.",
        ..Input::EMPTY
    };
}

/// The usage `--help` prints, read from the declaration above.
pub fn usage() -> String {
    let mut out = String::from(
        "Usage: console-scale [--fb PATH | --panel-mm WxH --mode WxH] [--vts N] [--setfont PATH] [--fonts-dir DIR] [--dry-run]\n\nRead the panel's physical size and mode, choose the console's scale by phoc's rule (ceil(dpi/180), capped so the screen keeps 360x540), and set a Terminus font of 16 x scale pixels on each VT.\n\nArguments:\n",
    );
    for r in &Contract::records() {
        let sig = r.usage();
        if !sig.is_empty() {
            out.push_str(&format!(
                "  {sig:<24} {}\n",
                r.summary.clone().unwrap_or_default()
            ));
        }
    }
    out
}
