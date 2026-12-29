//! The host's package kind that is built: a pacman package, and what pacman says of the installed one. Another
//! kind would stand beside this module and take the same [`Package`].
//!
//! The file is written here, not by `makepkg`: a package is a tar of the files with a `.PKGINFO` (the `key = value`
//! lines `makepkg`'s `write_pkginfo` writes), a `.MTREE` (the gzipped mtree of every file, which `pacman -Qkk`
//! checks against) and, when it has one, an `.INSTALL` scriptlet (PKGBUILD(5), "INSTALL/UPGRADE/REMOVE
//! SCRIPTING"). So it needs no root, no build folder and no program the host may lack, and the same declarations make
//! the same bytes.

use crate::links::LinkManager;
use crate::package::{Package, Version, PUBLIC_PACKAGE, VALUES_PACKAGE};
use flate2::{write::GzEncoder, Compression};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::io::Write;

/// The time every entry carries: fixed, so that the same declarations make the same bytes (2000-01-01 UTC).
const MTIME: u64 = 946_684_800;

/// What pacman's own hooks do not do for the package's files: udev, systemd and the modules have theirs, the network
/// manager has none, so the one whose profiles the package holds is told to read them again. None: it holds none.
fn scriptlet(package: &Package) -> Option<String> {
    let manager = [LinkManager::NetworkManager, LinkManager::Networkd]
        .into_iter()
        .find(|m| package.files.iter().any(|f| m.reads(&f.path)))?;
    let reload = manager.reload().join(" ");
    Some(
        ["post_install", "post_upgrade", "post_remove"]
            .map(|at| format!("{at}() {{ {reload}; }}\n"))
            .concat(),
    )
}

/// The name `makepkg` gives such a package's file.
pub fn file_name(version: &Version) -> String {
    format!("{VALUES_PACKAGE}-{version}-any.pkg.tar.gz")
}

/// The version of a values package file of that name; None for any other name.
pub fn written(file_name: &str) -> Option<Version> {
    let version = file_name
        .strip_prefix(VALUES_PACKAGE)?
        .strip_prefix('-')?
        .strip_suffix("-any.pkg.tar.gz")?;
    Version::parse(version)
}

/// The `.PKGINFO` of the package. Its build date is the version's: when what it was built from last changed.
fn pkginfo(package: &Package, version: &Version) -> String {
    let size: usize = package.files.iter().map(|f| f.content.len()).sum();
    format!(
        "pkgname = {VALUES_PACKAGE}\npkgbase = {VALUES_PACKAGE}\nxdata = pkgtype=pkg\npkgver = {version}\npkgdesc = lpoco lab host: this lab's udev rules, modules, links and share grant\nurl = https://github.com/linux-phone-oco/lab-tools\nbuilddate = {}\npackager = lpoco host\nsize = {size}\narch = any\nlicense = 0BSD\ndepend = {PUBLIC_PACKAGE}\n",
        version.stamp
    )
}

/// One entry of the archive: a folder has no content.
struct Entry {
    path: String,
    mode: u32,
    content: Option<Vec<u8>>,
}

/// The package's files and every folder above each, each once, in path order.
fn tree(package: &Package) -> Vec<Entry> {
    let mut all: BTreeMap<String, Entry> = BTreeMap::new();
    for f in &package.files {
        let path = f.path.trim_start_matches('/');
        for (at, _) in path.match_indices('/') {
            let folder = path[..=at].to_string();
            all.entry(folder.clone()).or_insert(Entry {
                path: folder,
                mode: 0o755,
                content: None,
            });
        }
        all.insert(
            path.to_string(),
            Entry {
                path: path.to_string(),
                mode: f.mode,
                content: Some(f.content.clone().into_bytes()),
            },
        );
    }
    all.into_values().collect()
}

