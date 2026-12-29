//! The judge: whether a composition's starts make it a proven N+1, no worse than N (docs decision
//! 2026-12-23-one-lab-layout-and-the-flow-to-the-default; design research/bringup/2026-12-23/one-flow-and-lab-layout.md
//! sections 6 (c), 13 and 14). `judge read` keeps what one start showed, in the phone's state folder; `judge first` and
//! `judge candidate` judge the kept reads and, accepting them, write the composition's baseline
//! (`baseline-NAME.txt`): the checks that passed in every one of them, which the next candidate is held to.
//! Every kept read of an image counts, so one flaky start refuses it; `judge discard` sets the reads aside.
//! [`verdict`] is the judgement, on values; the rest reads the phone and the files.
//!
//! What another tool asks of a judgement, it asks here and never reads from the files: `judge accepted NAME` says
//! what was accepted ([`Accepted`]), `judge compare BEFORE AFTER` holds one start's report to another's
//! ([`Compared`]), and `judge word NAME` judges a boot image that enters no root of its own: it must end in
//! fastboot by itself each time it is started from memory.

use crate::device::Device;
use crate::fastboot;
use crate::flash;
use crate::health::{self, Check};
use crate::phone::Phone;
use crate::suite;
use anyhow::{bail, Context, Result};
use lpoco_manifest::{Gaps, Image};
use osfact::brought_up::{self, BroughtUp, NEEDS_PATH};
use osfact::pack::{composition_text, COMPOSITION_PATH};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// Starts from memory a composition is judged by (design section 6 (c)).
const STARTS: usize = 3;
/// The seconds one of them stays up, its health read then (design section 13, point 2).
const HOUR_SECS: u64 = 3600;
/// The suite's check of what the root composes: at most one unproven change (health/suite 96-composed-base.sh; which
/// parts are one change is [`osfact::brought_up`]'s to say, to the check and to the judge alike).
const COMPOSED_BASE: &str = "kernel/composed-base";
/// The suite's check for a kernel warning outside [health] known_warnings (health/suite 20-kernel.sh).
const BOOT_WARNINGS: &str = "kernel/boot-warnings";

/// The commons' parts (lab-tools parts/), built in: an installed lpoco-lab has no source tree beside it.
const COMMONS: &[(&str, &str)] = &[
    (
        "boot/mark-and-restart",
        include_str!("../../parts/boot/mark-and-restart.toml"),
    ),
    (
        "boot/mark-when-well",
        include_str!("../../parts/boot/mark-when-well.toml"),
    ),
    (
        "boot/restart-word",
        include_str!("../../parts/boot/restart-word.toml"),
    ),
    (
        "console/readable",
        include_str!("../../parts/console/readable.toml"),
    ),
    (
        "health/awake",
        include_str!("../../parts/health/awake.toml"),
    ),
    ("health/day", include_str!("../../parts/health/day.toml")),
    (
        "health/suite",
        include_str!("../../parts/health/suite.toml"),
    ),
    ("health/up", include_str!("../../parts/health/up.toml")),
    (
        "qcom/modem-userland",
        include_str!("../../parts/qcom/modem-userland.toml"),
    ),
    (
        "stays-as-built",
        include_str!("../../parts/stays-as-built.toml"),
    ),
];

/// The sums the manifest declares for an image: a read counts only while they are still the image's.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Sums {
    sha256: String,
    root_sha256: Option<String>,
}

impl Sums {
    fn of(device: &Device, image: &str) -> Result<Sums> {
        let declared = image_of(device, image)?;
        let sha256 = declared.sha256.clone().with_context(|| {
            format!(
                "[images.{image}] declares no sha256: a start cannot be tied to the image it was of"
            )
        })?;
        Ok(Sums {
            sha256,
            root_sha256: root_of(declared).map(str::to_string),
        })
    }

    /// The first line of a baseline: the image it is of.
    fn heading(&self) -> String {
        format!(
            "# of sha256={} root_sha256={}",
            self.sha256,
            self.root_sha256.as_deref().unwrap_or("none")
        )
    }
}

fn image_of<'a>(device: &'a Device, image: &str) -> Result<&'a Image> {
    device
        .images
        .as_ref()
        .and_then(|i| i.named.get(image))
        .with_context(|| format!("device.toml declares no [images.{image}]"))
}

fn root_of(image: &Image) -> Option<&str> {
    image.root_sha256.as_ref().map(|s| s.as_str())
}

/// A start of `image` counts for `composition` when it is the composition's own image, or one that declares the same
/// root and kernel (the image that holds a boot lease for the hour).
fn of_the_composition(device: &Device, composition: &str, image: &str) -> Result<()> {
    let (own, other) = (image_of(device, composition)?, image_of(device, image)?);
    let same = root_of(own).is_some()
        && root_of(own) == root_of(other)
        && own.kernel_tag == other.kernel_tag;
    if image != composition && !same {
        bail!(
            "{image} is not of {composition}'s root: [images.{image}] and [images.{composition}] declare the same \
             root_sha256 and kernel_tag, or its start does not count"
        );
    }
    Ok(())
}

