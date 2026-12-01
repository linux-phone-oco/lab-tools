// SPDX-License-Identifier: MIT OR Apache-2.0
//! The rule: phoc's phoc_utils_compute_scale (phoc main 5180895, src/utils.c, research source `phoc-compute-scale`), taken
//! to a console font. The scale is ceil(dpi/180), at least 1, capped so the screen keeps 360x540 logical pixels; a panel
//! that reports a hard-coded aspect ratio for its size has none. The font is Terminus of height 16 x scale (kbd's setfont
//! doubles one above 32: `-d`).

/// A panel as the kernel reports it: physical size in mm and mode in pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Panel {
    pub mm_w: u32,
    pub mm_h: u32,
    pub px_w: u32,
    pub px_h: u32,
}

/// What was chosen, and whether it came from a real size.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Choice {
    pub scale: u32,
    /// Terminus's file name without extension, as setfont takes it: `ter-v24n`.
    pub font: String,
    /// setfont -d: the font is drawn doubled, so its cell is twice the file's.
    pub double: bool,
    /// Why the scale is 1 when the size was not known (the panel reports none, or an aspect ratio).
    pub not_known: Option<&'static str>,
}

impl Choice {
    /// The cell height in pixels the console gets.
    pub fn cell_height(&self) -> u32 {
        16 * self.scale
    }
}

const MIN_WIDTH: f64 = 360.0;
const MIN_HEIGHT: f64 = 540.0;
const MAX_DPI_TARGET: f64 = 180.0;
const INCH_IN_MM: f64 = 25.4;
/// The largest scale Terminus can give: 32 pixels doubled.
const MAX_SCALE: u32 = 4;

/// Some manufacturers hardcode the aspect ratio of the output in the physical size field (phoc's list).
fn is_aspect_ratio(w: u32, h: u32) -> bool {
    matches!(
        (w, h),
        (1600, 900) | (1600, 1000) | (160, 90) | (160, 100) | (16, 9) | (16, 10)
    )
}

/// phoc's cap: never below 1, then a lower step (0.25 below 2, 0.5 below 3, whole above).
fn max_scale(px_w: u32, px_h: u32) -> f64 {
    let m = (px_h as f64 / MIN_HEIGHT).min(px_w as f64 / MIN_WIDTH);
    if m < 1.0 {
        1.0
    } else if m < 2.0 {
        0.25 * (m / 0.25).floor()
    } else if m < 3.0 {
        0.5 * (m / 0.5).floor()
    } else {
        m.floor()
    }
}

/// The scale phoc would give this panel, made whole (a console cannot draw a fraction), or why the size is not known.
pub fn scale_for(p: Panel) -> Result<u32, &'static str> {
    if p.mm_w == 0 || p.mm_h == 0 {
        return Err("the panel reports no physical size");
    }
    if is_aspect_ratio(p.mm_w, p.mm_h) {
        return Err("the panel reports an aspect ratio for its size");
    }
    if p.px_w == 0 || p.px_h == 0 {
        return Err("the panel reports no mode");
    }
    let dpi = p.px_h as f64 / p.mm_h as f64 * INCH_IN_MM;
    let wanted = (dpi / MAX_DPI_TARGET).ceil();
    Ok(wanted.min(max_scale(p.px_w, p.px_h)).floor().max(1.0) as u32)
}

/// The font for a scale: Terminus of height 16 x scale, doubled above 32.
pub fn font_for(scale: u32) -> (String, bool) {
    let h = 16 * scale;
    if h > 32 {
        (format!("ter-v{}n", h / 2), true)
    } else {
        (format!("ter-v{h}n"), false)
    }
}

/// Choose the console font for a panel.
pub fn choose(p: Panel) -> Choice {
    let (scale, not_known) = match scale_for(p) {
        Ok(s) => (s.min(MAX_SCALE), None),
        Err(why) => (1, Some(why)),
    };
    let (font, double) = font_for(scale);
    Choice {
        scale,
        font,
        double,
        not_known,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(mm_w: u32, mm_h: u32, px_w: u32, px_h: u32) -> Panel {
        Panel {
            mm_w,
            mm_h,
            px_w,
            px_h,
        }
    }

    #[test]
    fn walleye_is_scale_3_with_24_pixel_terminus_doubled() {
        // 62x110 mm: panel-samsung-s6e3fa5.c width_mm/height_mm (source walleye-panel-driver-size); 443 dpi (research console-readable-inside)
        let c = choose(p(62, 110, 1080, 1920));
        assert_eq!((c.scale, c.font.as_str(), c.double), (3, "ter-v24n", true));
        assert_eq!(c.cell_height(), 48);
        assert_eq!(c.not_known, None);
    }

    #[test]
    fn the_fonts_per_scale() {
        assert_eq!(font_for(1), ("ter-v16n".into(), false));
        assert_eq!(font_for(2), ("ter-v32n".into(), false));
        assert_eq!(font_for(3), ("ter-v24n".into(), true));
        assert_eq!(font_for(4), ("ter-v32n".into(), true));
    }

    #[test]
    fn a_missing_size_is_scale_1_and_says_why() {
        for (panel, why) in [
            (p(0, 0, 1080, 1920), "no physical size"),
            (p(62, 0, 1080, 1920), "no physical size"),
            (p(160, 90, 1920, 1080), "aspect ratio"),
            (p(62, 110, 0, 0), "no mode"),
        ] {
            let c = choose(panel);
            assert_eq!(c.scale, 1, "{panel:?}");
            assert!(c.not_known.unwrap().contains(why), "{panel:?}");
        }
    }

    #[test]
    fn a_scale_past_terminus_is_held_at_4() {
        // 20x35 mm at 1440x2560: dpi 1857, wants 11, room for 4
        assert_eq!(choose(p(20, 35, 1440, 2560)).scale, 4);
        // 30x53 mm at 2160x3840: phoc itself would allow 6 (3840/540 = 7.1, 2160/360 = 6); Terminus stops at 4
        assert_eq!(choose(p(30, 53, 2160, 3840)).scale, 4);
    }

    #[test]
    fn phocs_steps_of_the_cap() {
        assert_eq!(max_scale(300, 400), 1.0);
        assert_eq!(max_scale(480, 800), 1.25);
        assert_eq!(max_scale(720, 1280), 2.0);
        assert_eq!(max_scale(1080, 1920), 3.0);
        assert_eq!(max_scale(1440, 2560), 4.0);
    }
}