/// The `.MTREE`, as `makepkg` has `bsdtar` write it (`type,uid,gid,mode,time,size,sha256`), one entry a line.
fn mtree<'a>(entries: impl Iterator<Item = &'a Entry>) -> String {
    let mut text = String::from("#mtree\n/set type=file uid=0 gid=0 mode=644\n");
    for e in entries {
        let mode = if e.mode == 0o644 {
            String::new()
        } else {
            format!(" mode={:o}", e.mode)
        };
        let path = e.path.trim_end_matches('/');
        let rest = match &e.content {
            None => format!("{mode} type=dir"),
            Some(c) => {
                let sum: String = Sha256::digest(c)
                    .iter()
                    .map(|b| format!("{b:02x}"))
                    .collect();
                format!("{mode} size={} sha256digest={sum}", c.len())
            }
        };
        text += &format!("./{path} time={MTIME}.0{rest}\n");
    }
    text
}

fn gzip(bytes: &[u8]) -> std::io::Result<Vec<u8>> {
    let mut z = GzEncoder::new(Vec::new(), Compression::default());
    z.write_all(bytes)?;
    z.finish()
}

fn tar_of<'a>(entries: impl Iterator<Item = &'a Entry>) -> std::io::Result<Vec<u8>> {
    let mut tar = tar::Builder::new(Vec::new());
    for e in entries {
        let mut h = tar::Header::new_gnu();
        h.set_mode(e.mode);
        h.set_uid(0);
        h.set_gid(0);
        h.set_username("root")?;
        h.set_groupname("root")?;
        h.set_mtime(MTIME);
        let content = e.content.as_deref().unwrap_or_default();
        h.set_size(content.len() as u64);
        h.set_entry_type(match e.content {
            Some(_) => tar::EntryType::Regular,
            None => tar::EntryType::Directory,
        });
        tar.append_data(&mut h, &e.path, content)?;
    }
    tar.into_inner()
}

/// The values package file's bytes.
pub fn archive(package: &Package, version: &Version) -> Result<Vec<u8>, String> {
    let file = |path: &str, content: Vec<u8>| Entry {
        path: path.to_string(),
        mode: 0o644,
        content: Some(content),
    };
    let said = |e: std::io::Error| format!("cannot write the package: {e}");
    let info = file(".PKGINFO", pkginfo(package, version).into_bytes());
    let install = scriptlet(package).map(|s| file(".INSTALL", s.into_bytes()));
    let body = tree(package);
    let listed = mtree([&info].into_iter().chain(&install).chain(&body));
    let mtree = file(".MTREE", gzip(listed.as_bytes()).map_err(said)?);
    let tar = tar_of(
        [&info]
            .into_iter()
            .chain(&install)
            .chain([&mtree])
            .chain(&body),
    )
    .map_err(said)?;
    gzip(&tar).map_err(said)
}

/// What the host's pacman says is installed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Installed {
    Version(String),
    Absent,
    /// pacman could not be asked
    NotMeasured(String),
}

/// `pacman -Q PACKAGE`, run with `LC_ALL=C`.
pub fn installed(package: &str, succeeded: bool, stdout: &str, stderr: &str) -> Installed {
    if succeeded {
        return match stdout.split_whitespace().collect::<Vec<_>>().as_slice() {
            [name, version] if *name == package => Installed::Version((*version).to_string()),
            _ => Installed::NotMeasured(format!("pacman answered {:?}", stdout.trim())),
        };
    }
    if stderr.contains("was not found") {
        Installed::Absent
    } else {
        Installed::NotMeasured(stderr.lines().next().unwrap_or("pacman failed").to_string())
    }
}

/// The reason `pacman -Qkk` gives for a file it may not read (one only root reads): its content is not measured.
pub const UNREAD: &str = "failed to calculate SHA256 checksum";

/// A file of the installed package that pacman does not find as it was installed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Altered {
    pub path: String,
    pub reason: String,
}

