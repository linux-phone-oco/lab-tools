//! The phone's way, held for agents: Claude Code's PreToolUse hook on the lab calls `devlab guard tool`,
//! so that changing the phone outside devlab is refused when it is tried, not remembered. The hook's JSON
//! comes on standard input; a refused command exits 2 and says why on standard error (Claude Code gives
//! that to the agent and does not run it).
//!
//! What is refused, in a Bash or Monitor command (each simple command of it, `sh -c`, `$(...)` and the scripts
//! it runs included, guard/scripts.rs): `ssh`, `scp`, `sftp`, `rsync`, `sshpass` to a phone's address - the phone
//! is changed through devlab, which holds it for each change - `fastboot` that does more than read, and telnet,
//! netcat and adb where the door does the same (guard/other_ways.rs). A phone's addresses are the ones devlab
//! has met: every manifest it loaded leaves them in its state (STATE/CODENAME/addresses), with the Wi-Fi
//! address it learned. A line that cannot be read, or is not judged in time, is refused too.
//!
//! What a script or a variable hides from these words, ssh itself can refuse: `guard ssh-config` (guard/ssh.rs).
//!
//! The ways every project shares - no git push to main, no Python, the practices and the inbox at the
//! start of a session - are the ideal-agent plugin's hooks (grenudi/ideal-agent), installed on the lab
//! since 2026-11-17; devlab keeps only what is its phone's.

mod other_ways;
mod scripts;
mod ssh;

use crate::command::GuardCmd;
use anyhow::Result;
use shell_reader::{fish, read, unwrapped, Simple, Unread};
use ssh::Held;
use std::collections::{BTreeMap, BTreeSet};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::Duration;

/// The address postmarketOS gives a phone on USB networking, known before any manifest is loaded.
const USB_NET: &str = "172.16.42.1";

/// How long one call may be judged: the hook is given 10 s (README), and one that runs out of its time lets the
/// command by.
const HOOK_PATIENCE: Duration = Duration::from_secs(8);

/// `devlab guard ...`
pub fn run(event: &GuardCmd) -> Result<()> {
    match event {
        GuardCmd::Tool => tool(),
        GuardCmd::SshConfig {
            also_without_a_terminal,
            check,
            ssh_config,
        } => {
            if !check {
                print!("{}", ssh::stanza(Held::of(*also_without_a_terminal)));
            } else if !ssh::check(ssh_config.as_deref())? {
                std::process::exit(1);
            }
            Ok(())
        }
        GuardCmd::SshMeets {
            also_without_a_terminal,
            host,
        } => {
            if !ssh::meets(Held::of(*also_without_a_terminal), host) {
                std::process::exit(1);
            }
            Ok(())
        }
        GuardCmd::SshRefuses {
            also_without_a_terminal,
            host,
        } => ssh::refuses(Held::of(*also_without_a_terminal), host),
    }
}

fn tool() -> Result<()> {
    let mut input = Vec::new();
    std::io::stdin().read_to_end(&mut input)?;
    let home = crate::cli::env().home.clone().unwrap_or_default();
    let verdict = judged_event(&input, met(&state_root()), home);
    let unjudged = verdict.unjudged.map(|what| {
        format!(
            "devlab guard, of what this line runs: {what}. What it does there was not judged; a lab phone is reached \
             through the door (devlab phone sh|root|put, or devlab mcp)."
        )
    });
    if let Some(why) = verdict.refused {
        eprintln!("devlab guard: {why}");
        unjudged.iter().for_each(|note| eprintln!("{note}"));
        std::process::exit(2);
    }
    if let Some(note) = unjudged {
        // said to the agent beside the call, which goes on as it would have
        let said = serde_json::json!({
            "hookSpecificOutput": {"hookEventName": "PreToolUse", "additionalContext": note}
        });
        println!("{said}");
    }
    Ok(())
}

/// What the guard says of a call: whether it is refused, and what of it could not be judged.
#[derive(Debug, Default, PartialEq)]
struct Verdict {
    refused: Option<String>,
    unjudged: Option<String>,
}

impl Verdict {
    fn refusal(why: String) -> Verdict {
        Verdict {
            refused: Some(why),
            unjudged: None,
        }
    }
}

