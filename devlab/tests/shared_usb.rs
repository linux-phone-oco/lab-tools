//! The lab machine's USB is one shared resource (docs item boot-waits-on-the-shared-usb): a boot or fastboot step of
//! one phone is refused while another phone's lease has it. Two phones on one host, each its own device.toml, one
//! HOME; `fastboot` is a stand-in that lists both serials and records what it is told.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, SystemTime};

struct Host(PathBuf);

impl Drop for Host {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

const WALLEYE: &str = "google-walleye";
const SURYA: &str = "xiaomi-surya";

impl Host {
    fn new(name: &str) -> Host {
        use std::os::unix::fs::PermissionsExt;
        let d = std::env::temp_dir().join(format!("lpoco-usb-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        for phone in [WALLEYE, SURYA] {
            std::fs::create_dir_all(d.join(phone)).unwrap();
            std::fs::write(
                d.join(phone).join("device.toml"),
                format!(
                    "[device]\ncodename = \"{phone}\"\n[connection]\nuser = \"u\"\naddresses = [\"10.9.9.8\"]\n\
                     [fastboot]\nserial = \"{phone}-serial\"\nslot_switch = true\n"
                ),
            )
            .unwrap();
        }
        std::fs::create_dir_all(d.join("bin")).unwrap();
        std::fs::create_dir_all(d.join("home")).unwrap();
        let fastboot = d.join("bin/fastboot");
        std::fs::write(
            &fastboot,
            format!(
                "#!/bin/sh\n\
                 if [ \"$1\" = devices ]; then printf '{WALLEYE}-serial\\tfastboot\\n{SURYA}-serial\\tfastboot\\n'; exit 0; fi\n\
                 echo \"$*\" >> {}\n",
                d.join("fastboot-calls").display()
            ),
        )
        .unwrap();
        std::fs::set_permissions(&fastboot, std::fs::Permissions::from_mode(0o755)).unwrap();
        std::fs::write(d.join("boot.img"), b"ANDROID!rest").unwrap();
        Host(d)
    }

    fn on(&self, phone: &str, args: &[&str]) -> (i32, String) {
        let path = format!(
            "{}:{}",
            self.0.join("bin").display(),
            std::env::var("PATH").unwrap()
        );
        let o = Command::new(env!("CARGO_BIN_EXE_lpoco-lab"))
            .args(args)
            .current_dir(self.0.join(phone))
            .env("HOME", self.0.join("home"))
            .env("PATH", path)
            .stdin(Stdio::null())
            .output()
            .unwrap();
        let said = format!(
            "{}{}",
            String::from_utf8_lossy(&o.stdout),
            String::from_utf8_lossy(&o.stderr)
        );
        (o.status.code().unwrap_or(-1), said)
    }

    fn ok(&self, phone: &str, args: &[&str]) -> String {
        let (code, said) = self.on(phone, args);
        assert_eq!(code, 0, "{phone} {args:?}: {said}");
        said
    }

    /// What fastboot was told to do (its `devices` listing is not recorded).
    fn told(&self) -> String {
        std::fs::read_to_string(self.0.join("fastboot-calls")).unwrap_or_default()
    }

    /// The holder file of a phone's lease, set as renewed `ago` seconds ago.
    fn renewed_ago(&self, phone: &str, ago: u64) {
        let holder = self.0.join(format!(
            "home/.local/state/devlab/{phone}/keeper.lease/holder"
        ));
        std::fs::File::options()
            .write(true)
            .open(holder)
            .unwrap()
            .set_modified(SystemTime::now() - Duration::from_secs(ago))
            .unwrap();
    }
}

#[test]
fn a_boot_of_one_phone_is_refused_while_the_others_lease_is_kept_and_let_through_when_free() {
    let host = Host::new("refused");
    host.ok(WALLEYE, &["keeper", "take", "walleye-keeper"]);
    let image = host.0.join("boot.img").display().to_string();
    for args in [
        &["fastboot", "reboot", "now"][..],
        &["fastboot", "reboot", "now", "--bootloader"],
        &["fastboot", "set-active", "now", "a"],
        &["fastboot", "boot", "now", &image],
        &["flash", "now", "image", "bootloader"],
        &["phone", "reboot"],
        &["kernel", "try", "k"],
    ] {
        let (code, said) = host.on(SURYA, args);
        assert_eq!(code, 1, "{args:?}: {said}");
        assert!(
            said.contains("google-walleye is kept by walleye-keeper")
                && said.contains("share the lab machine's USB"),
            "{args:?} names the holder: {said}"
        );
    }
    assert_eq!(host.told(), "", "nothing was told to the phone");
    // reading is no boot
    host.ok(SURYA, &["keeper", "status"]);
    host.ok(WALLEYE, &["keeper", "release", "walleye-keeper"]);
    host.ok(SURYA, &["fastboot", "reboot", "now"]);
    assert_eq!(host.told(), "-s xiaomi-surya-serial reboot\n");
}

#[test]
fn the_lease_taken_first_has_the_usb_so_two_keepers_never_block_each_other() {
    let host = Host::new("first");
    host.ok(SURYA, &["keeper", "take", "surya-keeper"]);
    // the leases are told apart by when they were taken, to the nanosecond the file system keeps
    std::thread::sleep(Duration::from_millis(20));
    host.ok(WALLEYE, &["keeper", "take", "walleye-keeper"]);
    // a renewal keeps the place in line
    host.ok(SURYA, &["keeper", "renew", "surya-keeper"]);
    host.ok(SURYA, &["fastboot", "reboot", "now"]);
    let (code, said) = host.on(WALLEYE, &["fastboot", "reboot", "now"]);
    assert_eq!(code, 1, "{said}");
    assert!(
        said.contains("xiaomi-surya is kept by surya-keeper"),
        "{said}"
    );
    // said first: a procedure that takes `kept by NAME,` at the start for its go-ahead stops before it sends
    // the phone anywhere it could not be brought back from
    let status = host.ok(WALLEYE, &["keeper", "status"]);
    assert!(
        status.starts_with("USB: xiaomi-surya is kept by surya-keeper")
            && status.contains("\nkept by walleye-keeper,"),
        "{status}"
    );
    assert!(
        !host.ok(SURYA, &["keeper", "status"]).contains("USB:"),
        "the holder is told nothing"
    );
}

#[test]
fn a_lapsed_lease_holds_nothing_and_a_lapsed_one_renewed_goes_to_the_back() {
    let host = Host::new("lapsed");
    host.ok(SURYA, &["keeper", "take", "surya-keeper"]);
    std::thread::sleep(Duration::from_millis(20));
    host.ok(WALLEYE, &["keeper", "take", "walleye-keeper"]);
    host.renewed_ago(SURYA, 2 * 60 * 60);
    host.ok(WALLEYE, &["fastboot", "reboot", "now"]);
    // it lapsed, so what it renews is a new claim: walleye's is now the older
    host.ok(SURYA, &["keeper", "renew", "surya-keeper"]);
    let (code, said) = host.on(SURYA, &["fastboot", "reboot", "now"]);
    assert_eq!(code, 1, "{said}");
    assert!(
        said.contains("google-walleye is kept by walleye-keeper"),
        "{said}"
    );
    // and the same for one that takes its own lapsed lease again
    host.renewed_ago(WALLEYE, 2 * 60 * 60);
    host.ok(WALLEYE, &["keeper", "take", "walleye-keeper"]);
    host.ok(SURYA, &["fastboot", "reboot", "now"]);
}

/// A lease as an older devlab wrote it: a holder file alone, taken `ago` seconds ago.
fn older_lease(host: &Host, phone: &str, who: &str, ago: u64) {
    let lease = host
        .0
        .join(format!("home/.local/state/devlab/{phone}/keeper.lease"));
    std::fs::create_dir_all(&lease).unwrap();
    std::fs::write(lease.join("holder"), format!("{who}\n")).unwrap();
    host.renewed_ago(phone, ago);
}

#[test]
fn a_lease_an_older_devlab_took_keeps_its_place_when_renewed() {
    let host = Host::new("older");
    older_lease(&host, WALLEYE, "walleye-keeper", 600);
    host.ok(SURYA, &["keeper", "take", "surya-keeper"]);
    host.ok(WALLEYE, &["keeper", "renew", "walleye-keeper"]);
    let (code, said) = host.on(SURYA, &["fastboot", "reboot", "now"]);
    assert_eq!(code, 1, "{said}");
    host.ok(WALLEYE, &["keeper", "take", "walleye-keeper"]);
    host.ok(WALLEYE, &["fastboot", "reboot", "now"]);
}

#[test]
fn the_hosts_follow_holding_every_lease_is_no_keeper_of_the_usb() {
    let host = Host::new("follow");
    older_lease(&host, WALLEYE, "lpoco-host-follow", 5);
    host.ok(SURYA, &["fastboot", "reboot", "now"]);
}

#[test]
fn a_boot_waits_while_another_phones_boot_is_under_way() {
    let host = Host::new("waits");
    let state = host.0.join("home/.local/state/devlab");
    std::fs::create_dir_all(&state).unwrap();
    // as a boot step of another phone holds it, with no lease anywhere
    let other = std::fs::File::create(state.join("usb.lock")).unwrap();
    other.lock().unwrap();
    let mut boot = Command::new(env!("CARGO_BIN_EXE_lpoco-lab"))
        .args(["fastboot", "reboot", "now"])
        .current_dir(host.0.join(SURYA))
        .env("HOME", host.0.join("home"))
        .env(
            "PATH",
            format!(
                "{}:{}",
                host.0.join("bin").display(),
                std::env::var("PATH").unwrap()
            ),
        )
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    std::thread::sleep(Duration::from_secs(1));
    assert_eq!(host.told(), "", "nothing is told while the other boots");
    drop(other);
    assert!(boot.wait().unwrap().success());
    assert_eq!(host.told(), "-s xiaomi-surya-serial reboot\n");
}

#[test]
fn a_boot_with_no_lease_anywhere_is_let_through() {
    let host = Host::new("free");
    host.ok(SURYA, &["fastboot", "reboot", "now"]);
    assert!(Path::new(&host.0.join("fastboot-calls")).exists());
}
