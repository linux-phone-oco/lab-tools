//! `[images]` and `[procedures.NAME]`: the images a procedure puts on the phone, by name, and the values only one
//! procedure uses (decision 2026-11-19-attended-keys-in-the-manifest).

use osfact::part::PartName;
use schemars::JsonSchema;
use serde::Deserialize;
use std::collections::BTreeMap;

/// `[images]`: `dir` is the folder the images live in, relative to the device repo; each `[images.NAME]` is one.
#[derive(Debug, Clone, Default, Deserialize, PartialEq, JsonSchema)]
pub struct Images {
    pub dir: Option<String>,
    #[serde(flatten)]
    pub named: BTreeMap<String, Image>,
}

/// `[images.NAME]`: one image, by its path relative to the device repo and, once known, its checksum.
#[derive(Debug, Clone, Deserialize, PartialEq, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Image {
    pub path: String,
    /// lowercase hex, 64 digits
    pub sha256: Option<String>,
    /// lowercase hex, 64 digits: the sha256 of the root image osfact packs for this image (`osfact pack now --image
    /// NAME`): OUT/rootfs.img, the raw ext4 image file, its bytes as they are (uncompressed, not in Android's
    /// sparse-image format), the file a `[[install.step]] write = "rootfs"` puts on its partition. A pack whose root
    /// differs is refused (osfact reads this key too: `osfact::declaration::DeclaredImage`, one type); a lab's check
    /// of a packed plan ties its root to this key. Not the sum of the boot image (`sha256`) nor of `root.tar.gz`;
    /// none says the root's sum is not declared
    pub root_sha256: Option<osfact::declaration::Sha256Word>,
    /// the int/ tag of the kernel the image was built from (made by `lpoco-bringup kernel assemble`); the root packed
    /// for this image says it on its composition's `kernel` line (osfact reads this key too)
    pub kernel_tag: Option<String>,
    /// how the image is made when no store or cache holds it (`lpoco-bringup image ensure`)
    pub recipe: Option<Recipe>,
    /// seconds this image takes to bring up its gadget after its boot, when it differs from `[boot] device_wait`
    /// (the device's wait for any test image): the boot waits this long for it, and it is the first of the run's
    /// bounds inside the `self_reboot_window`, so it is at most the window; none says the device's applies
    pub boot_wait: Option<u32>,
    /// seconds after its boot that the image's own init reboots the phone (a deadman), when it has one: a run
    /// whose step bounds pass it is refused ([`Image::check_bounds`]); none says it is not known yet
    pub self_reboot_window: Option<u32>,
    /// the script that, run on the phone, holds the reboot of `self_reboot_window` from then on (walleye's inits
    /// keep on while a file exists: `touch /tmp/hold`), when the image has one; it is declared only beside a
    /// window, and none says the image's reboot cannot be held
    pub self_reboot_hold: Option<String>,
    /// the one root part this image brings up, as a `parts/` folder holds it (`ufs`, `qcom/modem-userland`): its
    /// root is the device's proven `[[composition]]` plus this part, which has no proving run yet (osfact's
    /// composition says `part NAME unproven`; decision 2026-12-01-bringup-on-the-composed-base, point 1). The key
    /// goes when a run proves the part, which then stands in `[[composition]]` with that run; none says the image
    /// brings no part up
    pub unproven_part: Option<PartName>,
}

impl Image {
    /// The steps a run has after this image boots, each with the seconds it may take, in order: refused, naming the
    /// steps that end past the image's `self_reboot_window`, when their bounds sum past it - the phone would reboot
    /// itself under the step. An image that declares no window refuses nothing.
    pub fn check_bounds(&self, name: &str, steps: &[(String, u32)]) -> Result<(), String> {
        let Some(window) = self.self_reboot_window else {
            return Ok(());
        };
        let mut end = 0u32;
        let mut past = Vec::new();
        for (step, bound) in steps {
            end = end.saturating_add(*bound);
            if end > window {
                past.push(format!("{step} (ends at {end} s)"));
            }
        }
        if past.is_empty() {
            return Ok(());
        }
        Err(format!(
            "image {name} reboots itself {window} s after its boot (self_reboot_window), and the run's bounds pass it: {}",
            past.join(", ")
        ))
    }
}

/// `[images.NAME.recipe]`: the image is another image of this manifest (`control`) with parts swapped in, each part
/// named by the sha256 of its file, never by a path on one host (decision 2026-11-23-image-recipes-on-nix-fixed-output-paths).
#[derive(Debug, Clone, Deserialize, PartialEq, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Recipe {
    /// the name of the `[images.NAME]` this one is made from; it declares a sha256
    pub control: String,
    /// lowercase hex sha256 of the kernel file
    pub kernel: Option<String>,
    /// lowercase hex sha256 of the device tree file appended to the kernel
    pub dtb: Option<String>,
    /// lowercase hex sha256 of the ramdisk file
    pub ramdisk: Option<String>,
    /// the kernel command line to put in the header
    pub cmdline: Option<String>,
}

