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
