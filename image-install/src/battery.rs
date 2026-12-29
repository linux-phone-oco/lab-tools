//! A device's battery floor, held at its bootloader (`[install.battery]`). A device whose battery sags during a write
//! to a partition it starts from can be left with half of it, so where the declaration says which variable of the
//! bootloader answers the battery, that is asked as soon as the device answers in fastboot - before anything is read
//! from it or sent to it, on every arrival a plan makes there - and an answer under the floor (`[health]
//! battery_floor_mv`), or none that reads as a voltage, refuses; so does any answer but the good word of a declared
//! `ok` variable. The way back's own trips to the bootloader ask nothing: a refusal there would leave the slot
//! written the active one. A plan that itself puts back or repairs says `not_passed = "goes on"`: it asks, says the
//! answer in the run's words and log, and goes on - a phone half written is worse off refused than tried. One form of
//! answer is read, the one a bootloader was captured giving (tests/fixtures/slot): a line `VARIABLE: VALUE`.

use crate::install::{restarts_into_bootloader, Device, Install};
use crate::install_tables;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Seconds the bootloader's answer may take: as long as a plan's `fastboot boot` waits for a device that is still
/// arriving (`device::FASTBOOT_S`), since where the question is asked it is the first thing that waits.
const ASK_S: u32 = 60;

/// `[install.battery]` of a declaration.
#[derive(Debug, Clone, Deserialize, PartialEq, Eq, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BatteryQuestion {
    /// The bootloader's variable whose `fastboot getvar` answers the battery's voltage as a decimal number of
    /// millivolts (`battery-voltage` on walleye). The floor its answer is held to is `[health] battery_floor_mv`.
    pub variable: String,
    /// The bootloader's own word on whether the charge is enough, where it has one: asked after the voltage.
    pub ok: Option<BatteryOk>,
}

/// `[install.battery.ok]`: a bootloader's variable that says whether the charge is enough (`battery-soc-ok` on
/// surya). Any answer but `word` is not passed.
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BatteryOk {
    /// The variable `fastboot getvar` is asked.
    pub variable: String,
    /// The answer that says the charge is enough (`yes`).
    pub word: String,
}

/// What a run does where the battery's floor is not passed: under it, not known, or the bootloader's word against
/// it. No declaration says it: it is a plan's, and only `plan --put-back` writes `goes on`.
#[derive(Debug, Clone, Copy, Default, Deserialize, Serialize, PartialEq, Eq, JsonSchema)]
pub enum NotPassed {
    /// Nothing more is written and the way back is taken.
    #[default]
    #[serde(rename = "refuses")]
    Refuses,
    /// The run says it in its words and its log, and goes on: a plan that puts back or repairs.
    #[serde(rename = "goes on")]
    GoesOn,
}

impl NotPassed {
    fn is_default(&self) -> bool {
        *self == NotPassed::Refuses
    }
}

/// Whether the variable `said_at` names is one word a `getvar` takes.
fn check_variable(said_at: &str, variable: &str) -> Result<(), String> {
    let letter = |c: char| c.is_ascii_alphanumeric() || "-_:.".contains(c);
    match !variable.is_empty() && !variable.starts_with('-') && variable.chars().all(letter) {
        true => Ok(()),
        false => Err(format!(
            "{said_at} = {variable:?}: a bootloader's variable is one word"
        )),
    }
}

/// Whether the question's variables, and the good word, are each one word.
pub(crate) fn check_question(variable: &str, ok: Option<&BatteryOk>) -> Result<(), String> {
    check_variable("[install.battery] variable", variable)?;
    let Some(BatteryOk { variable, word }) = ok else {
        return Ok(());
    };
    check_variable("[install.battery.ok] variable", variable)?;
    match !word.is_empty() && word.chars().all(|c| c.is_ascii_graphic()) {
        true => Ok(()),
        false => Err(format!(
            "[install.battery.ok] word = {word:?}: the answer that says the charge is enough is one word"
        )),
    }
}

/// What holds of the question a plan carries.
pub(crate) fn check_plan(i: &Install) -> Result<(), String> {
    i.battery
        .as_ref()
        .map_or(Ok(()), |b| check_question(&b.variable, b.ok.as_ref()))
}

