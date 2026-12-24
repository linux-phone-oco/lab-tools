//! The acts on the phone and on this machine, each through the tool that owns it: `lpoco lab` (devlab) for the
//! bootloader and for the written root over its connection, image-install for the writes, the plan's own commands
//! for the kept slot's system. Each answers in its own words, which are said and logged.

use crate::declared::{Declared, Slot};
use lpoco_attended::{host, record, retry, RunInfo};
use std::process::Command;
use std::rc::Rc;
use std::time::Duration;

/// The longest one question of the phone or of a tool may take; a write is bounded by image-install's own waits.
const ASK: Duration = Duration::from_secs(300);
/// Seconds between two looks while something is waited for.
const EVERY: u64 = 2;

#[derive(Clone)]
pub struct Phone {
    pub run: Rc<RunInfo>,
    pub d: Rc<Declared>,
}

/// What a program said, when it ended.
pub struct Said {
    pub status: Option<i32>,
    pub stdout: String,
    pub stderr: String,
}

impl Said {
    pub fn both(&self) -> String {
        format!("{}{}", self.stdout, self.stderr)
    }
}

impl Phone {
    /// A program run on this machine; its words whatever its status. `limit` none: the tool bounds itself.
    pub fn program(
        &self,
        argv: &[String],
        stdin: &str,
        limit: Option<Duration>,
    ) -> Result<Said, String> {
        let (program, args) = argv.split_first().ok_or("an empty command")?;
        let mut command = Command::new(program);
        command.args(args).current_dir(&self.d.folder);
        let line = argv.join(" ");
        let out = host(command, stdin, limit).map_err(|e| format!("`{line}`: {e}"))?;
        let said = Said {
            status: out.status.code(),
            stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
            stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
        };
        record("out", &line, said.both().trim());
        Ok(said)
    }

    /// As [`Phone::program`], refused unless it ended with status 0.
    fn done(
        &self,
        argv: &[String],
        stdin: &str,
        limit: Option<Duration>,
    ) -> Result<String, String> {
        let said = self.program(argv, stdin, limit)?;
        if said.status == Some(0) {
            Ok(said.stdout)
        } else {
            Err(format!(
                "`{}` ended with status {:?}: {}",
                argv.join(" "),
                said.status,
                said.both().trim()
            ))
        }
    }

    fn lab_argv(&self, words: &[&str]) -> Vec<String> {
        let mut argv = vec![
            self.run.devlab.clone(),
            "--device".into(),
            self.run.device.display().to_string(),
        ];
        argv.extend(words.iter().map(|w| w.to_string()));
        argv
    }

    pub fn lab(&self, words: &[&str]) -> Result<String, String> {
        self.done(&self.lab_argv(words), "", Some(ASK))
    }

    pub fn lab_said(&self, words: &[&str]) -> Result<Said, String> {
        self.program(&self.lab_argv(words), "", Some(ASK))
    }

    /// Whether the phone answers in its bootloader now (`lpoco lab fastboot state`).
    pub fn in_fastboot(&self) -> Result<bool, String> {
        let said = self.lab(&["fastboot", "state"])?;
        Ok(said
            .lines()
            .next()
            .is_some_and(|l| l.ends_with("is in fastboot")))
    }

    pub fn getvar(&self, name: &str) -> Result<String, String> {
        // devlab prints the value, or fails naming what fastboot said
        let said = self.lab(&["fastboot", "getvar", name])?;
        Ok(said
            .lines()
            .last()
            .unwrap_or("")
            .rsplit(": ")
            .next()
            .unwrap_or("")
            .trim()
            .to_string())
    }

    pub fn current_slot(&self) -> Result<Slot, String> {
        let said = self.getvar("current-slot")?;
        Slot::of_letter(&said).ok_or(format!("the bootloader names no current slot: {said:?}"))
    }

    pub fn slot_flag(&self, name: &str, slot: Slot) -> Result<String, String> {
        self.getvar(&format!("{name}:{}", slot.letter()))
    }

    /// The slot holds the mark, and the bootloader has not given it up.
    pub fn slot_is_good(&self, slot: Slot) -> Result<(), String> {
        let letter = slot.letter();
        for (flag, wanted) in [("slot-successful", "yes"), ("slot-unbootable", "no")] {
            let is = self.slot_flag(flag, slot)?;
            if is != wanted {
                return Err(format!("{flag}:{letter} is {is}, not {wanted}"));
            }
        }
        Ok(())
    }

    pub fn set_active(&self, slot: Slot) -> Result<(), String> {
        println!(
            "{}",
            self.lab(&["fastboot", "set-active", "now", slot.letter()])?
                .trim()
        );
        let now = self.current_slot()?;
        if now != slot {
            return Err(format!(
                "after set_active {} the bootloader's current slot is {}",
                slot.letter(),
                now.letter()
            ));
        }
        Ok(())
    }

