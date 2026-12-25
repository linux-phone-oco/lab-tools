//! The boot format: how a device's kernel and ramdisk become the image its bootloader takes, and how that image
//! is counted back. The device says it in its declaration's `[boot]` table (the header facts, in the words of
//! a device-info file, and the keys of the lab that boots it) and names the format in `format`; a format is one
//! adapter behind [`BootFormat`], looked up by [`format`]. The first adapter is android-bootimg
//! ([`crate::android_bootimg`]). [`Boot`] is the one definition of the table: lpoco-manifest re-exports it.

use crate::android_bootimg::AndroidBootimg;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// The `[boot]` table of a declaration: the header facts of the device's boot image, and the keys the lab that
/// boots it reads (hooks, gadget, waits, the way to the bootloader). A key not declared here is refused.
#[derive(Debug, Clone, Deserialize, PartialEq, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Boot {
    /// the boot format's name (an adapter of [`format`]); android-bootimg when not declared
    #[serde(default = "default_format")]
    pub format: String,
    /// 0 is the only header version this tool packs and checks so far
    #[serde(default)]
    pub header_version: u32,
    #[serde(default)]
    pub base: u32,
    pub kernel_offset: u32,
    pub ramdisk_offset: u32,
    #[serde(default)]
    pub second_offset: u32,
    pub tags_offset: u32,
    pub pagesize: u32,
    /// "A.B.C"; none says the header holds no os words
    pub os_version: Option<String>,
    /// "YYYY-MM"
    pub os_patch_level: Option<String>,
    pub cmdline: String,
    /// the boot partition's size in bytes: an image must fit it
    pub partition_size: Option<u64>,
    /// the qcom,msm-id words the appended device tree must carry
    pub msm_id: Option<Vec<u32>>,
    /// the device tree appended to the kernel, a path under the parts folder
    pub dtb: Option<String>,
    pub kernel_compression: Option<String>,
    pub ramdisk_compression: Option<String>,
    /// the image carries an AVB hash footer (algorithm NONE) filling the boot partition
    #[serde(default)]
    pub avb_footer: bool,
    /// step name to executable (relative to the manifest): `inputs` runs on kernel and ramdisk before packing
    pub hooks: Option<std::collections::BTreeMap<String, String>>,
    /// the USB gadget the bring-up init (`lpoco-bringup initramfs init`) raises: how the phone names itself on the cable
    pub gadget: Option<BootGadget>,
    /// `[[boot.start]]`: the programs the bring-up init starts, in the order given (osfact reads and checks them only)
    #[serde(default)]
    pub start: Vec<Start>,
    /// The bring-up init hands over to a full root when its shell asks: `switch_root ROOT COMMAND [ARG...]` there
    /// asks the init, which as PID 1 checks that the root can be started, ends the ramdisk's shells and services,
    /// moves /proc, /sys and /dev into ROOT and runs busybox's switch_root; the `[[boot.start]]` programs live on.
    /// The line ends 0 where it is taken and 2, saying why, where the init stays. Not declared, the init does not
    /// hand over (osfact reads it only)
    #[serde(default)]
    pub hand_over: bool,
    /// Where the bring-up image sends the phone when a start gives up: `restart`, as when not declared, or
    /// `bootloader` by that word, so a default boot that failed is not started again in a circle (osfact reads it only)
    pub fall_back: Option<FallBack>,
    /// `[boot.root]`: the root of ours a default boot enters by itself (osfact reads it only)
    pub root: Option<Root>,
    /// Seconds the device takes to answer after a boot into a test image (an attended procedure waits this long)
    pub device_wait: Option<u32>,
    /// Seconds the phone takes to come back to its known-good system after a try
    pub back_wait: Option<u32>,
    /// How the lab takes the phone from its Linux to its bootloader: a helper pushed to the phone and the command that
    /// runs it (busybox's `reboot bootloader` drops the argument; the helper hands it to reboot(2) RESTART2)
    pub to_bootloader: Option<ToBootloader>,
}

fn default_format() -> String {
    AndroidBootimg::NAME.to_string()
}

