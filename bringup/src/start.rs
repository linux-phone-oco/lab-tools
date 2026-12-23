//! The `[[boot.start]]` lines of the bring-up init: each program of the device's manifest started in the
//! background, and what its entry says done when it ends. The init knows nothing of what a program is for.
//! Every decision is made here: init.sh only holds the places the lines go to.

use crate::boot::{OnExit, Start};

/// The body of init.sh's module loop when no program waits for a module, and when one does.
const INSMOD: &str = "insmod \"$m\" || say \"insmod $m failed\"";
const INSMOD_THEN_START: &str =
    "if insmod \"$m\"; then start_after \"$m\"; else say \"insmod $m failed\"; fi";

/// The comment by each entry's lines that says what it runs, `N runs PATH` after these words: `initramfs build`
/// reads it from the /init it packs, to refuse a ramdisk that lacks the program.
const RUNS: &str = "# boot.start entry ";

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
/// With `hand_over` a restart's line also works after the init has handed over.
pub(crate) fn lines(start: &[Start], label: &str, hand_over: bool) -> Result<Lines, String> {
    let mut functions = String::new();
    let mut cases = String::new();
    let mut after_modules = String::new();
    for (n, entry) in (1..).zip(start) {
        let run = run_lines(n, entry, label, hand_over)?;
        match &entry.after {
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
    let waits = !cases.is_empty();
    let before_modules = if waits {
        format!(
            "# [[boot.start]] with `after`: each started once insmod has loaded its module\n\
             {functions}start_after() {{\n{cases}}}\n"
        )
    } else {
        String::new()
    };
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
fn run_lines(n: i32, entry: &Start, label: &str, hand_over: bool) -> Result<[String; 3], String> {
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
        .map(|w| word(w))
        .collect::<Result<Vec<_>, _>>()?
        .join(" ");
    let ended = format!("echo \"{label}:\" {program} \"ended ($?): self-reboot now\"");
    let background = match entry.on_exit {
        OnExit::Nothing => format!("{command} &"),
        // said on the kernel log, then the fall back above; reboot -f is for a kernel without sysrq
        OnExit::Restart if !hand_over => format!(
            "( {command}; {ended} > /dev/kmsg 2>/dev/null; echo s > /proc/sysrq-trigger; sleep 1; echo b > /proc/sysrq-trigger; sleep 5; reboot -f ) &"
        ),
        // where the init hands over, this wrapper may end in the emptied ramdisk, without /proc and /dev: the kernel
        // log and the sysrq trigger are held open from before, and the program does not inherit them
        OnExit::Restart => format!(
            "( command exec 8>/dev/kmsg; command exec 9>/proc/sysrq-trigger; {command} 8>&- 9>&-; {ended} >&8; echo s >&9; sleep 1; echo b >&9; sleep 5; reboot -f ) &"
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
