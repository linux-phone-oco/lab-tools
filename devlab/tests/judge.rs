//! `lpoco lab judge` (docs item devlab-judges-against-n; design research/bringup/2026-12-23/one-flow-and-lab-layout.md
//! sections 6 (c), 13 and 14): the reads of a composition's starts are recorded from the phone and judged against N's
//! baseline. The phone here is a stand-in: `ssh` runs the tool's own scripts with /proc and the composition file from a
//! folder, and `lpoco-health` answers with walleye's captured report (tests/fixtures/judge/SOURCES.md). The composition
//! file is written by osfact's own writer from walleye's [[composition]] and the part that run brought up. The boot ids,
//! the uptimes, the image sums and every fault put into a report are made up, as the item's proof asks.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const REPORT: &str = include_str!("fixtures/judge/walleye-run-56.jsonl");
const MEMORY: &str = include_str!("fixtures/judge/mounts-memory");
const STORAGE: &str = include_str!("fixtures/judge/mounts-storage");
/// walleye's own verdict line of that run.
const HEALTHY: &str = "lpoco-health 19700101-000218: healthy: 22 pass, 9 in known gaps, 11 not measured, 0 fail [conditions: no-modem, no-network]\n";
const UNHEALTHY: &str = "lpoco-health 19700101-000218: UNHEALTHY: 1 failing of 42 - made up\n";
const TAG: &str = "int/walleye/proven/v7.3/4";

/// The gaps of walleye's device.toml, each with the item its comment names there.
const GAPS: &[(&str, &str)] = &[
    ("wifi", "walleye-wifi-wcn3990"),
    ("bluetooth", "walleye-wifi-wcn3990"),
    ("camera-rear", "walleye-camera-camss-diff"),
    ("camera-front", "walleye-camera-camss-diff"),
    ("haptics", "walleye-haptics-on-the-base"),
    ("nfc", "walleye-nfc-part-in-composition"),
    ("sensors", "walleye-sensors-on-the-base"),
    ("usb-otg", "walleye-usb-role-switch"),
];

/// walleye's [[composition]], each part with its run.
const PROVEN: &[(&str, &str)] = &[
    ("console/readable", "29"),
    ("core", "26"),
    ("health/awake", "29"),
    ("health/suite", "26"),
    ("lab/health", "26"),
    ("lab/usb-access", "26"),
];

/// The composition file of a root: the proven parts and those it brings up, by osfact's writer.
fn composition(unproven: &[&str]) -> String {
    let parts: Vec<(String, Option<String>)> = PROVEN
        .iter()
        .map(|(n, r)| (n.to_string(), Some(r.to_string())))
        .chain(unproven.iter().map(|n| (n.to_string(), None)))
        .collect();
    osfact::pack::composition_text(TAG, &parts).unwrap()
}

struct Lab(PathBuf);