/// `[boot] fall_back`: the restart a start that gives up makes.
#[derive(Debug, Clone, Copy, Deserialize, PartialEq, Eq, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum FallBack {
    /// a plain restart: the bootloader starts what it starts
    Restart,
    /// reboot(2) RESTART2 with the word `bootloader`: the phone stops in its bootloader
    Bootloader,
}

/// `[boot.root]`: with its gadget and network up, the bring-up init looks for a root of ours on the partition
/// (lpoco-root-finder), mounts it without writing to it under a tmpfs overlay and hands over; where it does not, it
/// gives the word `bootloader`. Only with `fall_back = "bootloader"` and `[boot.gadget] shell = false`. Every key is
/// required.
#[derive(Debug, Clone, Deserialize, PartialEq, Eq, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Root {
    /// the name of the partition in its table (GPT), as `[install.partition_write]` says it
    pub partlabel: String,
    /// the ext volume label a whole root of ours has, 1 to 16 bytes
    pub ext4_label: String,
    /// the folder of the image where the root is mounted and entered, as `[install.root]`'s; a petter's `--root`
    pub path: String,
    /// the root's PID 1, by its absolute path in the root
    pub command: String,
    /// seconds the finder serves its line on the port and takes the word there
    pub listen_wait: u32,
    /// the TCP port it does so on
    pub port: u16,
}

/// `[boot.to_bootloader]`: the helper (an `[images.NAME]` with a sha256) the lab pushes to the phone at `to`, and `run`,
/// the command it then runs there as root: `to` first, then plain words.
#[derive(Debug, Clone, Deserialize, PartialEq, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ToBootloader {
    /// the name of the `[images.NAME]` pushed
    pub tool: String,
    /// where it lands on the phone: a file under /tmp/ or /run/ (tmpfs, so nothing touches the card)
    pub to: String,
    /// the command run on the phone: `to`, then arguments
    pub run: String,
}

impl ToBootloader {
    /// Whether the table is one the lab can run; `helper` is what the lab's `[images]` say of the pushed tool.
    pub fn validate(&self, helper: Helper) -> Result<(), String> {
        let at = "boot.to_bootloader";
        let plain = |s: &str| {
            !s.is_empty()
                && s.chars()
                    .all(|c| c.is_ascii_alphanumeric() || "/_.-".contains(c))
        };
        // a scratch place only (it is pushed and run as root: a typo must not overwrite a system file), plain components
        let inside = ["/tmp/", "/run/"]
            .iter()
            .find_map(|p| self.to.strip_prefix(p))
            .is_some_and(|rest| {
                rest.split('/')
                    .all(|c| !c.is_empty() && c != "." && c != "..")
            });
        if !inside || !plain(&self.to) {
            return Err(format!(
                "{at}: to {:?} is not a file under /tmp/ or /run/ (letters, digits and _.- in plain components, no .. and no empty one)",
                self.to
            ));
        }
        let mut words = self.run.split(' ');
        if words.next() != Some(self.to.as_str()) || !words.all(plain) {
            return Err(format!(
                "{at}: run {:?} must be `{}` then arguments of letters, digits and _.-/ separated by single spaces",
                self.run, self.to
            ));
        }
        match helper {
            Helper::Missing => Err(format!(
                "{at}: needs [images.{}] (the helper pushed)",
                self.tool
            )),
            Helper::WithoutSha256 => Err(format!(
                "{at}: [images.{}] needs a sha256 (the helper is run as root)",
                self.tool
            )),
            Helper::Pinned => Ok(()),
        }
    }
}

/// What the lab's `[images]` say of the helper a `[boot.to_bootloader]` pushes (the images are the lab's, not osfact's).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Helper {
    /// no `[images.NAME]`
    Missing,
    /// an `[images.NAME]` with no sha256
    WithoutSha256,
    /// an `[images.NAME]` with a sha256
    Pinned,
}

