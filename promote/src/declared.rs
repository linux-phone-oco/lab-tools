//! `[procedures.promote]`: what a lab declares for the procedure, and the facts of its device.toml the procedure
//! reads, parsed once at the edge. A value of a `[procedures.NAME]` table is a number or a word (lpoco-manifest
//! refuses anything nested), so a list is words apart. A shape the procedure cannot run is refused here, before
//! anything.

use crate::checks::Check;
use crate::rows::{self, Evidence};
use image_install::partlabel::Partlabel;
use serde::Deserialize;
use std::path::{Path, PathBuf};

/// The table, as the lab writes it. What each key is: the crate's README.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Table {
    pub lane: String,
    #[serde(default)]
    pub checks: String,
    pub put_back: Option<String>,
    pub default: Option<String>,
    pub candidate: String,
    pub word: Option<String>,
    #[serde(default)]
    pub join_differs: String,
    pub plan: String,
    pub image_install: Option<String>,
    pub writes: String,
    pub product: String,
    pub kept_slot: Option<String>,
    pub root: String,
    pub to_bootloader: String,
    pub mark: Option<String>,
    pub mark_kept: Option<String>,
    pub root_wait: u32,
    pub verdict_wait: u32,
    pub fastboot_wait: u32,
    #[serde(default)]
    pub expected: String,
    #[serde(default)]
    pub same: String,
    pub hands: String,
    pub no_valid_boot: Option<String>,
    pub shown_write: Option<String>,
    pub shown_good_root: Option<String>,
    pub shown_failing_root: Option<String>,
    pub shown_hanging_root: Option<String>,
    pub shown_lapse: Option<String>,
    pub shown_killed_petter: Option<String>,
    pub read_by: Option<String>,
    pub way_back: Option<String>,
    /// with slots: the plan of the pack that writes the previous composition back to the written slot
    pub previous_plan: Option<String>,
    /// without slots, where the plan writes the root alone: the boot partition it keeps
    pub kept_boot: Option<String>,
    /// words apart, `STEP/MOMENT=KIND:POINTER`: what the lab has shown of the table's cells
    #[serde(default)]
    pub evidence: String,
}

/// A slot of a phone that has two.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Slot {
    A,
    B,
}

impl Slot {
    pub fn letter(self) -> &'static str {
        match self {
            Slot::A => "a",
            Slot::B => "b",
        }
    }

    pub fn other(self) -> Slot {
        match self {
            Slot::A => Slot::B,
            Slot::B => Slot::A,
        }
    }

    pub fn of_letter(letter: &str) -> Option<Slot> {
        match letter.trim().trim_start_matches('_') {
            "a" => Some(Slot::A),
            "b" => Some(Slot::B),
            _ => None,
        }
    }
}

/// What a slot's phone declares, all of it or none.
#[derive(Debug, Clone)]
pub struct Slots {
    /// never written, and what the put-back returns to
    pub kept: Slot,
    /// the line of the written root that marks its slot successful
    pub mark: String,
    /// the command of this machine that marks the kept slot successful once its system is up
    pub mark_kept: ToPhone,
}

/// A command of this machine that reaches this phone and no other: `adb` or `fastboot`, then `-s {serial}`. Nothing
/// else is run that the lab writes: no shell, no other program, nothing that could reach another lab's phone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToPhone(Vec<String>);

impl ToPhone {
    pub fn parse(argv: Vec<String>) -> Result<ToPhone, String> {
        match argv.iter().map(String::as_str).collect::<Vec<_>>().as_slice() {
            // adb and fastboot take the last -s: an option before the command, or a second serial, reaches another phone
            [program @ ("adb" | "fastboot"), "-s", "{serial}", command, rest @ ..]
                if !command.starts_with('-')
                    && (*program == "adb"
                        || !rest
                            .iter()
                            .any(|w| w.starts_with("-s") || w.starts_with("--serial"))) =>
            {
                Ok(ToPhone(argv))
            }
            _ => Err(format!(
                "`{}` is no command to this phone: it begins `adb -s {{serial}}` or `fastboot -s {{serial}}`, and no shell or other program is run for the lab",
                argv.join(" ")
            )),
        }
    }

