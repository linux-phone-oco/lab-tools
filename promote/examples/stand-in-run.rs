//! A stand-in for the runs whose logs the records name, for the procedure's tests: a virtual machine's run and a way
//! back's program, each a real run of lpoco-attended, so that the gate reads logs a run wrote and not typed ones.
//! Nothing of it reaches a phone or a disk. What it says it did comes from its environment: STAND_SHOWN (kinds, words
//! apart) of the plan STAND_PLAN, STAND_PUTS (PARTITION:FILE words) and STAND_FAILS (its second step fails).

use lpoco_attended::{procedure, run_step, Kind, Step};
use lpoco_promote::records;
use std::path::Path;

fn main() {
    let _run = procedure("stand-in-run", "google-walleye");
    let said = |name: &str| std::env::var(name).unwrap_or_default();
    for put in said("STAND_PUTS").split_whitespace() {
        let (partition, file) = put.split_once(':').expect("PARTITION:FILE");
        lpoco_promote::puts_back(partition, Path::new(file)).expect("the file is there");
    }
    for word in said("STAND_SHOWN").split_whitespace() {
        let kind: records::Kind =
            serde_json::from_value(serde_json::Value::String(word.into())).expect("a kind");
        lpoco_promote::shown(kind, Path::new(&said("STAND_PLAN"))).expect("the plan is there");
    }
    run_step(Step::new(Kind::Do, "the run on the stand-in disks", || {
        Ok::<(), String>(())
    }));
    let fails = !said("STAND_FAILS").is_empty();
    run_step(Step::new(
        Kind::Check,
        "what the run left holds",
        move || {
            if fails {
                Err("it does not hold".to_string())
            } else {
                Ok(())
            }
        },
    ));
}
