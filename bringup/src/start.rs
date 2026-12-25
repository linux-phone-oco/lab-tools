//! The `[[boot.start]]` lines of the bring-up init: each program of the device's manifest started in the
//! background, and what its entry says done when it ends. The init knows nothing of what a program is for, but
//! for the petter's fall back and root (petter.rs). Every decision is made here: init.sh only holds the places the
//! lines go to.

use crate::boot::{FallBack, OnExit, Start};
use crate::petter;

/// The body of init.sh's module loop when no program waits for a module, and when one does.
const INSMOD: &str = "insmod \"$m\" || say \"insmod $m failed\"";
const INSMOD_THEN_START: &str =
    "if insmod \"$m\"; then start_after \"$m\"; else say \"insmod $m failed\"; fi";

/// The comment by each entry's lines that says what it runs, `N runs PATH` after these words: `initramfs build`
/// reads it from the /init it packs, to refuse a ramdisk that lacks the program.
const RUNS: &str = "# boot.start entry ";

/// The program of the ramdisk that gives reboot(2) the word `bootloader` (lpoco-ffs-acm's restart2).
pub(crate) const RESTART2: &str = "/bin/restart2";

/// The comment of an init with `[boot] fall_back = "bootloader"`, the program after these words: `initramfs build`
/// reads it from the /init it packs, to refuse a ramdisk that lacks the program.
const BY_THE_WORD: &str = "# [boot] fall_back: the word bootloader is given by ";

/// Seconds a restart by the word is given before the wrapper's plain one: longer than the petter's way to the word,
/// a second after its sync and then 20 for the device shutdown (lease-petter's way_back.rs, SHUTDOWN_S), and short
/// of the watchdog's bite (qcom_wdt's 30).
pub(crate) const WORD_WAIT_S: u32 = 25;

/// The program an init of ours gives the word through; none where its fall back is a plain restart.
pub(crate) fn word_program(init: &str) -> Option<&str> {
    init.lines().find_map(|l| l.strip_prefix(BY_THE_WORD))
}

/// The programs an init of ours starts: each entry's number and the path it runs. An init with none says nothing.
pub(crate) fn programs(init: &str) -> impl Iterator<Item = (&str, &str)> {
    init.lines()
        .filter_map(|l| l.trim_start().strip_prefix(RUNS)?.split_once(" runs "))
}

/// What goes at init.sh's three places.
pub(crate) struct Lines {
    /// before the module loop: the programs that wait for a module, as functions, and who calls which
    pub before_modules: String,
    /// the body of the module loop
    pub insmod: &'static str,
    /// after the loop: every program not yet started, in the order declared
    pub after_modules: String,
}

/// The lines for these entries; `label` starts the init's log lines. With no entry the init is as without them.
/// With `hand_over` a restart's line also works after the init has handed over. With `fall_back` = bootloader a
/// restart is by that word, and the init says so for `initramfs build`, whatever it starts. `root` is where
/// `[boot.root]` mounts its root, which a petter's line has to say; with it the petter is started before the modules.
pub(crate) fn lines(
    start: &[Start],
    label: &str,
    hand_over: bool,
    fall_back: Option<FallBack>,
    root: Option<&str>,
) -> Result<Lines, String> {
    let mut functions = String::new();
    let mut cases = String::new();
    let mut after_modules = String::new();
    let mut early = String::new();
    for (n, entry) in (1..).zip(start) {
        let added = petter::added_words(n, entry, fall_back, root)?;
        let run = run_lines(n, entry, &added, label, hand_over, fall_back)?;
        match &entry.after {
            // Root::of has refused an `after` on it
            None if root.is_some() && petter::is_petter(entry) => {
                early.push_str(&format!("{}\n", run.join("\n")))
            }
            None => after_modules.push_str(&format!("{}\n", run.join("\n"))),
            Some(module) => {
                let module = module.as_str();
                functions.push_str(&format!(
                    "START{n}=\nstart{n}() {{\n    START{n}=1\n    {}\n}}\n",
                    run.join("\n    ")
                ));
                cases.push_str(&format!(
                    "    case $1 in {}) start{n} ;; esac\n",
                    file_patterns(module)
                ));
                after_modules.push_str(&format!(
                    "[ \"$START{n}\" ] || {{ say \"module {module} was not loaded from /modules.list: starting all the same\"; start{n}; }}\n"
                ));
            }
        }
    }
    if !after_modules.is_empty() {
        after_modules.insert_str(
            0,
            "# [[boot.start]]: the programs not yet started, in the order declared\n",
        );
    }
    if fall_back == Some(FallBack::Bootloader) {
        after_modules.insert_str(0, &format!("{BY_THE_WORD}{RESTART2}\n"));
    }
    let waits = !cases.is_empty();
    let mut before_modules = String::new();
    if !early.is_empty() {
        before_modules = format!(
            "# [boot.root]: the petter first, before the first module: a load that never returns ends at its window\n{early}"
        );
    }
    if waits {
        before_modules.push_str(&format!(
            "# [[boot.start]] with `after`: each started once insmod has loaded its module\n\
             {functions}start_after() {{\n{cases}}}\n"
        ));
    }
    Ok(Lines {
        before_modules,
        insmod: if waits { INSMOD_THEN_START } else { INSMOD },
        after_modules,
    })
}

