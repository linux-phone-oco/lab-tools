//! The way back of a phone without slots, checked on the day of the write: every file the plan would put back is kept
//! in two places, each copy summed today - by the gate itself where the copy is on this machine, else by a dated
//! record - and the program that puts them back was dry run today and said it writes exactly those files. A phone
//! with slots keeps its way back on its kept slot, asked of the bootloader before the first change.

use crate::disk;
use crate::records::{read_summed, Summed};
use crate::run_log;
use crate::sum::Sha256;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};

/// The way back's files (TOML, `[procedures.promote] way_back` names it).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct WayBack {
    /// `[procedures.promote] lane`: the lab's name of the phone; never its serial
    pub lane: String,
    pub file: Vec<Kept>,
    /// the log of a dry run of the program `[procedures.promote] put_back` names, of today
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dry_run: Option<Summed>,
}

/// One file of the way back that is kept in two places.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Kept {
    pub sha256: Sha256,
    /// where this is an archive (tar; plain, gzip, xz or zstd): the sums of the files of the way back it holds
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub holds: Vec<Sha256>,
    pub copy: Vec<Copy>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum Copy {
    Here(Here),
    Seen(Seen),
}

/// A copy on this machine: the gate sums it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Here {
    /// where it is kept, in words; two copies are in two places
    pub place: String,
    pub file: String,
}

/// A copy this lab may not reach from here: what was read of it, today.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Seen {
    pub place: String,
    /// the file that keeps what was read; it holds the sum and the day
    pub record: String,
    /// the day it was read, YYYY-MM-DD: today, or the write is refused
    pub on: String,
    pub sha256: Sha256,
}

impl Copy {
    fn place(&self) -> &str {
        match self {
            Copy::Here(c) => &c.place,
            Copy::Seen(c) => &c.place,
        }
    }
}

/// What the gate found of the way back: what to say, and the files the readers read.
pub struct Held {
    pub said: Vec<String>,
    pub evidence: Vec<PathBuf>,
}

/// `needed`: partition and sum of every file the plan would put back.
pub fn check(
    file: &Path,
    lane: &str,
    needed: &[(String, String)],
    path: impl Fn(&str) -> PathBuf,
) -> Result<Held, String> {
    let text = std::fs::read_to_string(file)
        .map_err(|e| format!("way_back: cannot read {}: {e}", file.display()))?;
    let way_back: WayBack = toml::from_str(&text)
        .map_err(|e| format!("way_back: {} is no way back: {e}", file.display()))?;
    if way_back.lane != lane {
        return Err(format!(
            "way_back is of the lane {:?}, and this phone's is {lane:?}: another phone's way back puts nothing back here",
            way_back.lane
        ));
    }
    if way_back.file.is_empty() {
        return Err("way_back names no file of the way back".into());
    }
    if let Some((partition, missing)) = needed.iter().find(|(_, sum)| {
        !way_back
            .file
            .iter()
            .any(|f| f.sha256.as_str() == sum || f.holds.iter().any(|h| h.as_str() == sum))
    }) {
        return Err(format!(
            "the plan's way back file of {partition} ({missing}) is in no file way_back names: it is not held in two places"
        ));
    }
    let today = chrono::Local::now().date_naive();
    let mut held = Held {
        said: Vec::new(),
        evidence: vec![file.to_path_buf()],
    };
    // the files that are the way back, or say what it is: none of them is the record of a reading of a copy
    let same = |p: &Path| p.canonicalize().unwrap_or_else(|_| p.to_path_buf());
    let mut own = vec![same(file)];
    own.extend(way_back.dry_run.iter().map(|d| same(&path(&d.file))));
    for copy in way_back.file.iter().flat_map(|k| &k.copy) {
        if let Copy::Here(c) = copy {
            own.push(same(&path(&c.file)));
        }
    }
    for kept in &way_back.file {
        let sum = &kept.sha256;
        two_places(kept, &path).map_err(|e| format!("the way back {sum}: {e}"))?;
        for (n, copy) in kept.copy.iter().enumerate() {
            let said = match copy {
                Copy::Here(c) => here(c, sum, &path),
                Copy::Seen(c) => seen(c, sum, today, &path).and_then(|record| {
                    if own.contains(&same(&record)) {
                        return Err(format!(
                            "{} is the way back's own file or a copy of it: no record of what was read elsewhere",
                            c.record
                        ));
                    }
                    held.evidence.push(record);
                    Ok(())
                }),
            };
            said.map_err(|e| {
                format!("the way back {sum}, copy {} ({}): {e}", n + 1, copy.place())
            })?;
        }
        if !kept.holds.is_empty() {
            the_archive_holds(kept, &path).map_err(|e| format!("the way back {sum}: {e}"))?;
        }
        held.said.push(format!(
            "the way back {sum}: {} copies with equal sums, summed today, in {}",
            kept.copy.len(),
            kept.copy
                .iter()
                .map(Copy::place)
                .collect::<Vec<_>>()
                .join(" and ")
        ));
    }
    if !needed.is_empty() {
        let dry = way_back.dry_run.as_ref().ok_or(
            "way_back says no dry_run: the program [procedures.promote] put_back names is dry run on the day of the write, and its log says what it writes",
        )?;
        let log = path(&dry.file);
        held.said.push(the_dry_run(dry, &log, needed, today)?);
        held.evidence.push(log);
    }
    Ok(held)
}