/// The verdict on the call the hook's event tells of; an event that cannot be read is refused.
fn judged_event(event: &[u8], met: Met, home: String) -> Verdict {
    let event: serde_json::Value = match serde_json::from_slice(event) {
        Ok(event) => event,
        Err(e) => {
            return Verdict::refusal(format!(
                "this command is refused: the guard cannot read the hook's event ({e}), so it cannot tell what \
                 would run."
            ))
        }
    };
    // Monitor runs a command of its own; the hook is asked of it where its matcher names it (README)
    if !matches!(event["tool_name"].as_str(), Some("Bash" | "Monitor")) {
        return Verdict::default();
    }
    let command = event["tool_input"]["command"].as_str().unwrap_or_default();
    let cwd = PathBuf::from(event["cwd"].as_str().unwrap_or("."));
    let judge = {
        let command = command.to_string();
        move || judged_line(&command, &cwd, &home, &met)
    };
    judged(HOOK_PATIENCE, command, judge)
}

/// The line's own words, then the scripts it runs.
fn judged_line(command: &str, cwd: &Path, home: &str, met: &Met) -> Verdict {
    if let Some(why) = refused(command, met) {
        return Verdict::refusal(why.said());
    }
    let found = scripts::judge(command, cwd, home, met);
    Verdict {
        refused: found.refused,
        unjudged: found.unjudged,
    }
}

/// What `judge` says of the line, or a refusal of it: a judging that does not end, or crashes, has no verdict,
/// and Claude Code lets by all but exit 2.
fn judged(
    patience: Duration,
    command: &str,
    judge: impl FnOnce() -> Verdict + Send + 'static,
) -> Verdict {
    let (answer, answered) = mpsc::channel();
    // a thread that cannot start drops its sender: the same as one that crashed
    let _ = std::thread::Builder::new().spawn(move || answer.send(judge()));
    answered.recv_timeout(patience).unwrap_or_else(|none| {
        let why = match none {
            RecvTimeoutError::Timeout => Unread::Slow,
            RecvTimeoutError::Disconnected => Unread::Failed,
        };
        Verdict::refusal(unread(command, why))
    })
}

/// The refusal of a line that is not read, named by its first words.
fn unread(line: &str, why: Unread) -> String {
    let words: Vec<&str> = line.split_whitespace().take(6).collect();
    let first: String = words.join(" ").chars().take(60).collect();
    format!(
        "the line that begins `{first}` is refused: the guard cannot read it, so it cannot tell what it would run \
         - {why}. Split it into simpler commands."
    )
}

fn state_root() -> PathBuf {
    PathBuf::from(crate::cli::env().home.clone().unwrap_or_default()).join(".local/state/devlab")
}

/// The files of a phone's state that hold an address of it.
const ADDRESS_FILES: [&str; 2] = ["addresses", "wifi-address"];

/// Every address devlab has met for a phone, under its state root.
pub fn phone_addresses(root: &Path) -> BTreeSet<String> {
    let mut all = BTreeSet::from([USB_NET.to_string()]);
    for dir in std::fs::read_dir(root).into_iter().flatten().flatten() {
        for name in ADDRESS_FILES {
            if let Ok(text) = std::fs::read_to_string(dir.path().join(name)) {
                all.extend(text.split_whitespace().map(str::to_string));
            }
        }
    }
    all
}

/// What devlab has met of the lab's phones.
#[derive(Clone)]
pub struct Met {
    pub addresses: BTreeSet<String>,
    /// the serials adb reaches a phone by, each with the `[connections.NAME]` that does (none for its own)
    pub adb: BTreeMap<String, Option<String>>,
}

fn met(root: &Path) -> Met {
    let mut adb = BTreeMap::new();
    for dir in std::fs::read_dir(root).into_iter().flatten().flatten() {
        if let Ok(text) = std::fs::read_to_string(dir.path().join("adb")) {
            let mut words = text.split_whitespace();
            if let Some(serial) = words.next() {
                adb.insert(serial.to_string(), words.next().map(str::to_string));
            }
        }
    }
    Met {
        addresses: phone_addresses(root),
        adb,
    }
}

/// Why a command is refused, in the words the agent is told.
#[derive(Debug, PartialEq, Eq)]
pub enum Why {
    /// what it would run reaches or changes a phone outside the door
    Reaches(String),
    /// it cannot be read, so what it would run is not known: said of a script's line, where it refuses the call's
    Unread(String),
}

impl Why {
    fn said(self) -> String {
        match self {
            Why::Reaches(why) | Why::Unread(why) => why,
        }
    }
}

/// Why this command is refused, if it is. A line the shell's grammar does not take is refused: what it would
/// run is not known, and the shell runs what stands before a syntax error.
pub fn refused(command: &str, met: &Met) -> Option<Why> {
    match read(command) {
        Ok(line) => refused_commands(line.commands, met),
        Err(why) => Some(Why::Unread(unread(command, why))),
    }
    .or_else(|| refused_hidden(command, met))
}

