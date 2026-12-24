//! The one `[[boot.start]]` program bringup knows: lpoco-lease-petter, whose `--fall-back` is `[boot] fall_back`
//! said once (lease-petter/README.md, "The fall back") and whose `--root` is `[boot.root] path`. bringup does not
//! depend on the petter's crate, which would release the family with every petter release (release-plz.toml); the
//! rest of the line the petter reads itself, at its start.

use crate::boot::{FallBack, OnExit, Start};
use std::path::Path;

const PROGRAM: &str = "lpoco-lease-petter";
const FLAG: &str = "--fall-back";

/// The words the init adds after entry `n`'s own, so that its petter falls back as `[boot]` says: none for another
/// program, where `[boot]` declares nothing (the line is then the device's own, as it was before the key), for a line
/// that says it already, and for a plain restart, the petter's own default. A line that says otherwise than `[boot]`
/// is refused; so is, by the word, a petter whose end is not a restart: one that does not take `--fall-back` ends at
/// once, and nothing would end that phone. With `[boot.root]` mounting its root at `root`, the petter's `--root` says
/// the same or is refused: the petter enters that root and reads its lease there.
pub(crate) fn added_words(
    n: i32,
    entry: &Start,
    declared: Option<FallBack>,
    root: Option<&str>,
) -> Result<&'static [&'static str], String> {
    let words = entry.run.words();
    if !is_petter(entry) {
        return Ok(&[]);
    }
    if let Some(root) = root.filter(|root| said(&words[1..], "--root") != Some(*root)) {
        return Err(format!(
            "[[boot.start]] entry {n}: the petter's line has to say --root {root}, the path [boot.root] mounts its root at"
        ));
    }
    let Some(declared) = declared else {
        return Ok(&[]);
    };
    if declared == FallBack::Bootloader && entry.on_exit != OnExit::Restart {
        return Err(format!(
            "[[boot.start]] entry {n}: with [boot] fall_back = \"bootloader\" the petter's entry has on_exit = \"restart\": a petter that does not take {FLAG} ends at once, and nothing would end that phone"
        ));
    }
    let want = word(declared);
    match said(&words[1..], FLAG) {
        None if declared == FallBack::Restart => Ok(&[]),
        None => Ok(&[FLAG, "bootloader"]),
        Some(said) if said.trim() == want => Ok(&[]),
        Some(said) => Err(format!(
            "[[boot.start]] entry {n}: its line says {FLAG} {said:?} and [boot] fall_back is {want}: say it once, in [boot]"
        )),
    }
}

/// Whether these entries start the petter with a restart behind it: the one end of a boot that hangs.
pub(crate) fn guards(start: &[Start]) -> bool {
    start
        .iter()
        .any(|entry| is_petter(entry) && entry.on_exit == OnExit::Restart)
}

fn is_petter(entry: &Start) -> bool {
    Path::new(entry.run.program()).file_name() == Some(PROGRAM.as_ref())
}

/// The word of the petter's invocation for this fall back.
fn word(fall_back: FallBack) -> &'static str {
    match fall_back {
        FallBack::Restart => "restart",
        FallBack::Bootloader => "bootloader",
    }
}

/// What these arguments say `flag` is, as the petter reads them: `FLAG WORD` or `FLAG=WORD`, the last one; empty
/// where the word is not there.
fn said<'a>(args: &'a [String], flag: &str) -> Option<&'a str> {
    let mut said = None;
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        match arg.split_once('=') {
            Some((name, word)) if name == flag => said = Some(word),
            _ if arg == flag => said = Some(args.next().map_or("", String::as_str)),
            _ => {}
        }
    }
    said
}