/// `[install.battery]` of a plan: the question, and the floor its answer is held to.
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BatteryFloor {
    /// The bootloader's variable, asked by `fastboot getvar`.
    pub variable: String,
    /// The least millivolts at which the device is read from or sent to in its bootloader: the declaration's
    /// `[health] battery_floor_mv`.
    pub floor_mv: u32,
    /// What the run does where the floor is not passed: `refuses` (when not said) or `goes on`, which only a plan
    /// that puts back says (`image-install plan now --put-back`).
    #[serde(default, skip_serializing_if = "NotPassed::is_default")]
    pub not_passed: NotPassed,
    /// The bootloader's own word on the charge, where the declaration names its variable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ok: Option<BatteryOk>,
}

/// What one question heard: what passed, or why it did not and what would mend that.
type Heard = Result<String, (String, &'static str)>;

const CHARGE_IT: &str = ". Charge it and run again";

/// Asks the bootloader of the battery, where the plan carries a question; the device answers in fastboot when this is
/// called. An answer that does not pass refuses - unless the plan goes on, which asks every question, says each
/// answer in the run's words and its log, and refuses for none.
pub(crate) fn hold(
    battery: Option<&BatteryFloor>,
    device: &mut dyn Device,
    say: &mut dyn FnMut(&str),
) -> Result<(), String> {
    let Some(b) = battery else {
        return Ok(());
    };
    let goes_on = b.not_passed == NotPassed::GoesOn;
    let voltage = voltage(b, device);
    take(voltage, goes_on, device, say)?;
    match &b.ok {
        Some(ok) => {
            let charge = charge(ok, device);
            take(charge, goes_on, device, say)
        }
        None => Ok(()),
    }
}

/// What the run does with what it heard.
fn take(
    heard: Heard,
    goes_on: bool,
    device: &mut dyn Device,
    say: &mut dyn FnMut(&str),
) -> Result<(), String> {
    if !goes_on {
        return heard
            .map(drop)
            .map_err(|(why, mend)| format!("{why}{mend}"));
    }
    let line = match heard {
        Ok(passed) => format!("battery: {passed}"),
        Err((why, _)) => format!(
            "{why}; the plan says [install.battery] not_passed = \"goes on\": the run goes on"
        ),
    };
    say(&line);
    device.remark(&line)
}

/// What `getvar` of `variable` said, or why that is not known.
fn ask(variable: &str, device: &mut dyn Device) -> Result<String, String> {
    let argv = ["fastboot", "-s", "{serial}", "getvar", variable].map(String::from);
    let asked = argv.join(" ");
    device
        .said(&argv, ASK_S)
        .map_err(|why| format!("`{asked}`: {why}"))
        .and_then(|said| match said.status {
            0 => Ok(said.shown().to_string()),
            status => Err(format!("`{asked}` ended with status {status}")),
        })
}

fn voltage(b: &BatteryFloor, device: &mut dyn Device) -> Heard {
    let BatteryFloor {
        variable, floor_mv, ..
    } = b;
    let floor = format!(
        "the floor is {floor_mv} mV ([install.battery] floor_mv, the device's [health] battery_floor_mv)"
    );
    match ask(variable, device).and_then(|said| millivolts(&said, variable)) {
        Ok(mv) if mv >= *floor_mv => Ok(format!(
            "the bootloader says {mv} mV, at or above the floor of {floor_mv} mV"
        )),
        Ok(mv) => Err((
            format!("the battery is under the floor: the bootloader says {mv} mV and {floor}"),
            CHARGE_IT,
        )),
        Err(why) => Err((
            format!(
                "the battery's voltage is not known ({why}) and {floor}: a floor that cannot be checked is not passed"
            ),
            "",
        )),
    }
}

fn charge(BatteryOk { variable, word }: &BatteryOk, device: &mut dyn Device) -> Heard {
    let read = ask(variable, device).and_then(|said| {
        answer(&said, variable)
            .map(str::to_string)
            .ok_or_else(|| format!("the answer holds no line `{variable}: VALUE`"))
    });
    match read {
        Ok(value) if value == *word => Ok(format!("the bootloader says `{variable}: {value}`")),
        Ok(value) => Err((
            format!(
                "the bootloader does not say the charge is enough: `{variable}: {value}`, where [install.battery.ok] asks `{word}`"
            ),
            CHARGE_IT,
        )),
        Err(why) => Err((
            format!(
                "whether the charge is enough is not known ({why}), where [install.battery.ok] asks `{word}` of `{variable}`: what cannot be checked is not passed"
            ),
            "",
        )),
    }
}

/// The value of the line `VARIABLE: VALUE` in what `getvar` of `variable` said.
fn answer<'a>(said: &'a str, variable: &str) -> Option<&'a str> {
    said.lines()
        .find_map(|line| line.strip_prefix(variable)?.strip_prefix(": "))
        .map(str::trim_end)
}

