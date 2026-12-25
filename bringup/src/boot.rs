//! The `[boot]` table of a device's manifest: declared once in osfact, read by lpoco-manifest, checked here.

pub use lpoco_manifest::boot::{
    Argv, Boot, BootGadget, Console, FallBack, ModuleName, OnExit, Root, ShellWord, Start,
    ToBootloader,
};

/// The `[boot]` table of the device manifest at a path, the whole manifest read and checked first, and the boot
/// format it names one osfact has (this crate packs android-bootimg only).
pub fn read(path: &std::path::Path) -> Result<Boot, String> {
    let boot = lpoco_manifest::read_boot(path)?;
    osfact::boot::format(&boot.format).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(boot)
}

/// The `[boot.gadget]` the files beside the init follow: the one the manifest at `path` declares; none where there is
/// no manifest, or it declares no `[boot]` or no gadget. A manifest that is there and cannot be read is an error, and
/// so is a `named` one that is not there: what a device declares is never answered with a default.
pub fn gadget_for_files(path: &std::path::Path, named: bool) -> Result<Option<BootGadget>, String> {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if !named && e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(format!("cannot read {}: {e}", path.display())),
    };
    let manifest =
        lpoco_manifest::Manifest::parse(&text).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(manifest.boot.and_then(|b| b.gadget))
}