/// Two places by their words, and not two files of one filesystem.
fn two_places(kept: &Kept, path: &impl Fn(&str) -> PathBuf) -> Result<(), String> {
    let places: BTreeSet<String> = kept
        .copy
        .iter()
        .map(|c| c.place().trim().to_lowercase())
        .filter(|p| !p.is_empty())
        .collect();
    if places.len() < 2 {
        return Err(format!(
            "it is kept in {} place(s): it is kept in two",
            places.len()
        ));
    }
    // a copy of this machine is where its disks are; one elsewhere is where its record says
    let at = kept
        .copy
        .iter()
        .map(|c| match c {
            Copy::Here(c) => disk::under(&path(&c.file)),
            Copy::Seen(c) => Ok(BTreeSet::from([format!("elsewhere: {}", c.place)])),
        })
        .collect::<Result<Vec<_>, _>>()?;
    if !at.iter().any(|a| at.iter().any(|b| a.is_disjoint(b))) {
        return Err(
            "every copy is on one disk of this machine: that is one place, whatever it is called"
                .into(),
        );
    }
    Ok(())
}

fn here(copy: &Here, sum: &Sha256, path: &impl Fn(&str) -> PathBuf) -> Result<(), String> {
    let is = Sha256::of_file(&path(&copy.file))?;
    if is != *sum {
        return Err(format!(
            "{} has sha256 {is}, not the way back's: the two copies differ",
            copy.file
        ));
    }
    Ok(())
}

fn seen(
    copy: &Seen,
    sum: &Sha256,
    today: chrono::NaiveDate,
    path: &impl Fn(&str) -> PathBuf,
) -> Result<PathBuf, String> {
    let on = chrono::NaiveDate::parse_from_str(&copy.on, "%Y-%m-%d")
        .map_err(|e| format!("on = {:?} is no day (YYYY-MM-DD): {e}", copy.on))?;
    if on != today {
        return Err(format!(
            "read on {on}, and today is {today}: a copy is read on the day of the write"
        ));
    }
    if copy.sha256 != *sum {
        return Err(format!(
            "the record says the copy read {}, not the way back's sum: the two copies differ",
            copy.sha256
        ));
    }
    let record = path(&copy.record);
    let text = std::fs::read_to_string(&record)
        .map_err(|e| format!("no record at {}: {e}", record.display()))?;
    for (what, word) in [("the sum", sum.as_str()), ("the day", copy.on.as_str())] {
        if !text.contains(word) {
            return Err(format!("{} does not hold {what} {word}", record.display()));
        }
    }
    Ok(record)
}

