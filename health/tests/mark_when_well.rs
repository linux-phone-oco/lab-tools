//! `lpoco-health mark-when-well`: the booted slot is marked successful only on the judge's `well`, only by its
//! letter, only when the running image is the one the slot's boot partition holds - run on made-up phones
//! (phone/mod.rs) whose qbootctl writes down what it is asked. The images are packed by osfact as lpoco-bringup packs
//! them, so their words are the builder's own.

mod phone;

use osfact::android_bootimg::{pack, read};
use phone::{fixture, Phone, WALLEYE};
use serde_json::{json, Value};

/// A boot image whose command line asks for its word, with `ramdisk`; and the line its header holds.
fn image(ramdisk: &[u8]) -> (Vec<u8>, String) {
    let declared = serde_json::from_value(json!({
        "kernel_offset": 0x8000, "ramdisk_offset": 0x100_0000, "tags_offset": 0x100, "pagesize": 4096,
        "cmdline": "clk_ignore_unused panic=5 lpoco.image=auto",
    }))
    .unwrap();
    let bytes = pack(&declared, b"a stand-in kernel", ramdisk).unwrap();
    let header = read(&bytes).unwrap().header.cmdline;
    let end = header.iter().position(|&c| c == 0).unwrap();
    let line = String::from_utf8(header[..end].to_vec()).unwrap();
    assert!(!line.ends_with("=auto"), "{line}");
    (bytes, line)
}

/// What the bootloader hands a kernel started from the image whose header holds `line`.
fn handed(line: &str, bootloader: &str) -> String {
    format!("{line} {}\n", fixture(bootloader).trim_end())
}

/// What the stand-in qbootctl prints once a slot is marked: `slot`'s Successful is 1.
fn print(slot: char, successful: u8, bootable: u8) -> String {
    let mut inside = false;
    fixture("came-up/qbootctl-print")
        .lines()
        .map(|l| {
            if l.starts_with("SLOT _") {
                inside = l == format!("SLOT _{slot}:");
            }
            match l.split_once(':') {
                Some(("\tSuccessful  ", _)) if inside => format!("\tSuccessful  : {successful}\n"),
                Some(("\tBootable    ", _)) if inside => format!("\tBootable    : {bootable}\n"),
                _ => format!("{l}\n"),
            }
        })
        .collect()
}

/// Walleye booted from slot a's own image and well, its slot not yet marked.
fn unmarked(name: &str) -> Phone {
    let phone = Phone::walleye(name);
    let (bytes, line) = image(b"the ramdisk of slot a");
    phone.put_bytes("dev/sda11", &bytes);
    phone.put(
        "proc/cmdline",
        &handed(&line, "came-up/walleye-slot-a-cmdline"),
    );
    phone.put("usr/bin/qbootctl-marked", &print('a', 1, 1));
    phone
}

trait Marking {
    fn marks(&self) -> (i32, Value);
    fn says(&self, outcome: &str, code: i32) -> Value;
    /// What qbootctl was asked besides printing.
    fn ran(&self) -> Option<String>;
    /// What systemctl was asked to restart.
    fn asked(&self) -> Option<String>;
}

impl Marking for Phone {
    fn marks(&self) -> (i32, Value) {
        self.asks(&["mark-when-well"])
    }

    fn says(&self, outcome: &str, code: i32) -> Value {
        let (got, answer) = self.marks();
        assert_eq!(
            (answer["outcome"].as_str().unwrap(), got),
            (outcome, code),
            "{}: {answer:#}",
            self.root.display()
        );
        answer
    }

    fn ran(&self) -> Option<String> {
        self.read("usr/bin/qbootctl-ran")
    }

    fn asked(&self) -> Option<String> {
        self.read("usr/bin/asked")
    }
}

