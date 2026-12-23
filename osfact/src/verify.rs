//! A built root checked against its composition (docs decision 2026-12-02-system-relations-are-osfact-s-typed-model,
//! point 2): what `osfact verify --root DIR|TARBALL` prints. Each thing the composition says the root holds is asked
//! of the root in the shape its owner keeps it - a package of the format's own database (`pkgformat`), a service of
//! the init's own wiring (`initsys`), a file by its path and text, the distribution by the root's os-release - and
//! answered with one line of the health contract, `pass|fail TEST COMPONENT detail`.
//!
//! What it does not say: that the root boots, that a service starts, a file's owner or the rest of its mode beyond
//! whether it can be run (a tar unpacked by the host's user keeps neither), or anything of a file no composition names
//! (a user a package script makes, the init's
//! own program). The distribution's name is taken for its os-release `ID`: the two are one word for every distribution
//! osfact builds today.

use crate::compose::Service;
use crate::composition::{Composed, File};
use crate::initsys::{self, InitSystem};
use crate::pinned::{self, FromFile, PACKAGES_PATH};
use crate::pkgformat;
use crate::root_tree::RootTree;
use std::collections::BTreeSet;
use std::fmt;
use std::os::unix::fs::PermissionsExt;

/// The test each kind of line belongs to (the health contract's TEST).
pub const TEST_OS_RELEASE: &str = "root-os-release";
pub const TEST_PACKAGE: &str = "root-package";
pub const TEST_PACKAGE_FILE: &str = "root-package-file";
pub const TEST_SERVICE: &str = "root-service";
pub const TEST_SERVICE_OFF: &str = "root-service-off";
pub const TEST_FILE: &str = "root-file";

/// Where a root says which distribution it is, in the order os-release(5) reads them.
const OS_RELEASE: &[&str] = &["etc/os-release", "usr/lib/os-release"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Pass,
    Fail,
}

/// One answer: a line of the health contract.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    pub outcome: Outcome,
    pub test: &'static str,
    /// What was asked about: a package, a service, a file's path, the distribution.
    pub component: String,
    pub detail: String,
}

impl fmt::Display for Line {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let outcome = match self.outcome {
            Outcome::Pass => "pass",
            Outcome::Fail => "fail",
        };
        write!(
            f,
            "{outcome} {} {} {}",
            self.test, self.component, self.detail
        )
    }
}

fn line(test: &'static str, component: &str, found: Result<String, String>) -> Line {
    let (outcome, detail) = match found {
        Ok(detail) => (Outcome::Pass, detail),
        Err(detail) => (Outcome::Fail, detail),
    };
    Line {
        outcome,
        test,
        component: component.to_string(),
        detail,
    }
}

/// Every answer of ROOT to COMPOSED, in the composition's order: the distribution, each package, each package of a
/// file of the lab, each service on and off, each file. An error is a composition osfact cannot ask a root about (a format or an init it has no adapter for).
pub fn root(composed: &Composed, root: &RootTree) -> Result<Vec<Line>, String> {
    let format = pkgformat::for_format(&composed.distribution.format)?;
    let init = initsys::for_init(&composed.distribution.init)?;
    let mut lines = vec![os_release(&composed.distribution.name, root)];
    lines.extend(packages(&composed.packages, format.as_ref(), root));
    lines.extend(package_files(&composed.package_files, root));
    lines.extend(services(&composed.services, init.as_ref(), root));
    lines.extend(services_off(&composed.services_off, init.as_ref(), root));
    lines.extend(composed.files.iter().map(|f| file(f, root)));
    Ok(lines)
}

/// How many of the lines failed.
pub fn failed(lines: &[Line]) -> usize {
    lines.iter().filter(|l| l.outcome == Outcome::Fail).count()
}

/// The root's os-release names the distribution: its `ID=` is the distribution's name.
fn os_release(distribution: &str, root: &RootTree) -> Line {
    let found = OS_RELEASE
        .iter()
        .find_map(|path| Some((path, root.read(path).ok()?)))
        .ok_or_else(|| format!("the root has no {}", OS_RELEASE.join(" or ")))
        .and_then(|(path, text)| match os_release_id(&text) {
            Some(id) if id == distribution => Ok(format!("ID={id} in {path}")),
            Some(id) => Err(format!("{path} says ID={id}")),
            None => Err(format!("{path} has no ID= line")),
        });
    line(TEST_OS_RELEASE, distribution, found)
}

/// The value of an os-release text's `ID=`, its quotes taken off (os-release(5): a shell-compatible assignment).
fn os_release_id(text: &str) -> Option<&str> {
    let value = text.lines().find_map(|l| l.strip_prefix("ID="))?;
    Some(value.trim().trim_matches(|c| c == '"' || c == '\''))
}