/// One read of one start, as it is kept: what the phone showed, in its own words.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Read {
    /// the `[images.NAME]` the phone was started from
    image: String,
    sums: Sums,
    boot: String,
    uptime_secs: u64,
    /// /proc/mounts
    mounts: String,
    /// the root's composition file, as osfact wrote it; empty where the root has none
    composition: String,
    /// what each composed part needs, as osfact wrote it beside the composition; empty where the root has none
    #[serde(default)]
    needs: String,
    /// the phone's own verdict: its words, and whether it called itself healthy
    healthy: bool,
    verdict: String,
    /// the report's lines (JSON)
    report: String,
}

/// The file system `/` is, when it is not one held in memory: a root on a partition is mounted over, so the last
/// mount of `/` is the one that stands.
fn not_in_memory(mounts: &str) -> Option<String> {
    let root = mounts
        .lines()
        .filter_map(|l| {
            let mut words = l.split_whitespace().skip(1);
            (words.next()? == "/").then(|| words.next()).flatten()
        })
        .next_back();
    match root {
        Some("tmpfs" | "rootfs" | "ramfs") => None,
        Some(other) => Some(format!("/ is {other}")),
        None => Some("the mounts name no /".into()),
    }
}

/// What the composition's image declares of its root.
struct Declared {
    composition: String,
    /// the composition file's kernel line, as osfact's writer renders the declared tag
    kernel_line: String,
    /// the part the image brings up: with what only it needs, one change
    brings_up: Option<String>,
}

impl Declared {
    fn of(device: &Device, composition: &str) -> Result<Declared> {
        let image = image_of(device, composition)?;
        let tag = image.kernel_tag.as_ref().with_context(|| {
            format!("[images.{composition}] declares no kernel_tag: the root's composition cannot be held to it")
        })?;
        let kernel_line = composition_text(tag, &[]).map_err(anyhow::Error::msg)?;
        Ok(Declared {
            composition: composition.to_string(),
            kernel_line: kernel_line.trim_end().to_string(),
            brings_up: image.unproven_part.as_ref().map(|p| p.as_str().to_string()),
        })
    }

    /// Where the composition file read back from a root differs from the declaration; `up`: what that root brings up.
    fn differs(&self, read_back: &str, up: &BroughtUp) -> Vec<String> {
        if read_back.trim().is_empty() {
            return vec![format!(
                "read back differs: the root says no composition (/{COMPOSITION_PATH})"
            )];
        }
        let mut differs = Vec::new();
        if !read_back.lines().any(|l| l == self.kernel_line) {
            differs.push(format!(
                "read back differs: the root does not say {}",
                self.kernel_line
            ));
        }
        let tops: Vec<&str> = up.changes.iter().map(|c| c.part.as_str()).collect();
        let declared: Vec<&str> = self.brings_up.as_deref().into_iter().collect();
        if tops != declared {
            let not_known = if up.needs_known || up.changes.len() < 2 {
                ""
            } else {
                " (what needs what is not recorded in this root: not known, each unproven part counts)"
            };
            differs.push(format!(
                "read back differs: the root brings up {up}, [images.{}] declares {}{not_known}",
                self.composition,
                self.brings_up.as_deref().unwrap_or("none")
            ));
        }
        differs
    }
}

/// What the reads of a composition are held to.
struct Bar<'a> {
    gaps: &'a Gaps,
    declared: &'a Declared,
    /// the health checks each declaration names, of the part brought up and of every part that comes with it
    part_checks: &'a BTreeMap<String, Vec<String>>,
    /// the proven N it is held to; none: the composition is the first N
    against: Option<&'a Proven>,
}

/// The proven N a candidate is held to.
struct Proven {
    name: String,
    baseline: BTreeSet<String>,
    /// the parts every one of its kept starts says it holds; none: no start of it is counted, so not known
    parts: Option<BTreeSet<String>>,
}

/// The judgement: what refuses the composition (none: it is accepted), and what is to be told either way.
#[derive(Debug, Default, PartialEq)]
pub struct Verdict {
    pub refused: Vec<String>,
    pub news: Vec<String>,
}

/// Findings said once, with every start that showed them.
#[derive(Default)]
struct Said(Vec<(String, Vec<String>)>);

impl Said {
    fn add(&mut self, what: String, boot: &str) {
        match self.0.iter_mut().find(|(w, _)| *w == what) {
            Some((_, boots)) if !boots.iter().any(|b| b == boot) => boots.push(boot.into()),
            Some(_) => {}
            None => self.0.push((what, vec![boot.into()])),
        }
    }

    fn lines(self) -> impl Iterator<Item = String> {
        self.0
            .into_iter()
            .map(|(what, boots)| format!("{what} [starts: {}]", boots.join(", ")))
    }
}

fn component(key: &str) -> &str {
    key.split_once('/').map_or(key, |(c, _)| c)
}

/// A part names a check by its id: `component/test`, or the test alone in whatever component reports it.
fn is_named(key: &str, id: &str) -> bool {
    key == id || (!id.contains('/') && key.split_once('/').is_some_and(|(_, test)| test == id))
}

