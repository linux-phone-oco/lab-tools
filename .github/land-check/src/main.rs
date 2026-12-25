//! Which tests a change can break, and running them: what `make land-check` runs on the lab machine in place of
//! `cargo test --workspace`. CI runs the whole.

use land_check::cli::{self, Ask, Command};
use land_check::graph::Graph;
use land_check::plan::{plan, Plan};
use land_check::rules::Rules;
use land_check::{changed, run, scan};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

fn main() -> ExitCode {
    match check() {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            eprintln!("land-check: {why}");
            ExitCode::FAILURE
        }
    }
}

fn check() -> Result<(), String> {
    let ask = cli::ask()?;
    let root = the_tree_s_top()?;
    let graph = Graph::read(&root)?;
    let rules = Rules::read(&root)?;
    rules.check(&root, &graph)?;
    let plan = what_to_run(&ask, &root, &graph, &rules)?;
    match ask.command {
        Command::Plan => say(&plan, ask.json),
        Command::Test => test(&root, &graph, &rules, &plan, ask.jobs),
    }
}

fn the_tree_s_top() -> Result<PathBuf, String> {
    let here = std::env::current_dir().map_err(|e| format!("no current folder: {e}"))?;
    if !here.join(land_check::rules::FILE).is_file() {
        return Err(format!(
            "run from the repository's top folder: no {} here",
            land_check::rules::FILE
        ));
    }
    here.canonicalize().map_err(|e| format!("{e}"))
}

fn what_to_run(ask: &Ask, root: &Path, graph: &Graph, rules: &Rules) -> Result<Plan, String> {
    let changed = if ask.whole {
        changed::Changed::Unknown("LAND_CHECK_WHOLE asks for it".into())
    } else {
        changed::since_default_branch(root)
    };
    let undeclared = scan::undeclared(root, graph, rules)?;
    Ok(plan(&changed, graph, rules).or_whole(undeclared.first().map(ToString::to_string)))
}

fn say(plan: &Plan, json: bool) -> Result<(), String> {
    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(plan).map_err(|e| format!("{e}"))?
        );
    } else {
        println!("{}", plan.statement());
    }
    Ok(())
}

fn test(root: &Path, graph: &Graph, rules: &Rules, plan: &Plan, jobs: usize) -> Result<(), String> {
    println!("{}", plan.statement());
    let built = run::build(root, graph)?;
    let (side_by_side, alone) = run::choose(&built, plan, rules)?;
    let outcomes = run::run(&side_by_side, &alone, jobs);
    let slowest = run::verdict(&outcomes)?;
    run::doc_tests(root)?;
    println!("land-check: {slowest}");
    println!("{}", plan.statement());
    Ok(())
}
