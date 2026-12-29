//! The host's system files as two packages (decision
//! 2026-12-12-the-lab-host-s-system-files-are-a-package-its-tools-stay-pinned): the public one, the same for every
//! lab, built from `packaging/arch/lpoco-lab-host/` and served by the signed repository; and the values package,
//! built here from the declarations. This module says what is in the values package, the version it takes, and
//! where the versions of `lpoco host` before the packages put the same files. Nothing here touches the host; a
//! package is installed and removed by its package manager, run by a person.
//!
//! The values package holds what is this lab's: the phones' serials, the links' addresses and the lab user's name.
//! It is built and kept on this machine and never published.
use crate::declaration::Device;
use crate::links::{net_links, LinkManager, NETWORKD_DIR, NM_DIR, OLD_NETWORKD_DIR, OLD_NM_DIR};
use crate::needs::{modules_of, modules_text, MODULES_FILE, OLD_MODULES_FILE};
use crate::pacman;
use crate::share;
use crate::udev::{rules_text, PACKAGED_UDEV_DIR, UDEV_DIR};
use sha2::{Digest, Sha256};
use std::fmt;

/// The public package: the share unit and its helper. It comes from the signed repository.
pub const PUBLIC_PACKAGE: &str = "lpoco-lab-host";

/// The package of this lab's values, built here; it depends on the public one.
pub const VALUES_PACKAGE: &str = "lpoco-lab-host-values";

/// The files of the public package an earlier version of `lpoco host` wrote elsewhere.
pub const PUBLIC_FILES: [&str; 2] = [share::SHARE_HELPER_DST, share::SHARE_UNIT_DST];

/// One file the package holds: where it is installed, its mode (owner and group are root) and its content.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Packaged {
    pub path: String,
    pub mode: u32,
    pub content: String,
}

/// What the declarations ask the host to hold that is this lab's own, as one package.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Package {
    /// sorted by path
    pub files: Vec<Packaged>,
}

/// A version of the values package, `STAMP.SUM-1`: when the declarations it was built from last changed (Unix
/// seconds) and the sum of what is in it. `vercmp` reads the stamp first, so a later one is newer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Version {
    pub stamp: u64,
    pub sum: String,
}

impl Version {
    pub fn parse(text: &str) -> Option<Version> {
        let (stamp, sum) = text.strip_suffix("-1")?.split_once('.')?;
        Some(Version {
            stamp: stamp.parse().ok()?,
            sum: sum.to_string(),
        })
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}-1", self.stamp, self.sum)
    }
}

impl Package {
    pub fn declared(
        devices: &[Device],
        group: Option<&str>,
        manager: Option<LinkManager>,
        share_user: Option<&str>,
    ) -> Package {
        let file = |path: String, mode: u32, content: String| Packaged {
            path,
            mode,
            content,
        };
        let mut files = Vec::new();
        for d in devices {
            let content = rules_text(d, group);
            // a gadget that asks no access and no name gives no rule: no file that would hold none
            if holds_a_rule(&content) {
                let path = format!("{PACKAGED_UDEV_DIR}/70-lpoco-{}.rules", d.codename);
                files.push(file(path, 0o644, content));
            }
        }
        if let Some(m) = manager {
            for link in net_links(devices) {
                files.push(file(m.file_for(&link.name), m.file_mode(), m.text(&link)));
            }
        }
        if let Some(user) = share_user.filter(|u| share::valid_user(u)) {
            files.push(file(
                share::POLKIT_DST.into(),
                0o644,
                share::polkit_text(user),
            ));
        }
        let modules = modules_of(devices);
        if !modules.is_empty() {
            files.push(file(MODULES_FILE.into(), 0o644, modules_text(&modules)));
        }
        files.sort_by(|a, b| a.path.cmp(&b.path));
        Package { files }
    }

    /// The sum of what is in it: the same declarations give the same sum and any other another.
    pub fn sum(&self) -> String {
        let mut sum = Sha256::new();
        for f in &self.files {
            // the lengths keep one file's end from being read as the next one's start
            sum.update(format!("{}\0{:o}\0{}\0", f.path, f.mode, f.content.len()));
            sum.update(f.content.as_bytes());
        }
        sum.finalize()
            .iter()
            .take(8)
            .map(|b| format!("{b:02x}"))
            .collect()
    }

    /// The version this content is called: the one installed or already written with it, else a new one dated
    /// `declared_at` and, whatever the declaring files say, later than any known. No clock is read: the plan, the
    /// check and the build agree, and the same inputs give the same file.
    pub fn version(
        &self,
        declared_at: u64,
        installed: Option<&Version>,
        written: Option<&Version>,
    ) -> Version {
        let sum = self.sum();
        let later = |w: &&Version| installed.is_none_or(|i| w.stamp > i.stamp);
        let same = installed
            .filter(|i| i.sum == sum)
            .or_else(|| written.filter(|w| w.sum == sum).filter(later));
        if let Some(same) = same {
            return same.clone();
        }
        let after_known = installed.into_iter().chain(written).map(|v| v.stamp + 1);
        Version {
            stamp: declared_at.max(after_known.max().unwrap_or(0)),
            sum,
        }
    }

