//! The seam between the two sides of the crate: what makes a device's image files names nothing that writes them to
//! a device or starts it. Each file of src/ is on one of three sides, listed here once; a making-side file that names
//! anything but the making side fails, and so does a file on no side, so a new module has to be placed. The source is
//! read as text, comments included: a doc link into the other side breaks with a split as a `use` does.

use std::fs;
use std::path::{Path, PathBuf};

/// The modules that write to a device, start it, or say how that is to be done.
const DEVICE_SIDE: &[&str] = &[
    "device",
    "install",
    "install_tables",
    "lease",
    "log",
    "plan",
    "slot",
    "slot_start",
];

/// The modules that make a device's image files: they name none of the device side's.
const MAKING_SIDE: &[&str] = &[
    "after_scripts",
    "android_bootimg",
    "apk",
    "avb",
    "boot",
    "compose",
    "composition",
    "deb",
    "declaration",
    "digest",
    "distro",
    "fdt",
    "image_set",
    "init",
    "initsys",
    "kept",
    "layer",
    "mechanism",
    "namespace",
    "netsys",
    "nfpm",
    "pack",
    "package_file",
    "part",
    "pinned",
    "pkgformat",
    "previous_form",
    "ramdisk",
    "relations",
    "root_links",
    "root_tree",
    "rootfs",
    "tree",
    "verify",
];