impl Drop for Lab {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn script(file: &Path, body: &str) {
    use std::os::unix::fs::PermissionsExt;
    std::fs::write(file, format!("#!/bin/sh\n{body}\n")).unwrap();
    std::fs::set_permissions(file, std::fs::Permissions::from_mode(0o755)).unwrap();
}

/// One start as the phone would show it to one read.
struct Start {
    boot: &'static str,
    uptime: u64,
    mounts: &'static str,
    report: String,
    verdict: &'static str,
    composition: String,
    /// The needs file beside the composition; empty: a root that has none.
    needs: String,
}

fn start(boot: &'static str, uptime: u64) -> Start {
    Start {
        boot,
        uptime,
        mounts: MEMORY,
        report: REPORT.to_string(),
        verdict: HEALTHY,
        composition: composition(&["ufs"]),
        needs: String::new(),
    }
}

/// Three starts, the third read again after an hour.
fn enough() -> Vec<Start> {
    vec![
        start("boot-1", 200),
        start("boot-2", 200),
        start("boot-3", 200),
        start("boot-3", 3605),
    ]
}

/// The report with the outcome of one check (component/test) changed, as a planted fault would show.
fn with(report: &str, key: &str, outcome: &str, detail: &str) -> String {
    let (component, test) = key.split_once('/').unwrap();
    let mut changed = 0;
    let out: String = report
        .lines()
        .map(|l| {
            let mut v: serde_json::Value = serde_json::from_str(l).unwrap();
            if v["component"] == component && v["test"] == test {
                v["outcome"] = outcome.into();
                v["detail"] = detail.into();
                changed += 1;
            }
            format!("{v}\n")
        })
        .collect();
    assert_eq!(changed, 1, "{key} is one line of the captured report");
    out
}

fn each(starts: &mut [Start], f: impl Fn(&mut Start)) {
    starts.iter_mut().for_each(f);
}

/// An `[images.NAME]` of the stand-in lab; the sums are a byte repeated, made up.
#[derive(Clone)]
struct Image {
    name: &'static str,
    sum: &'static str,
    root: &'static str,
    unproven: &'static str,
}

const fn image(name: &'static str, sum: &'static str, root: &'static str) -> Image {
    Image {
        name,
        sum,
        root,
        unproven: "ufs",
    }
}

/// proven-4 is N; proven-5 the candidate, its lease image of the same root.
fn images() -> Vec<Image> {
    vec![
        image("proven-4", "a4", "c4"),
        image("proven-5", "a5", "c5"),
        image("proven-5-lease", "b5", "c5"),
    ]
}

fn gap_table(gaps: &[(&str, &str)]) -> String {
    let lines: String = gaps
        .iter()
        .map(|(c, i)| format!("{c} = \"{i}\"\n"))
        .collect();
    format!("[health.gaps]\n{lines}")
}

fn ufs(health: &str) -> String {
    format!("for = \"the Pixel 2's UFS storage\"\nhealth = {health}\n")
}

fn refused(said: &str) -> Vec<&str> {
    said.lines()
        .filter_map(|l| l.strip_prefix("refused: "))
        .collect()
}

/// Exit 1, and a refusal that starts with these words.
fn assert_refused(run: (i32, String), words: &str) {
    let (code, said) = run;
    assert_eq!(code, 1, "{said}");
    assert!(
        refused(&said).iter().any(|r| r.starts_with(words)),
        "no refusal starts with {words:?}: {said}"
    );
}

impl Lab {
    fn new(name: &str) -> Lab {
        let d = std::env::temp_dir().join(format!("lpoco-judge-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        for sub in [
            "home",
            "bin",
            "lab/parts",
            "phone/bin",
            "phone/proc/sys/kernel/random",
            "phone/run",
            "phone/usr/share/osfact",
        ] {
            std::fs::create_dir_all(d.join(sub)).unwrap();
        }
        let phone = d.join("phone").display().to_string();
        script(
            &d.join("bin/ssh"),
            &format!(
                "case \"$*\" in *' true') exit 0;; esac\n\
                 sed -e 's|/proc/|{phone}/proc/|g' -e 's|/run/lpoco-health|{phone}/run/lpoco-health|g' \
                 -e 's|/usr/share/osfact/|{phone}/usr/share/osfact/|g' | PATH='{phone}/bin':\"$PATH\" sh -s"
            ),
        );
        script(
            &d.join("phone/bin/lpoco-health"),
            &format!(
                "if [ \"$1\" = latest ]; then cat '{phone}/report.jsonl'; exit 0; fi\n\
                 cat '{phone}/verdict' >&2\n\
                 ! grep -q UNHEALTHY '{phone}/verdict'"
            ),
        );
        std::fs::write(
            d.join("lab/parts/ufs.toml"),
            ufs("[\"ufs-sustained-read\"]"),
        )
        .unwrap();
        let lab = Lab(d);
        lab.manifest(&gap_table(GAPS), &images());
        lab
    }

    /// The lab's manifest: its gaps table and its images.
    fn manifest(&self, gaps: &str, images: &[Image]) {
        let key = self.0.join("id_test");
        std::fs::write(&key, "not a real key\n").unwrap();
        std::fs::set_permissions(&key, std::os::unix::fs::PermissionsExt::from_mode(0o600))
            .unwrap();
        let images: String = images
            .iter()
            .map(|i| {
                let unproven = match i.unproven {
                    "" => String::new(),
                    p => format!("unproven_part = \"{p}\"\n"),
                };
                format!(
                    "[images.{}]\npath = \"images/{}.img\"\nkernel_tag = \"{TAG}\"\nsha256 = \"{}\"\n\
                     root_sha256 = \"{}\"\n{unproven}",
                    i.name,
                    i.name,
                    i.sum.repeat(32),
                    i.root.repeat(32),
                )
            })
            .collect();
        std::fs::write(
            self.0.join("lab/device.toml"),
            format!(
                "[device]\ncodename = \"google-walleye\"\n\
                 [connection]\nlogin = \"key\"\nidentity = \"{}\"\nuser = \"root\"\naddresses = [\"10.9.9.8\"]\n\
                 [health]\ncomposed_kernel_mark = \"-proven-\"\n{gaps}\n{images}",
                key.display(),
            ),
        )
        .unwrap();
    }

    /// The images, one of them changed.
    fn with_image(&self, name: &str, change: impl Fn(&mut Image)) {
        let mut all = images();
        change(all.iter_mut().find(|i| i.name == name).unwrap());
        self.manifest(&gap_table(GAPS), &all);
    }

    fn run(&self, args: &[&str]) -> (i32, String) {
        let path = format!(
            "{}:{}",
            self.0.join("bin").display(),
            std::env::var("PATH").unwrap()
        );
        let o = Command::new(env!("CARGO_BIN_EXE_lpoco-lab"))
            .arg("--device")
            .arg(self.0.join("lab/device.toml"))
            .args(args)
            .current_dir(&self.0)
            .env("HOME", self.0.join("home"))
            .env("PATH", path)
            .env_remove("PHONE_PASS")
            .stdin(Stdio::null())
            .output()
            .unwrap();
        let said = format!(
            "{}{}",
            String::from_utf8_lossy(&o.stdout),
            String::from_utf8_lossy(&o.stderr)
        );
        (o.status.code().unwrap_or(-1), said)
    }

    /// `judge read` of the stand-in phone as it shows this start; what the tool said.
    fn try_read(&self, args: &[&str], s: &Start) -> (i32, String) {
        let phone = self.0.join("phone");
        let put = |file: &str, text: &str| std::fs::write(phone.join(file), text).unwrap();
        put("proc/mounts", s.mounts);
        put("proc/uptime", &format!("{}.17 100.00\n", s.uptime));
        put("proc/sys/kernel/random/boot_id", &format!("{}\n", s.boot));
        put("usr/share/osfact/composition", &s.composition);
        put("usr/share/osfact/composition-needs", &s.needs);
        let report: String = s
            .report
            .lines()
            .map(|l| {
                let mut v: serde_json::Value = serde_json::from_str(l).unwrap();
                v["boot"] = s.boot.into();
                format!("{v}\n")
            })
            .collect();
        put("report.jsonl", &report);
        put("verdict", s.verdict);
        let mut all = vec!["judge", "read"];
        all.extend_from_slice(args);
        self.run(&all)
    }

    fn read(&self, args: &[&str], s: &Start) {
        let (code, said) = self.try_read(args, s);
        assert_eq!(code, 0, "read {args:?}: {said}");
    }

    fn starts(&self, composition: &str, starts: &[Start]) {
        for s in starts {
            self.read(&[composition], s);
        }
    }

    fn baseline(&self, composition: &str) -> Option<String> {
        std::fs::read_to_string(self.0.join(format!(
            "home/.local/state/devlab/google-walleye/baseline-{composition}.txt"
        )))
        .ok()
    }

    /// N as walleye's captured run shows it, judged and its baseline written.
    fn with_n(name: &str) -> Lab {
        let lab = Lab::new(name);
        lab.starts("proven-4", &enough());
        let (code, said) = lab.run(&["judge", "first", "proven-4"]);
        assert_eq!(code, 0, "{said}");
        lab
    }

    fn candidate(&self) -> (i32, String) {
        self.run(&["judge", "candidate", "proven-5", "--against", "proven-4"])
    }
}

#[test]
fn three_starts_and_the_hour_from_memory_are_accepted_and_write_the_baseline_of_n() {
    let lab = Lab::with_n("accepted");
    let baseline = lab.baseline("proven-4").expect("written");
    assert!(baseline.contains("kernel/composed-base\n"), "{baseline}");
    assert!(baseline.contains("battery/charger-online\n"), "{baseline}");
    assert!(
        !baseline.contains("wifi/wifi-interface"),
        "a check that fails in a known gap is not of the baseline: {baseline}"
    );
    lab.starts("proven-5", &enough());
    let (code, said) = lab.candidate();
    assert_eq!(code, 0, "{said}");
    assert!(said.contains("accepted: proven-5"), "{said}");
    assert!(lab.baseline("proven-5").is_some(), "it is the next N");
}

#[test]
fn a_regression_against_n_is_refused_naming_its_check() {
    let lab = Lab::with_n("regression");
    let mut starts = enough();
    // only the hour's end read loses it: "not measured" is worse than N's pass
    starts[3].report = with(REPORT, "display-panel/console-readable", "skip", "made up");
    lab.starts("proven-5", &starts);
    let (code, said) = lab.candidate();
    assert_eq!(code, 1, "{said}");
    let r = refused(&said);
    assert_eq!(r.len(), 1, "{said}");
    assert!(
        r[0].starts_with("worse than proven-4: display-panel/console-readable (skip: made up)"),
        "{said}"
    );
    assert!(
        lab.baseline("proven-5").is_none(),
        "refused changes nothing"
    );
}

/// The composed-base line as the suite's own check says it of a root with this composition file.
fn composed_base(dir: &Path, composition: &str) -> (String, String) {
    let root = dir.join("root");
    std::fs::create_dir_all(root.join("proc/sys/kernel")).unwrap();
    std::fs::create_dir_all(root.join("usr/share/osfact")).unwrap();
    std::fs::write(root.join("proc/sys/kernel/osrelease"), "7.3.0-proven-4\n").unwrap();
    std::fs::write(root.join(osfact::pack::COMPOSITION_PATH), composition).unwrap();
    let suite = concat!(env!("CARGO_MANIFEST_DIR"), "/../health/suite");
    let o = Command::new("sh")
        .arg(format!("{suite}/checks/base/96-composed-base.sh"))
        .env("LPOCO_HEALTH_ROOT", &root)
        .env("LPOCO_HEALTH_LIB", format!("{suite}/lib.sh"))
        .env("COMPOSED_KERNEL_MARK", "-proven-")
        .output()
        .unwrap();
    let line = String::from_utf8(o.stdout).unwrap();
    let mut words = line.trim().splitn(4, ' ');
    let outcome = words.next().unwrap().to_string();
    (outcome, words.nth(2).unwrap().to_string())
}

#[test]
fn a_candidate_with_two_unproven_parts_is_refused_naming_them() {
    let lab = Lab::with_n("two-unproven");
    let two = composition(&["nfc", "ufs"]);
    let (outcome, detail) = composed_base(&lab.0, &two);
    assert_eq!(outcome, "fail", "{detail}");
    let mut starts = enough();
    each(&mut starts, |s| {
        s.report = with(REPORT, "kernel/composed-base", &outcome, &detail);
        s.verdict = UNHEALTHY;
        s.composition = two.clone();
    });
    lab.starts("proven-5", &starts);
    let run = lab.candidate();
    assert_refused(
        run.clone(),
        // "nfc ufs" from the check's own count, "nfc, ufs" where an lpoco-health on PATH counts for it
        "kernel/composed-base (fail: more than one unproven part on the base: nfc",
    );
    assert_refused(
        run,
        "read back differs: the root brings up nfc, ufs, [images.proven-5] declares ufs",
    );
}

#[test]
fn a_candidate_with_a_known_fault_given_on_purpose_is_refused_by_name() {
    let lab = Lab::with_n("known-fault");
    let mut starts = enough();
    each(&mut starts, |s| {
        s.report = with(REPORT, "touch/touch-axes", "fail", "the planted fault");
        s.verdict = UNHEALTHY;
    });
    lab.starts("proven-5", &starts);
    let (code, said) = lab.candidate();
    assert_eq!(code, 1, "{said}");
    let r = refused(&said);
    for wanted in [
        "unhealthy: touch/touch-axes (the planted fault)",
        "worse than proven-4: touch/touch-axes (fail: the planted fault)",
        "the phone's own report: lpoco-health 19700101-000218: UNHEALTHY: 1 failing of 42",
    ] {
        assert!(r.iter().any(|l| l.contains(wanted)), "{wanted}: {said}");
    }
    assert!(lab.baseline("proven-5").is_none());
}

#[test]
fn n_with_one_undeclared_failure_is_refused_as_n() {
    let lab = Lab::new("undeclared");
    let without_nfc: Vec<(&str, &str)> = GAPS.iter().copied().filter(|g| g.0 != "nfc").collect();
    lab.manifest(&gap_table(&without_nfc), &images());
    lab.starts("proven-4", &enough());
    let (code, said) = lab.run(&["judge", "first", "proven-4"]);
    assert_eq!(code, 1, "{said}");
    let r = refused(&said);
    assert_eq!(r.len(), 1, "{said}");
    assert!(
        r[0].starts_with("unhealthy: nfc/nfc-device (no NFC device)"),
        "{said}"
    );
    assert!(lab.baseline("proven-4").is_none());
    // and nothing can be judged against it
    lab.starts("proven-5", &enough());
    let (code, said) = lab.candidate();
    assert_eq!(code, 1, "{said}");
    assert!(said.contains("no baseline of proven-4"), "{said}");
}

#[test]
fn a_known_gap_that_names_no_item_is_not_declared() {
    let lab = Lab::new("no-item");
    let words: Vec<String> = GAPS.iter().map(|g| format!("\"{}\"", g.0)).collect();
    lab.manifest(&format!("gaps = [{}]", words.join(", ")), &images());
    lab.starts("proven-4", &enough());
    assert_refused(
        lab.run(&["judge", "first", "proven-4"]),
        "known gap nfc names no item",
    );
}

#[test]
fn a_known_gap_whose_check_passes_is_reported_so_it_is_taken_off() {
    let lab = Lab::with_n("gap-passes");
    let mut starts = enough();
    each(&mut starts, |s| {
        s.report = with(REPORT, "nfc/nfc-device", "pass", "made up: nfc0");
    });
    lab.starts("proven-5", &starts);
    let (code, said) = lab.candidate();
    assert_eq!(code, 0, "news, not a refusal: {said}");
    assert!(
        said.contains("known gap nfc (walleye-nfc-part-in-composition): nfc/nfc-device now passes"),
        "{said}"
    );
    assert!(!said.contains("known gap wifi ("), "{said}");
}

#[test]
fn fewer_starts_and_less_time_are_refused() {
    let lab = Lab::with_n("too-few");
    lab.starts(
        "proven-5",
        &[
            start("boot-1", 200),
            start("boot-2", 3599),
            start("boot-2", 200),
        ],
    );
    let run = lab.candidate();
    assert_refused(run.clone(), "fewer starts: 2 of the 3");
    assert_refused(run, "less time: the longest start was read at 3599 s");
}

#[test]
fn a_start_that_was_not_from_memory_is_refused_naming_it() {
    let lab = Lab::with_n("storage");
    let mut starts = enough();
    starts[1].mounts = STORAGE;
    lab.starts("proven-5", &starts);
    let (code, said) = lab.candidate();
    assert_eq!(code, 1, "{said}");
    assert!(
        refused(&said)
            .iter()
            .any(|r| r.starts_with("not from memory: / is overlay") && r.contains("boot-2")),
        "{said}"
    );
}

#[test]
fn the_new_parts_own_checks_must_pass_and_must_be_named() {
    let lab = Lab::with_n("part");
    let mut starts = enough();
    each(&mut starts, |s| {
        s.report = with(REPORT, "storage-ufs/ufs-sustained-read", "skip", "made up");
    });
    lab.starts("proven-5", &starts);
    assert_refused(
        lab.candidate(),
        "part ufs: its check ufs-sustained-read does not pass (skip: made up)",
    );
    // the check of another component by the same id is not this part's
    std::fs::write(
        lab.0.join("lab/parts/ufs.toml"),
        ufs("[\"camera-rear/image-sensor\"]"),
    )
    .unwrap();
    let (code, said) = lab.candidate();
    assert_eq!(code, 1, "{said}");
    assert!(
        said.contains("part ufs: its check camera-rear/image-sensor does not pass (fail:"),
        "{said}"
    );
    assert!(!said.contains("camera-front/image-sensor"), "{said}");
    std::fs::write(lab.0.join("lab/parts/ufs.toml"), ufs("[]")).unwrap();
    assert_refused(lab.candidate(), "part ufs: it names no health check");
}

/// The two files of a root that holds N's parts (ufs proven since) and brings up `brought`, each with the parts it
/// needs, by osfact's writers.
fn needing(brought: &[(&str, &[&str])]) -> (String, String) {
    needing_of(&[], brought)
}

/// As [`needing`], where proven parts need something too: `of_proven` says what, by their name.
fn needing_of(of_proven: &[(&str, &[&str])], brought: &[(&str, &[&str])]) -> (String, String) {
    let proven: Vec<(&str, &str)> = PROVEN
        .iter()
        .copied()
        .chain([("ufs", "61")])
        .filter(|(n, _)| !brought.iter().any(|(b, _)| b == n))
        .collect();
    let parts: Vec<(String, Option<String>)> = proven
        .iter()
        .map(|(n, r)| (n.to_string(), Some(r.to_string())))
        .chain(brought.iter().map(|(n, _)| (n.to_string(), None)))
        .collect();
    let needs: Vec<(&str, Vec<String>)> = proven
        .iter()
        .map(|(n, _)| {
            let needs = of_proven.iter().find(|(p, _)| p == n);
            (*n, needs.map_or(&[][..], |(_, needs)| needs))
        })
        .chain(brought.iter().copied())
        .map(|(n, needs)| (n, needs.iter().map(|s| s.to_string()).collect()))
        .collect();
    (
        osfact::pack::composition_text(TAG, &parts).unwrap(),
        osfact::brought_up::needs_text(needs.iter().map(|(n, needs)| (*n, needs.as_slice()))),
    )
}

/// The candidate brings up walleye's modem part, which needs the commons' qcom/modem-userland (walleye's
/// parts/modem.toml). Its health check is one of the captured report's, so that it can pass here.
fn modem_candidate(name: &str, root: (String, String)) -> Lab {
    let lab = Lab::with_n(name);
    std::fs::write(
        lab.0.join("lab/parts/modem.toml"),
        "for = \"the Pixel 2's modem\"\nneeds = [\"qcom/modem-userland\"]\nhealth = [\"ufs-sustained-read\"]\n",
    )
    .unwrap();
    lab.with_image("proven-5", |i| i.unproven = "modem");
    let mut starts = enough();
    each(&mut starts, |s| {
        (s.composition, s.needs) = root.clone();
    });
    lab.starts("proven-5", &starts);
    lab
}

const USERLAND: (&str, &[&str]) = ("qcom/modem-userland", &[]);
const MODEM: (&str, &[&str]) = ("modem", &["qcom/modem-userland"]);

#[test]
fn a_part_and_what_only_it_needs_is_judged_as_one_change_and_the_acceptance_names_both() {
    let lab = modem_candidate("one-change", needing(&[USERLAND, MODEM]));
    let (code, said) = lab.candidate();
    assert_eq!(code, 0, "{said}");
    assert!(
        said.contains("brought up: modem (with qcom/modem-userland)"),
        "{said}"
    );
}

#[test]
fn a_second_change_beside_it_is_refused_naming_what_came_with_each() {
    let lab = modem_candidate("two-changes", needing(&[USERLAND, MODEM, ("nfc", &[])]));
    assert_refused(
        lab.candidate(),
        "read back differs: the root brings up modem (with qcom/modem-userland), nfc, [images.proven-5] declares modem",
    );
}

/// A proven part gained a need after its run: N did not hold that part, so it is a change, whatever needs it now.
#[test]
fn a_need_a_proven_part_gained_that_n_did_not_hold_is_a_change_of_its_own() {
    let root = needing_of(&[("core", &["newfw"])], &[USERLAND, MODEM, ("newfw", &[])]);
    let lab = modem_candidate("gained-need", root);
    assert_refused(
        lab.candidate(),
        "read back differs: the root brings up modem (with qcom/modem-userland), newfw, [images.proven-5] declares modem",
    );
}

/// N's starts hold ufs with no run; a part proven since needs it.
#[test]
fn a_part_n_held_that_a_proven_part_needs_is_in_the_base() {
    let root = needing_of(&[("core", &["ufs"])], &[USERLAND, MODEM, ("ufs", &[])]);
    let lab = modem_candidate("held-need", root);
    let (code, said) = lab.candidate();
    assert_eq!(code, 0, "{said}");
    assert!(
        said.contains("[in the base already, needed by a proven part: ufs]"),
        "{said}"
    );
}

/// A read of N taken later, with the candidate on the phone, says nothing of what N held.
#[test]
fn a_later_read_of_n_does_not_widen_what_n_held() {
    let root = needing_of(&[("core", &["newfw"])], &[USERLAND, MODEM, ("newfw", &[])]);
    let lab = modem_candidate("widened", root.clone());
    let mut stray = start("boot-9", 200);
    (stray.composition, stray.needs) = root;
    lab.read(&["proven-4"], &stray);
    assert_refused(
        lab.candidate(),
        "read back differs: the root brings up modem (with qcom/modem-userland), newfw, [images.proven-5] declares modem",
    );
}

#[test]
fn an_n_with_no_counted_start_leaves_what_it_held_not_known() {
    let root = needing_of(&[("core", &["ufs"])], &[USERLAND, MODEM, ("ufs", &[])]);
    let lab = modem_candidate("n-unread", root);
    let of_n = lab
        .0
        .join("home/.local/state/devlab/google-walleye/starts/proven-4");
    std::fs::remove_dir_all(&of_n).unwrap();
    std::fs::create_dir(&of_n).unwrap();
    let run = lab.candidate();
    assert_refused(
        run.clone(),
        "read back differs: the root brings up modem (with qcom/modem-userland), ufs, [images.proven-5] declares modem",
    );
    assert!(
        run.1.contains(
            "ufs: a proven part needs it, and no kept start of proven-4 is counted: what it held is not known"
        ),
        "{}",
        run.1
    );
}

#[test]
fn a_gained_need_with_a_need_of_its_own_can_be_the_one_change_brought_up() {
    let lab = Lab::with_n("gained-chain");
    std::fs::write(
        lab.0.join("lab/parts/newfw.toml"),
        "for = \"what core needs since its run\"\nneeds = [\"newlib\"]\nhealth = [\"ufs-sustained-read\"]\n",
    )
    .unwrap();
    std::fs::write(
        lab.0.join("lab/parts/newlib.toml"),
        "for = \"what only that needs\"\n",
    )
    .unwrap();
    lab.with_image("proven-5", |i| i.unproven = "newfw");
    let root = needing_of(
        &[("core", &["newfw"])],
        &[("newlib", &[]), ("newfw", &["newlib"])],
    );
    let mut starts = enough();
    each(&mut starts, |s| {
        (s.composition, s.needs) = root.clone();
    });
    lab.starts("proven-5", &starts);
    let (code, said) = lab.candidate();
    assert_eq!(code, 0, "{said}");
    assert!(said.contains("brought up: newfw (with newlib)"), "{said}");
}

#[test]
fn a_part_that_comes_with_the_one_on_top_passes_its_own_checks_too() {
    let extra: (&str, &[&str]) = ("modem-extra", &[]);
    let modem: (&str, &[&str]) = ("modem", &["qcom/modem-userland", "modem-extra"]);
    let lab = modem_candidate("with-checks", needing(&[USERLAND, extra, modem]));
    std::fs::write(
        lab.0.join("lab/parts/modem-extra.toml"),
        "for = \"what only the modem part needs\"\nhealth = [\"extra-works\"]\n",
    )
    .unwrap();
    assert_refused(
        lab.candidate(),
        "part modem-extra: its check extra-works did not run",
    );
}

/// A root packed before osfact wrote what each part needs.
#[test]
fn a_root_without_the_needs_record_is_refused_as_before_saying_not_known() {
    let (composition, _) = needing(&[USERLAND, MODEM]);
    let lab = modem_candidate("no-record", (composition, String::new()));
    let run = lab.candidate();
    assert_refused(
        run.clone(),
        "read back differs: the root brings up qcom/modem-userland, modem, [images.proven-5] declares modem",
    );
    assert!(run.1.contains("not known"), "{}", run.1);
}

#[test]
fn a_part_of_the_commons_is_known_to_the_installed_program() {
    let lab = Lab::with_n("commons");
    lab.with_image("proven-5", |i| i.unproven = "console/readable");
    let mut starts = enough();
    each(&mut starts, |s| {
        s.composition = composition(&["ufs"])
            .replace("part console/readable 29\n", "")
            .replace("part ufs unproven", "part ufs 61")
            + "part console/readable unproven\n";
    });
    lab.starts("proven-5", &starts);
    let (code, said) = lab.candidate();
    assert_eq!(code, 0, "{said}");
}

#[test]
fn a_phone_that_runs_another_composition_than_the_image_declares_is_refused() {
    let lab = Lab::with_n("read-back");
    // the image says it brings up the console font; the phone runs the root that brings up ufs, as N does
    lab.with_image("proven-5", |i| i.unproven = "console/readable");
    lab.starts("proven-5", &enough());
    assert_refused(
        lab.candidate(),
        "read back differs: the root brings up ufs, [images.proven-5] declares console/readable",
    );
    // and an image that declares no new part, on a root that brings one up
    lab.with_image("proven-5", |i| i.unproven = "");
    assert_refused(
        lab.candidate(),
        "read back differs: the root brings up ufs, [images.proven-5] declares none",
    );
}

#[test]
fn starts_of_another_kernel_or_of_two_compositions_do_not_count_as_one() {
    let lab = Lab::with_n("two-compositions");
    let mut starts = enough();
    starts[0].composition = composition(&["ufs"]).replace("part core 26", "part core 30");
    starts[1].composition = composition(&["ufs"]).replace("v7.3/4", "v7.3/3");
    starts[2].composition = String::new();
    lab.starts("proven-5", &starts);
    let run = lab.candidate();
    assert_refused(
        run.clone(),
        "read back differs: the root does not say kernel int/walleye/proven/v7.3/4",
    );
    assert_refused(
        run.clone(),
        "read back differs: the root says no composition",
    );
    assert_refused(run, "read back differs: the starts state 4 compositions");
}

#[test]
fn the_hour_may_be_of_an_image_of_the_same_root_and_of_no_other() {
    let lab = Lab::with_n("images");
    lab.starts("proven-5", &enough()[..3]);
    let other = start("boot-9", 3605);
    let (code, said) = lab.try_read(&["proven-5", "--from-image", "proven-4"], &other);
    assert_eq!(code, 1, "N's image is not the candidate's: {said}");
    assert!(
        said.contains("proven-4 is not of proven-5's root"),
        "{said}"
    );
    lab.read(
        &["proven-5", "--from-image", "proven-5-lease"],
        &start("boot-4", 3605),
    );
    let (code, said) = lab.candidate();
    assert_eq!(code, 0, "{said}");
    // proven-5 is built anew: every start read was of the root before it
    lab.with_image("proven-5", |i| i.root = "d5");
    let run = lab.candidate();
    assert!(
        run.1.contains("4 reads of another image are not counted"),
        "{}",
        run.1
    );
    assert_refused(run, "fewer starts: 0 of the 3");
}

#[test]
fn a_stale_baseline_and_a_way_around_n_are_refused() {
    let lab = Lab::with_n("stale");
    lab.starts("proven-5", &enough());
    let (code, said) = lab.run(&["judge", "first", "proven-5"]);
    assert_eq!(code, 1, "{said}");
    assert!(
        said.contains("proven-4 is proven already: judge candidate proven-5 --against proven-4"),
        "{said}"
    );
    let (code, said) = lab.run(&["judge", "candidate", "proven-5", "--against", "proven-5"]);
    assert_eq!(code, 1, "{said}");
    assert!(said.contains("against itself"), "{said}");
    lab.with_image("proven-4", |i| i.root = "d4");
    let (code, said) = lab.candidate();
    assert_eq!(code, 1, "{said}");
    assert!(
        said.contains("proven-4 was built anew since its baseline"),
        "{said}"
    );
}

#[test]
fn a_wrong_read_is_set_aside_and_kept_so_the_starts_are_read_again() {
    let lab = Lab::with_n("discard");
    let mut wrong = start("boot-9", 200);
    wrong.mounts = STORAGE;
    lab.read(&["proven-5"], &wrong);
    lab.starts("proven-5", &enough());
    assert_eq!(
        lab.candidate().0,
        1,
        "one read from storage refuses the lot"
    );
    let (code, said) = lab.run(&["judge", "discard", "proven-5"]);
    assert_eq!(code, 0, "{said}");
    let aside = lab.0.join("home/.local/state/devlab/google-walleye/starts");
    let kept: Vec<String> = std::fs::read_dir(aside)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert!(
        kept.iter().any(|n| n.starts_with("proven-5.discarded-")),
        "set aside, not deleted: {kept:?}"
    );
    lab.starts("proven-5", &enough());
    let (code, said) = lab.candidate();
    assert_eq!(code, 0, "{said}");
    // N's own baseline goes with its reads
    let (code, said) = lab.run(&["judge", "discard", "proven-4"]);
    assert_eq!(code, 0, "{said}");
    assert!(lab.baseline("proven-4").is_none());
}

#[test]
fn what_was_accepted_is_asked_by_name_with_its_sums_and_the_n_it_was_held_to() {
    let lab = Lab::with_n("asked");
    let (code, said) = lab.run(&["judge", "accepted", "proven-5"]);
    assert_eq!(code, 1, "never judged: {said}");
    assert!(said.contains("proven-5 is not accepted"), "{said}");
    lab.starts("proven-5", &enough());
    assert_eq!(lab.candidate().0, 0);
    let answer = |name: &str| {
        let (code, said) = lab.run(&["judge", "accepted", name]);
        assert_eq!(code, 0, "{said}");
        serde_json::from_str::<serde_json::Value>(said.trim()).expect("one JSON object")
    };
    let state = lab.0.join("home/.local/state/devlab/google-walleye");
    assert_eq!(
        answer("proven-5"),
        serde_json::json!({
            "composition": "proven-5",
            "kind": "root",
            "sha256": "a5".repeat(32),
            "root_sha256": "c5".repeat(32),
            "against": "proven-4",
            "within": null,
            "report": state.join("report-proven-5.jsonl"),
        })
    );
    // the report kept is the longest start's, line for line as the phone showed it
    let kept = std::fs::read_to_string(state.join("report-proven-5.jsonl")).unwrap();
    let checks = |text: &str| text.lines().filter(|l| l.starts_with('{')).count();
    assert_eq!(checks(&kept), checks(REPORT), "{kept}");
    assert!(kept.contains("\"boot\":\"boot-3\""), "{kept}");
    // the first N was held to none
    assert_eq!(answer("proven-4")["against"], serde_json::Value::Null);
    // built anew since: what was judged is not what the manifest names now
    lab.with_image("proven-5", |i| i.sum = "d5");
    let (code, said) = lab.run(&["judge", "accepted", "proven-5"]);
    assert_eq!(code, 1, "{said}");
    assert!(said.contains("built anew since"), "{said}");
}

/// Two reports compared: every check that passed before and does not now is named, but for those expected.
#[test]
fn a_check_that_passed_and_is_gone_skipped_or_failing_is_named_and_the_expected_is_said_apart() {
    let lab = Lab::new("compare");
    let before = lab.0.join("before.jsonl");
    std::fs::write(&before, REPORT).unwrap();
    let after = lab.0.join("after.jsonl");
    let compare = |text: &str, expected: &str| {
        std::fs::write(&after, text).unwrap();
        let (code, said) = lab.run(&[
            "judge",
            "compare",
            before.to_str().unwrap(),
            after.to_str().unwrap(),
            "--expected",
            expected,
        ]);
        let answer: serde_json::Value = serde_json::from_str(said.trim()).expect(&said);
        (code, answer)
    };
    let (code, same) = compare(REPORT, "");
    assert_eq!(code, 0, "{same}");
    assert_eq!(
        same,
        serde_json::json!({"gone": [], "skipped": [], "worse": [], "differs": [], "expected": []})
    );
    // a check that still passes while what it says changed: caught only where its words are asked to stay
    let fewer = with(REPORT, "battery/charger-online", "pass", "made up: fewer");
    assert_eq!(compare(&fewer, "").0, 0);
    let same_words = |ids: &str| {
        std::fs::write(&after, &fewer).unwrap();
        let (code, said) = lab.run(&[
            "judge",
            "compare",
            before.to_str().unwrap(),
            after.to_str().unwrap(),
            "--same",
            ids,
        ]);
        (code, said)
    };
    let (code, said) = same_words("charger-online");
    assert_eq!(code, 1, "{said}");
    let answer: serde_json::Value = serde_json::from_str(said.trim()).expect(&said);
    let differs = answer["differs"][0].as_str().unwrap();
    assert!(
        differs.starts_with("battery/charger-online (was: ")
            && differs.ends_with("; now: made up: fewer)"),
        "{differs}"
    );
    let (code, said) = same_words("no-such-check");
    assert_eq!(code, 1, "{said}");
    assert!(
        said.contains("no check named no-such-check passed"),
        "{said}"
    );
    let without: String = REPORT
        .lines()
        .filter(|l| !l.contains("\"charger-online\""))
        .map(|l| format!("{l}\n"))
        .collect();
    let skipped = with(
        &without,
        "display-panel/console-readable",
        "skip",
        "made up",
    );
    let worse = with(&skipped, "kernel/boot-warnings", "fail", "made up");
    let (code, lost) = compare(&worse, "");
    assert_eq!(code, 1, "{lost}");
    assert_eq!(lost["gone"], serde_json::json!(["battery/charger-online"]));
    assert_eq!(
        lost["skipped"],
        serde_json::json!(["display-panel/console-readable"])
    );
    assert_eq!(
        lost["worse"],
        serde_json::json!(["kernel/boot-warnings (fail: made up)"])
    );
    // expected, by the check's id or its component/test: said apart, and nothing else excused
    let (code, meant) = compare(&worse, "charger-online display-panel/console-readable");
    assert_eq!(code, 1, "{meant}");
    assert_eq!(meant["gone"], serde_json::json!([]));
    assert_eq!(
        meant["expected"],
        serde_json::json!(["battery/charger-online", "display-panel/console-readable"])
    );
    let (code, meant) = compare(
        &worse,
        "charger-online display-panel/console-readable boot-warnings",
    );
    assert_eq!(code, 0, "{meant}");
}

/// A phone in its bootloader, as `judge word` meets it: a stand-in `fastboot` whose boot leaves it gone for one
/// look, and whose current slot and its mark are what the test says.
struct Booting(Lab);

const IMAGE: &str = "ANDROID! a boot image that enters no root, made up\n";

impl Booting {
    fn new(name: &str, slot: &str, successful: &str) -> Booting {
        let lab = Lab::new(name);
        let d = lab.0.clone();
        std::fs::create_dir_all(d.join("lab/images")).unwrap();
        std::fs::write(d.join("lab/images/d.img"), IMAGE).unwrap();
        let sum = Command::new("sha256sum")
            .arg(d.join("lab/images/d.img"))
            .output()
            .unwrap();
        let sum = String::from_utf8(sum.stdout).unwrap();
        let sum = sum.split_whitespace().next().unwrap();
        std::fs::write(
            d.join("lab/device.toml"),
            format!(
                "[device]\ncodename = \"google-walleye\"\n[fastboot]\nserial = \"STANDIN0001\"\n\
                 [connection]\nuser = \"root\"\naddresses = [\"10.9.9.8\"]\n\
                 [images]\ndir = \"images\"\n[images.d]\npath = \"d.img\"\nsha256 = \"{sum}\"\n"
            ),
        )
        .unwrap();
        let d = d.display();
        script(
            &lab.0.join("bin/fastboot"),
            &format!(
                "echo \"$*\" >> '{d}/fastboot-calls'\n\
                 case \"$*\" in\n\
                 devices) if [ -f '{d}/away' ]; then rm '{d}/away'; else printf 'STANDIN0001\\tfastboot\\n'; fi ;;\n\
                 *'getvar current-slot') echo 'current-slot: {slot}' >&2 ;;\n\
                 *'getvar slot-successful:'*) echo \"slot-successful:{slot}: {successful}\" >&2 ;;\n\
                 *getvar*) echo \"$4: no\" >&2 ;;\n\
                 *' boot '*) touch '{d}/away' ;;\n\
                 esac"
            ),
        );
        Booting(lab)
    }

