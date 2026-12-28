//! The scripts a line runs, read for what its own words do not show: a script named to `sh`, `bash`, `zsh`,
//! `dash`, `source` or `.`, one fed to a shell's standard input, a `*.sh` run as a program, and those each of them
//! runs in turn. A command in one is judged by the line's rules, on its literal words. What a variable stands for is
//! followed only to find the next script; where a variable stands for the program, that is said, not refused.
//! Nothing here refuses a script for not being readable.

use super::{basename, refused_words, shell_run, unwrapped_here, Met, Run, Why};
use shell_reader::{is_assignment, read, Simple};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::Duration;

/// How deep scripts are followed, how many are read, and how long each may be.
const DEPTH: usize = 3;
const FILES: usize = 16;
const BYTES: u64 = 256 * 1024;
/// The longest a word may grow by what its variables hold: past it, it is not known.
const LONGEST: usize = 4096;
/// How long all of them may take: what is not read by then is said, and the line is let by (HOOK_PATIENCE is for
/// the line, and past it the line is refused).
const PATIENCE: Duration = Duration::from_secs(3);

/// What the scripts of a line hold.
#[derive(Debug, Default)]
pub struct Found {
    /// why the line is refused for what one of them runs
    pub refused: Option<String>,
    /// what of them was not judged
    pub unjudged: Option<String>,
}

/// A shell as far as it is known from the text.
#[derive(Clone)]
struct Shell {
    /// variables as the text assigns them, and `$0`, `$1`.. as the call gives them
    vars: BTreeMap<String, String>,
    /// where a relative path may stand, the likeliest first
    folders: Vec<PathBuf>,
}

impl Shell {
    fn at(folders: Vec<PathBuf>, home: &str) -> Shell {
        let mut vars = BTreeMap::from([("HOME".to_string(), home.to_string())]);
        if let Some(here) = folders.first() {
            vars.insert("PWD".to_string(), here.display().to_string());
        }
        Shell { vars, folders }
    }

    /// The word as the shell would have it, where all it holds is known.
    fn expand(&self, word: &str) -> Option<String> {
        let word = match word.strip_prefix('~') {
            Some(rest) if rest.is_empty() || rest.starts_with('/') => {
                format!("{}{rest}", self.vars.get("HOME")?)
            }
            _ => word.to_string(),
        };
        let mut out = String::new();
        let mut rest = word.as_str();
        while let Some(at) = rest.find(['$', '`']) {
            out.push_str(&rest[..at]);
            let after = rest[at..].strip_prefix('$')?;
            let (name, after) = match after.strip_prefix('{') {
                Some(braced) => braced.split_once('}')?,
                None if after.starts_with(|c: char| c.is_ascii_digit()) => after.split_at(1),
                None => {
                    let end = after
                        .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
                        .unwrap_or(after.len());
                    after.split_at(end)
                }
            };
            out.push_str(self.vars.get(name)?);
            if out.len() > LONGEST {
                return None;
            }
            rest = after;
        }
        out.push_str(rest);
        (out.len() <= LONGEST).then_some(out)
    }

    fn assign(&mut self, word: &str) {
        let Some((name, value)) = word.split_once('=') else {
            return;
        };
        match self.expand(value) {
            Some(value) => self.vars.insert(name.to_string(), value),
            None => self.vars.remove(name),
        };
    }

    /// The file a word names. One whose folder is not known (`$(dirname "$0")/x.sh`) is looked for by its name,
    /// beside the script that names it first.
    fn file(&self, word: &str) -> Option<PathBuf> {
        let at = |folder: &PathBuf, named: &str| Some(folder.join(named)).filter(|p| p.is_file());
        match self.expand(word) {
            Some(path) => self.folders.iter().find_map(|folder| at(folder, &path)),
            None => {
                let (_, name) = word.rsplit_once('/')?;
                if name.contains(['$', '`']) {
                    return None;
                }
                // a script's own folder stands last (run)
                self.folders
                    .iter()
                    .rev()
                    .find_map(|folder| at(folder, name))
            }
        }
    }
}

struct Walk<'a> {
    met: &'a Met,
    home: &'a str,
    /// how deep each script, with the words it was run with, was read: one met again no shallower is not
    seen: BTreeMap<(PathBuf, Vec<String>), usize>,
    opened: usize,
    /// whether a lab phone's address stands in the line or in a script of it
    phone_named: bool,
    /// the words that stood where a program does and are variables, by where
    variables: BTreeMap<String, BTreeSet<String>>,
    unread: BTreeSet<String>,
}

/// What the scripts `command`, run in `cwd`, would run hold.
pub fn judge(command: &str, cwd: &Path, home: &str, met: &Met) -> Found {
    let (command, cwd, home) = (command.to_string(), cwd.to_path_buf(), home.to_string());
    let met = met.clone();
    within(PATIENCE, move || read_through(&command, &cwd, &home, &met))
}

