//! cable-lease-outlives-the-handover: the length of the one DHCP lease the bring-up init's udhcpd gives the lab
//! machine is the device's `[boot.gadget] dhcp_lease`, so that a lab can give the length its root's DHCP server
//! gives. Not declared, the files are byte for byte what they were.

use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output};

/// udhcpd.conf as the installed release wrote it (`lpoco bringup initramfs files --out DIR [--net 43]`,
/// lpoco-bringup 0.65.8, 2026-12-24); the net 43 one equals the file walleye's ramdisk shipped.
const RELEASED: &str = include_str!("fixtures/udhcpd-released-0.65.8.conf");
const RELEASED_NET43: &str = include_str!("fixtures/udhcpd-released-0.65.8-net43.conf");

const BOOT: &str = "[device]\ncodename = \"p\"\n[connection]\nuser = \"u\"\naddresses = [\"a\"]\n\
[boot]\nkernel_offset = 0x8000\nramdisk_offset = 0x1000000\ntags_offset = 0x100\npagesize = 4096\ncmdline = \"x\"\n";
const GADGET: &str =
    "[boot.gadget]\nserial = \"pixel-first-boot\"\nproduct = \"Pixel 2 (mainline)\"\n";

/// A fresh folder, with `manifest` as its device.toml where one is given.
fn folder(name: &str, manifest: Option<&str>) -> PathBuf {
    let d = std::env::temp_dir().join(format!("lpoco-dhcp-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    if let Some(text) = manifest {
        fs::write(d.join("device.toml"), text).unwrap();
    }
    d
}

/// `initramfs files --out out ARGS` run in `d`, as a lab's program runs it from its repository.
fn files(d: &std::path::Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_lpoco-bringup"))
        .args(["initramfs", "files", "--out", "out"])
        .args(args)
        .env_remove("LPOCO_DEVICE")
        .current_dir(d)
        .output()
        .unwrap()
}

fn conf(d: &std::path::Path, args: &[&str]) -> String {
    let o = files(d, args);
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    fs::read_to_string(d.join("out/udhcpd.conf")).unwrap()
}

fn refusal(d: &std::path::Path, args: &[&str]) -> String {
    let o = files(d, args);
    assert!(
        !o.status.success(),
        "{}",
        String::from_utf8_lossy(&o.stdout)
    );
    assert!(!d.join("out").exists(), "nothing is written when refused");
    String::from_utf8_lossy(&o.stderr).into_owned()
}

#[test]
fn a_declared_lease_is_the_one_udhcpd_gives() {
    // 43200 s: the 12h of the dhcp-range in both labs' parts/lab/usb-access.toml (read 2026-12-24)
    let manifest = format!("{BOOT}{GADGET}dhcp_lease = 43200\n");
    let d = folder("declared", Some(&manifest));
    let want = RELEASED_NET43.replace("option lease 3600\n", "option lease 43200\n");
    assert_ne!(want, RELEASED_NET43);
    assert_eq!(conf(&d, &["--net", "43"]), want);
}

#[test]
fn without_a_declared_lease_the_file_is_the_released_one_byte_for_byte() {
    let with_gadget = format!("{BOOT}{GADGET}");
    for (name, manifest) in [
        ("no-manifest", None),
        ("no-boot", Some("[device]\ncodename = \"p\"\n")),
        ("no-gadget", Some(BOOT)),
        ("no-key", Some(with_gadget.as_str())),
    ] {
        assert_eq!(conf(&folder(name, manifest), &[]), RELEASED, "{name}");
    }
    let d = folder("no-key-43", Some(&with_gadget));
    assert_eq!(conf(&d, &["--net", "43"]), RELEASED_NET43);
}

#[test]
fn a_manifest_that_cannot_be_read_is_never_answered_with_the_default() {
    let misspelled = format!("{BOOT}{GADGET}dhcp_leese = 43200\n");
    let e = refusal(&folder("misspelled", Some(&misspelled)), &[]);
    assert!(e.contains("dhcp_leese"), "{e}");
    let e = refusal(&folder("named", None), &["--device", "elsewhere.toml"]);
    assert!(e.contains("elsewhere.toml"), "{e}");
}

#[test]
fn a_lease_shorter_than_two_minutes_is_refused() {
    // dnsmasq(8), --dhcp-range: "The minimum lease time is two minutes", so a shorter one cannot be the root's too
    let short = format!("{BOOT}{GADGET}dhcp_lease = 119\n");
    let e = refusal(&folder("short", Some(&short)), &[]);
    assert!(e.contains("119") && e.contains("120"), "{e}");
    let least = format!("{BOOT}{GADGET}dhcp_lease = 120\n");
    assert!(conf(&folder("least", Some(&least)), &[]).contains("option lease 120\n"));
}