/// Why a line that reads as harmless is refused after all. shell-reader takes an apostrophe inside `${...}` as
/// opening a quote even between double quotes, where the shell has it as text, and so may read the commands
/// that follow as part of one word (a gap of its own, ideal-agent's). A line holding `${` beside an apostrophe
/// is read once more with every `${` undone, so that no apostrophe stands in braces. That may break the line
/// (an unquoted `${p%%|*}` becomes a pipe): what it runs is then not known, and it is refused if it names what
/// a command hidden in it would be refused for.
fn refused_hidden(line: &str, met: &Met) -> Option<Why> {
    // lines joined for the look alone: joined before a reading, a `\` that ends a comment or a quoted
    // here-document's line would pull the command after it in
    let joined = line.replace("\\\n", "");
    if !(joined.contains("${") && joined.contains('\'')) {
        return None;
    }
    // but a `${` that a continuation splits is one all the same
    let undone = line.replace("$\\\n{", "${").replace("${", "$_");
    match read(&undone) {
        Ok(undone) => refused_commands(undone.commands, met),
        // as written too: joined, the last word of a comment would be a part of the next line's program
        Err(why) => (names_guarded(&joined, &met.addresses) || names_guarded(line, &met.addresses))
            .then(|| Why::Unread(unread(line, why))),
    }
}

/// Whether the line names, quotes and backslashes aside, `fastboot`, or a program of the ssh family or one of
/// telnet's and netcat's and a phone's address: no command hidden in it could be refused without.
fn names_guarded(line: &str, phones: &BTreeSet<String>) -> bool {
    let text = line.replace(['\'', '"', '\\'], "");
    // as a program is named: a word of its own or the end of a path, not a part of a longer name
    let names: Vec<&str> = text
        .split(|c: char| !(c.is_ascii_alphanumeric() || "-_.".contains(c)))
        .collect();
    let has = |name: &str| names.contains(&name);
    has("fastboot")
        || ([
            "ssh", "scp", "sftp", "rsync", "sshpass", "telnet", "nc", "ncat", "netcat", "socat",
        ]
        .into_iter()
        .any(has)
            && phones.iter().any(|a| text.contains(a.as_str())))
}

fn refused_commands(commands: Vec<Simple>, met: &Met) -> Option<Why> {
    commands
        .into_iter()
        .find_map(|simple| refused_words(&simple.words, met))
}

/// Why one simple command is refused: as the grammar has it, or as a brace block that begins at any of its
/// words - zsh runs `{cmd ...}`, and a block after `repeat N`, where the grammar reads the brace as a word.
fn refused_words(words: &[String], met: &Met) -> Option<Why> {
    let blocks = words
        .iter()
        .enumerate()
        .filter(|(_, w)| w.starts_with('{'))
        .map(|(i, _)| block(&words[i..]));
    refused_command(words, met)
        .or_else(|| blocks.into_iter().find_map(|b| refused_command(&b, met)))
}

/// The words of a brace block that begins at the first of these, without its braces.
fn block(words: &[String]) -> Vec<String> {
    let mut block = words.to_vec();
    if let Some(first) = block.first_mut() {
        // a `{}` standing alone is nothing: `xargs --replace {} CMD`, where the old reader split
        *first = first.trim_start_matches(['{', '}']).to_string();
    }
    if let Some(last) = block.last_mut() {
        if let Some(open) = last.strip_suffix('}') {
            *last = open.to_string();
        }
    }
    if block.last().is_some_and(String::is_empty) {
        block.pop();
    }
    if block.first().is_some_and(String::is_empty) {
        block.remove(0);
    }
    block
}

/// Why this command is refused. A substitution where the program stands may give nothing, or what only runs
/// another command (`env $(cat .env | xargs) ssh ...`): the words after it are judged as a command too.
/// A loop, not a recursion: a line may hold any number of them, and an overflowed stack would let it by.
fn refused_command(words: &[String], met: &Met) -> Option<Why> {
    // which device adb takes where no `-s` names one: an assignment before the program says it
    let serial = words
        .iter()
        .take_while(|w| basename(w) != "adb")
        .find_map(|w| w.strip_prefix("ANDROID_SERIAL="));
    let mut words = unwrapped_here(words);
    loop {
        if let Some(why) = refused_program(&words, serial, met) {
            return Some(why);
        }
        let substitutes = |w: &String| w.contains("$(") || w.contains('`');
        if !words.first().is_some_and(substitutes) {
            return None;
        }
        words = unwrapped_here(&words[1..]);
    }
}