#[test]
fn a_slot_that_came_up_well_is_marked_once_by_its_letter() {
    let phone = unmarked("mark");
    let answer = phone.says("marked", 0);
    assert_eq!(answer["slot"], "a");
    assert_eq!(answer["came_up"]["verdict"], "well");
    assert!(answer["$schema"]
        .as_str()
        .unwrap()
        .ends_with("mark-when-well.schema.json"));
    assert_eq!(phone.ran().as_deref(), Some("-m a\n"));

    let again = phone.says("already_successful", 0);
    assert!(again.get("came_up").is_none(), "{again:#}");
    assert_eq!(phone.ran().as_deref(), Some("-m a\n"));
}

#[test]
fn the_second_slot_is_marked_by_its_own_letter() {
    let (bytes, line) = image(b"the ramdisk of slot b");
    let cmdline = handed(&line, "came-up/walleye-slot-b-cmdline");
    let phone = Phone::new("mark-b", &WALLEYE, "sda43", &cmdline);
    phone.qbootctl();
    phone.put("usr/bin/qbootctl-print", &print('b', 0, 1));
    phone.put("usr/bin/qbootctl-marked", &print('b', 1, 1));
    phone.put_bytes("dev/sda32", &bytes);
    phone.says("marked", 0);
    assert_eq!(phone.ran().as_deref(), Some("-m b\n"));
}

#[test]
fn nothing_is_marked_until_came_up_says_well() {
    type Break = fn(&Phone);
    let broken: [(&str, Break); 5] = [
        ("unhealthy", |p| {
            p.put("etc/lpoco-health/health.env", "GAPS=''\n")
        }),
        ("beat-failed", |p| p.shows("show-failed")),
        ("inside-the-window", |p| {
            p.put("proc/uptime", "200.00 7.00\n");
            p.put("run/phone/lease", "800\n");
        }),
        ("unguarded", |p| p.put("dev/kmsg", "6,1,1,-;booting\n")),
        ("sources-disagree", |p| {
            p.put("proc/device-tree/firmware/android/slot_suffix", "_b\0")
        }),
    ];
    for (name, wrong) in broken {
        let phone = unmarked(&format!("mark-{name}"));
        wrong(&phone);
        phone.says("unmarked", 4);
        assert_eq!(phone.ran(), None, "{name}");
        assert_eq!(phone.asked(), None, "{name}");
    }
}

#[test]
fn an_image_that_is_not_the_slots_own_is_never_marked() {
    let other = unmarked("mark-other-image");
    other.put_bytes("dev/sda11", &image(b"another ramdisk").0);

    let wordless = unmarked("mark-no-word");
    wordless.put("proc/cmdline", &fixture("came-up/walleye-slot-a-cmdline"));

    // an image packed by a tool that does not stamp: the same literal word on both sides
    let unstamped = unmarked("mark-unstamped");
    let (mut bytes, line) = image(b"the ramdisk of slot a");
    let word = line.rsplit('=').next().unwrap().as_bytes().to_vec();
    let at = bytes.windows(word.len()).position(|w| w == word).unwrap();
    bytes[at..at + word.len()].copy_from_slice(b"0000000000000000");
    unstamped.put_bytes("dev/sda11", &bytes);
    unstamped.put(
        "proc/cmdline",
        &handed(
            "lpoco.image=0000000000000000",
            "came-up/walleye-slot-a-cmdline",
        ),
    );

    // the header's word is right and the partition's ramdisk is not the one it names
    let changed = unmarked("mark-changed-content");
    let (mut bytes, _) = image(b"the ramdisk of slot a");
    let ramdisk = bytes.windows(8).position(|w| w == b"the ramd").unwrap();
    bytes[ramdisk] ^= 1;
    changed.put_bytes("dev/sda11", &bytes);

    for phone in [other, wordless, unstamped, changed] {
        let answer = phone.says("refused", 4);
        assert_eq!(answer["came_up"]["verdict"], "well", "{answer:#}");
        assert_eq!(phone.ran(), None, "{answer:#}");
    }
}

