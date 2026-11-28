// SPDX-License-Identifier: MIT OR Apache-2.0
//! What each file refers to exists. The types refuse a misspelled key and a value of the wrong kind; this module
//! checks the relations between files and tables - a profile's package format has an adapter, a declaration's boot
//! format has one and its device tree is among the parts, a plan's images are the files whose sha256 it names.
//! Every refusal names the file and the field: `FILE: field.path: why`.

use crate::{boot, declaration, distro, install, pkgformat, rootfs};
use std::path::Path;

fn refusal(file: &str, field: &str, why: String) -> String {
    format!("{file}: {field}: {why}")
}

fn is_digest(word: &str) -> bool {
    word.len() == 64
        && word
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// A distro profile: read, its package format an adapter osfact has, its pins' digests digests.
pub fn profile(file: &str, text: &str) -> Result<(), String> {
    let p = distro::read(text).map_err(|e| format!("{file}: {e}"))?;
    pkgformat::for_format(&p.distro.format).map_err(|e| refusal(file, "distro.format", e))?;
    for pin in &p.pin {
        if !is_digest(&pin.sha256) {
            return Err(refusal(
                file,
                &format!("pin[{}].sha256", pin.name),
                format!(
                    "'{}' is not a 64-character lowercase hex digest",
                    pin.sha256
                ),
            ));
        }
    }
    Ok(())
}

/// A device declaration: its osfact tables read, its boot format an adapter osfact has and, when the parts are
/// given, its device tree one of them.
pub fn declaration(file: &str, text: &str, parts: Option<&Path>) -> Result<(), String> {
    declaration::check(text).map_err(|e| format!("{file}: {e}"))?;
    let Ok(b) = boot::Boot::from_declaration(text) else {
        return Ok(()); // a declaration with no [boot] has no boot relations
    };
    boot::format(&b.format).map_err(|e| refusal(file, "boot.format", e))?;
    if let (Some(dir), Some(dtb)) = (parts, &b.dtb) {
        if !dir.join(dtb).is_file() {
            return Err(refusal(
                file,
                "boot.dtb",
                format!("{dtb} is not among the parts ({})", dir.display()),
            ));
        }
    }
    Ok(())
}

/// An install.toml: read, each image a file (the path as `install` resolves it, from the current folder) whose sha256 is the one the plan names.
pub fn plan(file: &str, text: &str) -> Result<(), String> {
    let p = install::read(text).map_err(|e| format!("{file}: {e}"))?;
    for image in &p.install.image {
        let field = format!("install.image[{}].sha256", image.name);
        let at = Path::new(&image.file);
        if !is_digest(&image.sha256) {
            return Err(refusal(
                file,
                &field,
                format!(
                    "'{}' is not a 64-character lowercase hex digest",
                    image.sha256
                ),
            ));
        }
        let have = rootfs::sha256(at).map_err(|e| {
            refusal(
                file,
                &format!("install.image[{}].file", image.name),
                format!("{}: {e}", at.display()),
            )
        })?;
        if have != image.sha256 {
            return Err(refusal(
                file,
                &field,
                format!(
                    "{} has sha256 {have}, the plan says {}",
                    at.display(),
                    image.sha256
                ),
            ));
        }
    }
    Ok(())
}