    /// The mode the package gives the file at `path`, when it holds it.
    pub fn mode_of(&self, path: &str) -> Option<u32> {
        self.files.iter().find(|f| f.path == path).map(|f| f.mode)
    }
}

/// The host's package kind: what builds the package's file, installs it and removes it. pacman is the one built;
/// another distribution's kind is a new variant here, the declarations and the files unchanged.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PackageKind {
    Pacman,
}

impl PackageKind {
    /// The kind of the host `has` answers for: whether a program is on its PATH.
    pub fn detect(has: &dyn Fn(&str) -> bool) -> Option<PackageKind> {
        has("pacman").then_some(PackageKind::Pacman)
    }

    /// The values package's file name at `version`.
    pub fn file_name(self, version: &Version) -> String {
        match self {
            PackageKind::Pacman => pacman::file_name(version),
        }
    }

    /// The version a values package file of that name was built as.
    pub fn written(self, file_name: &str) -> Option<Version> {
        match self {
            PackageKind::Pacman => pacman::written(file_name),
        }
    }

    /// The values package's file, the same bytes for the same files and version.
    pub fn archive(self, p: &Package, version: &Version) -> Result<Vec<u8>, String> {
        match self {
            PackageKind::Pacman => pacman::archive(p, version),
        }
    }

    /// Installs the file or replaces what is installed with it; run by a person, behind the root prefix.
    pub fn install_command(self, file: &str) -> Vec<String> {
        match self {
            PackageKind::Pacman => ["pacman", "-U", file].map(String::from).to_vec(),
        }
    }

    /// Installs the public package from the signed repository, where it is not installed.
    pub fn fetch_command(self) -> Vec<String> {
        match self {
            PackageKind::Pacman => ["pacman", "-S", "--needed", PUBLIC_PACKAGE]
                .map(String::from)
                .to_vec(),
        }
    }

    /// Takes a package and every file of it off the host.
    pub fn remove_command(self, name: &str) -> Vec<String> {
        match self {
            PackageKind::Pacman => ["pacman", "-R", name].map(String::from).to_vec(),
        }
    }
}

/// Whether a rule file's text holds anything but comments.
fn holds_a_rule(text: &str) -> bool {
    text.lines()
        .map(str::trim)
        .any(|l| !l.is_empty() && !l.starts_with('#'))
}

const OLD_SHARE_UNIT: &str = "/etc/systemd/system/lpoco-share@.service";
const OLD_SHARE_HELPER: &str = "/usr/local/libexec/lpoco-share";
const OLD_POLKIT: &str = "/etc/polkit-1/rules.d/50-lpoco.rules";