#[test]
fn an_unbootable_slot_is_never_marked() {
    // qbootctl -m would clear the unbootable flag first (qbootctl 0.2.2, mark_boot_successful)
    let phone = unmarked("mark-unbootable");
    phone.put("usr/bin/qbootctl-print", &print('a', 0, 0));
    phone.says("refused", 4);
    assert_eq!(phone.ran(), None);
}

#[test]
fn a_mark_that_does_not_read_back_is_a_failure_and_is_not_written_again_in_this_start() {
    let phone = unmarked("mark-not-taken");
    phone.gone("usr/bin/qbootctl-marked");
    phone.says("failed", 2);
    let again = phone.says("failed", 2);
    assert!(again["why"].as_str().unwrap().contains("once"), "{again:#}");
    assert_eq!(phone.ran().as_deref(), Some("-m a\n"));
    phone.put("usr/bin/state-lpoco-mark.timer", "active\n");
    let line = phone.runs(&["mark-when-well", "check"]).1;
    assert!(
        line.starts_with("fail boot-slot-mark power slot a: unmarked"),
        "{line}"
    );

    // a command that fails and leaves the slot unmarked is a failure too
    let refused = unmarked("mark-command-failed");
    refused.gone("usr/bin/qbootctl-marked");
    refused.put("usr/bin/qbootctl-exit", "1\n");
    refused.says("failed", 2);
    refused.says("failed", 2);
    assert_eq!(refused.ran().as_deref(), Some("-m a\n"));
}

#[test]
fn a_command_that_fails_with_the_flag_set_is_a_mark_partly_written_for_the_whole_start() {
    let phone = unmarked("mark-partly");
    phone.put("usr/bin/qbootctl-exit", "1\n");
    for _ in 0..2 {
        let answer = phone.says("partly_written", 2);
        let why = answer["why"].as_str().unwrap();
        assert!(why.contains("not known"), "{answer:#}");
    }
    assert_eq!(phone.ran().as_deref(), Some("-m a\n"));

    phone.put("usr/bin/state-lpoco-mark.timer", "active\n");
    let line = phone.runs(&["mark-when-well", "check"]).1;
    assert!(
        line.starts_with("fail boot-slot-mark power slot a: "),
        "{line}"
    );
}

#[test]
fn a_write_that_cannot_be_noted_is_not_made() {
    let phone = unmarked("mark-unnoted");
    // the folder of the note is a file: the note cannot be written
    phone.put("run/lpoco-health", "");
    phone.says("failed", 2);
    assert_eq!(phone.ran(), None);
}

/// Where the root notes its one write of the slot.
const NOTE: &str = "run/lpoco-health/slot-written";

#[test]
fn a_note_claimed_by_another_writes_nothing() {
    // two runs at once: what stands in the way of the claim cannot be read at all, as a note not yet written
    let phone = unmarked("mark-claimed");
    std::fs::create_dir_all(phone.root.join("run/lpoco-health")).unwrap();
    std::os::unix::fs::symlink("not-yet", phone.root.join(NOTE)).unwrap();
    phone.says("failed", 2);
    assert_eq!(phone.ran(), None);
}

#[test]
fn a_note_that_says_nothing_claims_no_mark_and_no_second_write() {
    let empty = unmarked("mark-note-empty");
    empty.put(NOTE, "");
    let unreadable = unmarked("mark-note-unreadable");
    unreadable.put(&format!("{NOTE}/a-folder-where-the-note-is"), "");

    for phone in [empty, unreadable] {
        let answer = phone.says("failed", 2);
        assert!(
            answer["why"].as_str().unwrap().contains("not seen"),
            "{answer:#}"
        );
        assert_eq!(phone.ran(), None, "{answer:#}");

        phone.put("usr/bin/qbootctl-print", &print('a', 1, 1));
        phone.says("partly_written", 2);
        phone.put("usr/bin/state-lpoco-mark.timer", "active\n");
        let line = phone.runs(&["mark-when-well", "check"]).1;
        assert!(
            line.starts_with("fail boot-slot-mark power slot a: successful"),
            "{line}"
        );
    }
}

