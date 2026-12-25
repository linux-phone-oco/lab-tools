//! The bring-up init: the shell script the phone's initramfs runs as /init, made from the device's
//! `[boot.gadget]` (serial, product, label, whether RNDIS is offered), its `[[boot.start]]` programs and the
//! gadget address. Replaces the init files each phone's lab kept for itself (walleye carried about twenty variants).

use crate::boot::Boot;
use crate::handover;
use crate::initramfs::{rewrite_net, DEFAULT_NET};
use crate::root::Root;
use crate::start;
use lpoco_manifest::{BootGadget, Console};

/// The self-test's check of the console function, by console (`console_check` in files/selftest.sh).
const CONSOLE_CHECK_ACM: &str = "console_check() {
    [ -c /dev/ttyGS0 ] && echo \"SELFTEST ttyGS0 exists (ACM console)\" || fail \"no /dev/ttyGS0\"
}
";
const CONSOLE_CHECK_FFS: &str = "console_check() {
    grep -q usb_f_fs \"${SELFTEST_MODULES:-/modules.list}\" 2>/dev/null \\
        && echo \"SELFTEST ffs function: usb_f_fs is in modules.list\" \\
        || fail \"usb_f_fs is not in /modules.list: the FunctionFS console cannot work\"
}
";

const TEMPLATE: &str = include_str!("init.sh");

const FILES: &[(&str, &str, u32)] = &[
    ("udhcpd.conf", include_str!("files/udhcpd.conf"), 0o644),
    ("udhcpc.script", include_str!("files/udhcpc.script"), 0o755),
    ("selftest.sh", include_str!("files/selftest.sh"), 0o755),
];

const RNDIS: &str = "mkdir -p $G/functions/rndis.usb0 $G/configs/c.2/strings/0x409
echo \"RNDIS + @CONSOLENAME@\" > $G/configs/c.2/strings/0x409/configuration
ln -s $G/functions/rndis.usb0 $G/configs/c.2/
ln -s $G/functions/@CONSOLE@ $G/configs/c.2/
";

/// The log window's function: a 2 MiB read-only LUN in memory, in the first configuration.
const WINDOW: &str =
    "mkdir -p $G/functions/mass_storage.0 || say \"window: mass_storage function failed\"
L=$G/functions/mass_storage.0/lun.0
WIN=/tmp/window.img
dd if=/dev/zero of=$WIN bs=1024 count=2048 2>/dev/null
echo 1 > $L/ro
echo 1 > $L/removable
echo $WIN > $L/file || say \"window: lun file failed\"
ln -s $G/functions/mass_storage.0 $G/configs/c.1/
";

/// The log window's writer, started before the gadget is bound (the host never reads a blank first image): every 5 s the first 64 KiB of the LUN is
/// rewritten in place with the uptime, the command line and the kernel log.
const WINDOW_LOOP: &str = "( while :; do
    { echo \"@LABEL@-LOG up=$(cut -d' ' -f1 /proc/uptime)s\"; echo '--- uname'; uname -a; echo '--- cmdline'; cat /proc/cmdline
      echo '--- kmsg'; dmesg | tail -n 200; } > /tmp/window.txt
    dd if=/tmp/window.txt of=$WIN bs=65536 count=1 conv=notrunc,sync 2>/dev/null
    sleep 5
done ) &
";

/// The kernel's ACM console: bind the controller the init waited for.
const BIND_ACM: &str = "if [ -z \"$UDC\" ]; then
    say \"NO UDC after 60 s: the USB controller did not probe\"
else
    echo \"$UDC\" > $G/UDC && say \"gadget bound to $UDC\" || say \"binding $UDC failed\"
fi
";

/// The FunctionFS console: mount the function, start the helper, which writes the descriptors to ep0 and only then binds the UDC (so the init never does).
const BIND_FFS: &str = "mkdir -p /dev/ffs
if ! mount -t functionfs acm /dev/ffs; then
    say \"functionfs mount failed: the gadget is not bound\"
