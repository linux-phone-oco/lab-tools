//! The acts on the phone and on this machine, each through the tool that owns it: `lpoco lab` (devlab) for the
//! bootloader and for the written root over its connection, image-install for the writes, the plan's own commands
//! for the kept slot's system. Each answers in its own words, which are said and logged.

use crate::declared::{Declared, Slot};
use crate::entered::Entered;
use crate::sum::Sha256;
use lpoco_attended::{
    host, record, retry, say, say_err, signalled, terminal_err, terminal_out, RunInfo,
};
use std::cell::Cell;
use std::io::{Read, Write};
use std::os::unix::process::CommandExt;
use std::process::{Child, Command, ExitStatus, Stdio};
use std::rc::Rc;
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

/// The longest one question of the phone or of a tool may take; a write is bounded by image-install's own waits.
const ASK: Duration = Duration::from_secs(300);
/// Seconds between two looks while something is waited for.
const EVERY: u64 = 2;
/// The least one ask inside a wait is given, however little of the wait is left, so that the last look can answer.
const LAST_LOOK: Duration = Duration::from_secs(5);
/// How long the writer's output is waited for once it has ended: what it started may hold its pipes for ever.
const LAST_WORDS: Duration = Duration::from_secs(10);
/// What stands where the phone's serial would.
const MASK: &str = "{serial}";

/// Copies `from` to `to` as it comes, `secret` replaced: only an end that could be the secret's beginning waits for
/// what follows.
fn copy_masked(mut from: impl Read, mut to: impl Write, secret: &str) {
    let secret = secret.as_bytes();
    let mut held: Vec<u8> = Vec::new();
    let mut chunk = [0u8; 4096];
    // where our own output is gone the pipe is still read to its end: the writer is never cut by it
    let mut gone = false;
    loop {
        let n = match from.read(&mut chunk) {
            Ok(0) | Err(_) => break,
            Ok(n) => n,
        };
        held.extend_from_slice(&chunk[..n]);
        let mut out = Vec::new();
        let mut at = 0;
        if !secret.is_empty() {
            while let Some(i) = held[at..].windows(secret.len()).position(|w| w == secret) {
                out.extend_from_slice(&held[at..at + i]);
                out.extend_from_slice(MASK.as_bytes());
                at += i + secret.len();
            }
        }
        let keep = (1..secret.len())
            .rev()
            .find(|k| held[at..].ends_with(&secret[..*k]))
            .unwrap_or(0);
        out.extend_from_slice(&held[at..held.len() - keep]);
        held.drain(..held.len() - keep);
        gone = gone || to.write_all(&out).and_then(|()| to.flush()).is_err();
    }
    if !gone {
        let _ = to.write_all(&held).and_then(|()| to.flush());
    }
}

/// [`copy_masked`] on a thread of its own, which says when it came to the end.
fn copied_out(
    from: impl Read + Send + 'static,
    to: impl Write + Send + 'static,
    secret: &str,
) -> Receiver<()> {
    let secret = secret.to_string();
    let (done, ended) = channel();
    std::thread::spawn(move || {
        copy_masked(from, to, &secret);
        let _ = done.send(());
    });
    ended
}

/// The end of the writer, however long it takes. It is in a process group of its own, so a signal to this run does
/// not reach it; one that comes is said and logged here, and the run ends by it once the step is done.
fn ended(child: &mut Child, line: &str) -> std::io::Result<ExitStatus> {
    let mut told = false;
    loop {
        if let Some(status) = child.try_wait()? {
            return Ok(status);
        }
        if let Some(signal) = signalled().filter(|_| !told) {
            told = true;
            let waits = format!(
                "{signal}: the write is not cut. image-install runs to its end, bounded by its own waits, and then the way back runs: leave the lab machine on"
            );
            record("waits", line, &waits);
            say_err!("{waits}");
        }
        std::thread::sleep(Duration::from_millis(200));
    }
}

