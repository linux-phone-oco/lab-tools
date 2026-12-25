//! The composition as data: what one device, one distribution and the parts named resolve to, as a value a test or
//! another tool asks osfact for instead of reading the parts' TOML (docs decision
//! 2026-12-02-system-relations-are-osfact-s-typed-model, point 2). `of` composes as `pack` does - the same
//! parts, the same refusals of composing, the file the pack writes in the root - and builds nothing; what `pack` asks of
//! a declaration beyond composing (a boot it can pack) is `osfact check`'s to say.
//! `osfact compose --format json` prints it; its JSON Schema is `schema/composition.schema.json`, projected from these types like the others.
//!
//! What it does not say yet: which init or program reads each file. That relation is not typed anywhere in osfact
//! (docs items osfact-check-sees-a-distribution-gap and osfact-file-names-its-reader add it, each with its field here).

use crate::compose::{Image, PackageNames, Service, ServiceName};
use crate::declaration::Declaration;
use crate::pack::{self, ImageRequest};
use crate::part::KernelNeeds;
use crate::pinned::FromFile;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::fs;

/// One image's resolved composition.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Composed {
    /// The device's codename (`[device] codename`).
    pub device: String,
    pub distribution: Distribution,
    /// The tag of the kernel the image is of: the asked image's `[images.NAME] kernel_tag`, else `[layer.kernel]
    /// tag`; none when the declaration names neither.
    pub kernel_tag: Option<String>,
    /// The parts in composed order: needs first, then name.
    pub parts: Vec<Part>,
    /// Every package the root build installs, in the distribution's names: its base set, then the parts'.
    pub packages: Vec<String>,
    /// Those of them the declaration gives as files of the lab (`[package_files]`), each by the sum of its file and
    /// whether it may be passed on. Left out when none is.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub package_files: Vec<FromFile>,
    /// Every service switched on, by the name the init knows it by: the distribution's own, then the parts'.
    pub services: Vec<Service>,
    /// Every service a package brings that is kept from starting, by the name the init knows it by. Left out when none is.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub services_off: Vec<String>,
    /// Every file osfact places in the root that no package ships.
    pub files: Vec<File>,
    pub ramdisk: Ramdisk,
    /// What the parts ask of the kernel.
    pub kernel: KernelNeeds,
    /// The health checks run after the install, by id.
    pub health: Vec<String>,
    /// The device partitions firmware is read from at install.
    pub firmware_from_partitions: Vec<String>,
}

/// The distribution the image is of.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Distribution {
    pub name: String,
    pub release: String,
    /// Its package format (apk, deb).
    pub format: String,
    /// Its init (openrc, systemd).
    pub init: String,
}

/// One composed part and what it resolved to in the distribution's names.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Part {
    /// Its path under `parts/`.
    pub name: String,
    /// Where it was found: `device`, `distribution` or `commons`.
    pub origin: String,
    /// The run that proved it; none: it has no run yet, and this image brings it up.
    pub proven: Option<String>,
    /// The parts it needs, each one of `parts`; left out when it needs none. The root says the same in
    /// `usr/share/osfact/composition-needs`, from which [`crate::brought_up`] says which parts are one change.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub needs: Vec<String>,
    pub packages: Vec<PackageNames>,
    /// Its services; how each is switched on is the composition's `services` entry of the same `name`.
    pub services: Vec<ServiceName>,
    /// The paths of the files it wants, relative to the root: each is one of the composition's `files`.
    pub files: Vec<String>,
    /// The health checks that prove it, by id.
    pub health: Vec<String>,
}

/// One file in the root.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct File {
    /// Its path relative to the root.
    pub path: String,
    /// Its permission bits in octal, as `stat -c %a` prints them (644).
    #[schemars(regex(pattern = "^[0-7]{1,4}$"))]
    pub mode: String,
    pub content: String,
}

