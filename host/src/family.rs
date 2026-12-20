//! The programs of the lpoco family: their names, their tags, and the leftovers an older install left beside them.

pub const FAMILY_URL: &str = "https://github.com/linux-phone-oco/lab-tools";
/// The programs of the lpoco family a lab host carries; each is released under its own tag.
pub const FAMILY: &[&str] = &[
    "lpoco",
    "lpoco-lab",
    "lpoco-bringup",
    "lpoco-health",
    "lpoco-host",
    "lpoco-tone",
    "lpoco-layer",
];
/// The old names, second binaries of lpoco-lab and lpoco-tone: no step of their own, but a stale one first on PATH is off the pin.
pub const OLD_NAMES: &[(&str, &str)] = &[("devlab", "lpoco-lab"), ("tone", "lpoco-tone")];

/// The programs in the install prefix named like the family (`lpoco...`) that neither the family nor a lab.toml pin
/// holds: leftovers of an older install (`lpoco-attended` 0.45.4 on 2026-11-26), sorted.
pub fn stray_programs(in_prefix: &[String], pinned: &[String]) -> Vec<String> {
    let mut v: Vec<String> = in_prefix
        .iter()
        .filter(|n| is_member_name(n))
        .filter(|n| !FAMILY.contains(&n.as_str()) && !pinned.contains(n))
        .cloned()
        .collect();
    v.sort();
    v.dedup();
    v
}

/// Whether `name` can be a family program's name: `lpoco`, then letters, digits and hyphens (it becomes a file name
/// in ~/.local/bin and a tag, so nothing else is taken from a host's answer).
pub fn is_member_name(name: &str) -> bool {
    name.starts_with("lpoco")
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// The git tag a family program is released under: `lpoco` as `lpoco-vX`, the others as `NAME-vX`.
pub fn family_tag(program: &str, version: &str) -> String {
    format!("{program}-v{version}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_member_name_is_lpoco_then_letters_digits_and_hyphens_only() {
        for good in ["lpoco", "lpoco-layer", "lpoco-ffs-acm", "lpoco2-x"] {
            assert!(is_member_name(good), "{good}");
        }
        for bad in [
            "",
            "tone",
            "lpoco/x",
            "lpoco-x/../../evil",
            "lpoco x",
            "lpoco-X",
            "lpoco.x",
            "lpoco\nx",
        ] {
            assert!(!is_member_name(bad), "{bad:?}");
        }
    }

    #[test]
    fn a_stray_is_family_named_unpinned_unlisted_sorted_and_once() {
        let s = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        let found = s(&[
            "lpoco-z",
            "lpoco-attended",
            "lpoco-lab",
            "lpoco-pinned",
            "land",
            "lpoco-z",
            "lpoco-a.new",
        ]);
        assert_eq!(
            stray_programs(&found, &s(&["lpoco-pinned"])),
            s(&["lpoco-attended", "lpoco-z"])
        );
    }
}