/// Where a version before the package put what the package now holds at `path`.
pub fn loose_twin(path: &str) -> Option<String> {
    let one = [
        (MODULES_FILE, OLD_MODULES_FILE),
        (share::SHARE_UNIT_DST, OLD_SHARE_UNIT),
        (share::SHARE_HELPER_DST, OLD_SHARE_HELPER),
        (share::POLKIT_DST, OLD_POLKIT),
    ];
    if let Some((_, old)) = one.iter().find(|(new, _)| *new == path) {
        return Some((*old).to_string());
    }
    [
        (PACKAGED_UDEV_DIR, UDEV_DIR),
        (NM_DIR, OLD_NM_DIR),
        (NETWORKD_DIR, OLD_NETWORKD_DIR),
    ]
    .iter()
    .find_map(|(new, old)| {
        let name = path.strip_prefix(new)?.strip_prefix('/')?;
        Some(format!("{old}/{name}"))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    fn device(codename: &str, gadget: &str, rest: &str) -> Device {
        let text = format!(
            "[device]\ncodename = \"{codename}\"\n[host]\nmodules = [\"cdc_acm\"]\n[[host.gadget]]\nserial = \"example-serial-{codename}\"\n{gadget}{rest}"
        );
        crate::declaration::parse_device(Path::new("device.toml"), &text).unwrap()
    }

    const LINK: &str = "access = [\"tty\"]\nnet_name = \"phone0\"\nnet_address = \"192.0.2.2/24\"\nnet_label = \"Phone: Example One (one)\"\n";
    const PHONE: &str = "[connection]\nuser = \"u\"\naddresses = [\"192.0.2.1\"]\n";

    /// A `[boot]` whose gadget says `serial`; the numbers are no phone's.
    fn boot(serial: &str) -> String {
        format!("[boot]\nkernel_offset = 1\nramdisk_offset = 2\ntags_offset = 3\npagesize = 4096\ncmdline = \"x\"\n[boot.gadget]\nserial = \"{serial}\"\nproduct = \"an example phone\"\n")
    }
    fn paths(p: &Package) -> Vec<&str> {
        p.files.iter().map(|f| f.path.as_str()).collect()
    }

    fn file<'a>(p: &'a Package, path: &str) -> &'a Packaged {
        p.files
            .iter()
            .find(|f| f.path == path)
            .unwrap_or_else(|| panic!("{path} not in {:?}", paths(p)))
    }

    #[test]
    fn the_declarations_become_files_under_usr_with_the_modes_their_readers_ask() {
        let p = Package::declared(
            &[device("one", LINK, PHONE)],
            None,
            Some(LinkManager::NetworkManager),
            Some("lab"),
        );
        assert_eq!(
            paths(&p),
            vec![
                "/usr/lib/NetworkManager/system-connections/phone0.nmconnection",
                "/usr/lib/modules-load.d/lpoco.conf",
                "/usr/lib/udev/rules.d/70-lpoco-one.rules",
                "/usr/share/polkit-1/rules.d/50-lpoco.rules",
            ]
        );
        // NetworkManager ignores a keyfile anyone but root can read (nm-settings-keyfile(5))
        assert_eq!(
            p.mode_of("/usr/lib/NetworkManager/system-connections/phone0.nmconnection"),
            Some(0o600)
        );
        assert_eq!(
            p.mode_of("/usr/lib/udev/rules.d/70-lpoco-one.rules"),
            Some(0o644)
        );
    }

    /// The grant moved house and grew nowhere: the rule is byte for byte what `prepare now` wrote before the
    /// packages (captured from lab-tools 0.67.7, `tests/fixtures/today/`). The share's unit and helper are the
    /// public package's, held to the same by `tests/public_package.rs`.
    #[test]
    fn the_grant_keeps_its_reach_and_is_the_only_share_file_built_here() {
        let p = Package::declared(&[], None, None, Some("lab"));
        assert_eq!(
            paths(&p),
            vec!["/usr/share/polkit-1/rules.d/50-lpoco.rules"]
        );
        assert_eq!(
            file(&p, "/usr/share/polkit-1/rules.d/50-lpoco.rules").content,
            include_str!("../tests/fixtures/today/50-lpoco.rules")
        );
    }

    #[test]
    fn a_link_profile_is_named_by_the_label_and_never_takes_the_default_route() {
        let p = Package::declared(
            &[device("one", LINK, PHONE)],
            None,
            Some(LinkManager::NetworkManager),
            None,
        );
        let text = &file(
            &p,
            "/usr/lib/NetworkManager/system-connections/phone0.nmconnection",
        )
        .content;
        for line in [
            "id=Phone: Example One (one)",
            "type=ethernet",
            "interface-name=phone0",
            "autoconnect=true",
            "method=manual",
            "address1=192.0.2.2/24",
            "never-default=true",
            "method=disabled",
        ] {
            assert!(text.lines().any(|l| l == line), "{line}: {text}");
        }
        let unlabelled = Package::declared(
            &[device(
                "one",
                "access = []\nnet_name = \"phone0\"\nnet_address = \"192.0.2.2/24\"\n",
                PHONE,
            )],
            None,
            Some(LinkManager::NetworkManager),
            None,
        );
        assert!(file(
            &unlabelled,
            "/usr/lib/NetworkManager/system-connections/phone0.nmconnection"
        )
        .content
        .contains("\nid=phone0\n"));
    }

    #[test]
    fn a_phone_without_the_link_fields_gets_its_serial_port_rules_and_no_profile() {
        let p = Package::declared(
            &[device("two", "access = [\"tty\"]\n", "")],
            None,
            Some(LinkManager::NetworkManager),
            None,
        );
        assert_eq!(
            paths(&p),
            vec![
                "/usr/lib/modules-load.d/lpoco.conf",
                "/usr/lib/udev/rules.d/70-lpoco-two.rules"
            ]
        );
        let rules = &file(&p, "/usr/lib/udev/rules.d/70-lpoco-two.rules").content;
        assert!(
            rules.contains("TAG+=\"uaccess\"") && !rules.contains("NAME="),
            "{rules}"
        );
    }

    #[test]
    fn a_gadget_that_asks_no_access_and_no_name_gives_no_rule_file() {
        let p = Package::declared(&[device("one", "access = []\n", "")], None, None, None);
        assert_eq!(paths(&p), vec!["/usr/lib/modules-load.d/lpoco.conf"]);
    }

    /// The name is set only for the gadget our bring-up init makes, where the phone's `[boot.gadget]` says what
    /// that gadget's manufacturer string is.
    #[test]
    fn the_rename_rule_asks_the_manufacturer_where_the_boot_gadget_of_that_serial_declares_it() {
        let p = Package::declared(
            &[device("one", LINK, &boot("example-serial-one"))],
            None,
            None,
            None,
        );
        let rules = &file(&p, "/usr/lib/udev/rules.d/70-lpoco-one.rules").content;
        assert!(
            rules.contains("ATTRS{serial}==\"example-serial-one\", ATTRS{manufacturer}==\"linux-phone-oco\", NAME=\"phone0\""),
            "{rules}"
        );
        assert!(
            !rules
                .lines()
                .any(|l| l.contains("uaccess") && l.contains("manufacturer")),
            "access goes by the serial alone: {rules}"
        );
        let other = boot("example-serial-other");
        let p = Package::declared(&[device("one", LINK, &other)], None, None, None);
        assert!(
            !file(&p, "/usr/lib/udev/rules.d/70-lpoco-one.rules")
                .content
                .contains("manufacturer"),
            "another gadget's words say nothing of this one"
        );
    }

    #[test]
    fn the_sum_is_the_contents_and_nothing_else() {
        let p = |label: &str| {
            Package::declared(
                &[device("one", &LINK.replace("Example One", label), PHONE)],
                None,
                Some(LinkManager::NetworkManager),
                None,
            )
        };
        let (a, b) = (p("Example One"), p("Example Uno"));
        assert_eq!(a.sum(), p("Example One").sum());
        assert_ne!(a.sum(), b.sum());
        assert!(a.sum().len() == 16 && a.sum().chars().all(|c| c.is_ascii_hexdigit()));
        let mut mode = a.clone();
        mode.files[0].mode = 0o644;
        assert_ne!(a.sum(), mode.sum(), "a mode is content too");
    }

    #[test]
    fn a_version_is_the_known_one_of_the_same_content_else_later_than_every_known_one() {
        let p = Package { files: Vec::new() };
        let sum = p.sum();
        let v = |stamp, sum: &str| Version {
            stamp,
            sum: sum.to_string(),
        };
        let other = |stamp| Some(v(stamp, "0000000000000000"));
        let same = |stamp| Some(v(stamp, &sum));
        for (installed, written, declared_at, want) in [
            // nothing known: the declaring files' date
            (None, None, 100, 100),
            // the same content keeps its version, whatever the files say now
            (same(7), None, 100, 7),
            (None, same(7), 100, 7),
            (same(7), other(200), 100, 7),
            // another content is later than all, and takes the files' date where that is later still
            (other(200), None, 100, 201),
            (None, other(200), 100, 201),
            (other(200), None, 300, 300),
            (other(200), other(250), 100, 251),
            // a file built before what is installed is not offered as it is
            (other(200), same(150), 100, 201),
        ] {
            let got = p.version(declared_at, installed.as_ref(), written.as_ref());
            assert_eq!(
                got,
                v(want, &sum),
                "{installed:?} {written:?} {declared_at}"
            );
        }
    }

    #[test]
    fn a_version_reads_back_as_it_is_written() {
        let v = Version {
            stamp: 1_700_000_000,
            sum: "0123456789abcdef".into(),
        };
        assert_eq!(v.to_string(), "1700000000.0123456789abcdef-1");
        assert_eq!(Version::parse(&v.to_string()), Some(v));
        for bad in ["", "1-1", "a.b-1", "1.b-2"] {
            assert_eq!(Version::parse(bad), None, "{bad}");
        }
    }

    #[test]
    fn each_packaged_file_has_its_place_from_before() {
        for (packaged, loose) in [
            (
                "/usr/lib/udev/rules.d/70-lpoco-one.rules",
                "/etc/udev/rules.d/70-lpoco-one.rules",
            ),
            (
                "/usr/lib/modules-load.d/lpoco.conf",
                "/etc/modules-load.d/lpoco.conf",
            ),
            (
                "/usr/lib/NetworkManager/system-connections/phone0.nmconnection",
                "/etc/NetworkManager/system-connections/phone0.nmconnection",
            ),
            (
                "/usr/lib/systemd/network/70-phone0.network",
                "/etc/systemd/network/70-phone0.network",
            ),
            (
                "/usr/lib/systemd/system/lpoco-share@.service",
                "/etc/systemd/system/lpoco-share@.service",
            ),
            (
                "/usr/lib/lpoco-lab-host/lpoco-share",
                "/usr/local/libexec/lpoco-share",
            ),
            (
                "/usr/share/polkit-1/rules.d/50-lpoco.rules",
                "/etc/polkit-1/rules.d/50-lpoco.rules",
            ),
        ] {
            assert_eq!(loose_twin(packaged).as_deref(), Some(loose), "{packaged}");
        }
        assert_eq!(loose_twin("/usr/bin/anything"), None);
    }
}
