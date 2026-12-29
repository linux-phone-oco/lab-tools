//! The day's six lines, from the run's samples and the limits the lab declared (health.env, DAY_*). Reads nothing.
//!
//! One rule for all six: a limit crossed fails at once; a line passes only when the asked length was sampled and
//! what it judges was read in every sample; everything else is not known yet, and says what is missing.

use super::sample::{Channel, Lease, Sample};
use super::GAP_S;
use std::collections::BTreeSet;

/// The limits of health.env: each unsaid, said, or said as something no limit can be read from.
pub struct Limits {
    pub day_s: Result<Option<u64>, String>,
    memory_min_percent: Result<Option<u64>, String>,
    temp_max_c: Result<Option<Vec<(String, u64)>>, String>,
    capacity_fall_max: Result<Option<u64>, String>,
}

impl Limits {
    pub fn declared(env: &[(String, String)]) -> Limits {
        let said = |key: &str| {
            env.iter()
                .find(|(k, _)| k == key)
                .map(|(_, v)| v.as_str())
                .filter(|v| !v.is_empty())
        };
        let number = |key: &str| match said(key) {
            None => Ok(None),
            Some(v) => v
                .parse()
                .map(Some)
                .map_err(|_| format!("health.env: {key} is no number: {v}")),
        };
        let sensors = |key: &str| match said(key) {
            None => Ok(None),
            Some(v) => v
                .split_whitespace()
                .map(|word| {
                    word.rsplit_once(':')
                        .and_then(|(name, max)| Some((name.to_string(), max.parse().ok()?)))
                        .ok_or_else(|| format!("health.env: {key}: {word} is no SENSOR:DEGREES"))
                })
                .collect::<Result<_, _>>()
                .map(Some),
        };
        Limits {
            day_s: number("DAY_S"),
            memory_min_percent: number("DAY_MEMORY_MIN_PERCENT"),
            temp_max_c: sensors("DAY_TEMP_MAX_C"),
            capacity_fall_max: number("DAY_CAPACITY_FALL_MAX"),
        }
    }
}

/// A day as its mark and samples tell it.
pub struct Run {
    /// The uptime the day began at.
    pub start_s: u64,
    pub asked_s: u64,
    /// The phone is on another boot than the day began on.
    pub restarted: bool,
    /// The uptime of the check, on the boot it is made on.
    pub now_s: u64,
    /// The samples of the day's boot from its start to the first that reaches the asked length; what came after
    /// is not the day's.
    pub samples: Vec<Sample>,
    /// Lines of the samples file that are no sample.
    pub unread_lines: usize,
}

impl Run {
    fn covered(&self) -> bool {
        let end = self.start_s.saturating_add(self.asked_s);
        self.samples.last().is_some_and(|s| s.up_s >= end)
    }

    /// Seconds into the run of the moment `up_s`.
    fn into(&self, up_s: u64) -> u64 {
        up_s.saturating_sub(self.start_s)
    }

    fn sampled_s(&self) -> u64 {
        self.samples.last().map_or(0, |s| self.into(s.up_s))
    }
}

/// What one check read of a run.
#[derive(Default)]
struct Reading {
    /// The limit crossed, in words.
    crossed: Option<String>,
    /// What is missing for a verdict.
    unknown: Option<String>,
    /// What was read.
    said: String,
}

impl Reading {
    fn unknown(why: impl Into<String>) -> Reading {
        Reading {
            unknown: Some(why.into()),
            ..Reading::default()
        }
    }

    fn crossed(why: impl Into<String>) -> Reading {
        Reading {
            crossed: Some(why.into()),
            ..Reading::default()
        }
    }
}

const CHECKS: [(&str, &str); 6] = [
    ("day-held", "kernel"),
    ("day-memory", "kernel"),
    ("day-temperature", "kernel"),
    ("day-charger-online", "battery"),
    ("day-charge-level", "battery"),
    ("day-way-home", "kernel"),
];

/// Whether `test` is one of the day's lines.
pub fn judges(test: &str) -> bool {
    CHECKS.iter().any(|&(of_the_day, _)| of_the_day == test)
}

