//! lpoco-root-finder: wait for the partition, look, say the line on the kernel log and the cable, then restart by the
//! word.

mod cli;
mod say;

use argenv_resolve::{InputResolveExt, Severity};
use cli::{Contract as C, Line};
use lpoco_root_finder::{look, written, BlockNodes, Reason, Report, Verdict, Wanted};
use std::time::{Duration, Instant};

/// Seconds a look may take past the wait for the partition.
const LOOK_S: u64 = 10;

fn main() {
    let line = the_line();
    let verdict = looked_until_listed(&line);
    let report = Report {
        partition: line.partition.clone(),
        verdict,
        sectors: written(line.sys.as_ref()),
    };
    say::on_the_logs(&report.line());
    let heard = say::on_the_cable(&line, &report.line());
    if let Some((program, word)) = &line.restart {
        say::restart(program, word);
    }
    std::process::exit(match heard {
        say::Heard::TheWord => say::THE_WORD_CAME,
        say::Heard::NoPort => say::THE_WORD_UNHEARD,
        say::Heard::Nothing => report.verdict.exit_code(),
    });
}

/// A wrong line ends 64: argenv's own end is 1, which here says "no root of ours".
fn the_line() -> Line {
    let r = C::parse_and_lint(argenv_resolve::OnProblems::WarnOnly);
    if C::HELP.get_from(&r).unwrap_or(false) {
        print!("{}", cli::usage());
        // not 0, which says "a root of ours"
        std::process::exit(64);
    }
    let wrong: Vec<String> = argenv_resolve::lint(&C::records(), &r)
        .iter()
        .filter(|f| f.severity() == Severity::Error)
        .map(ToString::to_string)
        .collect();
    let line = if wrong.is_empty() {
        Line::of(&r)
    } else {
        Err(wrong.join("; "))
    };
    line.unwrap_or_else(|why| {
        eprintln!("lpoco-root-finder: {why}\n\n{}", cli::usage());
        std::process::exit(64);
    })
}

/// The storage is probed beside the init: the partition may be listed a few seconds late.
fn looked_until_listed(line: &Line) -> Verdict {
    let wanted = Wanted {
        partition: line.partition.clone(),
        label: line.label.clone(),
        sys: line.sys.clone().into(),
        dev: line.dev.clone().into(),
    };
    let until = Instant::now() + Duration::from_secs(line.wait_s);
    let (say, said) = std::sync::mpsc::channel();
    std::thread::spawn(move || say.send(looked(&wanted, until)));
    // a read of failing storage may never return: the line and the restart come all the same
    said.recv_timeout(Duration::from_secs(line.wait_s + LOOK_S))
        .unwrap_or_else(|e| Verdict::Unread {
            why: format!("the look did not end: {e}"),
        })
}

fn looked(wanted: &Wanted, until: Instant) -> Verdict {
    loop {
        let verdict = look(wanted, &BlockNodes);
        let not_there = matches!(
            verdict,
            Verdict::NoRoot {
                reason: Reason::NoPartition {}
            } | Verdict::Unread { .. }
        );
        if !not_there || Instant::now() >= until {
            return verdict;
        }
        std::thread::sleep(Duration::from_millis(500));
    }
}
