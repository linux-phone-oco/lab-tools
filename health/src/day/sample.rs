//! One sample: what the kernel says of the phone at a moment, in the kernel's own names and units (the sysfs ABI:
//! Documentation/ABI/testing/sysfs-class-power, sysfs-class-thermal, sysfs-bus-iio; proc(5)). It judges nothing and
//! names nobody: no serial, model or maker is read, and a supply of a paired device (scope Device, named by its
//! address) is not read at all.

use crate::places::Places;
use crate::up;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

pub const SCHEMA: &str = concat!(
    "https://raw.githubusercontent.com/linux-phone-oco/lab-tools/lpoco-health-v",
    env!("CARGO_PKG_VERSION"),
    "/health/schema/day-sample.schema.json"
);

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Sample {
    #[serde(rename = "$schema")]
    pub schema: String,
    /// /proc/sys/kernel/random/boot_id
    pub boot: String,
    /// The whole seconds of /proc/uptime, sleep included.
    pub up_s: u64,
    /// /proc/meminfo, MemAvailable
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mem_available_kb: Option<u64>,
    /// The first line of /proc/stat.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stat_cpu: Option<String>,
    /// The lease the root writes itself; absent where it declares no writer (no up.env).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lease: Option<Lease>,
    /// Thermal zone type -> its temp, millidegrees Celsius.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub thermal: BTreeMap<String, String>,
    /// IIO temperature channel, DEVICE/LABEL -> its attributes.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub iio: BTreeMap<String, Channel>,
    /// Power supply name -> its attributes.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub power_supply: BTreeMap<String, Supply>,
    /// The sampler's own time on a CPU so far, ns (/proc/self/schedstat).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub own_cpu_ns: Option<u64>,
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Lease {
    /// The deadline in the lease less the uptime: zero or under, it had lapsed.
    LeftS(i64),
    /// A writer is declared and the lease could not be read.
    Unread(String),
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Channel {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub input: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub raw: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub offset: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scale: Option<String>,
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Supply {
    #[serde(rename = "type", skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub online: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub capacity: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub temp: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub voltage_now: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub current_now: Option<String>,
}

/// What the phone's files say now, the moment being `boot` and `up_s`.
pub fn take(places: &Places, boot: String, up_s: u64) -> Sample {
    let root = places.root.as_path();
    Sample {
        schema: SCHEMA.into(),
        boot,
        up_s,
        mem_available_kb: mem_available_kb(root),
        stat_cpu: first_line(&root.join("proc/stat")),
        lease: lease(places, up_s),
        thermal: thermal(root),
        iio: iio(root),
        power_supply: power_supplies(root),
        own_cpu_ns: first_line(&root.join("proc/self/schedstat"))
            .and_then(|line| line.split_whitespace().next()?.parse().ok()),
    }
}

/// An attribute's text; none where it cannot be read (a sensor that is off answers with an error).
fn attribute(folder: &Path, name: &str) -> Option<String> {
    let text = std::fs::read_to_string(folder.join(name)).ok()?;
    Some(text.trim().to_string()).filter(|t| !t.is_empty())
}

fn first_line(path: &Path) -> Option<String> {
    let text = std::fs::read_to_string(path).ok()?;
    text.lines().next().map(str::to_string)
}

/// The folder's entries whose name starts with `prefix`, in their names' order.
fn entries(folder: &Path, prefix: &str) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = std::fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().starts_with(prefix))
        .map(|e| e.path())
        .collect();
    found.sort();
    found
}

/// Under `name`, or `name#2` and on where the kernel names two alike.
fn insert<T>(map: &mut BTreeMap<String, T>, name: String, value: T) {
    let mut key = name.clone();
    let mut n = 1;
    while map.contains_key(&key) {
        n += 1;
        key = format!("{name}#{n}");
    }
    map.insert(key, value);
}

fn mem_available_kb(root: &Path) -> Option<u64> {
    let text = std::fs::read_to_string(root.join("proc/meminfo")).ok()?;
    let value = text.lines().find_map(|l| l.strip_prefix("MemAvailable:"))?;
    value.split_whitespace().next()?.parse().ok()
}

fn lease(places: &Places, up_s: u64) -> Option<Lease> {
    let read = match up::declaration(places) {
        Ok(None) => return None,
        Ok(Some(phone)) => up::deadline(places, &phone),
        Err(e) => Err(e),
    };
    Some(match read {
        Ok(deadline) => Lease::LeftS(signed(deadline) - signed(up_s)),
        Err(why) => Lease::Unread(why),
    })
}

fn signed(seconds: u64) -> i64 {
    i64::try_from(seconds).unwrap_or(i64::MAX)
}

fn thermal(root: &Path) -> BTreeMap<String, String> {
    let mut zones = BTreeMap::new();
    for zone in entries(&root.join("sys/class/thermal"), "thermal_zone") {
        if let (Some(kind), Some(temp)) = (attribute(&zone, "type"), attribute(&zone, "temp")) {
            insert(&mut zones, kind, temp);
        }
    }
    zones
}

fn iio(root: &Path) -> BTreeMap<String, Channel> {
    let mut channels = BTreeMap::new();
    for device in entries(&root.join("sys/bus/iio/devices"), "iio:device") {
        let Some(name) = attribute(&device, "name") else {
            continue;
        };
        for prefix in temperature_channels(&device) {
            let of = |suffix: &str| attribute(&device, &format!("{prefix}_{suffix}"));
            let label = of("label").unwrap_or_else(|| prefix.trim_start_matches("in_").to_string());
            let channel = Channel {
                input: of("input"),
                raw: of("raw"),
                offset: of("offset").or_else(|| attribute(&device, "in_temp_offset")),
                scale: of("scale").or_else(|| attribute(&device, "in_temp_scale")),
            };
            insert(&mut channels, format!("{name}/{label}"), channel);
        }
    }
    channels
}

/// `in_temp`, `in_temp1`, `in_temp_ambient`...: the names a device's temperature channels go by.
fn temperature_channels(device: &Path) -> BTreeSet<String> {
    entries(device, "in_temp")
        .iter()
        .filter_map(|file| {
            let file = file.file_name()?.to_str()?;
            file.strip_suffix("_input")
                .or_else(|| file.strip_suffix("_raw"))
                .map(str::to_string)
        })
        .collect()
}

fn power_supplies(root: &Path) -> BTreeMap<String, Supply> {
    entries(&root.join("sys/class/power_supply"), "")
        .iter()
        .filter(|supply| attribute(supply, "scope").as_deref() != Some("Device"))
        .filter_map(|supply| {
            let of = |name: &str| attribute(supply, name);
            let name = supply.file_name()?.to_string_lossy().into_owned();
            let said = Supply {
                kind: of("type"),
                online: of("online"),
                status: of("status"),
                capacity: of("capacity"),
                temp: of("temp"),
                voltage_now: of("voltage_now"),
                current_now: of("current_now"),
            };
            Some((name, said))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_sample_has_the_committed_schema() {
        schema_from_types::hold::<super::Sample>("schema/day-sample.schema.json");
    }

    #[test]
    fn a_sample_names_its_schema_at_this_release() {
        assert_eq!(
            super::SCHEMA,
            schema_from_types::raw_url(
                "linux-phone-oco/lab-tools",
                &format!("lpoco-health-v{}", env!("CARGO_PKG_VERSION")),
                "health/schema/day-sample.schema.json",
            )
        );
    }
}