/// The six lines, `OUTCOME TEST COMPONENT detail`. `run`: none where no day is marked; an error where the mark
/// cannot be read.
pub fn lines(run: &Result<Option<Run>, String>, limits: &Limits) -> Vec<String> {
    let verdicts = match run {
        Err(e) => CHECKS.map(|_| ("fail", e.clone())),
        Ok(None) => CHECKS.map(|_| {
            let why = "no mark: the run's start is not known (not known yet)";
            ("skip", why.to_string())
        }),
        Ok(Some(run)) => [
            held(run),
            whole(run, memory(run, limits)),
            whole(run, temperature(run, limits)),
            whole(run, charger_online(run)),
            whole(run, charge_level(run, limits)),
            whole(run, way_home(run)),
        ]
        .map(|reading| settle(run, reading)),
    };
    // a day stays marked until `day end`: on a later boot its lines must not be read as that boot's
    let whose = match run {
        Ok(Some(run)) if run.restarted => "; an earlier boot's day",
        _ => "",
    };
    CHECKS
        .iter()
        .zip(verdicts)
        .map(|((test, component), (outcome, detail))| {
            format!("{outcome} {test} {component} {detail}{whose}")
        })
        .collect()
}

/// A value is read in every sample only where every line of the samples is one: a damaged line may have held it.
/// (`day-held` judges the silences, which a lost line can only lengthen.)
fn whole(run: &Run, mut reading: Reading) -> Reading {
    if run.unread_lines > 0 && reading.unknown.is_none() {
        let lines = run.unread_lines;
        reading.unknown = Some(format!("{lines} lines of the samples file are no sample"));
    }
    reading
}

fn settle(run: &Run, reading: Reading) -> (&'static str, String) {
    if let Some(why) = reading.crossed {
        return ("fail", why);
    }
    let and = |more: String| match reading.said.is_empty() {
        true => more,
        false => format!("{}; {more}", reading.said),
    };
    if let Some(why) = reading.unknown {
        return ("skip", and(format!("{why}: not known yet")));
    }
    if !run.covered() {
        let (sampled, asked) = (run.sampled_s(), run.asked_s);
        return (
            "skip",
            and(format!("{sampled} of {asked} s sampled: not known yet")),
        );
    }
    ("pass", reading.said)
}

/// One boot, and no silence longer than the sampler's beat allows.
fn held(run: &Run) -> Reading {
    let silence = |from: u64, to: u64| {
        (to.saturating_sub(from) > GAP_S).then(|| {
            format!(
                "no sample for {} s, from {} s into the run",
                to - from,
                run.into(from)
            )
        })
    };
    let mut last = run.start_s;
    let mut silent = None;
    for s in &run.samples {
        silent = silent.or_else(|| silence(last, s.up_s));
        last = s.up_s;
    }
    if !run.covered() {
        if run.restarted {
            return Reading::crossed(format!(
                "restarted {} s into the run (the last sample's time) of {} s asked",
                run.into(last),
                run.asked_s
            ));
        }
        silent = silent.or_else(|| silence(last, run.now_s));
    }
    if let Some(why) = silent {
        return Reading::crossed(why);
    }
    let mut said = format!(
        "one boot, no silence over {GAP_S} s, {} samples, asked {} s",
        run.samples.len(),
        run.asked_s
    );
    if run.unread_lines > 0 {
        said = format!(
            "{said}; {} lines of the samples file are no sample",
            run.unread_lines
        );
    }
    Reading {
        said,
        ..Reading::default()
    }
}

/// Each sample's value of what `read` finds in it, with the sample's time into the run.
fn read<'a, T>(run: &'a Run, read: impl Fn(&'a Sample) -> Option<T>) -> Vec<(u64, T)> {
    run.samples
        .iter()
        .filter_map(|s| Some((run.into(s.up_s), read(s)?)))
        .collect()
}

/// What is missing when a thing was not read in every sample.
fn missing(run: &Run, what: &str, found: usize) -> Option<String> {
    let all = run.samples.len();
    (found < all || all == 0).then(|| format!("{what} read in {found} of {all} samples"))
}