#[test]
fn a_mark_that_ended_well_and_reads_back_only_later_is_the_slots() {
    let phone = unmarked("mark-read-back-later");
    phone.put("usr/bin/qbootctl-marked", "not a print\n");
    let answer = phone.says("failed", 2);
    assert!(
        answer["why"].as_str().unwrap().contains("read back"),
        "{answer:#}"
    );
    phone.put("usr/bin/qbootctl-print", &print('a', 1, 1));
    phone.says("already_successful", 0);
    assert_eq!(phone.ran().as_deref(), Some("-m a\n"));
}

#[test]
fn nothing_restarts_in_a_start_where_a_write_was_noted() {
    let phone = unmarked("mark-deadline-after-write");
    phone.gone("usr/bin/qbootctl-marked");
    phone.put("etc/lpoco-health/mark.env", DEADLINE);
    phone.says("failed", 2);
    // a later beat is not well any more, past the deadline
    phone.put("etc/lpoco-health/health.env", "GAPS=''\n");
    let answer = phone.says("unmarked", 4);
    assert!(
        answer["why"].as_str().unwrap().contains("no restart"),
        "{answer:#}"
    );
    assert_eq!(phone.asked(), None);
}

#[test]
fn a_phone_with_no_slots_has_nothing_to_mark() {
    let phone = Phone::surya("mark-surya");
    phone.says("no_slots", 0);
    assert_eq!(phone.ran(), None);
}

const DEADLINE: &str = "DEADLINE_S=900\n";

#[test]
fn an_unmarked_slot_with_no_verdict_restarts_once_at_the_declared_deadline() {
    let phone = unmarked("mark-deadline");
    phone.put("etc/lpoco-health/health.env", "GAPS=''\n");
    phone.put("etc/lpoco-health/mark.env", DEADLINE);
    let answer = phone.says("restarting", 4);
    assert_eq!(answer["deadline_s"], 900);
    assert_eq!(phone.asked().as_deref(), Some("reboot\n"));
    // the timer beats again before the phone is down
    phone.says("restarting", 4);
    assert_eq!(phone.asked().as_deref(), Some("reboot\n"));
    assert_eq!(phone.ran(), None);
}

#[test]
fn a_restart_that_could_not_be_asked_for_is_a_failure_asked_again() {
    let phone = unmarked("mark-deadline-no-systemctl");
    phone.put("etc/lpoco-health/mark.env", DEADLINE);
    phone.gone("usr/bin/systemctl");
    phone.says("failed", 2);
    phone.program("usr/bin/systemctl", "stand-in-systemctl");
    phone.put("usr/bin/state-lpoco-up.timer", "inactive\n");
    phone.says("restarting", 4);
    assert_eq!(phone.asked().as_deref(), Some("reboot\n"));
}

