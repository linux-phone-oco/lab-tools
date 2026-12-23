//! The boot image made at pack time, on the machine that packs: the kernel build's Image, compressed as `[boot]`
//! says, its device tree appended, packed with the ramdisk by osfact's boot format (header, AVB footer) and counted
//! back against `[boot]`. It goes into a package of its own, `NAME-bootimg`. A phone's own script makes the image
//! after a kernel install where mkbootimg can (`script_can_make`).

use lpoco_manifest::{Boot, BootMethod, Layer};
use osfact::android_bootimg::compress_kernel;
use osfact::boot::{self, Verdict};
use osfact::nfpm::{Item, PackageSpec, Source};
use std::fs;
use std::path::Path;

/// Whether the on-phone script (osfact's `bootimg_script`, mkbootimg) can make the image of this `[boot]`: it
/// neither compresses the kernel nor writes an AVB footer, and it is refused for a `[boot]` that asks for either.
pub fn script_can_make(b: &Boot) -> bool {
    !b.avb_footer && b.kernel_compression.is_none()
}

/// The image of the finished kernel build and the ramdisk as `[boot]` says it: the same inputs give the same
/// bytes. The device tree is `[boot]` dtb, else the first of `[layer.kernel]` dtbs, from the build's `dtbs/`. An
/// image that fails `[boot]` (past partition_size, the tree without its msm_id, no footer) is refused.
pub fn boot_image(
    layer: &Layer,
    b: &Boot,
    kernel_build: &Path,
    ramdisk: &Path,
) -> Result<Vec<u8>, String> {
    if layer.boot.as_ref().map(|l| l.method) != Some(BootMethod::AndroidBootimg) {
        return Err(
            "--ramdisk is given but the layer does not boot by android-bootimg: there is no boot image to make"
                .into(),
        );
    }
    if b.hooks.as_ref().is_some_and(|h| h.contains_key("inputs")) {
        return Err(
            "[boot.hooks] inputs runs on the kernel and ramdisk before packing, and lpoco layer pack does not run it: the image would not be the one the device's lab boots"
                .into(),
        );
    }
    let dtb = b
        .dtb
        .as_ref()
        .or_else(|| layer.kernel.as_ref().and_then(|k| k.dtbs.first()))
        .ok_or("the boot image needs a device tree: [boot] dtb, or [layer.kernel] dtbs")?;
    let read = |p: &Path| fs::read(p).map_err(|e| format!("{}: {e}", p.display()));
    let image = read(&kernel_build.join("Image"))?;
    let mut kernel = compress_kernel(&image, b.kernel_compression.as_deref())?;
    kernel.extend(read(&kernel_build.join("dtbs").join(dtb))?);
    let format = boot::format(&b.format)?;
    let packed = format.pack(b, &kernel, &read(ramdisk)?)?;
    let failed: Vec<String> = format
        .check(&packed, b)
        .iter()
        .filter(|f| matches!(f.verdict, Verdict::Fail(_)))
        .map(|f| f.line())
        .collect();
    if failed.is_empty() {
        Ok(packed)
    } else {
        Err(format!(
            "the boot image fails the declaration's [boot]: {}",
            failed.join("; ")
        ))
    }
}

/// `NAME-bootimg`, for arm64: [`boot_image`] installed as `/boot/NAME.img`, written under `stage`. It needs
/// `linux-NAME`, the package of the same kernel build.
pub fn boot_image_package(
    layer: &Layer,
    b: &Boot,
    kernel_build: &Path,
    ramdisk: &Path,
    stage: &Path,
) -> Result<PackageSpec, String> {
    let name = &layer.name;
    let package = format!("{name}-bootimg");
    let folder = stage.join(&package);
    let file = folder.join(format!("{name}.img"));
    let image = boot_image(layer, b, kernel_build, ramdisk)?;
    fs::create_dir_all(&folder).map_err(|e| format!("{}: {e}", folder.display()))?;
    fs::write(&file, image).map_err(|e| format!("{}: {e}", file.display()))?;
    Ok(PackageSpec {
        name: package,
        arch: Some("arm64"),
        description: format!("{name}: the boot image of its kernel, as its [boot] declares it"),
        depends: vec![format!("linux-{name}")],
        items: vec![Item {
            source: Source::Tree(file.to_string_lossy().into_owned()),
            dst: format!("/boot/{name}.img"),
            mode: 0o644,
            config: false,
        }],
        post_install: None,
    })
}