/// One read's checks against the gaps: a failure outside them, and what a gap says.
fn judge_gaps(checks: &[Check], gaps: &Gaps, at: &str, refused: &mut Said, news: &mut Said) {
    for c in checks {
        let gap = component(&c.key);
        match (c.outcome.as_str(), gaps.declares(gap), gaps.item(gap)) {
            ("fail", false, _) => {
                refused.add(format!("unhealthy: {} ({})", c.key, c.detail), at);
            }
            ("fail", true, None) => refused.add(
                format!("known gap {gap} names no item: say [health.gaps] {gap} = \"ITEM\""),
                at,
            ),
            ("pass", true, item) => news.add(
                format!(
                    "known gap {gap} ({}): {} now passes - take it off [health] gaps",
                    item.unwrap_or("no item named"),
                    c.key
                ),
                at,
            ),
            _ => {}
        }
    }
}

/// The part brought up and the parts that come with it, as a root says it.
fn brought<'a>(top: &'a str, up: &'a BroughtUp) -> impl Iterator<Item = &'a str> {
    let with = up.changes.iter().filter(move |c| c.part == top);
    std::iter::once(top).chain(with.flat_map(|c| c.with.iter().map(String::as_str)))
}

/// The checks of the part brought up and of those that come with it: each there, and passing - a gap excuses none of
/// them.
fn judge_part(checks: &[Check], bar: &Bar, up: &BroughtUp, at: &str, refused: &mut Said) {
    let Some(top) = &bar.declared.brings_up else {
        return;
    };
    for part in brought(top, up) {
        for id in bar.part_checks.get(part).into_iter().flatten() {
            let named: Vec<&Check> = checks.iter().filter(|c| is_named(&c.key, id)).collect();
            if named.is_empty() {
                refused.add(format!("part {part}: its check {id} did not run"), at);
            }
            for c in named.iter().filter(|c| c.outcome != "pass") {
                refused.add(
                    format!(
                        "part {part}: its check {id} does not pass ({}: {})",
                        c.outcome, c.detail
                    ),
                    at,
                );
            }
        }
    }
}

/// One read against the bar.
fn judge_read(read: &Read, checks: &[Check], bar: &Bar, refused: &mut Said, news: &mut Said) {
    let at = read.boot.as_str();
    if let Some(why) = not_in_memory(&read.mounts) {
        refused.add(format!("not from memory: {why}"), at);
    }
    if !read.healthy {
        refused.add(format!("the phone's own report: {}", read.verdict), at);
    }
    let mut up = brought_up::read(&read.composition, &read.needs);
    if let Some(n) = bar.against {
        let held = n.parts.iter().flatten().map(String::as_str).collect();
        for part in up.held_to(&read.needs, &held) {
            let why = match n.parts {
                Some(_) => format!(
                    "{part}: a proven part needs it now and {} did not hold it: it is new",
                    n.name
                ),
                None => format!(
                    "{part}: a proven part needs it, and no kept start of {} is counted: what it held is not known",
                    n.name
                ),
            };
            news.add(why, at);
        }
    }
    for differs in bar.declared.differs(&read.composition, &up) {
        refused.add(differs, at);
    }
    // what came with the part on top, or was in the base with no run of its own, is said, never just "one part"
    if up.changes.iter().any(|c| !c.with.is_empty()) || !up.in_base.is_empty() {
        news.add(format!("brought up: {up}"), at);
    }
    judge_gaps(checks, bar.gaps, at, refused, news);
    // never excused by a gap: the warnings and at most one unproven change
    for key in [BOOT_WARNINGS, COMPOSED_BASE] {
        match checks.iter().find(|c| c.key == key) {
            Some(c) if c.outcome == "pass" => {}
            Some(c) => refused.add(format!("{key} ({}: {})", c.outcome, c.detail), at),
            None => refused.add(format!("{key} (did not run)"), at),
        }
    }
    if let Some(n) = bar.against {
        for worse in health::regressions(&n.baseline, checks) {
            refused.add(format!("worse than {}: {worse}", n.name), at);
        }
    }
    judge_part(checks, bar, &up, at, refused);
}

/// Too few starts, too short, or a new part nothing can prove.
fn judge_count(reads: &[Read], bar: &Bar) -> Vec<String> {
    let mut refused = Vec::new();
    let boots: BTreeSet<&str> = reads.iter().map(|r| r.boot.as_str()).collect();
    if boots.len() < STARTS {
        refused.push(format!(
            "fewer starts: {} of the {STARTS} starts from memory that are needed",
            boots.len()
        ));
    }
    let longest = reads.iter().map(|r| r.uptime_secs).max().unwrap_or(0);
    if longest < HOUR_SECS {
        refused.push(format!(
            "less time: the longest start was read at {longest} s; one is read at {HOUR_SECS} s or later"
        ));
    }
    // the part on top says it works; what comes with it need not name a check of its own
    if let Some(part) = &bar.declared.brings_up {
        if bar.part_checks.get(part).is_none_or(Vec::is_empty) {
            refused.push(format!(
                "part {part}: it names no health check: nothing says it works (parts/{part}.toml: health = [..])"
            ));
        }
    }
    refused
}

