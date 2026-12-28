//! What `phone sh` and `phone root` exit with: the command's own status, or, for an ending that is the door's
//! and not the command's, a number of the door's own. Each is said here once: --help is made from it, the
//! tests include this file, and the README holds [`table`] as it is (a test holds it there).

use std::ops::RangeInclusive;

/// The statuses the door keeps for itself. No shell convention lives here (126, 127, and 128 + a signal).
pub const BAND: RangeInclusive<u32> = 240..=249;

/// How the last line on standard error begins when the ending is the door's. That line decides which ending
/// it was, the exit status agrees with it, and a status passed through from the command comes with none.
pub const LINE_HEAD: &str = "devlab: door: ";

/// The line of a command that ran to its end with one of the door's numbers.
pub fn reserved_line(command: impl std::fmt::Display) -> String {
    format!(
        "{}: the command ended with {command}",
        Ending::ReservedStatus.line()
    )
}

/// Whether these words are the door's: their exit is a command's status.
pub fn is_door(path: &[&str]) -> bool {
    matches!(path, ["phone", "sh" | "root"])
}

/// An ending of the door's own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ending {
    NoPhone,
    Refused,
    Timeout,
    Cut,
    DoorFailed,
    ReservedStatus,
}

impl Ending {
    pub const ALL: [Ending; 6] = [
        Ending::NoPhone,
        Ending::Refused,
        Ending::Timeout,
        Ending::Cut,
        Ending::DoorFailed,
        Ending::ReservedStatus,
    ];

    pub const fn number(self) -> u8 {
        match self {
            Ending::NoPhone => 240,
            Ending::Refused => 241,
            Ending::Timeout => 242,
            Ending::Cut => 243,
            Ending::DoorFailed => 244,
            Ending::ReservedStatus => 249,
        }
    }

    pub const fn name(self) -> &'static str {
        match self {
            Ending::NoPhone => "no-phone",
            Ending::Refused => "refused",
            Ending::Timeout => "timeout",
            Ending::Cut => "cut",
            Ending::DoorFailed => "door-failed",
            Ending::ReservedStatus => "reserved-status",
        }
    }

    /// The door's last line of this ending; [`reserved_line`] has the one that names a command's status too.
    pub fn line(self) -> String {
        format!("{LINE_HEAD}{} ({})", self.name(), self.number())
    }

    pub const fn when(self) -> &'static str {
        match self {
            Ending::NoPhone => {
                "nothing answers, or the session ended before word that the script began"
            }
            Ending::Refused => {
                "the login, sudo or adb root said no, or the script names a forbidden word"
            }
            Ending::Timeout => "--within passed, or a telnet shell stayed silent",
            Ending::Cut => "the script began and its status never came back",
            Ending::DoorFailed => "the manifest, the words of the command line, or this machine",
            Ending::ReservedStatus => "the command itself exited 240 to 249 (the number on stderr)",
        }
    }
}

/// A status the command ended with, as the door's exit: its own, unless it falls in the door's band.
pub fn exit_for(command: u32) -> u8 {
    match u8::try_from(command) {
        Ok(own) if !BAND.contains(&command) => own,
        _ => Ending::ReservedStatus.number(),
    }
}

/// The door's endings, one to a line: number, name, when.
pub fn table() -> String {
    Ending::ALL
        .iter()
        .map(|e| format!("  {}  {:<15}  {}\n", e.number(), e.name(), e.when()))
        .collect()
}

/// What --help of `phone sh` and `phone root` says of the exit status and of what the door adds.
pub fn help() -> String {
    format!(
        "\nExit status: the command's own (0 to 239, 250 to 255). The door's own endings:\n{}\n\
         With each of these the last line on standard error is `{LINE_HEAD}NAME (NUMBER)`, and for a command\n\
         that itself ended with one of them `{}`.\n\
         That line decides, the number agrees with it; a status passed through from the command comes with\n\
         no such line.\n\n\
         The door sends one line before the script (the phone prints a mark that the script began) and one\n\
         after it (the phone prints the command's status), and takes both marks out of standard output. A\n\
         line number in an error of the phone's shell is so one higher.\n",
        table(),
        reserved_line("N")
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_commands_status_is_its_own_outside_the_doors_band() {
        for own in [0, 1, 7, 126, 127, 143, 239, 250, 255] {
            assert_eq!(u32::from(exit_for(own)), own);
        }
        for taken in BAND {
            assert_eq!(exit_for(taken), Ending::ReservedStatus.number(), "{taken}");
        }
    }

    /// The shape callers read, as it was asked for: a change here is a change for them.
    #[test]
    fn the_doors_last_line_has_one_shape() {
        assert_eq!(Ending::Cut.line(), "devlab: door: cut (243)");
        assert_eq!(
            reserved_line(241),
            "devlab: door: reserved-status (249): the command ended with 241"
        );
    }

    #[test]
    fn every_ending_has_a_number_of_its_own_in_the_band() {
        let mut numbers: Vec<u8> = Ending::ALL.iter().map(|e| e.number()).collect();
        assert!(numbers.iter().all(|&n| BAND.contains(&u32::from(n))));
        numbers.sort_unstable();
        numbers.dedup();
        assert_eq!(numbers.len(), Ending::ALL.len());
    }
}