/// Whether taskset's own options, which stand before the mask, name a process that runs (`-p`, `--pid`).
fn asks_of_a_process(taskset: &[String]) -> bool {
    taskset
        .iter()
        .skip(1)
        .take_while(|a| a.starts_with('-') && *a != "--")
        .any(|a| a == "--pid" || (!a.starts_with("--") && a.contains('p')))
}

/// `unwrapped`, and what else only runs another command: the lab's one grant (`lab-agent root-exec ... -- CMD`),
/// `systemd-run`, `setsid` and `taskset MASK CMD`.
fn unwrapped_here(words: &[String]) -> Vec<String> {
    let mut w = unwrapped(words);
    loop {
        let command = match w.first().map(|f| basename(f)) {
            Some("lab-agent") if w.get(1).is_some_and(|verb| verb == "root-exec") => {
                w.iter().position(|a| a == "--").map_or(w.len(), |p| p + 1)
            }
            Some("systemd-run") => after_options(&w, &SYSTEMD_RUN_VALUED),
            Some("setsid") => after_options(&w, &[]),
            // else a mask or a list stands before the command
            Some("taskset") if !asks_of_a_process(&w) => after_options(&w, &[]) + 1,
            _ => return w,
        };
        w = unwrapped(&w[command.min(w.len())..]);
    }
}

/// The options of `systemd-run` whose value is a word of its own.
const SYSTEMD_RUN_VALUED: [&str; 24] = [
    "-u",
    "--unit",
    "-p",
    "--property",
    "-E",
    "--setenv",
    "--slice",
    "--description",
    "-M",
    "--machine",
    "-H",
    "--host",
    "--uid",
    "--gid",
    "--nice",
    "--service-type",
    "--working-directory",
    "--on-active",
    "--on-boot",
    "--on-startup",
    "--on-unit-active",
    "--on-unit-inactive",
    "--on-calendar",
    "--timer-property",
];

/// Where the command begins that stands after a program's options.
fn after_options(words: &[String], valued: &[&str]) -> usize {
    let mut i = 1;
    while let Some(word) = words.get(i) {
        if word == "--" {
            return i + 1;
        }
        if !word.starts_with('-') {
            break;
        }
        i += 1 + usize::from(valued.contains(&word.as_str()));
    }
    i
}

/// What a shell's words make it run.
enum Run<'a> {
    /// `-c TEXT`
    Text(&'a str),
    /// a script, and the words that are its `$1`..
    File(&'a str, &'a [String]),
    /// what comes on its standard input, with these words as its `$1`..
    Input(&'a [String]),
    /// nothing: `-n` only reads what it is given
    Nothing,
}

/// The words of `sh`, `bash`, `zsh`, `dash` or `fish`, as the shell takes them: the options first, `c` among them
/// (`-c`, `-xc`, `-e -c`) making the next word the text it runs.
fn shell_run(args: &[String]) -> Run<'_> {
    let (mut text, mut input) = (false, false);
    let mut i = 0;
    while let Some(word) = args.get(i) {
        if word == "--" || word == "-" {
            i += 1;
            break;
        }
        if word.starts_with("--") {
            text |= word == "--command";
            // bash's, whose value is a word of its own
            i += 1 + usize::from(matches!(word.as_str(), "--rcfile" | "--init-file"));
            continue;
        }
        let Some(flags) = word
            .strip_prefix(['-', '+'])
            .filter(|flags| !flags.is_empty())
        else {
            break;
        };
        if word.starts_with('-') {
            if flags.contains('n') {
                return Run::Nothing;
            }
            text |= flags.contains('c');
            input |= flags.contains('s');
        }
        // `-o errexit`, `-O extglob`: the next word is the option's
        i += 1 + usize::from(flags.ends_with(['o', 'O']));
    }
    match args.get(i) {
        Some(word) if text => Run::Text(word),
        Some(file) if !input => Run::File(file, &args[i + 1..]),
        _ => Run::Input(args.get(i..).unwrap_or_default()),
    }
}

fn basename(program: &str) -> &str {
    program.rsplit('/').next().unwrap_or(program)
}

/// The word after fish's `-c`, wherever that stands: fish has options of its own, with values, before it.
fn after_c(args: &[String]) -> Option<&str> {
    let at = args.iter().position(|a| a == "-c" || a == "--command")?;
    args.get(at + 1).map(String::as_str)
}

