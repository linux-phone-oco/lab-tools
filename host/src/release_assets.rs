//! The release assets of the family's programs: the file a release attaches, whether this host fits one, and the steps that install it.

use crate::family::{family_tag, FAMILY_URL, OLD_NAMES};
use crate::plan::{Step, ToolPlan};

/// The file a release attaches for a program: `NAME-x86_64-unknown-linux-gnu`, with `.sha256` beside it.
pub const ASSET_TARGET: &str = "x86_64-unknown-linux-gnu";

/// One program of the family at release `version`: its asset, else cargo from its tag.
pub fn family_plan(
    p: &str,
    v: &str,
    home: &str,
    found: &dyn Fn(&str) -> Option<String>,
    release_base: Option<&str>,
) -> ToolPlan {
    let build = [
        "cargo",
        "install",
        "--locked",
        "--git",
        FAMILY_URL,
        "--tag",
        &family_tag(p, v),
        p,
        "--root",
        &format!("{home}/.local"),
        "--force",
    ]
    .map(String::from)
    .to_vec();
    ToolPlan {
        name: p.to_string(),
        pinned: v.to_string(),
        found: found(p),
        installed_by: None,
        by_rev: false,
        on_path: false,
        steps: release_steps(home, p, v, release_base, build),
    }
}

/// Whether a release has an asset for this host at all: the family's assets are x86_64 Linux only.
pub fn asset_fits(os: &str, arch: &str) -> bool {
    os == "linux" && arch == "x86_64" && cfg!(target_env = "gnu")
}

/// The steps that install a family program at a version: its release asset checked against its hash, cargo when
/// there is none (`build` is the cargo command), or cargo alone when this host fits no asset.
fn release_steps(
    home: &str,
    program: &str,
    version: &str,
    release_base: Option<&str>,
    build: Vec<String>,
) -> Vec<Step> {
    let Some(base) = release_base else {
        return vec![Step::Run(build)];
    };
    let url = format!(
        "{}/{}/{program}-{ASSET_TARGET}",
        base.trim_end_matches('/'),
        family_tag(program, version)
    );
    let also = OLD_NAMES
        .iter()
        .filter(|(_, from)| *from == program)
        .map(|(old, _)| format!("{home}/.local/bin/{old}"))
        .collect();
    vec![Step::Release {
        sha_url: format!("{url}.sha256"),
        url,
        to: format!("{home}/.local/bin/{program}"),
        also,
        fallback: build,
    }]
}
