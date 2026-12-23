//! The sides of the image pipeline and what one may not need of another, as plain data: sides-are-said-first
//! (grenudi/one-overview). The checking is main.rs; a change of the cut is a change here.

/// Each side by name, with the crates of this workspace that are on it. A side here is whole crates.
pub const SIDES: &[(&str, &[&str])] = &[
    ("maker", &["osfact"]),
    ("contract", &["image-set"]),
    ("device", &["image-install"]),
];

/// (side, side it may not need): no crate of the first has a crate of the second in its tree - normal, build or dev.
pub const NEVER_NEEDS: &[(&str, &str)] = &[
    ("maker", "device"),
    ("device", "maker"),
    ("contract", "maker"),
    ("contract", "device"),
];

/// The ties that still cross a forbidden direction, as (crate, crate it needs). The list may only shrink: one that no
/// longer crosses fails the check until it is taken off.
pub const KNOWN: &[(&str, &str)] = &[];