/// Why this program with these arguments is refused, if it is; `serial` is adb's from the environment.
fn refused_program(words: &[String], serial: Option<&str>, met: &Met) -> Option<Why> {
    let (first, args) = words.split_first()?;
    let program = basename(first);
    if matches!(program, "sh" | "bash" | "zsh" | "dash" | "fish") {
        let inner = match shell_run(args) {
            Run::Text(inner) => Some(inner),
            _ if program == "fish" => after_c(args),
            _ => None,
        }?;
        // fish's text is not the grammar's: read by its own statements
        return if program == "fish" {
            refused_commands(fish(inner), met)
        } else {
            refused(inner, met)
        };
    }
    if program == "fastboot" {
        return fastboot_changes(args).map(Why::Reaches);
    }
    if !matches!(program, "ssh" | "scp" | "sftp" | "rsync" | "sshpass") {
        return other_ways::refused(program, args, serial, met).map(Why::Reaches);
    }
    let addr = args
        .iter()
        .find_map(|a| met.addresses.iter().find(|p| names(a, p)))?;
    Some(Why::Reaches(format!(
        "`{program}` to the phone ({addr}) is refused: change the phone through devlab, which holds it \
         for each change - devlab phone sh|root (commands on standard input), devlab phone put, \
         devlab kernel ..., or the MCP door (devlab mcp)."
    )))
}

/// Raw fastboot outside devlab only reads (devices, getvar, help, --version): anything else boots,
/// writes, erases or switches a slot on whichever phone it reaches - devlab names the phone by its
/// serial, holds it, and writes only where its manifest says so (2026-11-17, google-walleye beside surya).
fn fastboot_changes(args: &[String]) -> Option<String> {
    const VALUED: &[&str] = &[
        "-s",
        "-S",
        "-i",
        "-b",
        "-n",
        "-c",
        "-p",
        "--slot",
        "--os-version",
        "--os-patch-level",
    ];
    let mut verb = None;
    let mut skip = false;
    for a in args {
        if skip {
            skip = false;
            continue;
        }
        if a == "-w" || a.starts_with("--set-active") || a == "--wipe-and-use-fbe" {
            verb = Some(a.as_str());
            break;
        }
        if VALUED.contains(&a.as_str()) {
            skip = true;
            continue;
        }
        if a.starts_with('-') {
            continue;
        }
        verb = Some(a.as_str());
        break;
    }
    match verb {
        None | Some("devices" | "getvar" | "help") => None,
        Some(v) => Some(format!(
            "`fastboot {v}` is refused outside devlab: it changes whichever phone it reaches - devlab fastboot \
             state|getvar NAME|boot now IMAGE|reboot now names the phone by its manifest's serial and holds it; \
             writing (devlab flash) only where the manifest says [fastboot] writes = true."
        )),
    }
}

/// Whether an argument names this address as its host: `addr`, `user@addr`, `addr:path`, `user@addr:path`.
fn names(arg: &str, addr: &str) -> bool {
    let host = arg.rsplit('@').next().unwrap_or(arg);
    let host = host.split(':').next().unwrap_or(host);
    host == addr || arg.split(['=', ',']).any(|part| part == addr)
}

#[cfg(test)]
mod tests {
    use super::*;
    use shell_reader::simple_commands;

    fn phones() -> Met {
        Met {
            addresses: BTreeSet::from([USB_NET.to_string(), "192.168.178.182".to_string()]),
            adb: BTreeMap::new(),
        }
    }

    fn says(command: &str) -> Option<String> {
        refused(command, &phones()).map(Why::said)
    }

    #[test]
    fn a_quoted_heredoc_is_text_not_commands() {
        assert!(says("cat <<'EOF'\nssh user@172.16.42.1 true\nEOF\n").is_none());
        assert!(says("ssh user@172.16.42.1 true <<'EOF'\nuname\nEOF\n").is_some());
    }

    #[test]
    fn ssh_to_the_phone_is_refused_and_elsewhere_is_not() {
        for c in [
            "ssh user@172.16.42.1 uname -a",
            "scp f user@192.168.178.182:/tmp/",
            "sshpass -f ~/.config/devlab/xiaomi-surya/password ssh -o X=Y user@172.16.42.1",
            "rsync -a d/ user@172.16.42.1:/tmp/d",
            "sudo ssh 172.16.42.1",
            "bash -c 'ssh 172.16.42.1'",
        ] {
            assert!(says(c).is_some(), "refused: {c}");
        }
        for c in [
            "ssh git@github.com",
            "scp a user@10.0.0.2:/x",
            "devlab phone sh",
            "ping 172.16.42.1",
            "echo ssh user@172.16.42.1",
        ] {
            assert!(says(c).is_none(), "allowed: {c}");
        }
    }

