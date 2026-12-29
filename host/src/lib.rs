//! What the lab host needs, worked out from declarations and changed only by `prepare now`.
//! Two declarations: the lab's own (`lab.toml`: its devices, its root prefix, its tools at pins) and each
//! device's `[host]` table in its `device.toml` (decision 2026-11-17-lpoco-host).
//!
//! One module a job; every name is re-exported here, so `lpoco_host::NAME` is the path of each.

pub mod check_answer;
pub mod clones;
pub mod follow;
pub mod lock;
pub mod package;
pub mod pacman;
pub mod releases;
pub mod root_step;
pub mod share;
pub mod ssh_tries;
pub mod timer;
pub mod watch_status;

mod declaration;
mod family;
mod files;
mod gadgets;
mod groups;
mod links;
mod needs;
mod pieces;
mod plan;
mod release_assets;
#[cfg(test)]
mod test_support;
mod tools;
mod udev;
mod watchers;

pub use declaration::{
    expand_home, find_devices, one_per_codename, parse_device, parse_lab, read_device, safe_word,
    valid_cidr, Access, Clones, Device, Devices, Follow, Gadget, HostTable, Lab, Piece, Releases,
    ToolPin, DEFAULT_DEVICES, DEFAULT_ROOT,
};
pub use family::{family_tag, is_member_name, stray_programs, FAMILY, FAMILY_URL, OLD_NAMES};
pub use files::{FileChange, Seen};
pub use gadgets::{gadgets_seen, undeclared_gadgets, undeclared_line, SeenGadget};
pub use groups::{group_has_member, primary_group};
pub use links::{net_links, Link, LinkManager, NETWORKD_DIR, NM_DIR, OLD_NETWORKD_DIR, OLD_NM_DIR};
pub use needs::{
    commands_of, modules_of, modules_text, targets_of, MODULES_FILE, OLD_MODULES_FILE,
};
pub use pieces::{blob_id, stale_lines, stale_pieces, Stale};
pub use plan::{pin_matches, ArchiveHash, Step, ToolPlan, NOT_KNOWN};
pub use release_assets::{asset_fits, family_plan, ASSET_TARGET};
pub use tools::{pin_misses, stamp_path, tools_for};
pub use udev::{foreign_rules, left_rules, rules_text, KEPT_RULE, PACKAGED_UDEV_DIR, UDEV_DIR};
pub use watchers::{
    unasked_watchers, watch_instances, watch_plan, watch_unit_text, WATCH_TOOL, WATCH_UNIT,
};