    pub fn words(&self) -> &[String] {
        &self.0
    }
}

/// A line the written root runs as its administrator: one program and plain arguments, so that what the lab wrote
/// is what is run. No shell reads more into it: no `;`, `&`, `|`, `$`, quote, redirection or second line.
fn plain_line(key: &str, line: &str) -> Result<(), String> {
    let plain = |w: &str| {
        w.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._/=:,+-".contains(&b))
    };
    let mut words = line.split(' ').filter(|w| !w.is_empty());
    let program = words
        .next()
        .is_some_and(|w| !w.starts_with('-') && plain(w));
    if program && words.all(plain) {
        Ok(())
    } else {
        Err(format!(
            "[procedures.promote] {key} = {line:?} is no plain line: one program and arguments of letters, digits and . _ / = : , + -, run as written, with no shell around it"
        ))
    }
}

/// The write tool the lab pins: image-install, by any path to it and by no other name.
fn is_image_install(program: &str) -> bool {
    Path::new(program).file_name() == Some("image-install".as_ref())
}

/// The phone's shape, read off the declared writes.
#[derive(Debug, Clone)]
pub enum Shape {
    Slots(Slots),
    /// partitions written by their names, boot first
    Partitions,
}

/// The declaration, held to what the procedure can run.
#[derive(Debug, Clone)]
pub struct Declared {
    pub table: Table,
    pub shape: Shape,
    /// the partitions written: `NAME_{other}` with slots, partlabels without
    pub writes: Vec<String>,
    /// the folder of device.toml, which relative paths are read from
    pub folder: PathBuf,
    pub serial: String,
    /// `[device] codename`, which the plan names the device by
    pub codename: String,
    pub checks: Vec<Check>,
    pub battery_floor_mv: Option<u32>,
    pub evidence: Vec<Evidence>,
    images_dir: PathBuf,
    images: toml::value::Table,
}

/// `[images.NAME]`, as far as the procedure needs it.
pub struct Image {
    pub path: PathBuf,
    pub sha256: Option<String>,
}

/// Words apart, as a `[procedures.NAME]` value says a list.
pub fn words(text: &str) -> Vec<String> {
    text.split_whitespace().map(str::to_string).collect()
}

impl Declared {
    /// Reads the device.toml the run was given.
    pub fn read(device: &Path) -> Result<Declared, String> {
        let text = std::fs::read_to_string(device)
            .map_err(|e| format!("cannot read {}: {e}", device.display()))?;
        let file: toml::Table =
            toml::from_str(&text).map_err(|e| format!("{}: {e}", device.display()))?;
        let table_of = |name: &str| file.get(name).and_then(toml::Value::as_table);
        let said = table_of("procedures")
            .and_then(|p| p.get("promote"))
            .ok_or("device.toml has no [procedures.promote]")?;
        let serial = table_of("fastboot")
            .and_then(|f| f.get("serial"))
            .and_then(toml::Value::as_str)
            .ok_or("device.toml says no [fastboot] serial")?
            .to_string();
        // before anything reads the table: its words are printed, in refusals too
        let holds_it = |v: &toml::Value| v.as_str().is_some_and(|w| w.contains(&serial));
        if let Some((key, _)) = said
            .as_table()
            .and_then(|t| t.iter().find(|(_, v)| !serial.is_empty() && holds_it(v)))
        {
            return Err(format!(
                "[procedures.promote] {key} holds the phone's serial: what the table says is printed, so a command says {{serial}} and a program reads it from device.toml"
            ));
        }
        let table: Table = said
            .clone()
            .try_into()
            .map_err(|e| format!("[procedures.promote]: {e}"))?;
        let folder = device.parent().unwrap_or(Path::new(".")).to_path_buf();
        let images = table_of("images").cloned().unwrap_or_default();
        let images_dir = expand(
            images
                .get("dir")
                .and_then(toml::Value::as_str)
                .unwrap_or(""),
            &folder,
        );
        let codename = table_of("device")
            .and_then(|d| d.get("codename"))
            .and_then(toml::Value::as_str)
            .ok_or("device.toml says no [device] codename")?
            .to_string();
        let checks = words(&table.checks)
            .iter()
            .map(|said| Check::parse(said))
            .collect::<Result<Vec<_>, _>>()?;
        if table.lane.trim().is_empty() {
            return Err("[procedures.promote] lane is the lab's name of this phone, which records and output say: never its serial".into());
        }
        let (shape, writes) = shape(&table)?;
        let switches = table_of("fastboot")
            .and_then(|f| f.get("slot_switch"))
            .and_then(toml::Value::as_bool)
            .unwrap_or(false);
        if matches!(shape, Shape::Slots(_)) && !switches {
            return Err("device.toml does not say [fastboot] slot_switch = true: `lpoco lab fastboot set-active` refuses without it, and a slot written could be neither made active nor put back".into());
        }
        for (key, seconds) in [
            ("root_wait", table.root_wait),
            ("verdict_wait", table.verdict_wait),
            ("fastboot_wait", table.fastboot_wait),
        ] {
            if seconds == 0 {
                return Err(format!("[procedures.promote] {key} is at least 1 second"));
            }
        }
        let evidence = words(&table.evidence)
            .iter()
            .map(|said| Evidence::parse(said))
            .collect::<Result<Vec<_>, _>>()?;
        Ok(Declared {
            evidence,
            battery_floor_mv: table_of("health")
                .and_then(|h| h.get("battery_floor_mv"))
                .and_then(toml::Value::as_integer)
                .and_then(|n| u32::try_from(n).ok()),
            shape,
            writes,
            table,
            folder,
            serial,
            codename,
            checks,
            images_dir,
            images,
        })
    }

