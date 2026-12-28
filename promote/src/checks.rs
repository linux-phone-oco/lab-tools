//! What a lab declares must be so of the phone before the first write (`[procedures.promote] checks`): each a
//! partition's bytes, read over the connection `root` names. The script is built here from the declared words and only
//! reads. A check that could not be measured refuses, as one that does not hold.

use crate::phone::Phone;

/// What a partition must hold.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Expect {
    /// every byte zero
    Zero,
    /// these bytes (hex) at this offset
    Bytes { at: u64, hex: String },
}

/// One declared check: `NAME=zero:PARTITION` or `NAME=bytes:PARTITION:OFFSET:HEX`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Check {
    pub name: String,
    pub partition: String,
    pub expect: Expect,
}

/// A name of a check or a partition: it goes into a script, so nothing but these.
fn word(w: &str) -> bool {
    !w.is_empty()
        && w.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

impl Check {
    pub fn parse(said: &str) -> Result<Check, String> {
        let bad = || {
            format!(
                "[procedures.promote] checks {said:?} is no check: NAME=zero:PARTITION or NAME=bytes:PARTITION:OFFSET:HEX"
            )
        };
        let (name, what) = said.split_once('=').ok_or_else(bad)?;
        let parts: Vec<&str> = what.split(':').collect();
        let (partition, expect) = match parts.as_slice() {
            ["zero", partition] => (*partition, Expect::Zero),
            ["bytes", partition, at, hex] => {
                let hex = hex.to_ascii_lowercase();
                if hex.is_empty()
                    || hex.len() % 2 != 0
                    || !hex.bytes().all(|b| b.is_ascii_hexdigit())
                {
                    return Err(bad());
                }
                (
                    *partition,
                    Expect::Bytes {
                        at: at.parse().map_err(|_| bad())?,
                        hex,
                    },
                )
            }
            _ => return Err(bad()),
        };
        if !word(name) || !word(partition) {
            return Err(bad());
        }
        Ok(Check {
            name: name.to_string(),
            partition: partition.to_string(),
            expect,
        })
    }

    /// The script that reads it: the partition by its name as Linux or Android has it. It writes nothing.
    fn script(&self) -> String {
        let part = &self.partition;
        let find = format!(
            "p=/dev/disk/by-partlabel/{part}; [ -e \"$p\" ] || p=/dev/block/by-name/{part}; [ -e \"$p\" ] || exit 9"
        );
        match &self.expect {
            // a read that fails adds its own bytes, and is not taken for zeros
            Expect::Zero => format!(
                "{find}; echo \"size=$(wc -c < \"$p\") nonzero=$({{ tr -d '\\000' < \"$p\" || echo unread; }} | wc -c)\"\n"
            ),
            Expect::Bytes { at, hex } => format!(
                "{find}; echo \"hex=$(od -v -A n -t x1 -j {at} -N {} \"$p\" | tr -d ' \\n')\"\n",
                hex.len() / 2
            ),
        }
    }

    /// The answer held to what is expected: `Err` says the check and why.
    fn judge(&self, said: &str) -> Result<(), String> {
        let unmeasured = || {
            format!(
                "check {} could not be measured: {} of the phone answered {:?}: nothing is written",
                self.name,
                self.partition,
                said.trim()
            )
        };
        let value = |key: &str| {
            said.split_whitespace()
                .find_map(|w| w.strip_prefix(key))
                .ok_or_else(unmeasured)
        };
        match &self.expect {
            Expect::Zero => {
                let number = |key| value(key)?.parse::<u64>().map_err(|_| unmeasured());
                let (size, nonzero) = (number("size=")?, number("nonzero=")?);
                if size == 0 {
                    return Err(unmeasured());
                }
                if nonzero != 0 {
                    return Err(format!(
                        "check {}: {} is not all zero ({nonzero} of its {size} bytes): nothing is written",
                        self.name, self.partition
                    ));
                }
            }
            Expect::Bytes { at, hex } => {
                let is = value("hex=")?;
                if is.len() != hex.len() {
                    return Err(unmeasured());
                }
                if is != hex {
                    return Err(format!(
                        "check {}: {} holds {is} at byte {at}, not {hex}: nothing is written",
                        self.name, self.partition
                    ));
                }
            }
        }
        Ok(())
    }
}

/// Every declared check, read off the phone now; what to say of them.
pub fn pass(p: &Phone, checks: &[Check]) -> Result<Vec<String>, String> {
    checks
        .iter()
        .map(|check| {
            let said = p.root_read(&check.script()).map_err(|e| {
                format!(
                    "check {} could not be measured: the phone does not answer over connection {:?}, or has no {}: {e}; nothing is written",
                    check.name, p.d.table.root, check.partition
                )
            })?;
            if p.run.dry {
                return Ok(format!(
                    "check {} is NOT read: a dry run or an export reaches no phone",
                    check.name
                ));
            }
            check.judge(&said)?;
            Ok(format!("check {} holds, read off the phone", check.name))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_check_is_parsed_and_an_answer_that_is_short_or_empty_is_not_measured() {
        let zero = Check::parse("dtbo-empty=zero:dtbo").unwrap();
        assert_eq!(zero.judge("size=8 nonzero=0\n"), Ok(()));
        for (said, words) in [
            ("size=8 nonzero=2\n", "not all zero"),
            ("size=0 nonzero=0\n", "could not be measured"),
            ("\n", "could not be measured"),
        ] {
            assert!(zero.judge(said).unwrap_err().contains(words), "{said}");
        }
        let bytes = Check::parse("flags=bytes:vbmeta:120:00000003").unwrap();
        assert_eq!(bytes.judge("hex=00000003\n"), Ok(()));
        for (said, words) in [
            ("hex=00000000\n", "holds 00000000 at byte 120"),
            ("hex=0000\n", "could not be measured"),
            ("hex=\n", "could not be measured"),
        ] {
            assert!(bytes.judge(said).unwrap_err().contains(words), "{said}");
        }
        for bad in [
            "dtbo",
            "a=zero:dt;bo",
            "a=zero:",
            "a b=zero:x",
            "a=bytes:x:1:0",
            "a=bytes:x:-1:00",
            "a=run:x",
        ] {
            assert!(Check::parse(bad).is_err(), "{bad}");
        }
    }
}