fn is_sha256(s: &str) -> bool {
    s.len() == 64 && s.chars().all(|c| matches!(c, '0'..='9' | 'a'..='f'))
}

/// One value of `[procedures.NAME]`: a number or a word, nothing nested.
#[derive(Debug, Clone, Deserialize, PartialEq, JsonSchema)]
#[serde(untagged)]
pub enum ProcValue {
    Int(i64),
    Float(f64),
    Text(String),
}

impl Images {
    pub(crate) fn validate(&self) -> Result<(), String> {
        if let Some(d) = &self.dir {
            relative(&format!("images dir {d:?}"), d)?;
        }
        for (name, i) in &self.named {
            let at = format!("images.{name}");
            if !crate::is_kernel_name(name) {
                return Err(format!(
                    "{at}: not a name (lowercase letters, digits and -)"
                ));
            }
            relative(&format!("{at} path {:?}", i.path), &i.path)?;
            if let Some(t) = &i.kernel_tag {
                if t.strip_prefix("int/").is_none_or(str::is_empty)
                    || t.contains(char::is_whitespace)
                {
                    return Err(format!("{at} kernel_tag {t:?} is not an int/ tag"));
                }
            }
            if i.self_reboot_window == Some(0) {
                return Err(format!("{at} self_reboot_window must be at least 1 second"));
            }
            if let Some(hold) = &i.self_reboot_hold {
                if hold.trim().is_empty() {
                    return Err(format!(
                        "{at} self_reboot_hold is empty: say the script that holds the reboot, or leave it out"
                    ));
                }
                if i.self_reboot_window.is_none() {
                    return Err(format!(
                        "{at} self_reboot_hold holds a reboot the image does not declare: say its self_reboot_window too"
                    ));
                }
            }
            if i.boot_wait == Some(0) {
                return Err(format!("{at} boot_wait must be at least 1 second"));
            }
            if let (Some(w), Some(win)) = (i.boot_wait, i.self_reboot_window) {
                if w > win {
                    return Err(format!(
                        "{at} boot_wait {w} is past its self_reboot_window {win}: the image reboots before the wait ends"
                    ));
                }
            }
            if let Some(s) = &i.sha256 {
                if !is_sha256(s) {
                    return Err(format!("{at} sha256 {s:?} is not 64 lowercase hex digits"));
                }
            }
            if let Some(r) = &i.recipe {
                if i.sha256.is_none() {
                    return Err(format!(
                        "{at}: a recipe needs the sha256 the image must have"
                    ));
                }
                match self.named.get(&r.control) {
                    Some(c) if c.sha256.is_some() && r.control != *name => {}
                    _ => {
                        return Err(format!(
                            "{at}.recipe control {:?} is not another [images.NAME] with a sha256",
                            r.control
                        ))
                    }
                }
                for (part, v) in [
                    ("kernel", &r.kernel),
                    ("dtb", &r.dtb),
                    ("ramdisk", &r.ramdisk),
                ] {
                    if let Some(v) = v.as_ref().filter(|v| !is_sha256(v)) {
                        return Err(format!(
                            "{at}.recipe {part} {v:?} is not the 64 lowercase hex digits of a file's sha256"
                        ));
                    }
                }
                if let Some(c) = r
                    .cmdline
                    .as_ref()
                    .filter(|c| c.contains(['\0', '\n']) || c.len() > 1535)
                {
                    return Err(format!(
                        "{at}.recipe cmdline {c:?} holds a NUL or a newline, or is over the 1535 bytes the header holds"
                    ));
                }
            }
        }
        for name in self.named.keys() {
            // the controls from this image on, each an image of this manifest: none may be met twice
            let mut chain = vec![name.as_str()];
            let mut at = name.as_str();
            while let Some(r) = self.named.get(at).and_then(|i| i.recipe.as_ref()) {
                at = r.control.as_str();
                if chain.contains(&at) {
                    chain.push(at);
                    return Err(format!(
                        "images.{name}.recipe: controls form a cycle ({})",
                        chain.join(" -> ")
                    ));
                }
                chain.push(at);
            }
        }
        Ok(())
    }
}

/// A path that stays inside the device repo: not empty, not absolute, no `..`.
fn relative(what: &str, p: &str) -> Result<(), String> {
    let bad = p.is_empty() || p.starts_with('/') || p.split('/').any(|c| c == "..");
    if bad {
        return Err(format!(
            "{what} must be a non-empty path relative to the device repo, never absolute or with .."
        ));
    }
    Ok(())
}

/// The names of `[procedures.NAME]` are table names too.
pub(crate) fn validate_procedures(
    p: &BTreeMap<String, BTreeMap<String, ProcValue>>,
) -> Result<(), String> {
    for (name, values) in p {
        if !crate::is_kernel_name(name) {
            return Err(format!(
                "procedures.{name}: not a name (lowercase letters, digits and -)"
            ));
        }
        if let Some(k) = values.keys().find(|k| k.is_empty() || k.contains('.')) {
            return Err(format!(
                "procedures.{name}: key {k:?} is empty or holds a dot (a procedure reads its keys by name)"
            ));
        }
    }
    Ok(())
}
