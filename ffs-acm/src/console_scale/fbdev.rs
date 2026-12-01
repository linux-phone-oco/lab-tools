// SPDX-License-Identifier: MIT OR Apache-2.0
//! The panel as the kernel's framebuffer holds it. drm_fb_helper sets fb_var_screeninfo.width/height (mm) from the connector's
//! width_mm/height_mm and xres/yres from its mode (research source `drm-fb-helper-physical-size`), so no libdrm is needed.

use super::rule::Panel;
use std::os::fd::AsRawFd;

/// FBIOGET_VSCREENINFO (linux/fb.h)
const FBIOGET_VSCREENINFO: libc::Ioctl = 0x4600;
/// struct fb_var_screeninfo is 40 u32s (linux/fb.h); the words this reads are at these indexes.
const WORDS: usize = 40;
const XRES: usize = 0;
const YRES: usize = 1;
const HEIGHT_MM: usize = 22;
const WIDTH_MM: usize = 23;
/// "Unknown" in the fbdev's mm fields is -1.
const UNKNOWN: u32 = u32::MAX;

/// The panel in a framebuffer's variable screen info, as its 40 words. An unknown size reads as 0, which the rule says is not known.
pub fn panel_from_var(words: &[u32; WORDS]) -> Panel {
    let mm = |i: usize| if words[i] == UNKNOWN { 0 } else { words[i] };
    Panel {
        mm_w: mm(WIDTH_MM),
        mm_h: mm(HEIGHT_MM),
        px_w: words[XRES],
        px_h: words[YRES],
    }
}

/// Read the panel from a framebuffer device. `Ok(None)`: there is no such device (a root with no panel).
pub fn read_panel(path: &str) -> Result<Option<Panel>, String> {
    let f = match std::fs::File::open(path) {
        Ok(f) => f,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(format!("{path}: {e}")),
    };
    let mut words = [0u32; WORDS];
    // SAFETY: FBIOGET_VSCREENINFO writes one fb_var_screeninfo (40 u32s) to the pointer; `words` is that size and outlives the call
    let rc = unsafe { libc::ioctl(f.as_raw_fd(), FBIOGET_VSCREENINFO, words.as_mut_ptr()) };
    if rc != 0 {
        return Err(format!(
            "{path}: FBIOGET_VSCREENINFO: {}",
            std::io::Error::last_os_error()
        ));
    }
    Ok(Some(panel_from_var(&words)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_words_are_where_linux_fb_h_puts_them() {
        // struct fb_var_screeninfo: xres, yres, xres_virtual, yres_virtual, xoffset, yoffset, bits_per_pixel, grayscale,
        // 4 x struct fb_bitfield (3 words), nonstd, activate, height, width, ... (linux/fb.h; 8 + 12 + 2 = index 22, 23)
        let mut w = [0u32; WORDS];
        w[0] = 1080;
        w[1] = 1920;
        w[22] = 110;
        w[23] = 62;
        assert_eq!(
            panel_from_var(&w),
            Panel {
                mm_w: 62,
                mm_h: 110,
                px_w: 1080,
                px_h: 1920
            }
        );
    }

    #[test]
    fn an_unknown_size_is_none_not_a_huge_panel() {
        let mut w = [0u32; WORDS];
        w[0] = 1080;
        w[1] = 1920;
        w[22] = u32::MAX;
        w[23] = u32::MAX;
        let p = panel_from_var(&w);
        assert_eq!((p.mm_w, p.mm_h), (0, 0));
    }

    #[test]
    fn no_device_is_none() {
        assert_eq!(read_panel("/nonexistent/fb0"), Ok(None));
    }
}