fn memory(run: &Run, limits: &Limits) -> Reading {
    let min = match &limits.memory_min_percent {
        Err(e) => return Reading::crossed(e.clone()),
        Ok(None) => return Reading::unknown("day_memory_min_percent not declared"),
        Ok(Some(min)) => *min,
    };
    let values = read(run, |s| s.mem_available_kb);
    let (Some(&(from, first)), Some(&(to, last))) = (values.first(), values.last()) else {
        return Reading::unknown("MemAvailable not read");
    };
    let low = values.iter().map(|&(_, kb)| kb).min().unwrap_or(first);
    let percent = |kb: u64| u128::from(kb) * 100 / u128::from(first.max(1));
    let said = format!(
        "MemAvailable lowest {} % of the first ({low} of {first} kB), {:+.0} kB an hour, the limit is {min} %",
        percent(low),
        per_hour(first, last, to.saturating_sub(from)),
    );
    let crossed = u128::from(low) * 100 < u128::from(first) * u128::from(min);
    Reading {
        crossed: crossed.then(|| said.clone()),
        unknown: missing(run, "MemAvailable", values.len()),
        said,
    }
}

fn per_hour(first: u64, last: u64, seconds: u64) -> f64 {
    match seconds {
        0 => 0.0,
        s => (last as f64 - first as f64) * 3600.0 / s as f64,
    }
}

fn number(text: &str) -> Option<f64> {
    text.parse().ok()
}

/// A channel's degrees: `input`, or (raw + offset) * scale, each in millidegrees (sysfs-bus-iio).
fn channel_celsius(channel: &Channel) -> Option<f64> {
    if let Some(input) = &channel.input {
        return number(input).map(|m| m / 1000.0);
    }
    let raw = number(channel.raw.as_deref()?)?;
    let offset = match &channel.offset {
        Some(offset) => number(offset)?,
        None => 0.0,
    };
    let scale = number(channel.scale.as_deref()?)?;
    Some((raw + offset) * scale / 1000.0)
}

/// The degrees of the sensor `name` in a sample: a thermal zone (millidegrees), else an IIO channel, else a power
/// supply (tenths of a degree, sysfs-class-power).
fn celsius(sample: &Sample, name: &str) -> Option<f64> {
    if let Some(milli) = sample.thermal.get(name) {
        return number(milli).map(|m| m / 1000.0);
    }
    if let Some(channel) = sample.iio.get(name) {
        return channel_celsius(channel);
    }
    number(sample.power_supply.get(name)?.temp.as_deref()?).map(|t| t / 10.0)
}

fn hottest(run: &Run) -> Option<String> {
    run.samples
        .iter()
        .flat_map(|s| {
            let names = (s.thermal.keys())
                .chain(s.iio.keys())
                .chain(s.power_supply.keys());
            names.filter_map(|name| Some((name, celsius(s, name)?)))
        })
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(name, c)| format!("the hottest read is {name} {c:.1} C"))
}

fn temperature(run: &Run, limits: &Limits) -> Reading {
    let sensors = match &limits.temp_max_c {
        Err(e) => return Reading::crossed(e.clone()),
        Ok(None) => {
            return Reading {
                said: hottest(run).unwrap_or_default(),
                ..Reading::unknown("day_temp_max_c not declared")
            }
        }
        Ok(Some(sensors)) => sensors,
    };
    let (mut crossed, mut unknown, mut said) = (Vec::new(), Vec::new(), Vec::new());
    for (name, max) in sensors {
        let values = read(run, |s| celsius(s, name));
        if let Some(&(at, c)) = values.iter().find(|&&(_, c)| c > *max as f64) {
            crossed.push(format!(
                "{name} {c:.1} C {at} s into the run, the limit is {max} C"
            ));
        }
        unknown.extend(missing(run, name, values.len()));
        if let Some(top) = values.iter().map(|&(_, c)| c).max_by(f64::total_cmp) {
            said.push(format!("{name} {top:.1} C at most (limit {max})"));
        }
    }
    let joined = |words: Vec<String>| (!words.is_empty()).then(|| words.join(", "));
    Reading {
        crossed: joined(crossed),
        unknown: joined(unknown),
        said: said.join(", "),
    }
}