/// The judgement of a composition's reads.
fn verdict(reads: &[Read], bar: &Bar) -> Verdict {
    let mut refused = judge_count(reads, bar);
    let (mut said, mut news) = (Said::default(), Said::default());
    for read in reads {
        judge_read(
            read,
            &health::parse(&read.report),
            bar,
            &mut said,
            &mut news,
        );
    }
    refused.extend(said.lines());
    let compositions: BTreeSet<&str> = reads.iter().map(|r| r.composition.as_str()).collect();
    if compositions.len() > 1 {
        refused.push(format!(
            "read back differs: the starts state {} compositions",
            compositions.len()
        ));
    }
    Verdict {
        refused,
        news: news.lines().collect(),
    }
}

/// The baseline of a composition: the checks that passed in every read of it.
fn baseline_of(reads: &[Read]) -> BTreeSet<String> {
    let passing = reads.iter().map(|read| {
        let checks = health::parse(&read.report);
        let not: BTreeSet<&str> = checks
            .iter()
            .filter(|c| c.outcome != "pass")
            .map(|c| c.key.as_str())
            .collect();
        checks
            .iter()
            .filter(|c| !not.contains(c.key.as_str()))
            .map(|c| c.key.clone())
            .collect::<BTreeSet<String>>()
    });
    passing
        .reduce(|a, b| a.intersection(&b).cloned().collect())
        .unwrap_or_default()
}

/// A composition's name is a file's name too: an image's, as device.toml names images.
fn named(composition: &str) -> Result<&str> {
    if !lpoco_manifest::is_kernel_name(composition) {
        bail!("{composition:?} is not a composition's name (lowercase letters, digits and -)");
    }
    Ok(composition)
}

fn starts_dir(device: &Device, composition: &str) -> PathBuf {
    device.state_dir().join("starts").join(composition)
}

fn baseline_path(device: &Device, composition: &str) -> PathBuf {
    device
        .state_dir()
        .join(format!("baseline-{composition}.txt"))
}

/// The report of an accepted composition's longest start, as the phone showed it.
fn report_path(device: &Device, composition: &str) -> PathBuf {
    device
        .state_dir()
        .join(format!("report-{composition}.jsonl"))
}

/// The acceptance of a boot image judged by ending in fastboot. Its name is no baseline's, so it is never a proven N.
fn word_path(device: &Device, composition: &str) -> PathBuf {
    device.state_dir().join(format!("word-{composition}.txt"))
}

/// The baseline's line that says which N the composition was held to.
const AGAINST_LINE: &str = "# against ";
/// A word's line that says within how many seconds each start was back.
const WITHIN_LINE: &str = "# within ";

/// Writes an acceptance's file whole or not at all: never a part of one where an acceptance is read.
fn keep(file: &Path, text: &str) -> Result<()> {
    let mut part = file.as_os_str().to_owned();
    part.push(".part");
    std::fs::write(&part, text)
        .and_then(|()| std::fs::rename(&part, file))
        .with_context(|| format!("writing {}", file.display()))
}

/// Sets aside each file or folder that is there, under a name no composition has (it holds a dot); none is deleted.
/// The new names.
fn set_aside(paths: &[PathBuf]) -> Result<Vec<PathBuf>> {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let mut aside = Vec::new();
    for from in paths.iter().filter(|p| p.exists()) {
        let stem = from.file_stem().unwrap_or_default().to_string_lossy();
        let mut to = format!("{stem}.discarded-{now}");
        if let Some(extension) = from.extension() {
            to = format!("{to}.{}", extension.to_string_lossy());
        }
        let to = from.with_file_name(to);
        std::fs::rename(from, &to).with_context(|| format!("setting {} aside", from.display()))?;
        aside.push(to);
    }
    Ok(aside)
}

/// Reads the start the phone is in - the suite run now, then the uptime, the mounts and the root's composition - and
/// keeps it for the composition.
pub fn read(
    device: &Device,
    phone: &Phone,
    composition: &str,
    image: Option<&str>,
) -> Result<String> {
    let composition = named(composition)?;
    let image = image.unwrap_or(composition);
    of_the_composition(device, composition, image)?;
    let sums = Sums::of(device, image)?;
    health::settle(phone);
    let ran = suite::run(phone)?;
    let uptime_secs = phone.uptime().context("reading the phone's uptime")?;
    let boot = phone.boot_id().context("reading the boot id")?;
    let (ok, mounts) = phone.sh("cat /proc/mounts\n")?;
    if !ok {
        bail!("reading /proc/mounts on the phone failed");
    }
    let (_, composed) = phone.sh(&format!("cat /{COMPOSITION_PATH} 2>/dev/null; true\n"))?;
    let (_, needs) = phone.sh(&format!("cat /{NEEDS_PATH} 2>/dev/null; true\n"))?;
    if !suite::of_boot(&ran.report, &boot) {
        bail!(
            "the report is not of the boot the phone is in ({boot}): it restarted under the read"
        );
    }
    let read = Read {
        image: image.to_string(),
        sums,
        boot,
        uptime_secs,
        mounts,
        composition: composed,
        needs,
        healthy: ran.well,
        verdict: ran.verdict,
        report: ran.report,
    };
    let dir = starts_dir(device, composition);
    std::fs::create_dir_all(&dir)?;
    let kept = dir.join(format!("{}-{uptime_secs:07}.json", read.boot));
    std::fs::write(&kept, serde_json::to_string(&read)?)
        .with_context(|| format!("writing {}", kept.display()))?;
    Ok(format!(
        "read: {composition} (image {image}), boot {} at {uptime_secs} s: {}",
        read.boot, read.verdict
    ))
}