    /// Leaves the bootloader to what it starts.
    pub fn restart_from_fastboot(&self) -> Result<(), String> {
        self.lab(&["fastboot", "reboot", "now"]).map(drop)
    }

    /// The product the bootloader says, held to the declared one: another phone is never written.
    pub fn is_this_phone(&self) -> Result<(), String> {
        let product = self.getvar("product")?;
        if product != self.d.table.product {
            return Err(format!(
                "the phone in the bootloader says product {product}, [procedures.promote] product is {}",
                self.d.table.product
            ));
        }
        Ok(())
    }

    /// The battery at or above `[health] battery_floor_mv`, asked in the bootloader.
    pub fn battery_is_enough(&self) -> Result<(), String> {
        let Some(floor) = self.d.battery_floor_mv else {
            return Err("device.toml says no [health] battery_floor_mv: a write is not begun on a battery nobody read".into());
        };
        let said = self.getvar("battery-voltage")?;
        let mv: u32 = said
            .chars()
            .take_while(char::is_ascii_digit)
            .collect::<String>()
            .parse()
            .map_err(|_| format!("battery-voltage says {said:?}, no number of millivolts"))?;
        if mv < floor {
            return Err(format!(
                "the battery is at {mv} mV, below [health] battery_floor_mv {floor}: charge it first"
            ));
        }
        println!("  battery {mv} mV (floor {floor})");
        Ok(())
    }

    /// A script on the written root, over the connection the lab declares for it: its standard output.
    pub fn root_sh(&self, script: &str) -> Result<String, String> {
        let argv = self.lab_argv(&["phone", "root", "--connection", &self.d.table.root]);
        self.done(&argv, script, Some(ASK))
    }

    pub fn root_answers(&self) -> bool {
        self.root_sh("true\n").is_ok()
    }

    /// Wait up to `seconds` for `what`, looking every two.
    pub fn wait(
        &self,
        seconds: u32,
        what: &str,
        mut holds: impl FnMut() -> Result<bool, String>,
    ) -> Result<(), String> {
        let tries = seconds / EVERY as u32 + 1;
        retry(tries, EVERY, || match holds() {
            Ok(true) => Ok(()),
            Ok(false) => Err(format!("{what} did not come within {seconds} s")),
            Err(e) => Err(e),
        })
    }

    pub fn wait_for_root(&self) -> Result<(), String> {
        self.wait(self.d.table.root_wait, "the written root's answer", || {
            Ok(self.root_answers())
        })
    }

    pub fn wait_for_fastboot(&self) -> Result<(), String> {
        self.wait(
            self.d.table.fastboot_wait,
            "the phone in its bootloader",
            || self.in_fastboot(),
        )
    }

    /// The written root is told to go to its bootloader by the word, and seen there.
    pub fn root_to_fastboot(&self) -> Result<(), String> {
        // the answer is lost with the restart it asks for: what counts is the bootloader's own
        let _ = self.root_sh(&format!("{}\n", self.d.table.to_bootloader));
        self.wait_for_fastboot()
    }

    fn writer(&self) -> String {
        self.d
            .table
            .image_install
            .clone()
            .unwrap_or_else(|| "image-install".into())
    }

    /// image-install runs the plan (or one partition of it) on this phone, told its serial in the variable the plan
    /// reads it from. Its words come as it says them, on this run's own output: where a write fails it holds the
    /// phone and says how to repair it while it holds, so nothing of it may wait for its end. It is never cut: a
    /// write ends by image-install's own waits.
    pub fn image_install(&self, plan: &crate::plan::Plan, more: &[&str]) -> Result<(), String> {
        let program = self.writer();
        let mut command = Command::new(&program);
        command
            .args(["run", "now", "--plan"])
            .arg(&plan.file)
            .args(more)
            .env(&plan.serial_env, &self.d.serial)
            .current_dir(&self.d.folder);
        let line = format!(
            "{program} run now --plan {} {}",
            plan.file.display(),
            more.join(" ")
        );
        record("run", &line, "");
        let status = command.status().map_err(|e| format!("`{line}`: {e}"))?;
        record("out", &line, &status.to_string());
        if status.success() {
            Ok(())
        } else {
            Err(format!(
                "image-install failed ({status}): its words are above, and every line it sent is in install.log beside the plan"
            ))
        }
    }

    /// The write tool's version, as records name it.
    pub fn write_tool(&self) -> Result<String, String> {
        let said = self.done(&[self.writer(), "--version".into()], "", Some(ASK))?;
        Ok(said.trim().to_string())
    }
}