/// Whether a supply other than a battery is online (1 fixed, 2 programmable); none where no supply says.
fn charger_is_online(sample: &Sample) -> Option<bool> {
    let said: Vec<&str> = sample
        .power_supply
        .values()
        .filter(|s| s.kind.as_deref() != Some("Battery"))
        .filter_map(|s| s.online.as_deref())
        .collect();
    (!said.is_empty()).then(|| said.iter().any(|&online| online != "0"))
}

fn charger_online(run: &Run) -> Reading {
    let values = read(run, charger_is_online);
    let offline = values.iter().find(|&&(_, online)| !online);
    Reading {
        crossed: offline.map(|(at, _)| {
            format!("the charger was offline {at} s into the run, a run on the cable")
        }),
        unknown: missing(run, "a supply's `online`", values.len()),
        said: match values.is_empty() {
            true => String::new(),
            false => "a charger online in every sample that says, on the cable".into(),
        },
    }
}

fn capacity(sample: &Sample, battery: &str) -> Option<u64> {
    sample
        .power_supply
        .get(battery)?
        .capacity
        .as_deref()?
        .parse()
        .ok()
}

fn charge_level(run: &Run, limits: &Limits) -> Reading {
    let batteries: BTreeSet<&String> = run
        .samples
        .iter()
        .flat_map(|s| &s.power_supply)
        .filter(|(_, supply)| supply.kind.as_deref() == Some("Battery"))
        .map(|(name, _)| name)
        .collect();
    let max = match &limits.capacity_fall_max {
        Err(e) => return Reading::crossed(e.clone()),
        Ok(max) => *max,
    };
    let (mut crossed, mut unknown, mut said) = (Vec::new(), Vec::new(), Vec::new());
    for name in &batteries {
        let values = read(run, |s| capacity(s, name));
        unknown.extend(missing(run, &format!("{name}'s capacity"), values.len()));
        let Some(&(_, first)) = values.first() else {
            continue;
        };
        let (at, low) = values
            .iter()
            .copied()
            .min_by_key(|&(_, percent)| percent)
            .unwrap_or_default();
        let fall = first.saturating_sub(low);
        said.push(format!(
            "{name} fell {fall} points from {first} %, on the cable"
        ));
        if max.is_some_and(|max| fall > max) {
            crossed.push(format!(
                "{name} fell {fall} points from {first} % to {low} %, {at} s into a run on the cable"
            ));
        }
    }
    if batteries.is_empty() {
        unknown.push("no battery's capacity read".into());
    }
    if max.is_none() {
        unknown.insert(0, "day_capacity_fall_max not declared".into());
    }
    let joined = |words: Vec<String>| (!words.is_empty()).then(|| words.join(", "));
    Reading {
        crossed: joined(crossed),
        unknown: joined(unknown),
        said: said.join(", "),
    }
}

fn way_home(run: &Run) -> Reading {
    let leases = read(run, |s| s.lease.as_ref());
    if run.samples.is_empty() {
        return Reading::unknown("no sample of the run");
    }
    if leases.is_empty() {
        return Reading::unknown("no way home declared on this root (no up.env: part health/up)");
    }
    let crossed = leases.iter().find_map(|(at, lease)| match lease {
        Lease::LeftS(left) if *left > 0 => None,
        Lease::LeftS(left) => Some(format!(
            "the lease had lapsed {at} s into the run ({left} s left)"
        )),
        Lease::Unread(why) => Some(format!("the lease was not read {at} s into the run: {why}")),
    });
    let least = leases
        .iter()
        .filter_map(|(_, lease)| match lease {
            Lease::LeftS(left) => Some(*left),
            Lease::Unread(_) => None,
        })
        .min()
        .unwrap_or_default();
    Reading {
        crossed,
        unknown: missing(run, "the lease", leases.len()),
        said: format!("the lease lay ahead in every sample, {least} s at least"),
    }
}
