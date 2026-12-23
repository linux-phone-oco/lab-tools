//! What each file refers to exists. The types refuse a misspelled key and a value of the wrong kind; this module
//! checks the relations between files and tables - a profile's package format has an adapter, a declaration's boot
//! format has one and its device tree is among the parts. (A plan's images are the plan's to check: `plan`.)
//! Every refusal names the file and the field: `FILE: field.path: why`.

use crate::digest::is_digest;
use crate::{boot, declaration, distro, pkgformat};
use std::path::Path;

pub(crate) fn refusal(file: &str, field: &str, why: String) -> String {
    format!("{file}: {field}: {why}")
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

/// A device declaration: the making side's tables read, what pack needs of them (`packable`), its boot format an
/// adapter osfact has and, when the parts are given, its device tree one of them. [install] is read by the caller.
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

/// What every image needs of a declaration: the making side's tables read, and `[device] arch`.
pub fn with_arch(
    file: &str,
    text: &str,
) -> Result<(declaration::Declaration, declaration::Arch), String> {
    let d = declaration::check(text).map_err(|e| format!("{file}: {e}"))?;
    let arch = d.device.arch.ok_or_else(|| {
        refusal(
            file,
            "device.arch",
            "the declaration's [device] says no arch (the machine kind of its packages, e.g. arch = \"aarch64\")".into(),
        )
    })?;
    Ok((d, arch))
}

/// What `pack` needs of a declaration to make images, the one place it is said: what every image needs (`with_arch`), a
/// `[boot]`, and `partition_size` where `avb_footer` is set. `osfact check --device` and `osfact pack` both call it, so
/// check passes nothing pack refuses; both read [install] besides, and what its plan needs.
pub fn packable(file: &str, text: &str) -> Result<(declaration::Arch, boot::Boot), String> {
    let (_, arch) = with_arch(file, text)?;
    let b = boot::Boot::from_declaration(text).map_err(|e| refusal(file, "boot", e))?;
    if b.avb_footer && b.partition_size.is_none() {
        return Err(refusal(
            file,
            "boot.partition_size",
            "avb_footer = true needs it: the footer sits at the partition's end".into(),
        ));
    }
    Ok((arch, b))
}