    #[test]
    fn raw_fastboot_only_reads() {
        for c in [
            "fastboot devices",
            "fastboot -s FA81N1A00790 getvar all",
            "fastboot getvar current-slot 2>&1 | head",
            "fastboot --version",
            "echo fastboot flash boot x.img",
        ] {
            assert!(says(c).is_none(), "reads: {c}");
        }
        for c in [
            "fastboot flash boot boot.img",
            "fastboot -s FA81N1A00790 boot boot.img",
            "fastboot --slot b flash boot x",
            "fastboot erase userdata",
            "fastboot set_active b",
            "fastboot --set-active=b reboot",
            "fastboot -w getvar all",
            "fastboot reboot",
            "fastboot flashing lock",
            "sudo fastboot oem unlock",
            "bash -c 'fastboot flash boot x'",
        ] {
            assert!(says(c).is_some(), "changes: {c}");
        }
    }

    /// The shapes are ideal-agent's at tag v0.3.142, src/guard.rs: `echo 'a` and 5001 `( ` of
    /// `a_refusal_of_an_unread_line_names_why_and_the_way_round`, `x=<(python3 -V)` of
    /// `quotes_inside_braces_in_quotes_are_text`. The shell runs what stands before a syntax error, so the
    /// phone's command before one is the harm; and the text of `-c` is a line too.
    #[test]
    fn a_line_the_grammar_cannot_read_is_refused() {
        for (line, first_words) in [
            ("echo 'a", "echo 'a"),
            ("x=<(python3 -V)", "x=<(python3 -V)"),
            (&*"( ".repeat(5001), "( ( ( ( ( ("),
            ("fastboot reboot; echo 'a", "fastboot reboot; echo 'a"),
            ("bash -c \"echo 'a\"", "echo 'a"),
        ] {
            let why = says(line).unwrap_or_else(|| panic!("refused: {first_words}"));
            assert!(why.contains("cannot read"), "{why}");
            assert!(why.contains(&format!("`{first_words}")), "{why}");
        }
    }

    #[test]
    fn a_keyword_before_a_program_is_not_the_program() {
        let programs: Vec<String> = simple_commands("if true; then python3 x; fi")
            .iter()
            .filter_map(|w| unwrapped(w).first().cloned())
            .collect();
        assert_eq!(programs, ["true", "python3"]);
        for c in [
            "if true; then fastboot reboot; fi",
            "for i in 1 2; do ssh user@172.16.42.1 uname; done",
            "! fastboot erase userdata",
        ] {
            assert!(says(c).is_some(), "refused: {c}");
        }
    }

    #[test]
    fn a_word_holding_a_substitution_is_one_word() {
        // the substitution's own command comes first, as it runs first
        assert_eq!(
            simple_commands("scp f user@$(cat host):/tmp/"),
            [
                vec!["cat", "host"],
                vec!["scp", "f", "user@$(cat host):/tmp/"]
            ]
        );
        assert!(says("fastboot $(echo flash) boot x.img").is_some());
    }

    /// The old reader split a line at a substitution, so the words after one were a command of their own. Where
    /// the substitution stands for the program it may give nothing, or a wrapper: what follows is still judged.
    #[test]
    fn what_follows_a_substitution_in_the_programs_place_is_judged() {
        for c in [
            "env $(cat .env | xargs) ssh user@172.16.42.1 true",
            "$(true) fastboot reboot",
            "sudo `true` fastboot reboot",
            "xargs --max-procs $(nproc) ssh 172.16.42.1",
        ] {
            assert!(says(c).is_some(), "refused: {c}");
        }
        assert!(says("$(which fastboot) devices").is_none());
    }

    /// The lab's one grant only runs another command (ideal-agent's reader unwrapped it up to rev 5967ea8,
    /// src/shell.rs `unwrapped`; shell-reader does not).
    #[test]
    fn the_labs_root_grant_is_no_way_round() {
        for c in [
            "lab-agent root-exec -- fastboot reboot",
            "sudo lab-agent root-exec --why x -- ssh 172.16.42.1",
        ] {
            assert!(says(c).is_some(), "refused: {c}");
        }
    }

