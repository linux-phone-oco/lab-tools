//! Running what was planned: a test binary that fails fails the check, what the plan names is chosen, and nothing
//! drops out unsaid.

use land_check::changed::Changed;
use land_check::graph::Graph;
use land_check::plan::plan;
use land_check::rules::{Rules, DEFAULT_LIMIT};
use land_check::run::{all_built, choose, run, verdict, Binary};
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;

/// A program that says `word` and ends with `code`, in a folder of its own.
fn program(name: &str, word: &str, code: i32) -> Binary {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("run-{name}"));
    std::fs::create_dir_all(&dir).unwrap();
    let program = dir.join(name);
    std::fs::write(
        &program,
        format!("#!/bin/sh\necho {word} \"$CARGO_PKG_NAME\" \"$(pwd)\"\nexit {code}\n"),
    )
    .unwrap();
    std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
    Binary {
        package: "a".into(),
        target: name.into(),
        integration: true,
        program,
        dir,
        include_ignored: false,
        limit: DEFAULT_LIMIT,
    }
}

#[test]
fn a_failing_binary_fails_the_check_and_every_binary_is_run() {
    let pool = [
        // a job's binaries run one after another, and one failing does not stop the next
        vec![program("passes", "ok", 0), program("fails", "no", 101)],
        vec![program("passes_too", "ok", 0)],
    ];
    let alone = [program("fails_alone", "no", 1)];
    let outcomes = run(&pool, &alone, 2);
    assert_eq!(outcomes.len(), 4);
    let e = verdict(&outcomes).unwrap_err();
    assert!(
        e.starts_with("2 test binaries failed")
            && e.contains("a fails")
            && e.contains("a fails_alone"),
        "{e}"
    );
}

#[test]
fn a_binary_that_does_not_start_fails_the_check() {
    let mut gone = program("gone", "x", 0);
    std::fs::remove_file(&gone.program).unwrap();
    gone.target = "gone".into();
    assert!(verdict(&run(&[vec![gone]], &[], 1)).is_err());
}

#[test]
fn passing_binaries_pass() {
    let said = verdict(&run(&[vec![program("fine", "ok", 0)]], &[], 4)).unwrap();
    assert!(said.starts_with("1 test binaries passed"), "{said}");
}

fn graph() -> Graph {
    Graph::parse(
        br#"{"workspace_root":"/w","packages":[{"name":"vm","manifest_path":"/w/vm/Cargo.toml","dependencies":[],
        "targets":[{"name":"vm","kind":["lib"],"test":true},{"name":"qemu","kind":["test"],"test":true},
        {"name":"slow","kind":["test"],"test":true},{"name":"build-script-build","kind":["custom-build"],"test":false}]}]}"#,
    )
    .unwrap()
}

fn built(target: &str, integration: bool) -> Binary {
    Binary {
        package: "vm".into(),
        target: target.into(),
        integration,
        program: PathBuf::from("/w/target/x"),
        dir: PathBuf::from("/w/vm"),
        include_ignored: false,
        limit: DEFAULT_LIMIT,
    }
}

const RULES: &str =
    "whole-names = []\n[[alone]]\npackage = \"vm\"\ntargets = [\"qemu\"]\nwhy = \"x\"\n\
                     [[always]]\npackage = \"vm\"\ntargets = [\"qemu\"]\nwhy = \"x\"\n";

#[test]
fn the_virtual_machine_test_is_chosen_alone_when_nothing_of_its_crate_changed() {
    let rules = Rules::parse(RULES).unwrap();
    let nothing = Changed::Files(Default::default());
    let p = plan(&nothing, &graph(), &rules);
    let all = [built("vm", false), built("qemu", true), built("slow", true)];
    let (side_by_side, alone) = choose(&all, &p, &rules).unwrap();
    assert_eq!(side_by_side, Vec::<Vec<Binary>>::new());
    assert_eq!(alone, [built("qemu", true)]);
}

#[test]
fn a_package_s_unit_tests_can_be_named_alone() {
    let rules = Rules::parse(
        "whole-names = []\n[[alone]]\npackage = \"vm\"\ntargets = [\"(unit)\"]\nwhy = \"x\"\n",
    )
    .unwrap();
    let p = plan(&Changed::Unknown("x".into()), &graph(), &rules);
    let all = [built("vm", false), built("qemu", true)];
    let (side_by_side, alone) = choose(&all, &p, &rules).unwrap();
    assert_eq!(side_by_side, [vec![built("qemu", true)]]);
    assert_eq!(alone, [built("vm", false)]);
}

#[test]
fn tests_of_one_folder_are_one_job() {
    let rules = Rules::parse(
        "whole-names = []\n[[shared]]\nfolder = \"f\"\npackage = \"vm\"\ntargets = [\"qemu\", \"slow\"]\n\
         [[first]]\npackage = \"vm\"\ntargets = [\"slow\"]\nwhy = \"x\"\n",
    )
    .unwrap();
    let p = plan(&Changed::Unknown("x".into()), &graph(), &rules);
    let all = [built("vm", false), built("qemu", true), built("slow", true)];
    let (side_by_side, _) = choose(&all, &p, &rules).unwrap();
    assert_eq!(
        side_by_side,
        [
            vec![built("qemu", true), built("slow", true)],
            vec![built("vm", false)]
        ]
    );
}

#[test]
fn a_test_named_to_include_ignored_is_run_with_them() {
    let rules = Rules::parse(
        "whole-names = []\n[[include-ignored]]\npackage = \"vm\"\ntargets = [\"slow\"]\nwhy = \"x\"\n",
    )
    .unwrap();
    let p = plan(&Changed::Unknown("x".into()), &graph(), &rules);
    let all = [built("qemu", true), built("slow", true)];
    let (jobs, _) = choose(&all, &p, &rules).unwrap();
    let asked: Vec<(&str, bool)> = jobs
        .iter()
        .flatten()
        .map(|b| (b.target.as_str(), b.include_ignored))
        .collect();
    assert_eq!(asked, [("qemu", false), ("slow", true)]);

    // the binary gets the flag: this one ends 0 only with it
    let mut told = program("told", "ok", 0);
    std::fs::write(&told.program, "#!/bin/sh\n[ \"$1\" = --include-ignored ]\n").unwrap();
    told.include_ignored = true;
    verdict(&run(&[vec![told.clone()]], &[], 1)).unwrap();
    told.include_ignored = false;
    assert!(verdict(&run(&[vec![told]], &[], 1)).is_err());
}

#[test]
fn a_named_test_that_was_not_built_fails() {
    let rules = Rules::parse(RULES).unwrap();
    let p = plan(&Changed::Unknown("x".into()), &graph(), &rules);
    let e = choose(&[built("vm", false)], &p, &rules).unwrap_err();
    assert!(e.contains("vm qemu"), "{e}");
}

#[test]
fn a_test_target_cargo_declares_and_no_binary_was_seen_of_fails() {
    let all = [built("vm", false), built("qemu", true), built("slow", true)];
    all_built(&all, &graph()).unwrap();
    let e = all_built(&all[..2], &graph()).unwrap_err();
    assert!(e.contains("2 test binaries of 3"), "{e}");
    assert!(all_built(&[], &graph()).is_err());
}