/// Each package of the composition is in the format's database of the root. A root whose database cannot be read
/// fails every package, naming the database.
fn packages(
    wanted: &[String],
    format: &dyn pkgformat::PackageFormat,
    root: &RootTree,
) -> Vec<Line> {
    let database = format.database();
    let installed: Result<BTreeSet<String>, String> =
        root.read(database).and_then(|text| format.installed(&text));
    wanted
        .iter()
        .map(|name| {
            let found = match &installed {
                Err(e) => Err(e.clone()),
                Ok(names) if names.contains(name) => Ok(format!("installed, by {database}")),
                Ok(_) => Err(format!("not installed, by {database}")),
            };
            line(TEST_PACKAGE, name, found)
        })
        .collect()
}

/// Each package the composition takes from a file of the lab is said so in the root's packages file, with that file's
/// sum and the same word on passing it on.
fn package_files(wanted: &[FromFile], root: &RootTree) -> Vec<Line> {
    let said = root
        .read(PACKAGES_PATH)
        .and_then(|text| pinned::from_files(&text));
    let word = |may: bool| if may { "may" } else { "may not" };
    wanted
        .iter()
        .map(|file| {
            let found = match &said {
                Err(e) => Err(format!("{PACKAGES_PATH}: {e}")),
                Ok(said) => match said.iter().find(|s| s.name == file.name) {
                    None => Err(format!("{PACKAGES_PATH} names no file for it")),
                    Some(s) if s.sha256 != file.sha256 => Err(format!(
                        "installed from the file with sha256 {}, by {PACKAGES_PATH}",
                        s.sha256.as_str()
                    )),
                    Some(s) if s.may_be_passed_on != file.may_be_passed_on => Err(format!(
                        "{PACKAGES_PATH} says it {} be passed on",
                        word(s.may_be_passed_on)
                    )),
                    Some(_) => Ok(format!("from the file, by {PACKAGES_PATH}")),
                },
            };
            line(TEST_PACKAGE_FILE, file.name.as_str(), found)
        })
        .collect()
}

/// Each service of the composition is switched on in the root, in the init's own shape.
fn services(wanted: &[Service], init: &dyn InitSystem, root: &RootTree) -> Vec<Line> {
    wanted
        .iter()
        .map(|s| line(TEST_SERVICE, &s.name, init.switched_on(root, &s.wiring)))
        .collect()
}

/// Each service the composition keeps off is in the root and cannot start, in the init's own shape.
fn services_off(kept: &[String], init: &dyn InitSystem, root: &RootTree) -> Vec<Line> {
    kept.iter()
        .map(|s| line(TEST_SERVICE_OFF, s, init.kept_off(root, s)))
        .collect()
}

/// A file of the composition is in the root with the text the composition gives it, and can be run only where the
/// composition's mode says so: a hook a part put out of use by its mode is not in use again.
fn file(wanted: &File, root: &RootTree) -> Line {
    let found = match root.read(&wanted.path) {
        Err(_) if root.find(&wanted.path).is_none() => Err("not in the root".into()),
        Err(e) => Err(e),
        Ok(text) if text != wanted.content => {
            Err("in the root, its text not the composition's".into())
        }
        Ok(_) => {
            runs_as_wanted(wanted, root).map(|()| "in the root, its text the composition's".into())
        }
    };
    line(TEST_FILE, &wanted.path, found)
}

/// Whether anyone may run a file is the part of its mode that a tar unpacked by the host's user keeps under the usual umasks
/// (022, 077).
fn runs_as_wanted(wanted: &File, root: &RootTree) -> Result<(), String> {
    let refused = |e: String| format!("{}: {e}", wanted.path);
    let mode = u32::from_str_radix(&wanted.mode, 8)
        .map_err(|e| refused(format!("mode {:?}: {e}", wanted.mode)))?;
    let at = root
        .find(&wanted.path)
        .ok_or_else(|| "not in the root".to_string())?;
    let there = std::fs::metadata(at)
        .map_err(|e| refused(e.to_string()))?
        .permissions()
        .mode();
    let runs = |mode: u32| mode & 0o111 != 0;
    match (runs(there), runs(mode)) {
        (true, false) => Err(format!(
            "in the root and can be run (mode {:o}), the composition's cannot ({})",
            there & 0o7777,
            wanted.mode
        )),
        (false, true) => Err(format!(
            "in the root and cannot be run (mode {:o}), the composition's can ({})",
            there & 0o7777,
            wanted.mode
        )),
        _ => Ok(()),
    }
}