/// The files `pacman -Qkk PACKAGE` (run with `LC_ALL=C`) warns about, from what it printed on both streams.
pub fn altered(package: &str, output: &str) -> Vec<Altered> {
    let prefix = format!("warning: {package}: ");
    output
        .lines()
        .filter_map(|l| {
            let (path, reason) = l
                .strip_prefix(&prefix)?
                .strip_suffix(')')?
                .rsplit_once(" (")?;
            Some(Altered {
                path: path.to_string(),
                reason: reason.to_string(),
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::package::Packaged;
    use std::io::Read;

    /// Captured from pacman 7.1.0, `LC_ALL=C pacman -Qkk` on a throwaway root and database: of six files of mode
    /// 0644, one as installed, one with other content, one longer, one gone, one 0600 and one closed to the reader.
    /// The root's prefix is cut from the paths.
    #[test]
    fn the_files_pacman_finds_altered_are_read_from_its_warnings() {
        let text = include_str!("../tests/fixtures/pacman-qkk.txt");
        let said: Vec<(String, String)> = altered(PUBLIC_PACKAGE, text)
            .into_iter()
            .map(|a| (a.path, a.reason))
            .collect();
        let want = [
            ("/usr/lib/x/closed", "Permissions mismatch"),
            ("/usr/lib/x/closed", UNREAD),
            ("/usr/lib/x/gone", "No such file or directory"),
            ("/usr/lib/x/mode", "Permissions mismatch"),
            ("/usr/lib/x/size", "Size mismatch"),
            ("/usr/lib/x/size", "SHA256 checksum mismatch"),
            ("/usr/lib/x/sum", "SHA256 checksum mismatch"),
        ];
        assert_eq!(said, want.map(|(p, r)| (p.to_string(), r.to_string())));
    }

    fn package() -> Package {
        let f = |path: &str, mode: u32, content: &str| Packaged {
            path: path.into(),
            mode,
            content: content.into(),
        };
        Package {
            files: vec![
                f(
                    "/usr/lib/NetworkManager/system-connections/phone0.nmconnection",
                    0o600,
                    "[connection]\nid=phone0\n",
                ),
                f(
                    "/usr/lib/udev/rules.d/70-lpoco-one.rules",
                    0o644,
                    "# rules\n",
                ),
            ],
        }
    }

    fn version() -> Version {
        Version {
            stamp: 1_700_000_000,
            sum: "0123456789abcdef".into(),
        }
    }

    /// (path, mode, is a directory, content) of each entry, in order.
    fn entries(bytes: &[u8]) -> Vec<(String, u32, bool, Vec<u8>)> {
        let mut a = tar::Archive::new(flate2::read::GzDecoder::new(bytes));
        a.entries()
            .unwrap()
            .map(|e| {
                let mut e = e.unwrap();
                let h = e.header();
                assert_eq!(
                    (h.uid().unwrap(), h.gid().unwrap()),
                    (0, 0),
                    "root owns every entry"
                );
                let (path, mode, dir) = (
                    e.path().unwrap().to_string_lossy().into_owned(),
                    h.mode().unwrap(),
                    h.entry_type().is_dir(),
                );
                let mut content = Vec::new();
                e.read_to_end(&mut content).unwrap();
                (path, mode, dir, content)
            })
            .collect()
    }

    #[test]
    fn the_archive_holds_the_metadata_the_folders_and_the_files_with_their_modes() {
        let bytes = archive(&package(), &version()).unwrap();
        let got = entries(&bytes);
        let names: Vec<(&str, u32, bool)> = got
            .iter()
            .map(|(p, m, d, _)| (p.as_str(), *m, *d))
            .collect();
        assert_eq!(
            names,
            vec![
                (".PKGINFO", 0o644, false),
                (".INSTALL", 0o644, false),
                (".MTREE", 0o644, false),
                ("usr/", 0o755, true),
                ("usr/lib/", 0o755, true),
                ("usr/lib/NetworkManager/", 0o755, true),
                ("usr/lib/NetworkManager/system-connections/", 0o755, true),
                (
                    "usr/lib/NetworkManager/system-connections/phone0.nmconnection",
                    0o600,
                    false
                ),
                ("usr/lib/udev/", 0o755, true),
                ("usr/lib/udev/rules.d/", 0o755, true),
                ("usr/lib/udev/rules.d/70-lpoco-one.rules", 0o644, false),
            ]
        );
        assert_eq!(
            archive(&package(), &version()).unwrap(),
            bytes,
            "the same bytes again"
        );
    }

    #[test]
    fn the_metadata_names_the_package_and_lists_each_file_as_pacman_checks_it() {
        let p = package();
        let version = version();
        let got = entries(&archive(&p, &version).unwrap());
        let text = |name: &str| {
            let (_, _, _, content) = got.iter().find(|(n, ..)| n == name).unwrap();
            content.clone()
        };
        let info = String::from_utf8(text(".PKGINFO")).unwrap();
        for line in [
            "pkgname = lpoco-lab-host-values",
            "pkgbase = lpoco-lab-host-values",
            "xdata = pkgtype=pkg",
            "pkgver = 1700000000.0123456789abcdef-1",
            "builddate = 1700000000",
            "packager = lpoco host",
            "depend = lpoco-lab-host",
            "arch = any",
            "license = 0BSD",
            "size = 31",
        ] {
            assert!(info.lines().any(|l| l == line), "{line}: {info}");
        }
        let name = file_name(&version);
        assert_eq!(
            name,
            "lpoco-lab-host-values-1700000000.0123456789abcdef-1-any.pkg.tar.gz"
        );
        assert_eq!(written(&name), Some(version));
        for other in [
            "lpoco-lab-host-1-1-any.pkg.tar.gz",
            "lpoco-lab-host-values-0.1-1-any.pkg.tar.zst",
        ] {
            assert_eq!(written(other), None, "{other}");
        }
        assert_eq!(
            String::from_utf8(text(".INSTALL")).unwrap(),
            "post_install() { nmcli connection reload; }\npost_upgrade() { nmcli connection reload; }\npost_remove() { nmcli connection reload; }\n"
        );
        let mut mtree = String::new();
        flate2::read::GzDecoder::new(text(".MTREE").as_slice())
            .read_to_string(&mut mtree)
            .unwrap();
        assert!(
            mtree.starts_with("#mtree\n/set type=file uid=0 gid=0 mode=644\n"),
            "{mtree}"
        );
        // sha256sum of "# rules\n"
        assert!(
            mtree.contains("./usr/lib/udev/rules.d/70-lpoco-one.rules time=946684800.0 size=8 sha256digest=b063d404f1417cfe60efad23a84eb7a9539b123ebc87f401aa0b7c3b86067df1\n"),
            "{mtree}"
        );
        assert!(
            mtree.contains("./usr/lib/NetworkManager/system-connections/phone0.nmconnection time=946684800.0 mode=600 size=23 sha256digest="),
            "{mtree}"
        );
        assert!(
            mtree.contains("./usr/lib time=946684800.0 mode=755 type=dir\n"),
            "{mtree}"
        );
        assert!(mtree.contains("./.PKGINFO "), "{mtree}");
        assert!(mtree.contains("./.INSTALL "), "{mtree}");
    }

    #[test]
    fn the_scriptlet_tells_the_manager_the_profiles_are_for_and_none_is_written_without_one() {
        let with = |path: &str| {
            let mut p = package();
            p.files[0].path = path.into();
            let found = entries(&archive(&p, &version()).unwrap())
                .into_iter()
                .find(|(n, ..)| n == ".INSTALL");
            found.map(|(.., content)| String::from_utf8(content).unwrap())
        };
        let networkd = with("/usr/lib/systemd/network/70-phone0.network").unwrap();
        assert!(
            networkd.starts_with("post_install() { networkctl reload; }\n"),
            "{networkd}"
        );
        assert_eq!(
            with("/usr/lib/modules-load.d/lpoco.conf"),
            None,
            "pacman's own hooks do the rest"
        );
    }

    // The words below are pacman 7.1.0's for these cases (src/pacman/query.c and check.c).
    #[test]
    fn the_installed_version_is_read_or_said_absent() {
        assert_eq!(
            installed(PUBLIC_PACKAGE, true, "lpoco-lab-host 1-1\n", ""),
            Installed::Version("1-1".into())
        );
        let absent = "error: package 'lpoco-lab-host' was not found\n";
        assert_eq!(
            installed(PUBLIC_PACKAGE, false, "", absent),
            Installed::Absent
        );
        let broken = "error: failed to initialize alpm library\n";
        assert!(matches!(
            installed(PUBLIC_PACKAGE, false, "", broken),
            Installed::NotMeasured(_)
        ));
        assert!(matches!(
            installed(VALUES_PACKAGE, true, "lpoco-lab-host 1-1\n", ""),
            Installed::NotMeasured(_)
        ));
    }
}