/// Sets the kept reads of a composition and its baseline aside, deleting neither, so that it is read and judged anew.
pub fn discard(device: &Device, composition: &str) -> Result<String> {
    let composition = named(composition)?;
    let aside = set_aside(&[
        starts_dir(device, composition),
        baseline_path(device, composition),
        report_path(device, composition),
        word_path(device, composition),
    ])?;
    if aside.is_empty() {
        bail!("nothing is kept of {composition}");
    }
    Ok(aside
        .iter()
        .map(|to| format!("set aside: {}", to.display()))
        .collect::<Vec<_>>()
        .join("\n"))
}

/// The kept reads of a composition: those of its images as the manifest declares them now, and how many are not.
fn kept_reads(device: &Device, composition: &str) -> Result<(Vec<Read>, usize)> {
    let dir = starts_dir(device, composition);
    let mut files: Vec<PathBuf> = std::fs::read_dir(&dir)
        .with_context(|| format!("no start of {composition} was read (judge read {composition})"))?
        .map(|e| e.map(|e| e.path()))
        .collect::<std::io::Result<_>>()?;
    files.sort();
    let (mut counted, mut other) = (Vec::new(), 0);
    for file in files {
        let text = std::fs::read_to_string(&file)
            .with_context(|| format!("reading {}", file.display()))?;
        let read: Read = serde_json::from_str(&text)
            .with_context(|| format!("{} is not a kept read", file.display()))?;
        let as_declared = Sums::of(device, &read.image).is_ok_and(|now| now == read.sums)
            && of_the_composition(device, composition, &read.image).is_ok();
        if as_declared {
            counted.push(read);
        } else {
            other += 1;
        }
    }
    Ok((counted, other))
}

/// The health checks the part's own declaration names: the lab's parts/, else the commons'.
fn checks_of(manifest_dir: &Path, part: &str) -> Result<Vec<String>> {
    let roots = osfact::tree::Roots {
        device: Some(manifest_dir.to_path_buf()),
        distro: None,
        commons: None,
    };
    let of_the_lab =
        osfact::tree::load(&roots).map_err(|refused| anyhow::anyhow!(refused.join("; ")))?;
    let lab = of_the_lab.into_iter().find(|p| p.name.as_str() == part);
    let commons = COMMONS.iter().find(|(name, _)| *name == part);
    match (lab, commons) {
        (Some(_), Some(_)) => bail!("part {part}: both the lab's parts/ and the commons hold it"),
        (Some(p), None) => Ok(p.part.health),
        (None, Some((_, text))) => Ok(osfact::part::read(text).map_err(anyhow::Error::msg)?.health),
        (None, None) => bail!("part {part}: in no parts/ folder of the lab or the commons"),
    }
}

/// N's baseline, still of the image as the manifest declares it.
fn baseline_of_n(device: &Device, n: &str) -> Result<BTreeSet<String>> {
    let text = std::fs::read_to_string(baseline_path(device, n))
        .with_context(|| format!("no baseline of {n}: it is judged first (judge first {n})"))?;
    if text.lines().next() != Some(Sums::of(device, n)?.heading().as_str()) {
        bail!("{n} was built anew since its baseline: read its starts and judge it again");
    }
    Ok(text
        .lines()
        .filter(|l| !l.starts_with('#'))
        .map(str::to_string)
        .collect())
}

/// The proven N as its baseline and its kept starts show it.
fn proven(device: &Device, n: &str) -> Result<Proven> {
    let baseline = baseline_of_n(device, n)?;
    let (reads, _) = kept_reads(device, n)?;
    // what every start holds: a later read, of a phone on another root, never widens it
    let parts = reads
        .iter()
        .map(|r| {
            brought_up::parts(&r.composition)
                .map(|(name, _)| name.to_string())
                .collect::<BTreeSet<String>>()
        })
        .reduce(|a, b| a.intersection(&b).cloned().collect());
    Ok(Proven {
        name: n.to_string(),
        baseline,
        parts,
    })
}