/// `[boot.gadget]`: what the bring-up init says of the phone on the USB cable. The functions (ACM serial
/// console, ECM network, RNDIS for Windows hosts) and the address (`--net`) are the init's; the names are the device's.
#[derive(Debug, Clone, Deserialize, PartialEq, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BootGadget {
    /// the gadget's USB serial number string (the lab finds the phone by it)
    pub serial: ShellWord,
    /// the USB manufacturer string
    #[serde(default = "default_manufacturer")]
    pub manufacturer: ShellWord,
    /// the USB product string
    pub product: ShellWord,
    /// the word the init's log lines start with (`LABEL: up, kernel ...`)
    #[serde(default = "default_label")]
    pub label: ShellWord,
    /// a second configuration, RNDIS + ACM, for Windows hosts
    #[serde(default = "yes")]
    pub rndis: bool,
    /// the bring-up init's two root shells, telnet on port 23 and `sh` on the serial gadget, both without a password:
    /// started when not declared. With `false` neither is, the port refuses and nothing reads the serial port; only
    /// with `console = "acm"`. `[boot.root]` asks for `false` (osfact reads it only)
    #[serde(default = "yes")]
    pub shell: bool,
    /// a read-only mass-storage LUN the host can read: the init keeps the phone's kernel log and uptime written into it (a log window when the phone has no network yet)
    #[serde(default)]
    pub window: bool,
    /// the serial console: `acm` (the kernel's ACM function, default) or `ffs` (the `ffs-acm` helper over FunctionFS: one interface without CDC descriptors, for kernels whose ACM function is missing; the helper must be in the ramdisk as /bin/ffs-acm and it binds the UDC itself)
    #[serde(default)]
    pub console: Console,
    /// seconds of the one DHCP lease the init's udhcpd gives the lab machine on the cable (udhcpd.conf, written by
    /// `lpoco-bringup initramfs files`); 3600 when not declared, at least 120. After a hand-over the root's own DHCP
    /// server renews it only if it answers for a lease it did not give (dnsmasq: `dhcp-authoritative`): give the
    /// length that server gives
    #[serde(default)]
    pub dhcp_lease: DhcpLease,
}

/// The seconds of a `[boot.gadget] dhcp_lease`: at least dnsmasq's two minutes, so that a root's dnsmasq can give the
/// same length. An hour when not declared.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize, JsonSchema)]
#[serde(try_from = "u32", into = "u32")]
#[schemars(with = "u32", inline, extend("minimum" = 120))]
pub struct DhcpLease(u32);

impl DhcpLease {
    const LEAST: u32 = 120;
}

impl Default for DhcpLease {
    fn default() -> Self {
        DhcpLease(3600)
    }
}

impl TryFrom<u32> for DhcpLease {
    type Error = String;
    fn try_from(seconds: u32) -> Result<Self, String> {
        if seconds < Self::LEAST {
            return Err(format!(
                "a DHCP lease of {seconds} s: at least {} s (dnsmasq gives none shorter)",
                Self::LEAST
            ));
        }
        Ok(DhcpLease(seconds))
    }
}

impl From<DhcpLease> for u32 {
    fn from(lease: DhcpLease) -> u32 {
        lease.0
    }
}

/// Which serial console the bring-up init raises.
#[derive(Debug, Clone, Copy, Default, Deserialize, Serialize, PartialEq, Eq, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Console {
    #[default]
    Acm,
    Ffs,
}

/// A value that goes inside double quotes in a script: not empty, nothing that would end or expand them.
/// Only `new` and the manifest's reader make one, so a `BootGadget` cannot hold a word the init cannot carry.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(try_from = "String", into = "String")]
#[schemars(with = "String", inline)]
pub struct ShellWord(String);