/// The ramdisk the parts ask for, joined.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Ramdisk {
    /// Modules loaded before the root, in load order, each a path under `lib/modules/RELEASE/`.
    pub modules: Vec<String>,
    pub files: Vec<RamdiskFile>,
    pub links: Vec<crate::ramdisk::RamdiskLink>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RamdiskFile {
    /// Its path in the ramdisk.
    pub path: String,
    /// Its name in the folder the ramdisk is built from.
    pub from: String,
    /// Its permission bits in octal, as `stat -c %a` prints them (755).
    #[schemars(regex(pattern = "^[0-7]{1,4}$"))]
    pub mode: String,
}

/// The composition of the request, or every refusal composing finds. It reads no file of the lab: which one a package
/// is, the declaration says.
pub fn of(req: &ImageRequest) -> Result<Composed, String> {
    of_image(req, None)
}

/// [`of`] for one of the device's images, as `pack --image` packs it: the kernel is that image's, and an `image` the
/// declaration does not declare is refused.
pub fn of_image(req: &ImageRequest, image_name: Option<&str>) -> Result<Composed, String> {
    let declaration = declared(req)?;
    let kernel_tag = declaration
        .kernel_tag(image_name)
        .map_err(|e| format!("{}: {e}", req.device_file.display()))?
        .map(String::from);
    let mut image = pack::compose_image(req)?;
    pack::add_composition(&mut image, kernel_tag.as_deref())?;
    let distro = &image.profile.distro;
    let package_files = declaration
        .package_files
        .iter()
        .flat_map(|files| files.named(&distro.name, &distro.packages))
        .map(|(name, file)| FromFile {
            name: name.clone(),
            sha256: file.sha256.clone(),
            may_be_passed_on: file.may_be_passed_on,
        })
        .collect();
    Ok(Composed {
        package_files,
        ..project(declaration.device.codename, kernel_tag, image)
    })
}

/// The composition as the command prints it: pretty JSON with a closing newline.
pub fn json(composed: &Composed) -> String {
    let mut text = serde_json::to_string_pretty(composed).expect("a composition is JSON");
    text.push('\n');
    text
}

/// A composition read back from the JSON the command printed.
pub fn read(text: &str) -> Result<Composed, String> {
    serde_json::from_str(text)
        .map_err(|e| format!("not a composition (osfact compose --format json): {e}"))
}

/// The device's declaration.
fn declared(req: &ImageRequest) -> Result<Declaration, String> {
    let file = req.device_file.display();
    let text = fs::read_to_string(&req.device_file).map_err(|e| format!("{file}: {e}"))?;
    crate::declaration::check(&text).map_err(|e| format!("{file}: {e}"))
}

fn octal(mode: u32) -> String {
    format!("{mode:o}")
}

fn project(device: String, kernel_tag: Option<String>, image: Image) -> Composed {
    // the run of each part is the one composing settled (a part's own, or the declaration's), found by name
    let mut runs: std::collections::BTreeMap<String, Option<String>> =
        image.proving.into_iter().collect();
    let parts = image
        .resolved
        .into_iter()
        .map(|r| Part {
            proven: runs
                .remove(&r.name)
                .expect("composing records each part's run with what it resolved to"),
            name: r.name,
            origin: r.origin,
            needs: r.needs,
            packages: r.packages,
            services: r.services,
            files: r.files,
            health: r.health,
        })
        .collect();
    let distro = image.profile.distro;
    Composed {
        device,
        distribution: Distribution {
            name: distro.name,
            release: distro.release,
            format: distro.format,
            init: distro.init,
        },
        kernel_tag,
        parts,
        packages: distro.packages,
        package_files: Vec::new(),
        services: image.wired,
        services_off: image.profile.service_off,
        files: image
            .profile
            .file
            .into_iter()
            .map(|f| File {
                path: f.path,
                mode: octal(f.mode),
                content: f.content,
            })
            .collect(),
        ramdisk: Ramdisk {
            modules: image.ramdisk.modules,
            files: image
                .ramdisk
                .file
                .into_iter()
                .map(|f| RamdiskFile {
                    path: f.path,
                    from: f.from,
                    mode: octal(f.mode.unwrap_or(crate::ramdisk::DEFAULT_MODE)),
                })
                .collect(),
            links: image.ramdisk.link,
        },
        kernel: image.kernel,
        health: image.health,
        firmware_from_partitions: image.firmware_from_partitions,
    }
}
