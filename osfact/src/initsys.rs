// SPDX-License-Identifier: MIT OR Apache-2.0
//! The init adapter: what a distribution's init needs to start a service named neutrally (design.md section 4). A
//! part says `services = ["rmtfs"]`; the init a distribution names (`init = "openrc"`) turns it into the link or the
//! preset its own tool would make, and the package the init needs for it. A second init is one more type here and
//! one more line in `for_init`; nothing else changes.

use crate::root_links::Enable;

/// The level a part's services go to, in an init that has levels.
pub const PART_LEVEL: &str = "default";

/// The image's one preset file, which composing writes from every service's line.
pub const PRESET_FILE: &str = "etc/systemd/system-preset/50-osfact.preset";

/// What enabling one service puts in the root.
pub struct Wiring {
    /// Where the service is wired, in words (a link's path, a preset line): said when one service is wired two ways.
    pub place: String,
    /// The link its init's tool would make.
    pub link: Option<Enable>,
    /// A line of the image's preset file.
    pub preset: Option<String>,
    /// The package the init needs for the service, beside the service's own.
    pub package: Option<String>,
}

pub trait InitSystem {
    /// Enables SERVICE (the init's name for it) of PACKAGE at LEVEL, or says why the init cannot.
    fn enable(&self, service: &str, package: &str, level: &str) -> Result<Wiring, String>;

    /// Whether the init switches a unit on by a preset its package ships (systemd), as against a link in the root (OpenRC).
    fn presets_units(&self) -> bool;
}

/// Runlevel links to `/etc/init.d` scripts, each script in the package's `-openrc` subpackage.
struct Openrc;

impl InitSystem for Openrc {
    fn presets_units(&self) -> bool {
        false
    }

    fn enable(&self, service: &str, package: &str, level: &str) -> Result<Wiring, String> {
        let path = format!("etc/runlevels/{level}/{service}");
        Ok(Wiring {
            place: path.clone(),
            link: Some(Enable {
                path,
                target: format!("/etc/init.d/{service}"),
            }),
            preset: None,
            package: Some(format!("{package}-openrc")),
        })
    }
}

/// Units switched on by a preset (systemd.preset(5)): no levels, the unit comes with the package.
struct Systemd;

impl InitSystem for Systemd {
    fn presets_units(&self) -> bool {
        true
    }

    fn enable(&self, service: &str, _package: &str, level: &str) -> Result<Wiring, String> {
        if level != PART_LEVEL {
            return Err(format!(
                "systemd has no runlevel '{level}' (a service is enabled or not): {service}"
            ));
        }
        let line = format!("enable {service}.service");
        Ok(Wiring {
            place: format!("{PRESET_FILE}: {line}"),
            link: None,
            preset: Some(line),
            package: None,
        })
    }
}

pub fn for_init(init: &str) -> Result<Box<dyn InitSystem>, String> {
    match init {
        "openrc" => Ok(Box::new(Openrc)),
        "systemd" => Ok(Box::new(Systemd)),
        other => Err(format!(
            "osfact knows no init '{other}' (known: openrc, systemd)"
        )),
    }
}