    /// fish is not bash: its text is read by its own statements (ideal-agent v0.3.142, src/guard.rs).
    #[test]
    fn fish_text_is_read_as_fish() {
        assert!(says("fish -c 'for h in (cat f); ssh 172.16.42.1; end'").is_some());
        assert!(says("fish -c 'and fastboot reboot'").is_some());
        assert!(says("fish -c 'for f in (ls); echo $f; end'").is_none());
    }

    /// Claude Code blocks on exit 2 alone and gives the hook 10 s (README): a judging that does not end, or
    /// crashes, is a refusal before that.
    #[test]
    fn a_judging_that_does_not_end_or_crashes_is_a_refusal() {
        assert!(HOOK_PATIENCE < Duration::from_secs(10));
        let long = || {
            std::thread::sleep(Duration::from_secs(60));
            Verdict::default()
        };
        let why = judged(Duration::from_millis(50), "true", long)
            .refused
            .expect("refused");
        assert!(why.contains("past the deadline"), "{why}");
        let why = judged(HOOK_PATIENCE, "true", || panic!("x"))
            .refused
            .expect("refused");
        assert!(why.contains("the reader failed"), "{why}");
        assert_eq!(
            judged(HOOK_PATIENCE, "true", Verdict::default),
            Verdict::default()
        );
    }

    /// zsh, the lab's shell, runs `{cmd ...}` and a block after `repeat N` or `always`; the grammar reads the
    /// brace as a word, and the old reader split there (review of this change, 2026-12-24, run under `zsh -f`).
    #[test]
    fn a_brace_block_zsh_runs_is_judged() {
        for c in [
            "{fastboot reboot}",
            "true && {fastboot reboot}",
            "! {fastboot reboot}",
            "echo | {fastboot reboot}",
            "({fastboot reboot})",
            "echo $({fastboot reboot})",
            "{ssh user@172.16.42.1 uname}",
            "{ssh 172.16.42.1}",
            "{sudo fastboot reboot}",
            "echo a; {fastboot -s X flash boot y}",
            "repeat 1 {fastboot reboot}",
            "repeat 1 { fastboot reboot }",
            "repeat 1 { ssh user@172.16.42.1 }",
            "{ true } always { fastboot reboot; }",
            "zsh -c '{fastboot reboot}'",
            "xargs --replace {} fastboot reboot",
        ] {
            assert!(says(c).is_some(), "refused: {c}");
        }
        for c in [
            "{fastboot devices}",
            "find . -name x -exec rm {} \\;",
            "echo '{fastboot reboot}'",
            "jq '{ssh: .x}' f",
            "echo {a,b}",
        ] {
            assert!(says(c).is_none(), "allowed: {c}");
        }
    }