/// The checks of the part brought up and of every part a start says comes with it, by part.
fn checks_brought(
    manifest_dir: &Path,
    declared: &Declared,
    reads: &[Read],
) -> Result<BTreeMap<String, Vec<String>>> {
    let Some(top) = &declared.brings_up else {
        return Ok(BTreeMap::new());
    };
    let ups: Vec<BroughtUp> = reads
        .iter()
        .map(|r| brought_up::read(&r.composition, &r.needs))
        .collect();
    let parts: BTreeSet<&str> = std::iter::once(top.as_str())
        .chain(ups.iter().flat_map(|up| brought(top, up)))
        .collect();
    parts
        .into_iter()
        .map(|part| Ok((part.to_string(), checks_of(manifest_dir, part)?)))
        .collect()
}

/// The first N is judged once: with another composition proven, this one is its candidate.
fn none_proven_but(device: &Device, composition: &str) -> Result<()> {
    let Ok(entries) = std::fs::read_dir(device.state_dir()) else {
        return Ok(());
    };
    for entry in entries {
        let name = entry?.file_name().to_string_lossy().into_owned();
        let proven = name
            .strip_prefix("baseline-")
            .and_then(|n| n.strip_suffix(".txt"))
            .filter(|n| lpoco_manifest::is_kernel_name(n) && *n != composition);
        if let Some(n) = proven {
            bail!("{n} is proven already: judge candidate {composition} --against {n}");
        }
    }
    Ok(())
}

/// Judges the kept reads of a composition, against N's baseline or as the first N; accepted, its baseline is written.
pub fn judge(
    device: &Device,
    manifest_dir: &Path,
    composition: &str,
    against: Option<&str>,
) -> Result<Verdict> {
    let composition = named(composition)?;
    let declared = Declared::of(device, composition)?;
    let n = match against {
        Some(n) if n == composition => bail!("{n} cannot be judged against itself"),
        Some(n) => Some(proven(device, named(n)?)?),
        None => {
            none_proven_but(device, composition)?;
            None
        }
    };
    let (reads, other) = kept_reads(device, composition)?;
    let part_checks = checks_brought(manifest_dir, &declared, &reads)?;
    let mut judged = verdict(
        &reads,
        &Bar {
            gaps: &device.health.gaps,
            declared: &declared,
            part_checks: &part_checks,
            against: n.as_ref(),
        },
    );
    if other > 0 {
        judged
            .news
            .push(format!("{other} reads of another image are not counted"));
    }
    if judged.refused.is_empty() {
        let mut text = Sums::of(device, composition)?.heading() + "\n";
        if let Some(n) = against {
            text.push_str(&format!("{AGAINST_LINE}{n}\n"));
        }
        for key in baseline_of(&reads) {
            text.push_str(&key);
            text.push('\n');
        }
        let longest = reads
            .iter()
            .max_by_key(|r| r.uptime_secs)
            .context("an accepted composition has its reads")?;
        keep(&report_path(device, composition), &longest.report)?;
        keep(&baseline_path(device, composition), &text)?;
    } else if !set_aside(&[
        baseline_path(device, composition),
        report_path(device, composition),
    ])?
    .is_empty()
    {
        judged.news.push(format!(
            "the earlier acceptance of {composition} is set aside: it does not stand against these reads"
        ));
    }
    Ok(judged)
}

/// What a composition was accepted as: judged with its root by its starts (`root`), or a boot image that enters no
/// root of its own and ends in fastboot (`word`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Kind {
    Root,
    Word,
}

/// The answer of `judge accepted NAME`, one JSON object: what was accepted, of which images, held to which N.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Accepted {
    pub composition: String,
    pub kind: Kind,
    /// the sum of the image's boot image, as it is still declared
    pub sha256: String,
    pub root_sha256: Option<String>,
    /// the N it was held to; none: it was judged as the first N, or it is a word's
    pub against: Option<String>,
    /// for a word: the seconds within which each start was back in fastboot
    pub within: Option<u64>,
    /// the report of its longest start; none for a word's
    pub report: Option<PathBuf>,
}

/// The first line of an acceptance file, held to the image as the manifest declares it now.
fn still_of(device: &Device, composition: &str, text: &str) -> Result<Sums> {
    let sums = Sums::of(device, composition)?;
    if text.lines().next() != Some(sums.heading().as_str()) {
        bail!(
            "{composition} was built anew since it was judged: read its starts and judge it again"
        );
    }
    Ok(sums)
}

/// What was accepted under this name, of the images the manifest declares now.
pub fn accepted(device: &Device, composition: &str) -> Result<Accepted> {
    let composition = named(composition)?;
    let read = |file: PathBuf| match std::fs::read_to_string(&file) {
        Ok(text) => Ok(Some(text)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e).with_context(|| format!("reading {}", file.display())),
    };
    let (kind, text) = match read(baseline_path(device, composition))? {
        Some(text) => (Kind::Root, text),
        None => (
            Kind::Word,
            read(word_path(device, composition))?.with_context(|| {
                format!(
                    "{composition} is not accepted: it has no judgement (judge first, judge candidate or judge word)"
                )
            })?,
        ),
    };
    let sums = still_of(device, composition, &text)?;
    let report = match kind {
        Kind::Root => {
            let report = report_path(device, composition);
            if !report.is_file() {
                bail!("{composition}: no report was kept of its judgement: judge it again");
            }
            Some(report)
        }
        Kind::Word => None,
    };
    let line = |start: &str| text.lines().find_map(|l| l.strip_prefix(start));
    Ok(Accepted {
        composition: composition.to_string(),
        kind,
        sha256: sums.sha256,
        root_sha256: sums.root_sha256.filter(|_| kind == Kind::Root),
        against: line(AGAINST_LINE).map(str::to_string),
        within: line(WITHIN_LINE).and_then(|w| w.parse().ok()),
        report,
    })
}