    /// Without slots: the boot partition, the first one written or the one a write of the root alone keeps.
    pub fn boot_partition(&self) -> &str {
        match &self.table.kept_boot {
            Some(kept) => kept,
            None => self.writes.first().map_or("", String::as_str),
        }
    }

    /// Which of the table's three phones this one is.
    pub fn plan_kind(&self) -> rows::Plan {
        match self.shape {
            Shape::Slots(_) => rows::Plan::Slots,
            Shape::Partitions if self.writes.len() == 1 => rows::Plan::RootOnly,
            Shape::Partitions => rows::Plan::BootAndRoot,
        }
    }

    /// What the table takes from this declaration.
    pub fn lab_says(&self) -> rows::Lab {
        rows::Lab {
            previous: self.table.previous_plan.is_some(),
            evidence: self.evidence.clone(),
        }
    }

    /// The words the table is printed with for this phone.
    pub fn names(&self) -> rows::Names {
        let mut names = rows::Names {
            hands: self.table.hands.clone(),
            ..Default::default()
        };
        if let Shape::Slots(slots) = &self.shape {
            names.kept = slots.kept.letter().to_string();
            names.written = slots.kept.other().letter().to_string();
        }
        if let Some(said) = &self.table.no_valid_boot {
            names.no_valid_boot = said.clone();
        }
        names
    }

    /// A path of the table: `~/` is the home, a relative one is from the device.toml's folder.
    pub fn path(&self, path: &str) -> PathBuf {
        expand(path, &self.folder)
    }

    /// `[images.NAME]`: its file.
    pub fn image(&self, name: &str) -> Result<Image, String> {
        let path = self
            .images
            .get(name)
            .and_then(|i| i.get("path"))
            .and_then(toml::Value::as_str)
            .ok_or(format!("device.toml declares no [images.{name}] path"))?;
        Ok(Image {
            path: expand(path, &self.images_dir),
            sha256: self
                .images
                .get(name)
                .and_then(|i| i.get("sha256"))
                .and_then(toml::Value::as_str)
                .map(str::to_string),
        })
    }

    /// The programs the procedure runs on the written root: what its lines name, and lpoco-health's verdict.
    pub fn root_programs(&self) -> Result<Vec<String>, String> {
        let lines = [Some(&self.table.to_bootloader), self.table.mark.as_ref()];
        let mut programs = vec!["lpoco-health".to_string()];
        for line in lines.into_iter().flatten() {
            let program = line.split_whitespace().next().ok_or("a blank command")?;
            programs.push(program.to_string());
        }
        Ok(programs)
    }

    /// The argv with `{serial}` written in.
    pub fn argv(&self, argv: &[String]) -> Vec<String> {
        argv.iter()
            .map(|w| w.replace("{serial}", &self.serial))
            .collect()
    }
}