#[test]
fn nothing_restarts_without_a_deadline_before_it_or_for_another_image() {
    let undeclared = unmarked("mark-no-deadline");
    undeclared.put("etc/lpoco-health/health.env", "GAPS=''\n");
    let answer = undeclared.says("unmarked", 4);
    assert!(
        answer["why"].as_str().unwrap().contains("no deadline"),
        "{answer:#}"
    );

    let early = unmarked("mark-before-deadline");
    early.put("etc/lpoco-health/health.env", "GAPS=''\n");
    early.put("etc/lpoco-health/mark.env", "DEADLINE_S=1200\n");
    assert_eq!(early.says("unmarked", 4)["deadline_s"], 1200);

    // inside the petter's window a boot is judged not yet: a deadline there would restart every boot
    let inside = unmarked("mark-deadline-inside-window");
    inside.put("proc/uptime", "250.00 7.00\n");
    inside.put("etc/lpoco-health/mark.env", "DEADLINE_S=200\n");
    let answer = inside.says("unmarked", 4);
    assert!(
        answer["why"].as_str().unwrap().contains("window"),
        "{answer:#}"
    );

    let odd = unmarked("mark-odd-deadline");
    odd.put("etc/lpoco-health/health.env", "GAPS=''\n");
    odd.put("etc/lpoco-health/mark.env", "DEADLINE_S=soon\n");
    odd.says("unmarked", 4);

    // a RAM trial of another image: restarting would end it and count no try of the slot
    let trial = unmarked("mark-deadline-other-image");
    trial.put_bytes("dev/sda11", &image(b"another ramdisk").0);
    trial.put("etc/lpoco-health/health.env", "GAPS=''\n");
    trial.put("etc/lpoco-health/mark.env", DEADLINE);
    trial.says("unmarked", 4);

    // well, and refused: there is a verdict
    let well = unmarked("mark-deadline-well-refused");
    well.put_bytes("dev/sda11", &image(b"another ramdisk").0);
    well.put("etc/lpoco-health/mark.env", DEADLINE);
    well.says("refused", 4);

    for phone in [undeclared, early, inside, odd, trial, well] {
        assert_eq!(phone.asked(), None, "{}", phone.root.display());
    }
}

#[test]
fn nothing_restarts_where_the_petters_window_cannot_be_read() {
    let unheld = unmarked("mark-deadline-no-petter");
    unheld.gone("proc/345/cmdline");
    unheld.put("etc/lpoco-health/mark.env", DEADLINE);

    let two = unmarked("mark-deadline-two-petters");
    two.petter(346, &[("--window", "900")]);
    two.put("etc/lpoco-health/mark.env", DEADLINE);

    for phone in [unheld, two] {
        let answer = phone.says("unmarked", 4);
        assert!(
            answer["why"].as_str().unwrap().contains("window"),
            "{answer:#}"
        );
        assert_eq!(phone.asked(), None, "{}", phone.root.display());
    }
}

#[test]
fn a_start_still_not_yet_past_the_window_and_the_deadline_is_restarted() {
    // no report of this start at the deadline: no verdict, however it is called
    let phone = unmarked("mark-deadline-not-yet");
    phone.gone("var/lib/lpoco-health/latest.jsonl");
    phone.put("etc/lpoco-health/mark.env", DEADLINE);
    let answer = phone.says("restarting", 4);
    assert_eq!(answer["came_up"]["verdict"], "not_yet", "{answer:#}");
}

#[test]
fn the_health_check_says_the_slots_mark() {
    let line = |phone: &Phone| phone.runs(&["mark-when-well", "check"]).1;
    let active = |phone: &Phone| {
        phone.put("usr/bin/state-lpoco-mark.timer", "active\n");
    };

    let without = unmarked("check-no-part");
    assert!(
        line(&without).starts_with("skip boot-slot-mark power "),
        "{}",
        line(&without)
    );

    let waiting = unmarked("check-unmarked");
    active(&waiting);
    assert_eq!(
        line(&waiting),
        "pass boot-slot-mark power slot a: unmarked, no deadline\n"
    );
    waiting.put("etc/lpoco-health/mark.env", DEADLINE);
    assert_eq!(
        line(&waiting),
        "pass boot-slot-mark power slot a: unmarked, restarts at 900 s of uptime without the verdict\n"
    );

    let marked = unmarked("check-marked");
    active(&marked);
    marked.put("usr/bin/qbootctl-print", &print('a', 1, 1));
    assert_eq!(
        line(&marked),
        "pass boot-slot-mark power slot a: successful\n"
    );

    let surya = Phone::surya("check-surya");
    active(&surya);
    assert!(line(&surya).starts_with("skip boot-slot-mark power "));

    let dumb = unmarked("check-no-qbootctl");
    active(&dumb);
    dumb.gone("usr/bin/qbootctl");
    assert!(
        line(&dumb).starts_with("fail boot-slot-mark power "),
        "{}",
        line(&dumb)
    );
    assert_eq!(dumb.ran(), None);
}
