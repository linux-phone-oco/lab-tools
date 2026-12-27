//! Whether the image this kernel was started from is the one the slot's boot partition holds. A kernel started from
//! memory (`fastboot boot`) over the same root comes up as well, and marking then would vouch for a boot partition
//! that never started.
//!
//! The image's word (`lpoco.image=`, osfact::android_bootimg) tells one image from another: a hash of its parts and
//! its command line, which lpoco-bringup and osfact put into the header when the line asks for it, and which the
//! bootloader hands on in /proc/cmdline. The word of the slot's partition is computed again from the parts read there,
//! so a partition written in part is not taken for the image its header names. Not told apart: a start from memory of
//! the very image the partition holds.

use crate::came_up::{self, Letter};
use crate::places::Places;
use osfact::android_bootimg::{self, image_word, v0_id, IMAGE_WORD};

/// The word of the running kernel's command line.
fn running(places: &Places) -> Result<String, String> {
    let cmdline = std::fs::read_to_string(places.root.join("proc/cmdline"))
        .map_err(|e| format!("/proc/cmdline: {e}"))?;
    let words: Vec<&str> = cmdline
        .split_whitespace()
        .filter_map(|word| word.strip_prefix(IMAGE_WORD))
        .collect();
    match words.as_slice() {
        [one] => Ok((*one).to_string()),
        [] => Err(format!(
            "the running image carries no {IMAGE_WORD} word: nothing says it is the slot's"
        )),
        more => Err(format!(
            "the command line has {} {IMAGE_WORD} words",
            more.len()
        )),
    }
}

/// The word of the image on the boot partition of `letter`: the one of the parts there, which its header must say.
fn held(places: &Places, letter: Letter) -> Result<String, String> {
    let node = came_up::boot_node(places, letter)?;
    let said = |e: String| format!("/dev/{node}: {e}");
    let bytes =
        std::fs::read(places.root.join("dev").join(&node)).map_err(|e| said(e.to_string()))?;
    let image = android_bootimg::read(&bytes).map_err(said)?;
    let cmdline = android_bootimg::cmdline_of(&image.header).map_err(said)?;
    let word = image_word(&v0_id(image.kernel, image.ramdisk, image.second), &cmdline);
    let written = cmdline
        .split(' ')
        .any(|w| w.strip_prefix(IMAGE_WORD) == Some(word.as_str()));
    if !written {
        return Err(said(format!(
            "its header does not say the word of the image it holds, {IMAGE_WORD}{word}"
        )));
    }
    Ok(word)
}

/// Nothing when the running image is the slot's own.
pub fn of_slot(places: &Places, letter: Letter) -> Result<(), String> {
    let running = running(places)?;
    let held = held(places, letter)?;
    if running != held {
        return Err(format!(
            "boot_{} holds image {held}, and this kernel was started from image {running}",
            letter.word()
        ));
    }
    Ok(())
}
