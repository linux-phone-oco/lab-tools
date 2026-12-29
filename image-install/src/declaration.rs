//! The declaration a plan was made from, as the plan names it (`[install.declaration]`): the file, and the sha256 of
//! the values image-install reads of it. A plan holds those values as they were when it was made - the way back, the
//! places written, the waits - so `run`, its dry run and `check --plan` ask the file again and refuse a plan whose
//! declaration reads differently now: a stale way back or partition name is not run without a word.

use crate::battery::NotPassed;
use crate::install::Install;
use crate::{battery, install_tables, partition_write, slot};
use image_set::digest::Sha256Word;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::io::ErrorKind;
use std::path::Path;

/// `[install.declaration]` of a plan: the declaration (device.toml) the plan was made from.
#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Eq, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(rename = "InstallDeclaration")]
pub struct Declaration {
    /// The declaration's file on the host, absolute, as `plan` was given it (a link is kept, and followed at the run).
    pub path: String,
    /// The sha256 of the values image-install reads of it - `[device]`, `[boot] back_wait`, `[install]` and
    /// `[procedures.promote] kept_slot` - as JSON with each table's keys in order: a comment, the order of keys and
    /// what others read of the file change nothing. Not the sha256 of the file.

    #[schemars(with = "String", regex(pattern = "^[0-9a-f]{64}$"))]
    pub values_sha256: Sha256Word,
}

impl Declaration {
    /// The declaration in `file`, whose text is `text`, as a plan made from it names it.
    pub fn of(file: &Path, text: &str) -> Result<Declaration, String> {
        Declaration::of_saying(file, text, NotPassed::Refuses)
    }

    /// The same, for a plan that says `not_passed`: what the plan does with a battery floor not passed is no value
    /// of the declaration, so it is summed beside them and the sum holds it as made.
    pub(crate) fn of_saying(
        file: &Path,
        text: &str,
        not_passed: NotPassed,
    ) -> Result<Declaration, String> {
        let absolute = std::path::absolute(file).map_err(|e| format!("{}: {e}", file.display()))?;
        let path = absolute
            .into_os_string()
            .into_string()
            .map_err(|p| format!("{p:?}: a plan names its declaration in UTF-8"))?;
        Ok(Declaration {
            path,
            values_sha256: values_sum(text, not_passed)?,
        })
    }
}

/// Whether the declaration a plan names still reads as it did: the line that says how far that was checked, or the
/// refusal. A plan that names none, or whose declaration's file is not there, is not checked, and the line says so.
///
/// A plan of writes is held to more, what it overwrites being gone: one that cannot be checked is refused, not said,
/// and it must write what the declaration declares (`partition_write::is_as_declared`): the sum is of the
/// declaration, not of the plan, which a hand can change. A plan that goes on past the battery's floor is refused
/// the same where it cannot be checked: its word is held by the sum alone.
pub fn still_reads(plan_file: &str, plan: &Install) -> Result<String, String> {
    let not_passed = plan
        .battery
        .as_ref()
        .map_or(NotPassed::Refuses, |b| b.not_passed);
    let writes = plan.partition_write.is_some();
    let goes_on = not_passed == NotPassed::GoesOn;
    let refused = |why: String| {
        format!(
            "{plan_file}: install.declaration: {why}: make the plan again (image-install plan now)"
        )
    };
    let unchecked = |why: String, said: &str| {
        let held = match (goes_on, writes) {
            (true, _) => "a plan that goes on past the battery's floor",
            (false, true) => "a plan of writes",
            (false, false) => return Ok(format!("warning: {plan_file}: {why}{said}")),
        };
        Err(refused(format!(
            "{why}: {held} is run only where its declaration is read again"
        )))
    };
    let Some(Declaration {
        path,
        values_sha256,
    }) = plan.declaration.as_ref()
    else {
        return unchecked(
            "it names no declaration (made by hand, or before a plan named one)".into(),
            ": it is not checked against a device.toml",
        );
    };
    let text = match std::fs::read_to_string(path) {
        Err(e) if e.kind() == ErrorKind::NotFound => {
            return unchecked(
                format!("the declaration it was made from, {path}, is not there"),
                ": it is not checked against it",
            )
        }
        read => read.map_err(|e| refused(format!("{path}: {e}")))?,
    };

    let sum = |word| values_sum(&text, word).map_err(|e| refused(format!("{path}: {e}")));
    if sum(not_passed)? != *values_sha256 {
        let other = match not_passed {
            NotPassed::Refuses => NotPassed::GoesOn,
            NotPassed::GoesOn => NotPassed::Refuses,
        };
        return Err(refused(match sum(other)? == *values_sha256 {
            true => format!(
                "the plan's [install.battery] not_passed was changed after the plan was made from {path}"
            ),
            false => format!("{path} reads differently than when the plan was made"),
        }));
    }
    if writes {
        partition_write::is_as_declared(plan, &text)
            .map_err(|e| refused(format!("{path}: {e}")))?;
    }
    slot::is_as_declared(plan, &text).map_err(|e| refused(format!("{path}: {e}")))?;
    battery::is_as_declared(plan, &text).map_err(|e| refused(format!("{path}: {e}")))?;
    Ok(format!(
        "declaration: {path} reads as when the plan was made"
    ))
}

/// The sha256 of what image-install reads of a declaration, in one form for one set of values, and of what the plan
/// made from it says of a floor not passed where that is not the refusal.
fn values_sum(text: &str, not_passed: NotPassed) -> Result<Sha256Word, String> {
    let mut values = in_order(&toml::Value::Table(install_tables::values_read(text)?));
    if not_passed == NotPassed::GoesOn {
        values["the plan"] = serde_json::json!({ "battery.not_passed": not_passed });
    }
    let sum: String = Sha256::digest(values.to_string())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    Sha256Word::new(&sum)
}

/// A value as JSON with each table's keys in order, however the file writes them.
fn in_order(value: &toml::Value) -> serde_json::Value {
    match value {
        toml::Value::Table(table) => {
            let mut entries: Vec<_> = table.iter().collect();
            entries.sort_by_key(|(key, _)| *key);
            entries
                .into_iter()
                .map(|(key, v)| (key.clone(), in_order(v)))
                .collect::<serde_json::Map<_, _>>()
                .into()
        }
        toml::Value::Array(values) => values.iter().map(in_order).collect(),
        toml::Value::String(s) => s.clone().into(),
        toml::Value::Integer(n) => (*n).into(),
        toml::Value::Float(n) => (*n).into(),
        toml::Value::Boolean(b) => (*b).into(),
        toml::Value::Datetime(d) => d.to_string().into(),
    }
}
