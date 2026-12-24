//! The judge: whether a composition's starts make it a proven N+1, no worse than N (docs decision
//! 2026-12-23-one-lab-layout-and-the-flow-to-the-default; design research/bringup/2026-12-23/one-flow-and-lab-layout.md
//! sections 6 (c), 13 and 14). `judge read` keeps what one start showed, in the phone's state folder; `judge first` and
//! `judge candidate` judge the kept reads and, accepting them, write the composition's baseline
//! (`baseline-NAME.txt`): the checks that passed in every one of them, which the next candidate is held to.
//! Every kept read of an image counts, so one flaky start refuses it; `judge discard` sets the reads aside.
//! [`verdict`] is the judgement, on values; the rest reads the phone and the files.

use crate::device::Device;
use crate::health::{self, Check};
use crate::phone::Phone;
use crate::suite;
use anyhow::{bail, Context, Result};
use lpoco_manifest::{Gaps, Image};
use osfact::pack::{composition_text, COMPOSITION_PATH};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

/// Starts from memory a composition is judged by (design section 6 (c)).
const STARTS: usize = 3;
/// The seconds one of them stays up, its health read then (design section 13, point 2).
const HOUR_SECS: u64 = 3600;
/// The suite's check of what the root composes: at most one part unproven (health/suite 96-composed-base.sh).
const COMPOSED_BASE: &str = "kernel/composed-base";
/// The suite's check for a kernel warning outside [health] known_warnings (health/suite 20-kernel.sh).
const BOOT_WARNINGS: &str = "kernel/boot-warnings";

/// The commons' parts (lab-tools parts/), built in: an installed lpoco-lab has no source tree beside it.
const COMMONS: &[(&str, &str)] = &[
    (
        "console/readable",
        include_str!("../../parts/console/readable.toml"),
    ),
    (
        "health/awake",
        include_str!("../../parts/health/awake.toml"),
    ),
    (
        "health/suite",
        include_str!("../../parts/health/suite.toml"),
    ),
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
    /// the part the image brings up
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

    /// Where the composition file read back from a root differs from the declaration.
    fn differs(&self, read_back: &str) -> Vec<String> {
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
        let up: Vec<&str> = read_back
            .lines()
            .filter_map(|l| l.strip_prefix("part ")?.strip_suffix(" unproven"))
            .collect();
        let declared: Vec<&str> = self.brings_up.as_deref().into_iter().collect();
        if up != declared {
            let words = |parts: &[&str]| {
                if parts.is_empty() {
                    "none".to_string()
                } else {
                    parts.join(", ")
                }
            };
            differs.push(format!(
                "read back differs: the root brings up {}, [images.{}] declares {}",
                words(&up),
                self.composition,
                words(&declared)
            ));
        }
        differs
    }
}

/// What the reads of a composition are held to.
struct Bar<'a> {
    gaps: &'a Gaps,
    declared: &'a Declared,
    /// the health checks the declaration of the part brought up names
    part_checks: &'a [String],
    /// N's name and baseline; none: the composition is the first N
    against: Option<(&'a str, &'a BTreeSet<String>)>,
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

/// The checks of the part brought up: each there, and passing - a gap excuses none of them.
fn judge_part(checks: &[Check], bar: &Bar, at: &str, refused: &mut Said) {
    let Some(part) = &bar.declared.brings_up else {
        return;
    };
    for id in bar.part_checks {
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

/// One read against the bar.
fn judge_read(read: &Read, checks: &[Check], bar: &Bar, refused: &mut Said, news: &mut Said) {
    let at = read.boot.as_str();
    if let Some(why) = not_in_memory(&read.mounts) {
        refused.add(format!("not from memory: {why}"), at);
    }
    if !read.healthy {
        refused.add(format!("the phone's own report: {}", read.verdict), at);
    }
    for differs in bar.declared.differs(&read.composition) {
        refused.add(differs, at);
    }
    judge_gaps(checks, bar.gaps, at, refused, news);
    // never excused by a gap: the warnings and the one unproven part
    for key in [BOOT_WARNINGS, COMPOSED_BASE] {
        match checks.iter().find(|c| c.key == key) {
            Some(c) if c.outcome == "pass" => {}
            Some(c) => refused.add(format!("{key} ({}: {})", c.outcome, c.detail), at),
            None => refused.add(format!("{key} (did not run)"), at),
        }
    }
    if let Some((n, baseline)) = bar.against {
        for worse in health::regressions(baseline, checks) {
            refused.add(format!("worse than {n}: {worse}"), at);
        }
    }
    judge_part(checks, bar, at, refused);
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
    if let (Some(part), []) = (&bar.declared.brings_up, bar.part_checks) {
        refused.push(format!(
            "part {part}: it names no health check: nothing says it works (parts/{part}.toml: health = [..])"
        ));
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
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let starts = starts_dir(device, composition);
    let baseline = baseline_path(device, composition);
    // a name with a dot is no composition's: what is set aside is never read again
    let aside = [
        (
            starts.clone(),
            starts.with_file_name(format!("{composition}.discarded-{now}")),
        ),
        (
            baseline.clone(),
            baseline.with_file_name(format!("baseline-{composition}.discarded-{now}.txt")),
        ),
    ];
    let mut said = Vec::new();
    for (from, to) in aside.iter().filter(|(from, _)| from.exists()) {
        std::fs::rename(from, to).with_context(|| format!("setting {} aside", from.display()))?;
        said.push(format!("set aside: {}", to.display()));
    }
    if said.is_empty() {
        bail!("nothing is kept of {composition}");
    }
    Ok(said.join("\n"))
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
    let part_checks = match &declared.brings_up {
        Some(part) => checks_of(manifest_dir, part)?,
        None => Vec::new(),
    };
    let n = match against {
        Some(n) if n == composition => bail!("{n} cannot be judged against itself"),
        Some(n) => Some((n, baseline_of_n(device, named(n)?)?)),
        None => {
            none_proven_but(device, composition)?;
            None
        }
    };
    let (reads, other) = kept_reads(device, composition)?;
    let mut judged = verdict(
        &reads,
        &Bar {
            gaps: &device.health.gaps,
            declared: &declared,
            part_checks: &part_checks,
            against: n.as_ref().map(|(name, b)| (*name, b)),
        },
    );
    if other > 0 {
        judged
            .news
            .push(format!("{other} reads of another image are not counted"));
    }
    if judged.refused.is_empty() {
        let mut text = Sums::of(device, composition)?.heading() + "\n";
        for key in baseline_of(&reads) {
            text.push_str(&key);
            text.push('\n');
        }
        std::fs::write(baseline_path(device, composition), text)?;
    }
    Ok(judged)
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