/// How one report stands to an earlier one: every check that passed there and does not pass here, by name, and
/// every one asked to say the same that says otherwise. What a caller expects to differ is said under `expected`
/// and nowhere else.
#[derive(Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Compared {
    /// passed before, not reported now
    pub gone: Vec<String>,
    /// passed before, not measured now
    pub skipped: Vec<String>,
    /// passed before, failing now
    pub worse: Vec<String>,
    /// passed both times and asked to say the same, and does not: what it said, and what it says
    pub differs: Vec<String>,
    /// of the above, those the caller expected
    pub expected: Vec<String>,
}

impl Compared {
    /// Nothing that passed before is lost or says otherwise, but for what was expected.
    pub fn holds(&self) -> bool {
        self.gone.is_empty()
            && self.skipped.is_empty()
            && self.worse.is_empty()
            && self.differs.is_empty()
    }
}

/// A report's checks, every line of it: a line that is a check cut short would ask less of the report held to it.
fn whole_report(which: &str, text: &str) -> Result<Vec<Check>> {
    for (n, line) in text.lines().enumerate() {
        if line.trim_start().starts_with('{') && health::parse(line).is_empty() {
            bail!(
                "the {which} report's line {} is no whole check: {line}",
                n + 1
            );
        }
    }
    Ok(health::parse(text))
}

/// `after` held to `before`, two reports' JSON lines; `expected` and `same` name checks as a part names them. A
/// check can pass while what it counted fell (two of three sensors gone), and a report carries no count of its
/// own, only the check's words: a check named in `same` must say them unchanged.
pub fn compare(before: &str, after: &str, expected: &[&str], same: &[&str]) -> Result<Compared> {
    let (before, after) = (
        whole_report("earlier", before)?,
        whole_report("later", after)?,
    );
    if !before.iter().any(|c| c.outcome == "pass") {
        bail!("the earlier report holds no check that passed: it says nothing to hold another to");
    }
    if let Some(id) = same.iter().find(|id| {
        !before
            .iter()
            .any(|c| c.outcome == "pass" && is_named(&c.key, id))
    }) {
        bail!("no check named {id} passed in the earlier report: it could hold the later one to nothing");
    }
    let mut out = Compared::default();
    let mut seen = BTreeSet::new();
    for was in before.iter().filter(|c| c.outcome == "pass") {
        if !seen.insert(was.key.as_str()) {
            continue;
        }
        // a check reported twice holds only where every one of its lines passes
        let now: Vec<&Check> = after.iter().filter(|c| c.key == was.key).collect();
        let lost = match now.iter().find(|c| c.outcome != "pass") {
            None if now.is_empty() => (&mut out.gone, was.key.clone()),
            None => match now.iter().find(|c| c.detail != was.detail) {
                Some(c) if same.iter().any(|id| is_named(&was.key, id)) => (
                    &mut out.differs,
                    format!("{} (was: {}; now: {})", c.key, was.detail, c.detail),
                ),
                _ => continue,
            },
            Some(c) if c.outcome == "skip" => (&mut out.skipped, was.key.clone()),
            Some(c) => (
                &mut out.worse,
                format!("{} ({}: {})", c.key, c.outcome, c.detail),
            ),
        };
        if expected.iter().any(|id| is_named(&was.key, id)) {
            out.expected.push(lost.1);
        } else {
            lost.0.push(lost.1);
        }
    }
    for list in [
        &mut out.gone,
        &mut out.skipped,
        &mut out.worse,
        &mut out.differs,
        &mut out.expected,
    ] {
        list.sort();
    }
    Ok(out)
}

/// The starts a boot image is judged by when it enters no root.
const WORD_STARTS: usize = STARTS;

/// An image is not started from memory on a phone with slots while the current slot is not marked successful: a
/// refused image marks the current slot unbootable (walleye's research fastboot-boot-slot-state). A phone whose
/// bootloader names no current slot has none. The rule for every start from memory is image-install's to hold (docs
/// item ram-boot-slot-rules); this one is asked here because this verb starts a phone.
fn no_unmarked_slot(device: &Device) -> Result<()> {
    let Some(slot) = fastboot::current_slot(device)? else {
        return Ok(());
    };
    let marked = fastboot::getvar(device, &format!("slot-successful:{slot}"));
    match marked.as_deref() {
        Ok("yes") => Ok(()),
        said => bail!(
            "slot {slot} is the current one and is not marked successful ({}): nothing is started from memory, for a \
             refused image would mark it unbootable",
            said.map_or_else(|e| e.to_string(), |v| format!("slot-successful:{slot} is {v}"))
        ),
    }
}