#[derive(Clone)]
pub struct Phone {
    pub run: Rc<RunInfo>,
    pub d: Rc<Declared>,
    /// while something is waited for ([`Phone::wait`]): when that wait ends, which no ask inside it outlasts
    pub until: Cell<Option<Instant>>,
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
    /// The words with the phone's serial taken out: no serial is printed or logged by this procedure.
    pub fn mask(&self, said: &str) -> String {
        match self.d.serial.as_str() {
            "" => said.to_string(),
            serial => said.replace(serial, MASK),
        }
    }

    /// A program run on this machine; its words whatever its status, the serial taken out of them. `limit` none: the
    /// tool bounds itself. Private: what reaches the phone to change it goes through a named call that takes the
    /// table's token ([`Entered`]).
    fn program(
        &self,
        argv: &[String],
        stdin: &str,
        limit: Option<Duration>,
    ) -> Result<Said, String> {
        let (program, args) = argv.split_first().ok_or("an empty command")?;
        let mut command = Command::new(program);
        command.args(args).current_dir(&self.d.folder);
        let line = self.mask(&argv.join(" "));
        let limit = match self.until.get() {
            Some(until) => {
                let left = until
                    .saturating_duration_since(Instant::now())
                    .max(LAST_LOOK);
                Some(limit.map_or(left, |l| l.min(left)))
            }
            None => limit,
        };
        let out = host(command, stdin, limit).map_err(|e| self.mask(&format!("`{line}`: {e}")))?;
        let said = Said {
            status: out.status.code(),
            stdout: self.mask(&String::from_utf8_lossy(&out.stdout)),
            stderr: self.mask(&String::from_utf8_lossy(&out.stderr)),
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
                self.mask(&argv.join(" ")),
                said.status,
                said.both().trim()
            ))
        }
    }

    /// The longest one ask of a program that bounds nothing itself (an `adb shell` on a phone that stopped
    /// answering): a minute, or the whole wait for the root where that is shorter. No ask waits for ever.
    pub fn one_ask(&self) -> Option<Duration> {
        Some(Duration::from_secs(
            u64::from(self.d.table.root_wait).min(60),
        ))
    }

    pub fn lab_argv(&self, words: &[&str]) -> Vec<String> {
        let mut argv = vec![
            self.run.devlab.clone(),
            "--device".into(),
            self.run.device.display().to_string(),
        ];
        argv.extend(words.iter().map(|w| w.to_string()));
        argv
    }

    fn lab(&self, words: &[&str]) -> Result<String, String> {
        self.done(&self.lab_argv(words), "", Some(ASK))
    }

    /// What the judge says of an image it accepted (`lpoco lab judge accepted NAME`): a read of this machine.
    pub fn judge_accepted(&self, name: &str) -> Result<String, String> {
        self.lab(&["judge", "accepted", name])
    }

    /// Two health reports held to each other by the judge (`lpoco lab judge compare ...`): a read of this machine.
    pub fn judge_compare(&self, words: &[&str]) -> Result<Said, String> {
        let mut all = vec!["judge", "compare"];
        all.extend_from_slice(words);
        self.program(&self.lab_argv(&all), "", Some(ASK))
    }

    /// `debugfs` asked of an image file of this machine.
    pub fn debugfs_stat(&self, place: &str, image: &std::path::Path) -> Result<Said, String> {
        let argv = [
            "debugfs".to_string(),
            "-R".into(),
            format!("stat {place}"),
            image.display().to_string(),
        ];
        self.program(&argv, "", None)
    }

    /// The plan's own question of the system the phone runs (`[install.from_android] probe`): whether it answers.
    pub fn probe(&self, argv: &[String]) -> Result<bool, String> {
        Ok(self.program(argv, "", self.one_ask())?.status == Some(0))
    }

    /// The plan's own command that sends that system to its bootloader.
    pub fn send_system_to_bootloader(&self, _: &Entered, argv: &[String]) -> Result<(), String> {
        let said = self.program(argv, "", self.one_ask())?;
        if said.status != Some(0) {
            return Err(format!("`{}` failed: {}", argv.join(" "), said.both()));
        }
        Ok(())
    }

    /// The declared command that marks the kept slot successful: whether it was taken.
    pub fn mark_kept(&self, _: &Entered, argv: &[String]) -> Result<bool, String> {
        Ok(self.program(argv, "", self.one_ask())?.status == Some(0))
    }

    /// The written root marks its slot successful, by the declared line.
    pub fn mark_written(&self, _: &Entered, line: &str) -> Result<(), String> {
        self.root_read(&format!("{line}\n")).map(drop)
    }

    /// The bootloader starts an image from its memory, writing nothing: what it said.
    pub fn boot_from_memory(&self, _: &Entered, image: &str) -> Result<String, String> {
        self.lab(&["fastboot", "boot", "now", image])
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

    pub fn set_active(&self, _: &Entered, slot: Slot) -> Result<(), String> {
        say!(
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
    pub fn restart_from_fastboot(&self, _: &Entered) -> Result<(), String> {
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
        say!("  battery {mv} mV (floor {floor})");
        Ok(())
    }

    /// A script that reads, on the root the phone runs, over the connection the lab declares for it: its standard
    /// output. A line that changes the phone goes through [`Phone::mark_written`] or [`Phone::root_to_fastboot`]. A
    /// dry run reaches no phone: an export logs the script (a `script` line) and gets nothing back.
    pub fn root_read(&self, script: &str) -> Result<String, String> {
        if self.run.dry {
            return lpoco_attended::phone_on(&self.d.table.root).root(script);
        }
        let argv = self.lab_argv(&["phone", "root", "--connection", &self.d.table.root]);
        self.done(&argv, script, Some(ASK))
    }

    pub fn root_answers(&self) -> bool {
        self.root_read("true\n").is_ok()
    }

    /// The sha256 of the first `length` bytes of a partition, read by the root the phone runs.
    pub fn partition_sum(&self, partition: &str, length: u64) -> Result<String, String> {
        // the name is one the plan writes or keeps: image-install's own reader took it, so it is a plain word
        let script = format!(
            "p=/dev/disk/by-partlabel/{partition}; [ -e \"$p\" ] || p=/dev/block/by-name/{partition}; echo \"sum=$(head -c {length} \"$p\" | sha256sum | cut -c 1-64)\"\n"
        );
        let said = self.root_read(&script)?;
        said.split_whitespace()
            .find_map(|w| w.strip_prefix("sum="))
            .filter(|sum| sum.len() == 64)
            .map(str::to_string)
            .ok_or(format!(
                "the sum of {partition} was not read: {:?}",
                said.trim()
            ))
    }

    /// Wait up to `seconds` by the clock for `what`, looking every two: an ask that hangs is cut at the wait's end.
    pub fn wait(
        &self,
        seconds: u32,
        what: &str,
        mut holds: impl FnMut() -> Result<bool, String>,
    ) -> Result<(), String> {
        let late = format!("{what} did not come within {seconds} s");
        let until = Instant::now() + Duration::from_secs(seconds.into());
        let around = self.until.replace(Some(until));
        let tries = seconds / EVERY as u32 + 1;
        let mut last = Err(late.clone());
        let waited = retry(tries, EVERY, || {
            last = match holds() {
                Ok(true) => Ok(()),
                Ok(false) => Err(late.clone()),
                Err(e) => Err(e),
            };
            if last.is_err() && Instant::now() < until {
                return last.clone();
            }
            Ok(())
        });
        self.until.set(around);
        // a failure met at the wait's end says first that the wait is over
        waited.and(last).map_err(|e| {
            if e == late || Instant::now() < until {
                e
            } else {
                format!("{late}: {e}")
            }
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
    pub fn root_to_fastboot(&self, _: &Entered) -> Result<(), String> {
        // the answer is lost with the restart it asks for: what counts is the bootloader's own
        let _ = self.root_read(&format!("{}\n", self.d.table.to_bootloader));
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
    /// reads it from. Its words come as it says them, on this run's own output with the serial taken out: where a
    /// write fails it holds the phone and says how to repair it while it holds, so nothing of it may wait for its
    /// end. It is never cut: it runs in a process group of its own, so neither Ctrl-C nor a closing terminal reaches
    /// it, and a write ends by image-install's own waits.
    pub fn image_install(
        &self,
        _: &Entered,
        plan: &crate::plan::Plan,
        more: &[&str],
    ) -> Result<(), String> {
        self.writer_runs(plan, more)
    }

    /// The write tool's lines for a plan, said by its own dry run: nothing of the phone is touched.
    pub fn image_install_dry_run(
        &self,
        plan: &crate::plan::Plan,
        more: &[&str],
    ) -> Result<(), String> {
        let mut more = more.to_vec();
        more.push("--dry-run");
        self.writer_runs(plan, &more)
    }

    fn writer_runs(&self, plan: &crate::plan::Plan, more: &[&str]) -> Result<(), String> {
        if let Some(signal) = signalled() {
            return Err(format!("stopped by {signal}: no write is begun"));
        }
        // what is written is the plan the gate passed: image-install reads the file at each call
        let is = Sha256::of_file(&plan.file)?;
        if is.as_str() != plan.sha256 {
            return Err(format!(
                "the plan {} has sha256 {is}, and the gate passed it with {}: it changed since it was read, and nothing more is written",
                plan.file.display(),
                plan.sha256
            ));
        }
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
        let mut child = command
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .process_group(0)
            .spawn()
            .map_err(|e| format!("`{line}`: {e}"))?;
        let copied = [
            child
                .stdout
                .take()
                .map(|from| copied_out(from, terminal_out(), &self.d.serial)),
            child
                .stderr
                .take()
                .map(|from| copied_out(from, terminal_err(), &self.d.serial)),
        ];
        let status = ended(&mut child, &line).map_err(|e| format!("`{line}`: {e}"))?;
        let until = Instant::now() + LAST_WORDS;
        for end in copied.into_iter().flatten() {
            let left = until.saturating_duration_since(Instant::now());
            if end.recv_timeout(left) == Err(RecvTimeoutError::Timeout) {
                let held = format!(
                    "image-install ended, and something it started still holds its output after {} s: not waited for",
                    LAST_WORDS.as_secs()
                );
                record("out", &line, &held);
                say_err!("{held}");
                break;
            }
        }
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

#[cfg(test)]
mod tests {
    use super::*;

    /// A reader that gives its pieces one at a time, as a pipe does.
    struct Pieces(Vec<&'static [u8]>);

    impl Read for Pieces {
        fn read(&mut self, into: &mut [u8]) -> std::io::Result<usize> {
            if self.0.is_empty() {
                return Ok(0);
            }
            let piece = self.0.remove(0);
            into[..piece.len()].copy_from_slice(piece);
            Ok(piece.len())
        }
    }

    #[test]
    fn the_serial_is_taken_out_of_what_a_program_says_however_it_is_cut() {
        for pieces in [
            vec![&b"-s SERIAL0001 getvar\nSERIAL0001"[..]],
            vec![&b"-s SER"[..], b"IAL0", b"001 getvar\nS", b"ERIAL0001"],
        ] {
            let mut out = Vec::new();
            copy_masked(Pieces(pieces), &mut out, "SERIAL0001");
            assert_eq!(
                String::from_utf8(out).unwrap(),
                "-s {serial} getvar\n{serial}"
            );
        }
        let mut out = Vec::new();
        copy_masked(Pieces(vec![b"a SERI"]), &mut out, "SERIAL0001");
        assert_eq!(out, b"a SERI");
    }

    /// An output that is gone, as a closed terminal's.
    struct Gone;

    impl Write for Gone {
        fn write(&mut self, _: &[u8]) -> std::io::Result<usize> {
            Err(std::io::ErrorKind::BrokenPipe.into())
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn a_writer_is_read_to_its_end_where_our_output_is_gone() {
        let mut from = Pieces(vec![b"one", b"two", b"three"]);
        copy_masked(&mut from, Gone, "SERIAL0001");
        assert!(from.0.is_empty(), "left unread: {:?}", from.0);
    }
}