/// The voltage in what `getvar` of `variable` said.
fn millivolts(said: &str, variable: &str) -> Result<u32, String> {
    let value = answer(said, variable)
        .ok_or_else(|| format!("the answer holds no line `{variable}: NUMBER`"))?;
    value
        .bytes()
        .all(|b| b.is_ascii_digit())
        .then(|| value.parse().ok())
        .flatten()
        .ok_or_else(|| {
            format!("the answer `{variable}: {value}` is not a decimal number of millivolts")
        })
}

/// What a dry run says of the floor, where the plan carries one: what is asked, and which of the two the plan does
/// with an answer that does not pass.
pub(crate) fn said(i: &Install) -> Option<String> {
    let serial = &i.serial_env;
    let then = match restarts_into_bootloader(i) {
        true => "sends no restart, the phone left in its bootloader",
        false => "takes its way back",
    };
    i.battery.as_ref().map(|b| {
        let BatteryFloor { variable, floor_mv, not_passed, ok } = b;
        let (charge, other) = ok.as_ref().map_or((String::new(), ""), |BatteryOk { variable, word }| {
            (
                format!(", then `fastboot -s ${serial} getvar {variable}`, answered `{word}`"),
                ", or with any other answer to the second",
            )
        });
        let done = match not_passed {
            NotPassed::Refuses => format!(
                "under it, or with no answer that reads as a number of millivolts{other}, the run writes nothing more and {then}"
            ),
            NotPassed::GoesOn => "the plan says [install.battery] not_passed = \"goes on\": whatever the answer, or with none, it is said in the run's words and its log and the run goes on".to_string(),
        };
        format!(
            "as soon as the phone answers in fastboot, each time the run comes there and before anything else is read from it or sent to it (the way back asks nothing): `fastboot -s ${serial} getvar {variable}`, at least {floor_mv} mV{charge} - {done}"
        )
    })
}

/// Whether a plan asks and holds what its declaration says. What it does with an answer that does not pass is no
/// declaration's word: it is held by the sum of what the plan was made from (`declaration`).
pub(crate) fn is_as_declared(plan: &Install, declaration: &str) -> Result<(), String> {
    let declared = install_tables::check(declaration)?.battery();
    let asked = plan.battery.clone().map(|b| BatteryFloor {
        not_passed: NotPassed::Refuses,
        ..b
    });
    match asked == declared {
        true => Ok(()),
        false => Err(
            "the plan's [install.battery] is not what the declaration makes: it was changed after it was made"
                .into(),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::millivolts;

    /// What walleye's bootloader said (tests/fixtures/slot/SOURCES.md).
    const SAID: &str = include_str!("../tests/fixtures/slot/fastboot-battery-voltage.txt");

    #[test]
    fn the_captured_answer_reads_as_its_millivolts_and_no_other_form_does() {
        assert_eq!(millivolts(SAID, "battery-voltage"), Ok(4367));
        // another variable's answer, and forms nobody captured: none is guessed at
        assert!(millivolts(SAID, "battery").is_err());
        for said in [
            "",
            "battery-voltage: \n",
            "battery-voltage: 3812mV\n",
            "battery-voltage: 0xee4\n",
            "battery-voltage: +4367\n",
            "battery-voltage: 4.3\n",
            "battery-voltage:4367\n",
            "(bootloader) battery-voltage:4367\n",
            "getvar:battery-voltage  FAILED (remote: 'GetVar Variable Not found')\n",
        ] {
            assert!(millivolts(said, "battery-voltage").is_err(), "{said:?}");
        }
    }
}