/// Judges a boot image that enters no root: started from memory [`WORD_STARTS`] times, each start must leave
/// fastboot and be back in it within `within` seconds, the bootloader refusing nothing and no slot flag moved.
/// Nothing is written to the phone; the phone is in fastboot before and after. An earlier acceptance of the name is
/// set aside before the first start: a run that does not end in an acceptance leaves none.
pub fn word(device: &Device, manifest_dir: &Path, name: &str, within: u64) -> Result<String> {
    let name = named(name)?;
    if within == 0 || within > fastboot::WATCHED_SECS {
        bail!("--within wants 1 to {} seconds", fastboot::WATCHED_SECS);
    }
    let image = image_of(device, name)?;
    if image.root_sha256.is_some() {
        bail!("[images.{name}] declares a root_sha256: an image with a root is judged by its starts (judge read, then first or candidate), not by ending in fastboot");
    }
    let sums = Sums::of(device, name)?;
    let dir = device
        .images
        .as_ref()
        .and_then(|i| i.dir.clone())
        .unwrap_or_default();
    let file = manifest_dir.join(dir).join(&image.path);
    let bytes = std::fs::read(&file).with_context(|| format!("reading {}", file.display()))?;
    let here = flash::sha256(&bytes).context("sha256sum of the image failed")?;
    if here != sums.sha256 {
        bail!(
            "{} is not [images.{name}]: its sha256 is {here}, the manifest says {}",
            file.display(),
            sums.sha256
        );
    }
    no_unmarked_slot(device)?;
    set_aside(&[word_path(device, name)])?;
    std::fs::create_dir_all(device.state_dir())
        .with_context(|| format!("making {}", device.state_dir().display()))?;
    // what is booted is what was summed, whatever becomes of the lab's file between the starts
    let summed = device.state_dir().join(format!("word-{name}.img"));
    std::fs::write(&summed, &bytes)?;
    let judged = word_starts(device, name, &summed, within);
    let _ = std::fs::remove_file(&summed);
    let mut said = judged?;
    let mut text = sums.heading() + "\n" + &format!("{WITHIN_LINE}{within}\n");
    for line in &said {
        text.push_str(&format!("# {line}\n"));
    }
    keep(&word_path(device, name), &text)?;
    said.push(format!(
        "accepted: {name} ends in fastboot by itself, {WORD_STARTS} starts from memory; word-{name}.txt written"
    ));
    Ok(said.join("\n"))
}

/// The starts of a word, each said; the first that does not hold ends them.
fn word_starts(device: &Device, name: &str, image: &Path, within: u64) -> Result<Vec<String>> {
    let mut said = Vec::new();
    for start in 1..=WORD_STARTS {
        no_unmarked_slot(device)?;
        let watched = fastboot::watch(device, image)?;
        let not = |why: &str| {
            anyhow::anyhow!(
                "not accepted: start {start} of {name} {why}:\n{}",
                watched.said
            )
        };
        if watched.refused {
            return Err(not("was refused by the bootloader"));
        }
        if watched.flags_changed {
            return Err(not("changed the slots' flags"));
        }
        match (watched.left_after, watched.back_after) {
            (Some(left), Some(back)) if back <= within => said.push(format!(
                "start {start}: left fastboot after {left} s, back in it after {back} s"
            )),
            _ => return Err(not(&format!("did not end in fastboot within {within} s"))),
        }
    }
    Ok(said)
}

/// The judgement in words, one finding a line: `refused: ...` for each refusal, then what was decided.
pub fn words(composition: &str, against: Option<&str>, judged: &Verdict) -> String {
    let mut out: Vec<String> = judged.news.clone();
    out.extend(judged.refused.iter().map(|r| format!("refused: {r}")));
    let held = against.map_or("as the first N".to_string(), |n| {
        format!("no check worse than {n}")
    });
    out.push(if judged.refused.is_empty() {
        format!(
            "accepted: {composition}, {held}: {STARTS} starts from memory and one read after {HOUR_SECS} s \
             (distinct boots are counted; that a restart was cold is not measured); baseline-{composition}.txt written"
        )
    } else {
        format!(
            "not accepted: {composition} ({} refusals)",
            judged.refused.len()
        )
    });
    out.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_part_of_the_commons_is_built_in() {
        let roots = osfact::tree::Roots {
            device: None,
            distro: None,
            commons: Some(Path::new(env!("CARGO_MANIFEST_DIR")).join("..")),
        };
        let on_disk: Vec<String> = osfact::tree::load(&roots)
            .unwrap()
            .iter()
            .map(|p| p.name.as_str().to_string())
            .collect();
        let built_in: Vec<&str> = COMMONS.iter().map(|(n, _)| *n).collect();
        assert_eq!(
            on_disk, built_in,
            "a part on disk that devlab does not carry"
        );
    }
}