elif [ -x /bin/ffs-acm ]; then
    /bin/ffs-acm &
    say \"ffs-acm started: it binds the UDC after its descriptors\"
else
    say \"ffs-acm missing: /bin/ffs-acm is not in the ramdisk, the gadget is not bound\"
fi
";

/// The telnet shell, at init.sh's place after the DHCP server.
const TELNET: &str = "telnetd -l /bin/sh -b 172.16.42.1
say \"telnetd on 172.16.42.1:23\"

";

/// What stands there with `[boot.gadget] shell = false`: the self-test is told to hold the port to refusing.
const NO_TELNET: &str = "# [boot.gadget] shell = false: no telnet and no shell on the serial port
export SELFTEST_TELNET=SELFTEST-telnet-refuses

";

/// A shell on the kernel's ACM console for as long as the phone runs (the FunctionFS helper bridges its own).
const SHELL_ACM: &str = "if [ -c /dev/ttyGS0 ]; then
    ( while :; do setsid sh -c 'exec sh </dev/ttyGS0 >/dev/ttyGS0 2>&1'; sleep 1; done ) &
fi
";

/// How long init.sh waits for the USB controller, and then for usb0.
pub(crate) const UDC_WAIT_S: u32 = 60;
pub(crate) const USB0_WAIT_S: u32 = 20;

/// With `[boot.root]`, init.sh's first write once /proc is there: a panic restarts after 10 s also where the command
/// line says no `panic=`, with no watchdog held by anyone.
const PANIC_RESTARTS: &str = "echo 10 > /proc/sys/kernel/panic\n";

/// The self-test is asked for on the command line.
const SELFTEST_ASKED: &str = "grep -q 'bringup.selftest=1' /proc/cmdline && SELFTEST=1\n";

/// The init text for this gadget at 172.16.`net`.1, as the device's `[boot]` says: it starts the `[[boot.start]]`
/// programs; with `hand_over` it hands over to a root when its shell asks, and with `[boot.root]` to the root it finds
/// by itself (handover.rs, root.rs); where it gives up itself, it sends the phone as `fall_back` says, plainly where
/// none is declared. The address is rewritten in the template first, the device's own words after, so a serial that
/// looks like an address comes out as written.
pub fn make(g: &BootGadget, boot: &Boot, net: u8) -> Result<String, String> {
    let root = boot
        .root
        .as_ref()
        .map(|r| Root::of(r, g.shell, boot.fall_back, boot.hand_over, &boot.start))
        .transpose()?;
    let ffs = g.console == Console::Ffs;
    if ffs && !g.shell {
        return Err("[boot.gadget] shell = false with console = \"ffs\": the ffs-acm helper is itself the shell on the serial gadget, and it is what binds the gadget - say console = \"acm\"".into());
    }
    // a root is entered by a phone that has nobody beside it: a panic restarts it, and the self-test, which ends in
    // poweroff, is not taken from the command line
    let (panic, selftest) = match root {
        Some(_) => (PANIC_RESTARTS, ""),
        None => ("", SELFTEST_ASKED),
    };
    let template = TEMPLATE
        .replace("@TELNET@\n", if g.shell { TELNET } else { NO_TELNET })
        .replace("@PANIC@\n", panic)
        .replace("@SELFTEST@\n", selftest)
        .replace("@UDCWAIT@", &UDC_WAIT_S.to_string())
        .replace("@USB0WAIT@", &USB0_WAIT_S.to_string());
    let template = if net == DEFAULT_NET {
        template
    } else {
        let bytes = rewrite_net(template.into_bytes(), net, "init")?;
        String::from_utf8(bytes).map_err(|e| e.to_string())?
    };
    let handover = handover::texts(boot.hand_over, root.as_ref())?;
    let shell = if ffs || !g.shell {
        String::new()
    } else {
        SHELL_ACM.replace("\nfi\n", &format!("\n{}fi\n", handover.shell_loop))
    };
    let window_loop = if g.window {
        format!("{WINDOW_LOOP}{}", handover.window_loop)
    } else {
        String::new()
    };
    let text = template
        .replace("@HANDOVER@\n", &handover.setup)
        .replace("@BIND@\n", if ffs { BIND_FFS } else { BIND_ACM })
        .replace("@SHELL@\n", &shell)
        .replace("@RNDIS@\n", if g.rndis { RNDIS } else { "" });
    let (func, name) = if ffs {
        ("ffs.acm", "FFS-ACM")
    } else {
        ("acm.usb0", "ACM")
    };
    let text = text
        .replace("@WINDOW@\n", if g.window { WINDOW } else { "" })
        .replace("@WINDOWLOOP@\n", &window_loop)
        .replace("@CONSOLE@", func)
        .replace("@CONSOLENAME@", name)
        .replace("@LABEL@", g.label.as_str())
        .replace("@SERIAL@", g.serial.as_str())
        .replace("@MANUFACTURER@", g.manufacturer.as_str())
        .replace("@PRODUCT@", g.product.as_str());
    // an init that enters a root leaves its programs in the emptied ramdisk, as one that hands over when asked
    let lines = start::lines(
        &boot.start,
        g.label.as_str(),
        boot.hand_over || root.is_some(),
        boot.fall_back,
        root.as_ref().map(Root::path),
    )?;
    fill(
        &text,
        [
            ("@STARTFN@\n", &lines.before_modules),
            ("@INSMOD@", lines.insmod),
            ("@START@\n", &lines.after_modules),
            ("@WAIT@\n", &handover.end),
        ],
    )
}