/// The tops, which join the two sides and may name both.
const TOPS: &[&str] = &["cli", "lib", "main", "schema"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Side {
    Device,
    Making,
    Top,
}

/// The one side a module is on; none for a module no list names, or more than one does.
fn side(module: &str) -> Option<Side> {
    let mut on = [
        (DEVICE_SIDE, Side::Device),
        (MAKING_SIDE, Side::Making),
        (TOPS, Side::Top),
    ]
    .into_iter()
    .filter(|(list, _)| list.contains(&module))
    .map(|(_, side)| side);
    on.next().filter(|_| on.next().is_none())
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

fn word(text: &str) -> &str {
    &text[..text.find(|c| !is_word(c)).unwrap_or(text.len())]
}

/// The first word of each entry of the `{...}` group that opens `text`, with where it stands: the modules a
/// `crate::{a, b::{c, d}}` names are `a` and `b`. A `*` entry is a word of its own.
fn heads(text: &str) -> Vec<(usize, &str)> {
    let (mut depth, mut head, mut found) = (0, true, Vec::new());
    let mut at = 0;
    while let Some(c) = text[at..].chars().next() {
        let rest = &text[at..];
        if rest.starts_with("//") {
            at += rest.find('\n').unwrap_or(rest.len());
            continue;
        }
        match c {
            '{' => depth += 1,
            '}' => depth -= 1,
            ',' if depth == 1 => head = true,
            _ if depth == 1 && head && (is_word(c) || c == '*') => {
                let name = if c == '*' { "*" } else { word(rest) };
                found.push((at, name));
                head = false;
                at += name.len();
                continue;
            }
            _ => {}
        }
        if depth == 0 {
            break;
        }
        at += c.len_utf8();
    }
    found
}

/// What of `text` a making-side file may not name, by line. Through `crate::` and `osfact::` it may name the making
/// side's modules and nothing else: a device-side module, a top, an item lib.rs hands out and `*` are all found.
/// `super::` is also how a module's own tests reach it, so there only a module of another side is found. The crate
/// under another name would hide every use after it, and is found itself.
fn off_the_making_side(text: &str) -> Vec<(usize, &str)> {
    let mut found = Vec::new();
    for prefix in ["crate::", "osfact::", "super::"] {
        let off = |name: &str| match side(name) {
            Some(side) => side != Side::Making,
            None => prefix != "super::",
        };
        for (at, _) in text.match_indices(prefix) {
            if text[..at].chars().next_back().is_some_and(is_word) {
                continue;
            }
            let rest = text[at + prefix.len()..].trim_start();
            let start = text.len() - rest.len();
            let names = if rest.starts_with('{') {
                heads(rest)
            } else if rest.starts_with('*') {
                vec![(0, "*")]
            } else {
                vec![(0, word(rest))]
            };
            // a glob of `super` from the file's own level is the whole crate; inside a module it is the file's items
            let of_the_crate = text[..at]
                .rsplit('\n')
                .next()
                .is_some_and(|line| !line.starts_with(' ') && line.ends_with("use "));
            found.extend(
                names
                    .into_iter()
                    .filter(|(_, name)| off(name) || (*name == "*" && of_the_crate))
                    .map(|(i, name)| (start + i, name)),
            );
        }
    }
    for renamed in ["crate as ", "crate self as "] {
        found.extend(text.match_indices(renamed).map(|(at, _)| (at, "crate")));
    }
    found.sort_unstable();
    found
        .into_iter()
        .map(|(at, name)| (text[..at].matches('\n').count() + 1, name))
        .collect()
}

fn src() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("src")
}

fn sources(dir: &Path, out: &mut Vec<PathBuf>) {
    for e in fs::read_dir(dir).expect("src readable") {
        let p = e.expect("entry").path();
        if p.is_dir() {
            sources(&p, out);
        } else if p.extension().is_some_and(|x| x == "rs") {
            out.push(p);
        }
    }
}

/// Each source file with the module of the crate it is of (a folder's files are the folder's module).
fn modules() -> Vec<(String, PathBuf)> {
    let mut files = Vec::new();
    sources(&src(), &mut files);
    files.sort();
    files
        .into_iter()
        .map(|file| {
            let under = file.strip_prefix(src()).expect("under src");
            let first = under.iter().next().expect("a name");
            let module = Path::new(first).file_stem().expect("a stem");
            (module.to_string_lossy().into_owned(), file)
        })
        .collect()
}

#[test]
fn the_making_side_names_only_itself() {
    let mut hits = Vec::new();
    for (module, file) in modules() {
        if side(&module) != Some(Side::Making) {
            continue;
        }
        let text = fs::read_to_string(&file).expect("read");
        for (line, name) in off_the_making_side(&text) {
            hits.push(format!("{}:{line}: {name}", file.display()));
        }
    }
    assert!(
        hits.is_empty(),
        "making-side modules that name what is not on the making side:\n{}",
        hits.join("\n")
    );
}

#[test]
fn every_source_file_is_on_one_side_and_every_listed_module_is_a_file() {
    let modules = modules();
    let unplaced: Vec<_> = modules
        .iter()
        .filter(|(module, _)| side(module).is_none())
        .map(|(_, file)| file.display().to_string())
        .collect();
    assert!(
        unplaced.is_empty(),
        "place each on one side in tests/maker_knows_no_device.rs: {unplaced:?}"
    );
    let gone: Vec<_> = [DEVICE_SIDE, MAKING_SIDE, TOPS]
        .concat()
        .into_iter()
        .filter(|listed| modules.iter().all(|(module, _)| module != listed))
        .collect();
    assert!(gone.is_empty(), "listed and no file of src/: {gone:?}");
}

#[test]
fn each_way_of_naming_another_side_is_found_with_its_line() {
    for (text, want) in [
        ("use crate::install::Plan;", vec![(1, "install")]),
        ("let x = crate::slot_start::check(i)?;", vec![(1, "slot_start")]),
        ("use crate::{boot, install};", vec![(1, "install")]),
        (
            "use crate::{\n    boot::{self, Boot},\n    // the plan's\n    install::{\n        Plan, Step,\n    },\n    lease,\n};",
            vec![(4, "install"), (7, "lease")],
        ),
        ("use super::slot::Slot;", vec![(1, "slot")]),
        ("use super::super::log::Logged;", vec![(1, "log")]),
        ("use super::{device, tree};", vec![(1, "device")]),
        ("\nosfact::plan::plan_text(t, p)", vec![(2, "plan")]),
        ("/// See [`crate::install_tables::check`].", vec![(1, "install_tables")]),
        // a top joins the sides, so naming one reaches the device side through it
        ("let s = crate::schema::of(kind);", vec![(1, "schema")]),
        // lib.rs can hand out a device-side item under a name of its own
        ("let p = crate::read_plan(text)?;", vec![(1, "read_plan")]),
        // the whole crate in reach: by glob, or under another name
        ("use crate::*;", vec![(1, "*")]),
        ("\nuse super::*;", vec![(2, "*")]),
        ("pub(crate) use super::*;", vec![(1, "*")]),
        ("use crate as c;", vec![(1, "crate")]),
        ("use crate::{self as me, boot};", vec![(1, "self")]),
        ("extern crate self as me;", vec![(1, "crate")]),
    ] {
        assert_eq!(off_the_making_side(text), want, "{text}");
    }
}

#[test]
fn what_stays_on_the_making_side_is_not_found() {
    for text in [
        "use crate::declaration::Declaration;",
        "use crate::{boot, distro::{self, Profile}, pack::Packed};",
        // `install` inside another module's group is that module's own item
        "use crate::rootfs::{install, Request};",
        "use mycrate::install;",
        // a module's own tests take the module's items
        "mod tests {\n    use super::*;\n    use super::helper;\n}",
        "// the install plan of the device (install.toml), made by `plan`",
    ] {
        assert_eq!(off_the_making_side(text), Vec::new(), "{text}");
    }
}

#[test]
fn a_module_no_list_names_is_on_no_side() {
    assert_eq!(side("pack"), Some(Side::Making));
    assert_eq!(side("plan"), Some(Side::Device));
    assert_eq!(side("main"), Some(Side::Top));
    assert_eq!(side("a_new_module"), None);
}
