//! `[boot.root]`: the root of ours a default boot enters by itself. The table is read here into what can be used
//! (osfact reads it only), and its steps are the init's last: handover/root.sh, over the hand-over's own check and
//! move (handover/pid1.sh).

use crate::boot::{self, FallBack};
use crate::start::{RESTART2, WORD_WAIT_S};

const STEPS: &str = include_str!("handover/root.sh");

/// The program that finds the root (lpoco-root-finder). bringup does not depend on its crate, which would release
/// the family with every finder release (release-plz.toml); its flags are in root.sh, proven in tests/root_qemu.rs.
const FINDER: &str = "/bin/lpoco-root-finder";

/// The comment of an init with `[boot.root]`, the finder after these words: `initramfs build` reads it.
const FOUND_BY: &str = "# [boot.root]: the root is found by ";

/// The longest ext volume label, and the longest wait the finder takes.
const LABEL_BYTES: usize = 16;
const LONGEST_WAIT_S: u32 = 3600;

/// The programs an init with `[boot.root]` cannot do without, besides restart2 (start.rs): none where it has none.
pub(crate) fn programs(init: &str) -> impl Iterator<Item = &str> {
    init.lines()
        .find_map(|l| l.strip_prefix(FOUND_BY))
        .into_iter()
        .flat_map(|finder| ["/bin/busybox", finder])
}

/// A `[boot.root]` the init can use.
pub(crate) struct Root<'a>(&'a boot::Root);

impl<'a> Root<'a> {
    /// The declared table, refused where the init could not do what it says: without the word to give up by, beside
    /// `[boot] hand_over` (whose ask an init that hands over by itself would never answer), or with a value the
    /// finder or a mount would refuse on the phone.
    pub(crate) fn of(
        declared: &'a boot::Root,
        fall_back: Option<FallBack>,
        hand_over: bool,
    ) -> Result<Root<'a>, String> {
        if fall_back != Some(FallBack::Bootloader) {
            return Err("[boot.root] needs [boot] fall_back = \"bootloader\": where no root is entered it gives that word".into());
        }
        if hand_over {
            return Err("[boot.root] and [boot] hand_over = true: the init hands over to its root by itself and answers no shell's switch_root - one of the two".into());
        }
        let boot::Root {
            partlabel,
            ext4_label,
            path,
            command,
            listen_wait,
            port,
        } = declared;
        let word = |w: &str| !w.is_empty() && !w.chars().any(char::is_control);
        let absolute = |w: &str| word(w) && w.starts_with('/');
        // where the ramdisk's own are mounted, or the root's parts
        let taken = ["proc", "sys", "dev", "run", "bin"];
        let mut parts = path.split('/').filter(|p| !p.is_empty() && *p != ".");
        let folder = absolute(path)
            && parts.clone().all(|p| p != "..")
            && parts.next().is_some_and(|first| !taken.contains(&first));
        for (ok, key, wants) in [
            (word(partlabel), "partlabel", "the name of a partition"),
            (
                word(ext4_label) && ext4_label.len() <= LABEL_BYTES,
                "ext4_label",
                "a volume label of 1 to 16 bytes",
            ),
            (
                folder,
                "path",
                "an absolute folder of the image's own, not under /proc, /sys, /dev, /run or /bin",
            ),
            (absolute(command), "command", "an absolute path in the root"),
            (
                *listen_wait <= LONGEST_WAIT_S,
                "listen_wait",
                "at most 3600 seconds",
            ),
            (*port != 0, "port", "a TCP port"),
        ] {
            if !ok {
                return Err(format!("boot.root.{key}: {wants}"));
            }
        }
        Ok(Root(declared))
    }

    /// Where the root is mounted and entered.
    pub(crate) fn path(&self) -> &str {
        &self.0.path
    }

    /// The init's steps: each word of the device one literal shell word, put in one pass down the text, so that
    /// none of them is read again.
    pub(crate) fn steps(&self) -> Result<String, String> {
        let quoted = |w: &str| {
            shlex::try_quote(w)
                .map(|q| q.into_owned())
                .map_err(|e| format!("boot.root: {w:?} cannot be quoted: {e}"))
        };
        // the text outside and the names inside the marks take turns
        STEPS
            .split('@')
            .enumerate()
            .map(|(n, part)| {
                if n % 2 == 0 {
                    return Ok(part.to_string());
                }
                match part {
                    "FINDER" => Ok(FINDER.to_string()),
                    "RESTART2" => Ok(RESTART2.to_string()),
                    "GIVE" => Ok(WORD_WAIT_S.to_string()),
                    "PARTLABEL" => quoted(&self.0.partlabel),
                    "LABEL" => quoted(&self.0.ext4_label),
                    "PATH" => quoted(&self.0.path),
                    "COMMAND" => quoted(&self.0.command),
                    "LISTEN" => Ok(self.0.listen_wait.to_string()),
                    "PORT" => Ok(self.0.port.to_string()),
                    unknown => Err(format!("root.sh has a mark nothing fills: {unknown}")),
                }
            })
            .collect()
    }
}