fn expand(path: &str, from: &Path) -> PathBuf {
    match path.strip_prefix("~/") {
        Some(rest) => Path::new(&std::env::var("HOME").unwrap_or_default()).join(rest),
        None => from.join(path),
    }
}

/// The shape the writes say, and the refusals that need no file: a write nobody makes, a mix of slot and named
/// partitions, a slot phone without its kept slot or its marks.
fn shape(t: &Table) -> Result<(Shape, Vec<String>), String> {
    const AT: &str = "[procedures.promote]";
    let writes = words(&t.writes);
    if writes.is_empty() {
        return Err(format!("{AT} writes names no partition"));
    }
    let slots = writes.iter().filter(|w| w.ends_with("_{other}")).count();
    if slots != 0 && slots != writes.len() {
        return Err(format!(
            "{AT} writes mixes partitions of a slot (NAME_{{other}}) and partitions by name"
        ));
    }
    for write in &writes {
        let base = write.strip_suffix("_{other}").unwrap_or(write);
        Partlabel::parse(base).map_err(|e| format!("{AT} writes {write:?}: {e}"))?;
        if slots == 0 && (base.ends_with("_a") || base.ends_with("_b")) {
            return Err(format!(
                "{AT} writes {write:?}: a slot's partition is written as NAME_{{other}}, never by its letter"
            ));
        }
    }
    plain_line("to_bootloader", &t.to_bootloader)?;
    if let Some(mark) = &t.mark {
        plain_line("mark", mark)?;
    }
    if let Some(program) = t.image_install.as_deref().filter(|p| !is_image_install(p)) {
        return Err(format!(
            "{AT} image_install = {program:?} is not image-install: the write tool is pinned by its path, never replaced by another program"
        ));
    }
    let slot_keys = [
        ("kept_slot", t.kept_slot.is_some()),
        ("mark", t.mark.is_some()),
        ("mark_kept", t.mark_kept.is_some()),
        ("previous_plan", t.previous_plan.is_some()),
    ];
    if slots == 0 {
        if let Some((key, _)) = slot_keys.iter().find(|(_, is)| *is) {
            return Err(format!(
                "{AT} {key} is a phone's with slots, and writes names no partition of one"
            ));
        }
        if t.put_back.as_deref().is_none_or(|p| p.trim().is_empty()) {
            return Err(format!(
                "{AT} put_back names no command: a phone without slots is written only where the command that puts its partitions back is declared"
            ));
        }
        match (&t.kept_boot, writes.len()) {
            (None, 1) => return Err(format!(
                "{AT} kept_boot names no partition: a write of the root alone keeps the boot partition and reads its sum before and after"
            )),
            (Some(kept), 1) if !writes.contains(kept) => {
                Partlabel::parse(kept).map_err(|e| format!("{AT} kept_boot {kept:?}: {e}"))?;
            }
            (Some(_), _) => return Err(format!(
                "{AT} kept_boot is declared where writes names one partition, the root's, and not the boot partition itself"
            )),
            (None, _) => {}
        }
        return Ok((Shape::Partitions, writes));
    }
    if t.kept_boot.is_some() {
        return Err(format!("{AT} kept_boot is a phone's without slots"));
    }
    if t.put_back.is_some() {
        return Err(format!(
            "{AT} put_back is a phone's without slots: a phone with slots is put back by its kept slot, which this procedure does"
        ));
    }
    let missing =
        |key: &str| format!("{AT} {key} is needed where writes names a slot's partitions");
    let kept = t.kept_slot.as_deref().ok_or_else(|| missing("kept_slot"))?;
    let kept = match kept {
        "a" => Slot::A,
        "b" => Slot::B,
        other => return Err(format!("{AT} kept_slot = {other:?}: a slot is a or b")),
    };
    let mark = t.mark.clone().ok_or_else(|| missing("mark"))?;
    let mark_kept = words(t.mark_kept.as_deref().ok_or_else(|| missing("mark_kept"))?);
    if mark.trim().is_empty() || mark_kept.is_empty() {
        return Err(format!("{AT} mark and mark_kept each name a command"));
    }
    let mark_kept = ToPhone::parse(mark_kept).map_err(|e| format!("{AT} mark_kept: {e}"))?;
    Ok((
        Shape::Slots(Slots {
            kept,
            mark,
            mark_kept,
        }),
        writes,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn table(writes: &str, more: &str) -> Table {
        toml::from_str(&format!(
            "lane = \"l\"\ncandidate = \"c\"\nplan = \"p\"\nwrites = {writes:?}\nproduct = \"x\"\nroot = \"r\"\n\
             to_bootloader = \"t\"\nroot_wait = 1\nverdict_wait = 1\nfastboot_wait = 1\nhands = \"h\"\n{more}"
        ))
        .unwrap()
    }

    const SLOT_KEYS: &str =
        "kept_slot = \"b\"\nmark = \"m\"\nmark_kept = \"adb -s {serial} shell k\"\n";
    const PUT_BACK: &str = "put_back = \"procedures/put-back.rs\"\n";

    #[test]
    fn the_shape_is_what_the_writes_say_and_what_cannot_be_run_is_refused() {
        let slots = table("boot_{other} system_{other}", SLOT_KEYS);
        assert!(matches!(shape(&slots), Ok((Shape::Slots(_), _))));
        let named = table("boot userdata", PUT_BACK);
        assert!(matches!(shape(&named), Ok((Shape::Partitions, _))));
        for (writes, more, said) in [
            ("boot_{other} userdata", SLOT_KEYS, "mixes"),
            ("boot_a", "", "never by its letter"),
            ("persist", "", "nobody writes it"),
            ("xbl_{other}", SLOT_KEYS, "nobody writes it"),
            ("modem_{other}", SLOT_KEYS, "nobody writes it"),
            ("boot_{other}", "", "kept_slot is needed"),
            ("boot", "kept_slot = \"b\"\n", "a phone's with slots"),
            ("", "", "names no partition"),
            ("boot userdata", "", "put_back names no command"),
        ] {
            let refused = shape(&table(writes, more)).map(|_| ()).unwrap_err();
            assert!(refused.contains(said), "{writes:?}: {refused}");
        }
    }

    #[test]
    fn a_line_the_root_runs_is_one_program_with_plain_arguments_and_the_writer_is_image_install() {
        for line in [
            "restart2 --command bootloader",
            "qbootctl -m",
            "/usr/bin/x a=1:2,3",
        ] {
            assert_eq!(plain_line("mark", line), Ok(()), "{line}");
        }
        for line in [
            "",
            "-x",
            "qbootctl -m; dd if=/dev/zero of=/dev/sda",
            "a && b",
            "a | b",
            "a $(b)",
            "a `b`",
            "a > /dev/sda",
            "a\nb",
            "sh -c 'x'",
        ] {
            assert!(plain_line("mark", line).is_err(), "{line:?}");
        }
        let with = |program: &str| {
            shape(&table(
                "boot userdata",
                &format!("{PUT_BACK}image_install = {program:?}\n"),
            ))
            .map(|_| ())
        };
        assert_eq!(
            with("/nix/store/x-image-install-0.3.0/bin/image-install"),
            Ok(())
        );
        assert!(with("/bin/sh")
            .unwrap_err()
            .contains("is not image-install"));
    }

    #[test]
    fn the_command_run_for_the_lab_reaches_this_phone_by_adb_or_fastboot_and_nothing_else_does() {
        let parse = |line: &str| ToPhone::parse(words(line));
        assert!(parse("adb -s {serial} shell bootctl mark-boot-successful").is_ok());
        assert!(parse("fastboot -s {serial} getvar product").is_ok());
        for line in [
            "sh -c 'adb -s OTHER shell x' -s {serial}",
            "ssh user@phone -s {serial}",
            "/usr/bin/adb -s {serial} shell x",
            "adb -s OTHER shell -s {serial}",
            "adb -s {serial}",
            "adb shell x",
            "adb -s {serial} -s OTHER shell x",
            "adb -s {serial} -t 1 shell x",
            "fastboot -s {serial} getvar product -s OTHER",
            "fastboot -s {serial} getvar --serial=OTHER product",
        ] {
            assert!(parse(line).is_err(), "{line}");
        }
    }
}