    /// The stand-in's answer to one question changed.
    fn answering(&self, from: &str, to: &str) {
        let program = self.0 .0.join("bin/fastboot");
        let text = std::fs::read_to_string(&program).unwrap();
        assert!(text.contains(from), "{text}");
        std::fs::write(program, text.replace(from, to)).unwrap();
    }

    fn word(&self, within: &str) -> (i32, String) {
        self.0.run(&["judge", "word", "d", "--within", within])
    }

    fn boots(&self) -> usize {
        std::fs::read_to_string(self.0 .0.join("fastboot-calls"))
            .unwrap_or_default()
            .lines()
            .filter(|l| l.contains(" boot "))
            .count()
    }
}

#[test]
fn an_image_that_ends_in_fastboot_three_times_is_accepted_as_a_word_of_its_own_kind() {
    let phone = Booting::new("word", "a", "yes");
    let (code, said) = phone.word("120");
    assert_eq!(code, 0, "{said}");
    assert_eq!(phone.boots(), 3, "{said}");
    assert!(said.contains("accepted: d ends in fastboot"), "{said}");
    let (code, said) = phone.0.run(&["judge", "accepted", "d"]);
    assert_eq!(code, 0, "{said}");
    let answer: serde_json::Value = serde_json::from_str(said.trim()).expect(&said);
    assert_eq!(answer["kind"], "word", "{said}");
    assert_eq!(answer["root_sha256"], serde_json::Value::Null);
    assert_eq!(answer["report"], serde_json::Value::Null);
    // it is no proven composition: nothing is held to it
    assert!(phone.0.baseline("d").is_none());
}

#[test]
fn a_start_that_is_not_back_in_time_accepts_nothing() {
    let phone = Booting::new("word-late", "a", "yes");
    let (code, said) = phone.word("1");
    assert_eq!(code, 1, "{said}");
    assert!(
        said.contains("start 1 of d did not end in fastboot within 1 s"),
        "{said}"
    );
    assert_eq!(phone.boots(), 1);
    assert_eq!(phone.0.run(&["judge", "accepted", "d"]).0, 1);
}

#[test]
fn nothing_is_started_while_the_current_slot_is_not_marked_successful() {
    let phone = Booting::new("word-unmarked", "a", "no");
    let (code, said) = phone.word("120");
    assert_eq!(code, 1, "{said}");
    assert!(
        said.contains("slot a is the current one and is not marked successful"),
        "{said}"
    );
    assert_eq!(phone.boots(), 0, "{said}");
    // a phone without slots names none, and has no such mark to read
    let without = Booting::new("word-no-slots", "", "no");
    let (code, said) = without.word("120");
    assert_eq!(code, 0, "{said}");
    // a question that failed is no answer
    let unheard = Booting::new("word-unheard", "a", "no");
    unheard.answering(
        "echo 'current-slot: a' >&2",
        "echo 'getvar:current-slot FAILED (Status read failed)' >&2; exit 1",
    );
    let (code, said) = unheard.word("120");
    assert_eq!(code, 1, "{said}");
    assert_eq!(unheard.boots(), 0, "{said}");
}

#[test]
fn an_image_the_bootloader_refuses_or_that_moves_a_slot_flag_is_not_accepted() {
    let refusing = Booting::new("word-refused", "a", "yes");
    let away = refusing.0 .0.join("away");
    refusing.answering(
        "*' boot '*) touch",
        "*' boot '*) echo \"FAILED (remote: 'bad image')\" >&2; touch",
    );
    let (code, said) = refusing.word("120");
    assert_eq!(code, 1, "{said}");
    assert!(said.contains("was refused by the bootloader"), "{said}");
    assert!(!away.exists());
    // accepted once, then a run that does not hold leaves no acceptance
    let moving = Booting::new("word-moved", "a", "yes");
    assert_eq!(moving.word("120").0, 0);
    assert_eq!(moving.0.run(&["judge", "accepted", "d"]).0, 0);
    let flag = moving.0 .0.join("moved");
    moving.answering(
        "*getvar*) echo \"$4: no\" >&2 ;;",
        &format!(
            "*getvar*) if [ -f '{0}' ]; then echo \"$4: yes\" >&2; else echo \"$4: no\" >&2; fi ;;",
            flag.display()
        ),
    );
    moving.answering(
        "*' boot '*) touch",
        &format!("*' boot '*) touch '{}'; touch", flag.display()),
    );
    let (code, said) = moving.word("120");
    assert_eq!(code, 1, "{said}");
    assert!(said.contains("changed the slots' flags"), "{said}");
    assert_eq!(moving.0.run(&["judge", "accepted", "d"]).0, 1);
}

#[test]
fn a_judgement_refused_later_leaves_no_acceptance_and_an_image_with_a_root_is_no_word() {
    let lab = Lab::with_n("refused-later");
    lab.starts("proven-5", &enough());
    assert_eq!(lab.candidate().0, 0);
    let mut wrong = start("boot-9", 200);
    wrong.mounts = STORAGE;
    lab.read(&["proven-5"], &wrong);
    let (code, said) = lab.candidate();
    assert_eq!(code, 1, "{said}");
    assert!(
        said.contains("the earlier acceptance of proven-5 is set aside"),
        "{said}"
    );
    assert_eq!(lab.run(&["judge", "accepted", "proven-5"]).0, 1);
    assert_eq!(lab.run(&["judge", "accepted", "proven-4"]).0, 0);
    let (code, said) = lab.run(&["judge", "word", "proven-5", "--within", "120"]);
    assert_eq!(code, 1, "{said}");
    assert!(said.contains("declares a root_sha256"), "{said}");
}

#[test]
fn a_report_with_a_line_cut_short_asks_nothing_less_of_the_other() {
    let lab = Lab::new("compare-cut");
    let (before, after) = (lab.0.join("before.jsonl"), lab.0.join("after.jsonl"));
    let cut = &REPORT.trim_end()[..REPORT.trim_end().len() - 20];
    std::fs::write(&before, cut).unwrap();
    std::fs::write(&after, REPORT).unwrap();
    let (code, said) = lab.run(&[
        "judge",
        "compare",
        before.to_str().unwrap(),
        after.to_str().unwrap(),
    ]);
    assert_eq!(code, 1, "{said}");
    assert!(said.contains("is no whole check"), "{said}");
}