/// What `walk` finds, or that it did not come to an end: a script's reading is no reason to refuse the line.
fn within(patience: Duration, walk: impl FnOnce() -> Found + Send + 'static) -> Found {
    let (answer, answered) = mpsc::channel();
    // a thread that cannot start drops its sender: the same as one that crashed
    let _ = std::thread::Builder::new().spawn(move || answer.send(walk()));
    answered.recv_timeout(patience).unwrap_or_else(|none| {
        let why = match none {
            RecvTimeoutError::Timeout => format!("not through in {} s", patience.as_secs()),
            RecvTimeoutError::Disconnected => "the reading of them failed".to_string(),
        };
        Found {
            refused: None,
            unjudged: Some(format!("could not read: the scripts it runs ({why})")),
        }
    })
}

fn read_through(command: &str, cwd: &Path, home: &str, met: &Met) -> Found {
    let mut walk = Walk {
        met,
        home,
        seen: BTreeMap::new(),
        opened: 0,
        phone_named: false,
        variables: BTreeMap::new(),
        unread: BTreeSet::new(),
    };
    walk.name_phones(command);
    let commands = read(command).map(|line| line.commands).unwrap_or_default();
    let mut shell = Shell::at(vec![cwd.to_path_buf()], home);
    let refused = walk.commands(&commands, &mut shell, 0, None);
    Found {
        refused,
        unjudged: walk.unjudged(),
    }
}

