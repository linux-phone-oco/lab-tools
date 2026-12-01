// SPDX-License-Identifier: MIT OR Apache-2.0
//! The proof of item osfact-layer-packing-seam, "pin the kernel-install script body": the plugin osfact's
//! `kernel-install` boot trigger writes is run by sh, against a stub of the image script, and what it passes on is
//! checked. Where each expected value comes from (a check names its source):
//! - the arguments `kernel-install add` gives a plugin: kernel-install(8) ($1 add|remove, $2 kernel version, $3 entry
//!   directory, $4 kernel image, $5.. the initrds), as the code's own comment cites;
//! - the behaviour (entry's initrd first, then the staging area's, `initrd.img-VERSION` too; an error naming the
//!   missing piece; `remove` does nothing): the plugin as it was in lpoco-layer's `add_boot_trigger()` before
//!   stage 2b (layer/src/lib.rs at 591e36a^), whose text differs from today's only in a comment.

use osfact::distro::BootTriggerKind;
use osfact::mechanism;
use osfact::nfpm::Source;
use std::path::Path;
use std::process::{Command, Output};
use std::sync::Mutex;

/// A freshly written script must not be exec'd while another thread forks with its write fd open (ETXTBSY):
/// writing the stub and running a plugin take this lock.
static EXEC: Mutex<()> = Mutex::new(());

/// A scratch directory with the plugin and a stub image script that records its arguments.
struct Rig {
    dir: std::path::PathBuf,
}

impl Rig {
    fn new(case: &str) -> Rig {
        let _g = EXEC.lock().unwrap_or_else(|e| e.into_inner());
        let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!(
            "osfact-kernel-install-{}-{case}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("entry")).unwrap();
        std::fs::create_dir_all(dir.join("staging")).unwrap();
        let stub = dir.join("p-bootimg");
        std::fs::write(&stub, "#!/bin/sh\nprintf '%s\\n' \"$@\" > \"$0.args\"\n").unwrap();
        std::fs::set_permissions(&stub, std::os::unix::fs::PermissionsExt::from_mode(0o755))
            .unwrap();
        let mut items = mechanism::boot_trigger(
            BootTriggerKind::KernelInstall,
            "p",
            stub.to_str().unwrap(),
            "unused",
        );
        let plugin = items
            .iter()
            .position(|i| i.dst.starts_with("/usr/lib/kernel/install.d/"))
            .expect("an install.d plugin");
        let Source::Text(body) = &items.remove(plugin).source else {
            panic!("the plugin is text")
        };
        std::fs::write(dir.join("plugin"), body).unwrap();
        Rig { dir }
    }
    fn touch(&self, rel: &str) {
        std::fs::write(self.dir.join(rel), "x").unwrap();
    }
    fn run(&self, args: &[&str]) -> Output {
        let _g = EXEC.lock().unwrap_or_else(|e| e.into_inner());
        Command::new("sh")
            .arg(self.dir.join("plugin"))
            .args(args)
            .env("KERNEL_INSTALL_STAGING_AREA", self.dir.join("staging"))
            .output()
            .unwrap()
    }
    fn image_script_args(&self) -> Vec<String> {
        std::fs::read_to_string(self.dir.join("p-bootimg.args"))
            .map(|s| s.lines().map(str::to_string).collect())
            .unwrap_or_default()
    }
    fn entry(&self) -> String {
        self.dir.join("entry").to_str().unwrap().to_string()
    }
    fn at(&self, rel: &str) -> String {
        Path::new(&self.dir).join(rel).to_str().unwrap().to_string()
    }
}

impl Drop for Rig {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn stderr(o: &Output) -> String {
    String::from_utf8_lossy(&o.stderr).into_owned()
}

#[test]
fn add_hands_the_image_script_the_kernel_the_entrys_initrd_and_the_entry_for_its_output() {
    let r = Rig::new("add");
    r.touch("entry/initrd");
    let e = r.entry();
    let o = r.run(&["add", "6.1.0-w", &e, "/boot/Image.gz"]);
    assert!(o.status.success(), "{}", stderr(&o));
    assert_eq!(
        r.image_script_args(),
        [
            "6.1.0-w",
            "--kernel",
            "/boot/Image.gz",
            "--initrd",
            &r.at("entry/initrd"),
            "--out",
            &r.at("entry/boot.img")
        ]
    );
}

#[test]
fn the_initrd_is_found_where_each_base_puts_it_in_order() {
    // entry's initrd, entry's initrd.img-VERSION, staging's initrd, staging's initrd.img-VERSION, then $5
    let order = [
        "entry/initrd",
        "entry/initrd.img-6.1.0-w",
        "staging/initrd",
        "staging/initrd.img-6.1.0-w",
    ];
    for (i, found) in order.iter().enumerate() {
        let r = Rig::new(&format!("order{i}"));
        for later in &order[i..] {
            r.touch(later);
        }
        let e = r.entry();
        let o = r.run(&["add", "6.1.0-w", &e, "/k"]);
        assert!(o.status.success(), "{}", stderr(&o));
        assert_eq!(
            r.image_script_args()[4],
            r.at(found),
            "with {:?} present",
            &order[i..]
        );
    }
}

#[test]
fn the_fifth_argument_is_appended_to_the_staging_initrds_name() {
    let r = Rig::new("fifth");
    let elsewhere = r.at("staging/initrd.img-6.1.0-w-extra");
    r.touch("staging/initrd.img-6.1.0-w-extra");
    let e = r.entry();
    // the plugin looks for $staging/initrd.img-$2$5; its source is the plugin before stage 2b (591e36a^), not kernel-install(8), which gives the initrds as $5.. - this pins what it does
    let o = r.run(&["add", "6.1.0-w", &e, "/k", "-extra"]);
    assert!(o.status.success(), "{}", stderr(&o));
    assert_eq!(r.image_script_args()[4], elsewhere);
}

#[test]
fn without_an_initrd_it_fails_naming_the_version_and_writes_no_image() {
    let r = Rig::new("noinitrd");
    let e = r.entry();
    let o = r.run(&["add", "6.1.0-w", &e, "/k"]);
    assert!(!o.status.success());
    assert!(
        stderr(&o).contains("p: no initrd for 6.1.0-w"),
        "{}",
        stderr(&o)
    );
    assert!(r.image_script_args().is_empty());
}

#[test]
fn without_an_entry_directory_it_fails_naming_the_layout() {
    let r = Rig::new("noentry");
    let o = r.run(&["add", "6.1.0-w"]);
    assert!(!o.status.success());
    assert!(
        stderr(&o).contains("p: no entry directory (a layout other than bls)"),
        "{}",
        stderr(&o)
    );
    assert!(r.image_script_args().is_empty());
}

#[test]
fn remove_does_nothing_and_succeeds() {
    let r = Rig::new("remove");
    let o = r.run(&["remove", "6.1.0-w"]);
    assert!(o.status.success(), "{}", stderr(&o));
    assert!(r.image_script_args().is_empty());
}