    /// shell-reader reads an apostrophe inside `${...}` as opening a quote, even between double quotes, where
    /// the shell has it as text: what stands up to the next one would be one word (same review).
    #[test]
    fn an_apostrophe_inside_braces_hides_no_command() {
        for c in [
            "echo \"${x:-can't}\"\nfastboot reboot\necho \"${y:-don't}\"",
            "echo \"${x-'}\"; fastboot reboot; echo \"${x-'}\"",
            "x=\"${x#'}\"; fastboot reboot; x=\"${x%'}\"",
            "echo \"${a[@]/#/'}\"; fastboot reboot; echo \"${a[@]/%/'}\"",
            "echo \"${(j:':)a}\"; fastboot reboot; echo \"${(j:':)a}\"",
            "cat <<< \"${x:-'}\"; fastboot reboot; cat <<< \"${x:-'}\"",
            "echo > \"${x:-'}\"; fastboot reboot; echo > \"${x:-'}\"",
            "echo \"${x:-\\}'}\"; fastboot reboot; echo \"${x:-\\}'}\"",
            "zsh -c 'echo \"${x:-can'\\''t}\"; fastboot reboot; echo \"${x:-can'\\''t}\"'",
            // where no pairing of braces is the shell's own (second pass of the review)
            r##"echo "${x:-{'}"; fastboot reboot; echo "${x:-{'}""##,
            r##"echo "${x//{/'}"; fastboot reboot; echo "${x//{/'}""##,
            r##"echo "${x:-"}"'}"; fastboot reboot; echo "${x:-"}"'}""##,
            r##"echo "${x#"}"'}"; fastboot reboot; echo "${x#"}"'}""##,
            r##"echo "${x:-$(: {)can't}"; fastboot reboot; echo "${x:-$(: {)don't}""##,
            "echo \"$\\\n{x:-'}\"; fastboot reboot; echo \"$\\\n{x:-'}\"",
            // what is hidden is judged by its quotes and `-c` too
            "echo \"${x-'}\"; bash -c 'fastboot reboot'; echo \"${x-'}\"",
            "echo \"${x-'}\"; ssh \"user@172.16.42.1\" true; echo \"${x-'}\"",
            // the words of `for`, `case` and `[[` are no command's, and swallow the same way
            r#"for a in "${x:-'}"; do :; done; fastboot reboot; for b in "${x:-'}"; do :; done"#,
            r#"[[ -n "${x:-'}" ]]; fastboot reboot; [[ -n "${x:-'}" ]]"#,
            // beside an expansion that cannot be undone without breaking the line
            r#"echo ${p%%|*}; echo "${x-'}"; fastboot reboot; echo "${x-'}""#,
            r#"echo "${x:-can't}"; fastboot -s "${S}" reboot; echo "${y:-don't}"; echo ${(f)z}"#,
            r#"echo ${(f)z}; echo "${x-'}"; fa\stboot reboot; echo "${x-'}""#,
            r#"echo ${(f)z}; echo "${x-'}"; ssh "user@172.16.42.1" true; echo "${x-'}""#,
            // a backslash at the end of a comment or of a quoted heredoc's line continues nothing
            "echo \"${x:-can't}\" # note \\\nfastboot reboot\necho \"${y:-don't}\"",
            "echo \"${x:-can't}\" \\\n# note \\\nfastboot reboot\necho \"${y:-don't}\"",
            "cat <<'EOF'\nx \\\nEOF\necho \"${x:-can't}\"; fastboot reboot; echo \"${y:-don't}\"\ncat <<'EOF'\nEOF",
            // and joined, the comment's last word would be a part of the program's name
            "echo \"${x:-can't}\" # x\\\nfastboot reboot\necho \"${y:-don't}\"; echo ${(f)z}",
        ] {
            assert!(says(c).is_some(), "refused: {c}");
        }
        for c in [
            "echo ${V:-'a b'}; ls",
            "echo '${x}' 'fastboot reboot'",
            "awk '{print $1}' f; echo ${x:-'a'}",
            "cat > n.md <<'EOF'\nfastboot reboot, then ${x:-'}\nEOF",
            "for i in ${p%%|*}; do ssh git@github.com 'ls'; done",
            // from a line of a walleye session (transcripts of 2026-12): a path holds the word, no program does
            "set -- ${=p} $p; b=${p##* }; ls research/walleye-first-fastboot-boot/$b; echo '=='",
        ] {
            assert!(says(c).is_none(), "allowed: {c}");
        }
    }

    /// A lone surrogate and a byte that is no UTF-8 let `fastboot reboot` by (same review, run on the binary).
    #[test]
    fn an_event_that_cannot_be_read_is_refused() {
        for event in [
            &br#"{"tool_name":"Bash","tool_input":{"command":"fastboot reboot #\ud800"}}"#[..],
            b"{\"tool_name\":\"Bash\",\"tool_input\":{\"command\":\"fastboot reboot #\xff\"}}",
        ] {
            let why = judged_event(event, phones(), String::new())
                .refused
                .expect("refused");
            assert!(why.contains("cannot read"), "{why}");
        }
        let other = br#"{"tool_name":"Read","tool_input":{"file_path":"x"}}"#;
        assert_eq!(
            judged_event(other, phones(), String::new()),
            Verdict::default()
        );
    }

    #[test]
    fn the_ways_every_project_shares_are_the_plugins() {
        // no push to main and no Python are held by the ideal-agent plugin's hook, not here
        for c in ["git push origin main", "python3 x.py"] {
            assert!(says(c).is_none(), "not devlab's: {c}");
        }
    }

    #[test]
    fn a_phones_addresses_are_the_ones_devlab_met() {
        let root = std::env::temp_dir().join(format!("devlab-guard-{}", std::process::id()));
        std::fs::create_dir_all(root.join("a")).unwrap();
        std::fs::create_dir_all(root.join("b")).unwrap();
        std::fs::write(root.join("a/addresses"), "10.1.1.1\n10.1.1.2\n").unwrap();
        std::fs::write(root.join("b/wifi-address"), "10.2.2.2").unwrap();
        let met = phone_addresses(&root);
        for a in [USB_NET, "10.1.1.1", "10.1.1.2", "10.2.2.2"] {
            assert!(met.contains(a), "{a}");
        }
        let _ = std::fs::remove_dir_all(root);
    }
}