/// The template's marks filled in one pass down the text, in the order they stand: what goes in is never read
/// again, so a program's argument that looks like a mark comes out as written.
fn fill(template: &str, marks: [(&str, &str); 4]) -> Result<String, String> {
    let mut out = String::new();
    let mut rest = template;
    for (mark, value) in marks {
        let (before, after) = rest
            .split_once(mark)
            .ok_or_else(|| format!("the init's template has no {}", mark.trim()))?;
        out.push_str(before);
        out.push_str(value);
        rest = after;
    }
    out.push_str(rest);
    Ok(out)
}

/// The files the init reads beside itself: the DHCP server's one lease, the client script and the self-test,
/// each at 172.16.`net`.x. The self-test checks the console of `gadget` and the lease lasts as it says; with no
/// gadget declared, the ACM console and the default length. Written into `dir` (made when missing); the scripts
/// are executable.
pub fn write_files(
    dir: &std::path::Path,
    net: u8,
    gadget: Option<&BootGadget>,
) -> Result<Vec<&'static str>, String> {
    use std::os::unix::fs::PermissionsExt;
    let console_check = match gadget.map(|g| g.console).unwrap_or_default() {
        Console::Ffs => CONSOLE_CHECK_FFS,
        Console::Acm => CONSOLE_CHECK_ACM,
    };
    let lease = u32::from(gadget.map(|g| g.dhcp_lease).unwrap_or_default()).to_string();
    std::fs::create_dir_all(dir).map_err(|e| format!("cannot make {}: {e}", dir.display()))?;
    let mut names = Vec::new();
    for (name, text, mode) in FILES {
        let text = text
            .replace("@CONSOLECHECK@\n", console_check)
            .replace("@LEASE@", &lease);
        let bytes = if net == DEFAULT_NET {
            text.as_bytes().to_vec()
        } else {
            rewrite_net(text.as_bytes().to_vec(), net, name)?
        };
        let p = dir.join(name);
        std::fs::write(&p, bytes).map_err(|e| format!("cannot write {}: {e}", p.display()))?;
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(*mode))
            .map_err(|e| format!("cannot set the mode of {}: {e}", p.display()))?;
        names.push(*name);
    }
    Ok(names)
}