impl ShellWord {
    pub fn new(v: &str) -> Result<ShellWord, String> {
        if v.is_empty()
            || v.chars()
                .any(|c| matches!(c, '"' | '$' | '`' | '\\' | '\n' | '@'))
        {
            return Err(format!(
                "{v:?}: not empty, and none of \" $ ` \\ @ or a line break"
            ));
        }
        Ok(ShellWord(v.to_string()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl From<ShellWord> for String {
    fn from(w: ShellWord) -> String {
        w.0
    }
}

impl TryFrom<String> for ShellWord {
    type Error = String;
    fn try_from(v: String) -> Result<Self, String> {
        ShellWord::new(&v)
    }
}

fn default_manufacturer() -> ShellWord {
    ShellWord("linux-phone-oco".into())
}
fn default_label() -> ShellWord {
    ShellWord("bringup-init".into())
}
fn yes() -> bool {
    true
}

/// `[[boot.start]]`: a program the bring-up init starts in the background, once /proc, /sys and /dev are mounted
/// and before it waits for anything. What the program is for is the device's own business.
#[derive(Debug, Clone, Deserialize, PartialEq, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Start {
    /// a module of the image's /modules.list: the program is started once that module is loaded; when not declared,
    /// after all of them. A module the list did not load (not named in it, its insmod failed, built into the kernel)
    /// is said, and the program is started after all of them
    pub after: Option<ModuleName>,
    /// the program, by its absolute path in the image, and its arguments: each one word, as written
    pub run: Argv,
    /// what the init does when the program ends
    pub on_exit: OnExit,
}

/// What the init does when a program it started ends. It has no default.
#[derive(Debug, Clone, Copy, Deserialize, PartialEq, Eq, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum OnExit {
    /// say in the kernel log that it ended, then restart the machine: sysrq s, sysrq b, reboot(2) last
    Restart,
    /// nothing
    Nothing,
}

/// A program's argument vector: at least the program, named by an absolute path; no word holds a control
/// character (a line break, a NUL), so an entry is one line of the script that starts it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(try_from = "Vec<String>")]
#[schemars(with = "Vec<String>", inline, extend("minItems" = 1))]
pub struct Argv(Vec<String>);

impl Argv {
    /// The words, the program first.
    pub fn words(&self) -> &[String] {
        &self.0
    }

    pub fn program(&self) -> &str {
        &self.0[0]
    }
}

impl TryFrom<Vec<String>> for Argv {
    type Error = String;
    fn try_from(words: Vec<String>) -> Result<Self, String> {
        let program = words.first().ok_or("run names no program")?;
        if !program.starts_with('/') {
            return Err(format!("run: {program:?} is not an absolute path"));
        }
        if let Some(word) = words.iter().find(|w| w.chars().any(char::is_control)) {
            return Err(format!("run: {word:?} holds a control character"));
        }
        Ok(Argv(words))
    }
}

/// A kernel module's name: letters, digits, `_` and `-` (no path, no `.ko`).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(try_from = "String")]
#[schemars(with = "String", inline)]
pub struct ModuleName(String);

impl ModuleName {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for ModuleName {
    type Error = String;
    fn try_from(v: String) -> Result<Self, String> {
        let part_of_a_name = |c: char| c.is_ascii_alphanumeric() || c == '_' || c == '-';
        if v.is_empty() || !v.chars().all(part_of_a_name) {
            return Err(format!(
                "after: {v:?} is not a module's name (letters, digits, _ and -; no path, no .ko)"
            ));
        }
        Ok(ModuleName(v))
    }
}

#[derive(Deserialize)]
struct Declaration {
    boot: Option<Boot>,
}

/// The refusal of a declaration that says no `[boot]`.
const NO_BOOT: &str = "the declaration has no [boot] table";

impl Boot {
    /// The `[boot]` table of a declaration's text.
    pub fn from_declaration(text: &str) -> Result<Boot, String> {
        let d: Declaration = toml::from_str(text).map_err(|e| format!("the declaration: {e}"))?;
        d.boot.ok_or_else(|| NO_BOOT.to_string())
    }

    /// The os words as the header holds them: version << 11 | patch level (0 when none is asked).
    pub fn os_word(&self) -> Result<u32, String> {
        os_word(self.os_version.as_deref(), self.os_patch_level.as_deref())
    }
}

/// The os words as the header holds them for `A.B.C` and `YYYY-MM` (0 for each that is not asked).
pub fn os_word(version: Option<&str>, patch_level: Option<&str>) -> Result<u32, String> {
    let v = version.map(parse_os_version).transpose()?.unwrap_or(0);
    let p = patch_level.map(parse_patch_level).transpose()?.unwrap_or(0);
    Ok((v << 11) | p)
}

/// The os words as `A.B.C` and `YYYY-MM` (none when the word is 0).
pub fn os_words(word: u32) -> (Option<String>, Option<String>) {
    let (v, p) = (word >> 11, word & 0x7ff);
    let version = (v != 0).then(|| format!("{}.{}.{}", v >> 14, (v >> 7) & 127, v & 127));
    let patch = (p != 0).then(|| format!("{}-{:02}", 2000 + (p >> 4), p & 15));
    (version, patch)
}

fn parse_os_version(s: &str) -> Result<u32, String> {
    let parts: Vec<u32> = s
        .split('.')
        .map(|p| {
            p.parse::<u32>()
                .map_err(|_| format!("os_version `{s}` is not A.B.C"))
        })
        .collect::<Result<_, _>>()?;
    if parts.is_empty() || parts.len() > 3 || parts.iter().any(|&p| p > 127) {
        return Err(format!(
            "os_version `{s}` is not A.B.C (each part below 128)"
        ));
    }
    let g = |i: usize| parts.get(i).copied().unwrap_or(0);
    Ok((g(0) << 14) | (g(1) << 7) | g(2))
}

fn parse_patch_level(s: &str) -> Result<u32, String> {
    let bad = || format!("os_patch_level `{s}` is not YYYY-MM");
    let (y, m) = s.split_once('-').ok_or_else(bad)?;
    let (y, m): (u32, u32) = (y.parse().map_err(|_| bad())?, m.parse().map_err(|_| bad())?);
    if !(2000..=2127).contains(&y) || !(1..=12).contains(&m) {
        return Err(bad());
    }
    Ok(((y - 2000) << 4) | m)
}

/// One counted fact: `ok`, a miss (`FAIL`), or a thing the declaration did not ask about (`not measured`).
#[derive(Debug, PartialEq)]
pub enum Verdict {
    Ok(String),
    Fail(String),
    NotMeasured(String),
}

#[derive(Debug, PartialEq)]
pub struct Finding {
    pub name: &'static str,
    pub verdict: Verdict,
}

impl Finding {
    pub fn line(&self) -> String {
        match &self.verdict {
            Verdict::Ok(d) => format!("ok   {}: {d}", self.name),
            Verdict::Fail(d) => format!("FAIL {}: {d}", self.name),
            Verdict::NotMeasured(d) => format!("--   {}: not measured: {d}", self.name),
        }
    }
}

/// A boot format: what a bootloader's image is made of and counted by.
pub trait BootFormat {
    /// The image for these header facts, the kernel (a device tree appended when the device wants one) and the ramdisk.
    fn pack(&self, boot: &Boot, kernel: &[u8], ramdisk: &[u8]) -> Result<Vec<u8>, String>;
    /// What an image must be for the device whose declaration says `boot`, counted fact by fact.
    fn check(&self, image: &[u8], boot: &Boot) -> Vec<Finding>;
}

/// The adapters there are, by the name a declaration gives.
pub const FORMATS: &[&str] = &[AndroidBootimg::NAME];

/// The adapter named `name`.
pub fn format(name: &str) -> Result<Box<dyn BootFormat>, String> {
    match name {
        AndroidBootimg::NAME => Ok(Box::new(AndroidBootimg)),
        other => Err(format!(
            "boot format {other:?} is not one osfact has; it has {}",
            FORMATS.join(", ")
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn os_words_round_trip() {
        let w = os_word(Some("8.1.0"), Some("2020-01")).unwrap();
        assert_eq!(os_words(w), (Some("8.1.0".into()), Some("2020-01".into())));
    }
}

#[cfg(test)]
mod os_word_refusals {
    use super::*;

    #[test]
    fn what_is_not_a_version_or_a_patch_level_is_refused_in_words() {
        for (v, p, said) in [
            (Some("8.x"), None, "os_version `8.x` is not A.B.C"),
            (Some("8.1.200"), None, "each part below 128"),
            (Some("1.2.3.4"), None, "os_version `1.2.3.4`"),
            (None, Some("2020"), "os_patch_level `2020` is not YYYY-MM"),
            (None, Some("1999-05"), "os_patch_level `1999-05`"),
            (None, Some("2020-13"), "os_patch_level `2020-13`"),
        ] {
            let e = os_word(v, p).unwrap_err();
            assert!(e.contains(said), "{e}");
        }
        assert_eq!(os_word(None, None), Ok(0));
    }
}

#[cfg(test)]
mod table_tests {
    use super::*;

    #[test]
    fn the_default_gadget_words_pass_the_one_gate() {
        for w in [default_manufacturer(), default_label()] {
            assert_eq!(ShellWord::new(w.as_str()).unwrap(), w);
        }
    }
}
