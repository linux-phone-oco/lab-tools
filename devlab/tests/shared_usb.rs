//! Two phones on one host run side by side: another phone's keeper lease holds no step of this one. Two device.toml,
//! one HOME; `fastboot` is a stand-in that lists both serials and records what it is told, and the shell is a port
//! nothing listens on.

use std::path::PathBuf;
use std::process::{Command, Stdio};

struct Host(PathBuf);

impl Drop for Host {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

const WALLEYE: &str = "google-walleye";
const SURYA: &str = "xiaomi-surya";

impl Host {
    fn new() -> Host {
        use std::os::unix::fs::PermissionsExt;
        let d = std::env::temp_dir().join(format!("lpoco-usb-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        for phone in [WALLEYE, SURYA] {
            std::fs::create_dir_all(d.join(phone)).unwrap();
            std::fs::write(
                d.join(phone).join("device.toml"),
                format!(
                    "[device]\ncodename = \"{phone}\"\n\
                     [connection]\nuser = \"u\"\naddresses = [\"127.0.0.1\"]\ntransport = \"telnet\"\nshell_port = 1\n\
                     [fastboot]\nserial = \"{phone}-serial\"\nslot_switch = true\nwrites = true\n"
                ),
            )
            .unwrap();
        }
        std::fs::create_dir_all(d.join("bin")).unwrap();
        std::fs::create_dir_all(d.join("home")).unwrap();
        let fastboot = d.join("bin/fastboot");
        // a phone told to boot is missing from one listing, as one that left fastboot and came back: the watch of a
        // boot ends there
        std::fs::write(
            &fastboot,
            format!(
                "#!/bin/sh\n\
                 if [ \"$1\" = devices ]; then\n\
                 for s in {WALLEYE}-serial {SURYA}-serial; do\n\
                 if [ -e {dir}/left-$s ]; then rm {dir}/left-$s; else printf '%s\\tfastboot\\n' $s; fi\n\
                 done; exit 0; fi\n\
                 if [ \"$3\" = boot ]; then : > {dir}/left-$2; fi\n\
                 echo \"$*\" >> {dir}/fastboot-calls\n",
                dir = d.display()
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
}

#[test]
fn another_phones_kept_lease_holds_no_boot_reboot_or_write_of_this_one() {
    let host = Host::new();
    host.ok(WALLEYE, &["keeper", "take", "walleye-keeper"]);
    let image = host.0.join("boot.img").display().to_string();
    for (args, told) in [
        (&["fastboot", "boot", "now", &image][..], " boot "),
        (&["fastboot", "reboot", "now"], " reboot\n"),
        (&["fastboot", "set-active", "now", "a"], " set_active a\n"),
    ] {
        host.ok(SURYA, args);
        assert!(host.told().contains(told), "{args:?}: {}", host.told());
    }
    // these need more phone than this stand-in is: each fails at what it needs, not at the other phone's lease
    for args in [
        &["flash", "now", &image, &image][..],
        &["phone", "reboot"],
        &["kernel", "try", "k"],
    ] {
        let (code, said) = host.on(SURYA, args);
        assert_eq!(code, 1, "{args:?}: {said}");
        assert!(!said.contains(WALLEYE), "{args:?}: {said}");
    }
    // its own lease is all a phone's status speaks of
    assert!(host.ok(SURYA, &["keeper", "status"]).starts_with("free"));
    // a lab machine that ran lpoco 0.66.0 has a `usb.lock` file beside the phones' folders: it is no phone's lease
    std::fs::write(host.0.join("home/.local/state/devlab/usb.lock"), "").unwrap();
    host.ok(WALLEYE, &["keeper", "release", "walleye-keeper"]);
}
