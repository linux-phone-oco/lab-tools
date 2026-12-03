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

/// A distro profile: read, its package format an adapter osfact has, its pins' digests digests, each emulator's package pinned.
pub fn profile(file: &str, text: &str) -> Result<(), String> {
    let p = distro::read(text).map_err(|e| format!("{file}: {e}"))?;
    let carried = distro::only_the_distro(&p);
    if !carried.is_empty() {
        let lines: Vec<String> = carried
            .into_iter()
            .map(|c| refusal(file, "a distribution holds only the distribution", c))
            .collect();
        return Err(lines.join("\n"));
    }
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
    for e in &p.emulator {
        p.pinned(&e.package)
            .map_err(|why| refusal(file, &format!("emulator[{}].package", e.arch), why))?;
    }
    Ok(())
}

/// A device declaration: its osfact tables read, what pack needs of it (`packable`), its boot format an adapter osfact has and, when the parts are
/// given, its device tree one of them.
pub fn declaration(file: &str, text: &str, parts: Option<&Path>) -> Result<(), String> {
    let (_, b) = packable(file, text)?;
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

/// A declaration's compositions: each is of a distribution osfact knows - one it carries or the one given beside it
/// (`given`, the name of --distro's distribution). A table of any other is never an image's (pack keeps the table of
/// the image's distribution), so a misspelled name would drop its parts and their runs without a word.
pub fn composed_distributions(file: &str, text: &str, given: Option<&str>) -> Result<(), String> {
    let d = declaration::check(text).map_err(|e| format!("{file}: {e}"))?;
    let mut known: Vec<&str> = distro::carried()
        .iter()
        .map(|p| p.distro.name.as_str())
        .chain(given)
        .collect();
    known.sort_unstable();
    known.dedup();
    let refused: Vec<String> = d
        .composition
        .iter()
        .filter(|c| !known.contains(&c.distribution.as_str()))
        .map(|c| {
            refusal(
                file,
                "composition.distribution",
                format!(
                    "{} is no distribution osfact knows ({}; one of your own is known when given with --distro)",
                    c.distribution,
                    known.join(", ")
                ),
            )
        })
        .collect();
    if refused.is_empty() {
        Ok(())
    } else {
        Err(refused.join("\n"))
    }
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

/// What `pack` needs of a declaration, the one place it is said: the osfact tables read, `[device] arch`, a `[boot]`
/// with `back_wait`, and `partition_size` where `avb_footer` is set. `osfact check --device` and `osfact pack` both
/// call it, so check passes nothing pack refuses.
pub fn packable(file: &str, text: &str) -> Result<(declaration::Arch, boot::Boot), String> {
    let d = declaration::check(text).map_err(|e| format!("{file}: {e}"))?;
    let arch = d.device.arch.ok_or_else(|| {
        refusal(
            file,
            "device.arch",
            "the declaration's [device] says no arch (the machine kind of its packages, e.g. arch = \"aarch64\")".into(),
        )
    })?;
    let b = boot::Boot::from_declaration(text).map_err(|e| refusal(file, "boot", e))?;
    if b.back_wait.is_none() {
        return Err(refusal(
            file,
            "boot.back_wait",
            "seconds the way back waits are missing".into(),
        ));
    }
    if b.avb_footer && b.partition_size.is_none() {
        return Err(refusal(
            file,
            "boot.partition_size",
            "avb_footer = true needs it: the footer sits at the partition's end".into(),
        ));
    }
    Ok((arch, b))
}
