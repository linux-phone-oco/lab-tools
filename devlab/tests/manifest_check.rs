//! `lpoco-lab manifest check --device FILE` (backlog device-toml-checked-against-host): a device repo's CI asks
//! the host's own reader whether it can read device.toml - what every command reads, parsed and validated only,
//! so no state directory, no phone and no lease is touched.

use std::path::{Path, PathBuf};
use std::process::Command;

const CONNECTED: &str =
    "[device]\ncodename = \"x\"\n[connection]\nuser = \"u\"\naddresses = [\"10.0.0.1\"]\n";

struct Scratch(PathBuf);
impl Scratch {
    fn new(name: &str) -> Scratch {
        let d = std::env::temp_dir().join(format!(
            "lpoco-manifest-check-{name}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("home")).unwrap();
        Scratch(d)
    }
    fn file(&self, text: &str) -> PathBuf {
        let f = self.0.join("device.toml");
        std::fs::write(&f, text).unwrap();
        f
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn check(s: &Scratch, args: &[&Path]) -> (i32, String, String) {
    let o = Command::new(env!("CARGO_BIN_EXE_lpoco-lab"))
        .args(["manifest", "check"])
        .args(args)
        .current_dir(&s.0)
        .env("HOME", s.0.join("home"))
        .env_remove("XDG_STATE_HOME")
        .env_remove("XDG_CONFIG_HOME")
        .output()
        .unwrap();
    (
        o.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&o.stdout).into_owned(),
        String::from_utf8_lossy(&o.stderr).into_owned(),
    )
}

fn with_device(s: &Scratch, f: &Path) -> (i32, String, String) {
    check(s, &[Path::new("--device"), f])
}

#[test]
fn a_manifest_the_host_reads_passes_and_leaves_no_trace() {
    let s = Scratch::new("ok");
    let f = s.file(CONNECTED);
    let (code, out, err) = with_device(&s, &f);
    assert_eq!(code, 0, "{out}{err}");
    assert!(
        out.contains("device.toml") && out.contains(env!("CARGO_PKG_VERSION")),
        "{out}"
    );
    let left: Vec<_> = std::fs::read_dir(s.0.join("home")).unwrap().collect();
    assert!(left.is_empty(), "the check wrote into HOME: {left:?}");
}

#[test]
fn the_manifest_is_found_above_when_no_device_is_given() {
    let s = Scratch::new("above");
    s.file(CONNECTED);
    let (code, out, err) = check(&s, &[]);
    assert_eq!(code, 0, "{out}{err}");
}

#[test]
fn a_key_the_host_cannot_read_fails_naming_file_key_and_version() {
    let s = Scratch::new("bad");
    let f = s.file(&format!("{CONNECTED}[nonesuch]\na = 1\n"));
    let (code, out, err) = with_device(&s, &f);
    assert_eq!(code, 1, "{err}");
    assert!(out.is_empty(), "{out}");
    assert!(
        err.contains("device.toml") && err.contains("nonesuch"),
        "{err}"
    );
    assert!(err.contains(env!("CARGO_PKG_VERSION")), "{err}");
}

#[test]
fn a_value_the_host_refuses_fails_with_the_reason() {
    let s = Scratch::new("refused");
    let f = s.file(&format!("{CONNECTED}[kernels]\ntest = [\"A b\"]\n"));
    let (code, _, err) = with_device(&s, &f);
    assert_eq!(code, 1, "{err}");
    assert!(
        err.contains("device.toml") && err.contains("is not a kernel name"),
        "{err}"
    );
}

#[test]
fn a_manifest_the_commands_would_refuse_is_refused_here_too() {
    let s = Scratch::new("unconnected");
    let f = s.file("[device]\ncodename = \"x\"\n");
    let (code, _, err) = with_device(&s, &f);
    assert_eq!(code, 1, "{err}");
    assert!(err.contains("[connection] is missing"), "{err}");
}

#[test]
fn a_missing_file_fails_naming_it() {
    let s = Scratch::new("missing");
    let (code, _, err) = with_device(&s, &s.0.join("absent.toml"));
    assert_eq!(code, 1, "{err}");
    assert!(err.contains("absent.toml"), "{err}");
}

const ROOT: &str = "[install.root]\nport = 9001\nreceive = \"nc -l -p 9001\"\nto = \"/tmp/root.tar.gz\"\nwait = 60\npath = \"/mm\"\nsize_mib = 400\ncommand = \"/sbin/init\"\n";

/// The slot a lab's plan of slot steps writes, which image-install runs none without.
#[test]
fn a_named_target_slot_is_read() {
    let s = Scratch::new("target-slot");
    let f = s.file(&format!("{CONNECTED}[install]\ntarget_slot = \"a\"\n"));
    let (code, out, err) = with_device(&s, &f);
    assert_eq!(code, 0, "{out}{err}");
}

#[test]
fn an_osfact_table_osfact_reads_passes() {
    let s = Scratch::new("osfact-ok");
    let f = s.file(&format!("{CONNECTED}{ROOT}"));
    let (code, out, err) = with_device(&s, &f);
    assert_eq!(code, 0, "{out}{err}");
}

#[test]
fn a_misspelled_osfact_key_is_refused_through_osfact_naming_it() {
    let s = Scratch::new("osfact-bad");
    let f = s.file(&format!(
        "{CONNECTED}{}",
        ROOT.replace("size_mib", "size_mb")
    ));
    let (code, out, err) = with_device(&s, &f);
    assert_eq!(code, 1, "{out}{err}");
    assert!(
        err.contains("device.toml") && err.contains("size_mb"),
        "{err}"
    );
}

/// The way back is of osfact's [install], which the manifest keeps unread: a key of it spelled wrong is refused,
/// never read as no way back.
#[test]
fn a_misspelled_way_back_key_is_refused_through_osfact_naming_it() {
    let s = Scratch::new("way-back-bad");
    let f = s.file(&format!(
        "{CONNECTED}[install.way_back]\nback_onn = [\"adb\"]\n"
    ));
    let (code, out, err) = with_device(&s, &f);
    assert_eq!(code, 1, "{out}{err}");
    assert!(
        err.contains("the declaration:") && err.contains("unknown field `back_onn`"),
        "{err}"
    );
}

/// A boot lease is one image's (item install-lease-and-hard-limit-per-image): osfact reads the lease, the manifest
/// the images, and the check holds the two together. The values are google-walleye-lab's (device.toml at 1e2871e1:
/// [images.proven-4-lease] and its lease).
const LEASE: &str = "[install.connection]\naddress = \"172.16.43.1\"\nshell_port = 23\nwait = 60\n\
    [install.lease.proven-4-lease]\npath = \"/run/walleye/lease\"\nreach = 90\nperiod = 30\nhard_limit = 900\n";

#[test]
fn a_lease_of_a_declared_image_passes() {
    let s = Scratch::new("lease-ok");
    let image = "[images.proven-4-lease]\npath = \"images-proven-4-lease/boot-proven-4-lease.img\"\nself_reboot_window = 180\n";
    let f = s.file(&format!("{CONNECTED}{ROOT}{LEASE}{image}"));
    let (code, out, err) = with_device(&s, &f);
    assert_eq!(code, 0, "{out}{err}");
}

#[test]
fn a_lease_of_an_image_the_manifest_does_not_declare_is_refused_naming_it() {
    let s = Scratch::new("lease-no-image");
    let f = s.file(&format!("{CONNECTED}{ROOT}{LEASE}"));
    let (code, out, err) = with_device(&s, &f);
    assert_eq!(code, 1, "{out}{err}");
    assert!(
        err.contains("install.lease.proven-4-lease") && err.contains("[images.proven-4-lease]"),
        "{err}"
    );
}

/// The retired form of the lease, one for the whole device: google-walleye-lab's own `[install.lease]` table,
/// captured from its device.toml at d1f5fc95 (the parent of #1892, which renamed it by hand).
const LEASE_OF_THE_DEVICE: &str = include_str!(
    "../../image-install/tests/fixtures/previous-forms/install-lease-of-the-device.toml"
);

#[test]
fn the_retired_form_of_the_lease_is_refused_naming_the_form_of_today() {
    let s = Scratch::new("lease-retired-form");
    let f = s.file(&format!("{CONNECTED}{ROOT}{LEASE_OF_THE_DEVICE}"));
    let (code, out, err) = with_device(&s, &f);
    assert_eq!(code, 1, "{out}{err}");
    assert!(err.contains("[install.lease.IMAGE]"), "{err}");
}
