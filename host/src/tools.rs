//! The host's tools at their pins: each tool of lab.toml worked out as a plan, and the devices whose pin the lab's does not meet.

use crate::declaration::{Device, Lab, ToolPin};
use crate::family::{FAMILY, OLD_NAMES};
use crate::plan::{pin_matches, ArchiveHash, Step, ToolPlan, NOT_KNOWN};
use crate::release_assets::family_plan;

/// `release_base`: where a tag's release assets are (None when this host fits no asset, so cargo builds). `found` is the version a program reports, `stamp` the rev a script tool's install recorded, `on_path` whether a program is on PATH.
pub fn tools_for(
    lab: &Lab,
    home: &str,
    found: &dyn Fn(&str) -> Option<String>,
    stamp: &dyn Fn(&str) -> Option<String>,
    on_path: &dyn Fn(&str) -> bool,
    release_base: Option<&str>,
    github: &str,
) -> Vec<ToolPlan> {
    let mut plans = Vec::new();
    for (name, pin) in &lab.tools {
        match pin {
            ToolPin::Version(v) if name == "lpoco" => {
                for p in FAMILY {
                    plans.push(family_plan(p, v, home, found, release_base));
                }
                for (old, from) in OLD_NAMES {
                    plans.push(ToolPlan {
                        name: (*old).to_string(),
                        pinned: v.clone(),
                        found: found(old),
                        steps: vec![],
                        installed_by: Some((*from).to_string()),
                        by_rev: false,
                        on_path: false,
                    });
                }
            }
            ToolPin::Version(_) => plans.push(ToolPlan {
                name: name.clone(),
                pinned: NOT_KNOWN.to_string(),
                found: found(name),
                steps: vec![],
                installed_by: None,
                by_rev: false,
                on_path: false,
            }),
            ToolPin::Script {
                git,
                path,
                rev,
                version: _,
            } => {
                let dir = format!("{home}/.cache/lpoco-host/src-{name}");
                plans.push(ToolPlan {
                    name: name.clone(),
                    pinned: rev.clone(),
                    installed_by: None,
                    by_rev: true,
                    on_path: on_path(name),
                    found: if on_path(name) { stamp(name) } else { None },
                    steps: vec![
                        Step::Run(
                            ["git", "clone", "--quiet", git, &dir]
                                .map(String::from)
                                .to_vec(),
                        ),
                        Step::Run(
                            ["git", "-C", &dir, "checkout", "--quiet", rev]
                                .map(String::from)
                                .to_vec(),
                        ),
                        Step::Copy {
                            from: format!("{dir}/{path}"),
                            to: format!("{home}/.local/bin/{name}"),
                        },
                        Step::Stamp {
                            to: stamp_path(home, name),
                            rev: rev.clone(),
                        },
                    ],
                });
            }
            ToolPin::Release {
                repository,
                tag,
                asset,
                checksums,
                sha256,
                member,
                ..
            } => {
                let base = format!(
                    "{}/{repository}/releases/download/{tag}",
                    github.trim_end_matches('/')
                );
                let url = format!("{base}/{asset}");
                let to = format!("{home}/.local/bin/{name}");
                let fetch_step = match (checksums, sha256, member) {
                    (Some(sums), _, Some(member)) => Step::ReleaseArchive {
                        hash: ArchiveHash::SumsFile(format!("{base}/{sums}")),
                        url,
                        member: member.clone(),
                        to,
                    },
                    (None, Some(sha), Some(member)) => Step::ReleaseArchive {
                        hash: ArchiveHash::Pinned(sha.clone()),
                        url,
                        member: member.clone(),
                        to,
                    },
                    _ => Step::Release {
                        sha_url: format!("{url}.sha256"),
                        url,
                        to,
                        also: vec![],
                        fallback: vec![],
                    },
                };
                plans.push(ToolPlan {
                    name: name.clone(),
                    pinned: tag.clone(),
                    installed_by: None,
                    by_rev: true,
                    on_path: on_path(name),
                    found: if on_path(name) { stamp(name) } else { None },
                    steps: vec![
                        fetch_step,
                        Step::Stamp {
                            to: stamp_path(home, name),
                            rev: tag.clone(),
                        },
                    ],
                });
            }
        }
    }
    plans
}

/// Devices whose `[tools] lpoco` pin the lab's does not meet: nothing is prepared for them.
pub fn pin_misses<'a>(lab: &Lab, devices: &'a [Device]) -> Vec<(&'a Device, String)> {
    let Some(ToolPin::Version(have)) = lab.tools.get("lpoco") else {
        return vec![];
    };
    devices
        .iter()
        .filter_map(|d| match &d.lpoco_pin {
            Some(p) if !pin_matches(p, have) => Some((
                d,
                format!("{} pins lpoco {p}, the lab has {have}", d.path.display()),
            )),
            _ => None,
        })
        .collect()
}

/// Where a script tool's install records its rev.
pub fn stamp_path(home: &str, name: &str) -> String {
    format!("{home}/.local/share/lpoco-host/rev-{name}")
}