/// Every sum `holds` claims is the sum of a file the archive lists.
fn the_archive_holds(kept: &Kept, path: &impl Fn(&str) -> PathBuf) -> Result<(), String> {
    let archive = kept
        .copy
        .iter()
        .find_map(|c| match c {
            Copy::Here(c) => Some(path(&c.file)),
            Copy::Seen(_) => None,
        })
        .ok_or("it says what it holds, and no copy of it is on this machine to list")?;
    let listed = listed(&archive).map_err(|e| format!("cannot list {}: {e}", archive.display()))?;
    if let Some(missing) = kept.holds.iter().find(|h| !listed.contains(h.as_str())) {
        return Err(format!(
            "{} holds no file of sha256 {missing}, and way_back says it does",
            archive.display()
        ));
    }
    Ok(())
}

/// The sums of the files a tar archive holds, plain or packed with gzip, xz or zstd, told by its first bytes.
fn listed(archive: &Path) -> Result<BTreeSet<String>, String> {
    let said = |e: std::io::Error| e.to_string();
    let mut file = BufReader::new(std::fs::File::open(archive).map_err(said)?);
    let head = file.fill_buf().map_err(said)?;
    let packed: Box<dyn Read> = if head.starts_with(&[0x1f, 0x8b]) {
        Box::new(flate2::read::MultiGzDecoder::new(file))
    } else if head.starts_with(&[0xfd, b'7', b'z', b'X', b'Z', 0]) {
        Box::new(xz2::read::XzDecoder::new_multi_decoder(file))
    } else if head.starts_with(&[0x28, 0xb5, 0x2f, 0xfd]) {
        Box::new(ruzstd::decoding::StreamingDecoder::new(file).map_err(|e| e.to_string())?)
    } else {
        Box::new(file)
    };
    let mut sums = BTreeSet::new();
    for entry in tar::Archive::new(packed).entries().map_err(said)? {
        let mut entry = entry.map_err(said)?;
        let kind = entry.header().entry_type();
        if kind.is_file() || kind.is_gnu_sparse() {
            sums.insert(crate::sum::of_reader(&mut entry).map_err(said)?);
        }
    }
    Ok(sums)
}

/// The dry run of the put back, of today, writing exactly the partitions and files the plan puts back.
fn the_dry_run(
    dry: &Summed,
    log: &Path,
    needed: &[(String, String)],
    today: chrono::NaiveDate,
) -> Result<String, String> {
    let at = "way_back dry_run";
    let text = read_summed(at, "log", log, &dry.sha256)?;
    let text = String::from_utf8(text).map_err(|_| format!("{at}: {} is no log", log.display()))?;
    let run = run_log::dry_run(&text).map_err(|e| format!("{at}: {}: {e}", log.display()))?;
    let ran = chrono::DateTime::from_timestamp(run.seconds, 0)
        .map(|t| t.with_timezone(&chrono::Local).date_naive());
    if ran != Some(today) {
        return Err(format!(
            "{at}: it ran on {}, and today is {today}: the way back is checked on the day of the write",
            ran.map_or("no day".into(), |d| d.to_string())
        ));
    }
    let mut wanted: Vec<(String, String)> = needed.to_vec();
    wanted.sort();
    if run.writes != wanted {
        let said = |w: &[(String, String)]| {
            if w.is_empty() {
                "nothing".into()
            } else {
                w.iter()
                    .map(|(p, s)| format!("{p} ({s})"))
                    .collect::<Vec<_>>()
                    .join(", ")
            }
        };
        return Err(format!(
            "{at}: the dry run writes {}, and the plan's way back is {}: it does not put back what is written",
            said(&run.writes),
            said(&wanted)
        ));
    }
    Ok(format!(
        "the way back's dry run of today writes exactly {}",
        wanted
            .iter()
            .map(|(p, _)| p.as_str())
            .collect::<Vec<_>>()
            .join(", ")
    ))
}