/// The lines that start entry `n`: what it runs, for `initramfs build`; said; then the program in the background
/// with what follows its end. Every word is one literal shell word.
///
/// `on_exit = "restart"` is lpoco-lease-petter's own fall back (lease-petter/README.md, "The fall back"): sysrq s,
/// a second, sysrq b, then reboot(2), here `reboot -f` 5 s on. No device shutdown comes first: a `reboot -f` on
/// walleye never ended, its device shutdown hanging in the IPA driver (google-walleye-lab's research
/// walleye-modem-way-back-slow-read-reboot-f-hangs-with-ipa).
///
/// By the word the order is the other way round, as the petter's is: only reboot(2) carries it, so restart2 comes
/// first, in the background - it shuts the devices down and may hang there - and the plain restart above follows
/// within [`WORD_WAIT_S`]: all of them where it hangs, sooner where the shell's sleep is woken by its end.
///
/// Where the init hands over, the wrapper waits [`WORD_WAIT_S`] also where there is no restart2 to run, in the
/// emptied ramdisk: the program that ended may be the petter's waiting process, whose end has the petting one
/// restart by the word at that very moment, and a plain sysrq beside it takes the word away. Nothing is started
/// there, so that no child's end wakes the sleep.
fn run_lines(
    n: i32,
    entry: &Start,
    added: &[&str],
    label: &str,
    hand_over: bool,
    fall_back: Option<FallBack>,
) -> Result<[String; 3], String> {
    let word = |w: &str| {
        shlex::try_quote(w)
            .map(|q| q.into_owned())
            .map_err(|e| format!("boot.start: {w:?} cannot be quoted: {e}"))
    };
    let program = word(entry.run.program())?;
    let command = entry
        .run
        .words()
        .iter()
        .map(String::as_str)
        .chain(added.iter().copied())
        .map(word)
        .collect::<Result<Vec<_>, _>>()?
        .join(" ");
    let ended = format!("echo \"{label}:\" {program} \"ended ($?): self-reboot now\"");
    let by_the_word = match fall_back {
        None | Some(FallBack::Restart) => String::new(),
        Some(FallBack::Bootloader) if hand_over => format!(
            "if [ -x {RESTART2} ]; then {RESTART2} --command bootloader & fi; sleep {WORD_WAIT_S}; "
        ),
        Some(FallBack::Bootloader) => format!(
            "[ -x {RESTART2} ] && {{ {RESTART2} --command bootloader & sleep {WORD_WAIT_S}; }}; "
        ),
    };
    let background = match entry.on_exit {
        OnExit::Nothing => format!("{command} &"),
        // said on the kernel log, then the fall back above; reboot -f is for a kernel without sysrq
        OnExit::Restart if !hand_over => format!(
            "( {command}; {ended} > /dev/kmsg 2>/dev/null; {by_the_word}echo s > /proc/sysrq-trigger; sleep 1; echo b > /proc/sysrq-trigger; sleep 5; reboot -f ) &"
        ),
        // where the init hands over, this wrapper may end in the emptied ramdisk, without /proc and /dev: the kernel
        // log and the sysrq trigger are held open from before, and the program does not inherit them
        OnExit::Restart => format!(
            "( command exec 8>/dev/kmsg; command exec 9>/proc/sysrq-trigger; {command} 8>&- 9>&-; {ended} >&8; {by_the_word}echo s >&9; sleep 1; echo b >&9; sleep 5; reboot -f ) &"
        ),
    };
    Ok([
        format!("{RUNS}{n} runs {}", entry.run.program()),
        format!("say starting {program}"),
        background,
    ])
}

/// The `case` patterns of a module's file in /modules.list: any folder, compressed or not; `-` and `_` are one
/// letter in a module's name, as the kernel has it.
fn file_patterns(module: &str) -> String {
    let name = module.replace(['-', '_'], "[-_]");
    format!("{name}.ko | {name}.ko.* | */{name}.ko | */{name}.ko.*")
}
