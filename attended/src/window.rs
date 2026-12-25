//! The reboot window of a booted image: the bounds judged against it, and what holds the reboot before a person is asked.

use crate::config::config;
use crate::log::note;
use crate::phone::{phone, Reading};
use crate::state::STATE;
use crate::step::Step;
use crate::way_back::leave_failed;

/// A step that boots an image opens its window; a later step with a bound is added to it, and the run ends before
/// that step when the bounds so far pass the image's `self_reboot_window` (item osfact-image-self-reboot-window).
pub(crate) fn judge_window(s: &Step, path: &str, n: u32) {
    let (image, steps) = {
        let mut st = STATE.lock().unwrap_or_else(|e| e.into_inner());
        if s.closes_window {
            st.window = None;
            return;
        }
        match (&s.boots, s.bound) {
            (Some((image, wait)), _) => {
                st.window = Some((image.clone(), vec![(s.name.clone(), *wait)]));
            }
            (None, Some(bound)) => {
                let Some((_, steps)) = st.window.as_mut() else {
                    return;
                };
                steps.push((s.name.clone(), bound));
            }
            (None, None) => return,
        }
        st.window.clone().expect("the window was just set")
    };
    let Some(declared) = config()
        .manifest
        .images
        .as_ref()
        .and_then(|i| i.named.get(&image))
    else {
        return;
    };
    if let Err(why) = declared.check_bounds(&image, &steps) {
        let c = config();
        note("FAIL", path, &why);
        crate::say_err!(
            "{}: stopped at {} {n} {:?}: {why}",
            c.name,
            s.kind.word(),
            s.name
        );
        leave_failed();
    }
}

/// A person's answer has no bound, so it is never waited for inside an image's `self_reboot_window` (walleye's run
/// 30: the ok came 166 s after the ask and the phone had restarted itself; item attended-ask-outlasts-boot-fallback).
/// A step that asks a person while such a window is open gets the image's `self_reboot_hold` to send first, and the
/// window is over from there: the bounds after it are held to nothing. Where the image declares no hold the run ends
/// here, a dry run too: the ask belongs before the boot.
pub(crate) fn hold_before_ask(s: &Step, path: &str, n: u32) -> Option<Hold> {
    if !s.prompts() {
        return None;
    }
    let c = config();
    let mut st = STATE.lock().unwrap_or_else(|e| e.into_inner());
    let image = st.window.as_ref()?.0.clone();
    let declared = c.manifest.images.as_ref()?.named.get(&image)?;
    let window = declared.self_reboot_window?;
    match &declared.self_reboot_hold {
        Some(script) => {
            st.window = None;
            Some(Hold {
                image,
                script: script.clone(),
            })
        }
        None => {
            drop(st);
            let why = format!(
                "image {image} reboots itself {window} s after its boot (self_reboot_window) and declares no \
                 self_reboot_hold: a person's answer cannot be waited for inside it - ask before the boot, or \
                 declare what holds the image's reboot"
            );
            note("FAIL", path, &why);
            crate::say_err!(
                "{}: stopped at {} {n} {:?}: {why}",
                c.name,
                s.kind.word(),
                s.name
            );
            leave_failed();
        }
    }
}

/// What holds the booted image's own reboot, sent to the phone before a person is asked inside its window.
pub(crate) struct Hold {
    image: String,
    script: String,
}

impl Hold {
    pub(crate) fn said(&self) -> String {
        format!(
            "first the reboot of image {} is held (self_reboot_hold: {})",
            self.image, self.script
        )
    }

    /// Send it by the device's default connection; the ask does not open when the phone did not take it.
    pub(crate) fn send(&self) -> Result<(), String> {
        // only its status is read: what it prints does not say whether the reboot is held
        let sent = phone().via("sh", &self.script, Reading::Searched);
        sent.map(|_| ()).map_err(|why| {
            format!(
                "image {}'s self_reboot_hold did not hold its reboot, so the person is not asked: {why}",
                self.image
            )
        })
    }
}