impl Walk<'_> {
    fn name_phones(&mut self, text: &str) {
        self.phone_named |= self.met.addresses.iter().any(|a| text.contains(a.as_str()));
    }

    fn unjudged(&self) -> Option<String> {
        let mut said = Vec::new();
        // a variable for a program is no news where no phone is spoken of
        if self.phone_named && !self.variables.is_empty() {
            let each: Vec<String> = self
                .variables
                .iter()
                .map(|(at, words)| {
                    let words: Vec<&str> = words.iter().map(String::as_str).collect();
                    format!("{at}: {}", words.join(" "))
                })
                .collect();
            said.push(format!(
                "could not read: the program is a variable ({})",
                each.join("; ")
            ));
        }
        said.extend(
            self.unread
                .iter()
                .map(|what| format!("could not read: {what}")),
        );
        (!said.is_empty()).then(|| said.join("; "))
    }

    /// The first refusal among these commands, of the line itself (`script` none: its words are judged by the
    /// caller) or of a script, and of what they run.
    fn commands(
        &mut self,
        commands: &[Simple],
        shell: &mut Shell,
        depth: usize,
        script: Option<&Path>,
    ) -> Option<String> {
        commands
            .iter()
            .take_while(|simple| !leaves_the_network(&simple.words))
            .find_map(|simple| self.command(simple, shell, depth, script))
    }

    fn command(
        &mut self,
        simple: &Simple,
        shell: &mut Shell,
        depth: usize,
        script: Option<&Path>,
    ) -> Option<String> {
        if let Some(path) = script {
            match refused_words(&simple.words, self.met) {
                Some(Why::Reaches(why)) => return Some(stands_in(&why, path)),
                Some(Why::Unread(_)) => {
                    self.unread.insert(format!(
                        "{} (a line in it the grammar does not take)",
                        path.display()
                    ));
                }
                None => {}
            }
        }
        let words = &simple.words;
        let declares = words.first().is_some_and(|w| {
            ["export", "local", "readonly", "declare", "typeset"].contains(&w.as_str())
        });
        if declares || words.iter().all(|w| is_assignment(w)) {
            words.iter().for_each(|w| shell.assign(w));
            return None;
        }
        let words = unwrapped_here(words);
        let (first, args) = words.split_first()?;
        // a script run as a program, its folder in a variable as often as not
        if first.ends_with(".sh") {
            if let Some(path) = shell.file(first) {
                return self.run(path, args, shell, depth);
            }
        }
        if is_variable(first) {
            let at = script.map_or_else(|| "the line".to_string(), file_name);
            self.variables.entry(at).or_default().insert(first.clone());
            return None;
        }
        match basename(first) {
            "cd" => {
                let to = shell.expand(args.first()?)?;
                let to = shell.folders.first()?.join(to);
                shell
                    .vars
                    .insert("PWD".to_string(), to.display().to_string());
                shell.folders.insert(0, to);
                None
            }
            // read into this shell
            "." | "source" => {
                let path = shell.file(args.first()?)?;
                self.follow(&path, shell, depth)
            }
            "sh" | "bash" | "zsh" | "dash" => match shell_run(args) {
                Run::Text(text) => {
                    let commands = read(text).map(|line| line.commands).unwrap_or_default();
                    self.commands(&commands, &mut shell.clone(), depth, script)
                }
                Run::File(file, args) => self.run(shell.file(file)?, args, shell, depth),
                Run::Input(args) => {
                    let (_, from) = simple.redirections.iter().find(|(op, _)| op == "<")?;
                    self.run(shell.file(from)?, args, shell, depth)
                }
                Run::Nothing => None,
            },
            _ => None,
        }
    }

    /// A script run in a shell of its own, with these words as its `$1`..
    fn run(
        &mut self,
        path: PathBuf,
        args: &[String],
        caller: &Shell,
        depth: usize,
    ) -> Option<String> {
        let args: Vec<Option<String>> = args.iter().map(|a| caller.expand(a)).collect();
        let mut folders = caller.folders.clone();
        folders.extend(path.parent().map(Path::to_path_buf));
        let mut shell = Shell::at(folders, self.home);
        shell
            .vars
            .insert("0".to_string(), path.display().to_string());
        for (i, arg) in args.iter().enumerate() {
            if let Some(arg) = arg {
                shell.vars.insert((i + 1).to_string(), arg.clone());
            }
        }
        let with = args.into_iter().map(Option::unwrap_or_default).collect();
        let met_as = (path.clone(), with);
        if self.seen.get(&met_as).is_some_and(|&at| at <= depth) {
            return None;
        }
        self.seen.insert(met_as, depth);
        self.follow(&path, &mut shell, depth)
    }

    /// The script at `path`, read and judged in `shell`. One that runs itself ends at the depth.
    fn follow(&mut self, path: &Path, shell: &mut Shell, depth: usize) -> Option<String> {
        let text = self.open(path, depth)?;
        self.name_phones(&text);
        let commands = match read(&text) {
            Ok(line) => line.commands,
            Err(why) => {
                self.unread.insert(format!("{} ({why})", path.display()));
                return None;
            }
        };
        if let Some(why) = self.commands(&commands, shell, depth + 1, Some(path)) {
            return Some(why);
        }
        // what an apostrophe inside `${...}` hides from the reader (refused_hidden)
        if !(text.contains("${") && text.contains('\'')) {
            return None;
        }
        let undone = text.replace("$\\\n{", "${").replace("${", "$_");
        read(&undone)
            .ok()?
            .commands
            .iter()
            .take_while(|simple| !leaves_the_network(&simple.words))
            .find_map(|simple| match refused_words(&simple.words, self.met) {
                Some(Why::Reaches(why)) => Some(stands_in(&why, path)),
                _ => None,
            })
    }

    fn open(&mut self, path: &Path, depth: usize) -> Option<String> {
        let about = path.display();
        if depth >= DEPTH {
            self.unread
                .insert(format!("{about} (run {DEPTH} scripts deep and more)"));
            return None;
        }
        if self.opened >= FILES {
            self.unread.insert(format!("{about} (too many scripts)"));
            return None;
        }
        let size = std::fs::metadata(path).ok().filter(|m| m.is_file())?.len();
        if size > BYTES {
            self.unread.insert(format!("{about} (too long)"));
            return None;
        }
        self.opened += 1;
        let bytes = std::fs::read(path).ok()?;
        // a program that is no text is no script
        (!bytes.contains(&0)).then(|| String::from_utf8_lossy(&bytes).into_owned())
    }
}

/// Whether a script here runs itself again in a network of its own (`unshare -n ... "$0"`), as a rehearsal does
/// whose virtual machine has the phone's address: what stands after reaches nothing of this machine's network.
fn leaves_the_network(words: &[String]) -> bool {
    let Some(at) = words.iter().position(|w| basename(w) == "unshare") else {
        return false;
    };
    let args = &words[at + 1..];
    let own_network = args
        .iter()
        .take_while(|a| a.starts_with('-') && *a != "--")
        .any(|a| a == "--net" || (!a.starts_with("--") && a.contains('n')));
    own_network && args.iter().any(|a| a == "$0" || a == "${0}")
}

fn stands_in(why: &str, path: &Path) -> String {
    format!(
        "{why} It stands in {}, which this line runs.",
        path.display()
    )
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// `$NAME` or `${NAME...}`; not a substitution, and not `"$@"`, which a wrapper runs its own words by.
fn is_variable(word: &str) -> bool {
    word.strip_prefix('$').is_some_and(|name| {
        name.strip_prefix('{')
            .unwrap_or(name)
            .starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_reading_that_does_not_end_is_said_and_refuses_nothing() {
        let found = within(Duration::from_millis(10), || {
            std::thread::sleep(Duration::from_secs(60));
            Found::default()
        });
        assert_eq!(found.refused, None);
        let said = found.unjudged.unwrap_or_default();
        assert!(said.contains("not through in"), "{said}");
    }
}
