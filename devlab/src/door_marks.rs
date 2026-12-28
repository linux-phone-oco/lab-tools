//! The two marks the door has a phone's shell print around a script, and the taking of them out of its standard
//! output as it comes. A mark carries this run's nonce, so nothing a script prints is taken for one. Bytes are
//! passed on as soon as they cannot be the start of a mark.

/// Where every mark starts: a record separator, which words do not hold.
const START: u8 = 0x1e;

/// The marks of one run, and what has been seen of them.
pub struct Marks {
    nonce: String,
    /// bytes that may yet be a mark
    held: Vec<u8>,
    /// the script began on the phone
    pub begun: bool,
    /// the status the phone's shell said the script ended with
    pub status: Option<u32>,
}

/// What the bytes at a record separator are.
enum At {
    Begun(usize),
    Status(u32, usize),
    /// more bytes are needed to say
    NotYet,
    /// no mark of this run: the script's own byte
    Not,
}

impl Marks {
    pub fn new(nonce: String) -> Marks {
        Marks {
            nonce,
            held: Vec::new(),
            begun: false,
            status: None,
        }
    }

    /// The line the door puts before the script.
    pub fn line_before(&self) -> String {
        format!("printf '\\036lpoco-door %s begun\\n' {}\n", self.nonce)
    }

    /// What the door has the outer shell do after the script's shell ends.
    pub fn command_after(&self) -> String {
        format!("printf '\\036lpoco-door %s status %d\\n' {} $?", self.nonce)
    }

    /// Takes in what came; returns what is to be passed on now.
    pub fn take(&mut self, came: &[u8]) -> Vec<u8> {
        self.held.extend_from_slice(came);
        let mut out = Vec::new();
        let mut at = 0;
        loop {
            let rest = &self.held[at..];
            let Some(start) = rest.iter().position(|&b| b == START) else {
                out.extend_from_slice(rest);
                at = self.held.len();
                break;
            };
            out.extend_from_slice(&rest[..start]);
            at += start;
            match self.read(&self.held[at..]) {
                At::Begun(len) => {
                    self.begun = true;
                    at += len;
                }
                At::Status(status, len) => {
                    self.status = Some(status);
                    at += len;
                }
                At::NotYet => break,
                At::Not => {
                    out.push(START);
                    at += 1;
                }
            }
        }
        self.held.drain(..at);
        out
    }

    /// At the output's end: what was held for a mark that did not become one.
    pub fn rest(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.held)
    }

    fn read(&self, bytes: &[u8]) -> At {
        let begun = format!("\u{1e}lpoco-door {} begun\n", self.nonce);
        let status = format!("\u{1e}lpoco-door {} status ", self.nonce);
        if bytes.starts_with(begun.as_bytes()) {
            return At::Begun(begun.len());
        }
        if let Some(after) = bytes.strip_prefix(status.as_bytes()) {
            let digits = after.iter().take_while(|b| b.is_ascii_digit()).count();
            return match after.get(digits) {
                // a shell's status is at most three digits
                None if digits <= 3 => At::NotYet,
                Some(b'\n') => std::str::from_utf8(&after[..digits])
                    .ok()
                    .and_then(|n| n.parse().ok())
                    .map_or(At::Not, |n| At::Status(n, status.len() + digits + 1)),
                _ => At::Not,
            };
        }
        if begun.as_bytes().starts_with(bytes) || status.as_bytes().starts_with(bytes) {
            return At::NotYet;
        }
        At::Not
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RUN: &str = "41-7";

    fn said(script_output: &[u8], status: u32) -> Vec<u8> {
        let mut all = format!("\u{1e}lpoco-door {RUN} begun\n").into_bytes();
        all.extend_from_slice(script_output);
        all.extend_from_slice(format!("\u{1e}lpoco-door {RUN} status {status}\n").as_bytes());
        all
    }

    /// What is passed on, and what was seen, of `came` given in these pieces.
    fn through(pieces: &[&[u8]]) -> (Vec<u8>, bool, Option<u32>) {
        let mut marks = Marks::new(RUN.into());
        let mut out = Vec::new();
        for piece in pieces {
            out.extend(marks.take(piece));
        }
        out.extend(marks.rest());
        (out, marks.begun, marks.status)
    }

    #[test]
    fn marks_split_across_two_reads_anywhere_are_still_taken_out_whole() {
        let all = said(b"one\ntwo, no newline", 143);
        for cut in 0..=all.len() {
            assert_eq!(
                through(&[&all[..cut], &all[cut..]]),
                (b"one\ntwo, no newline".to_vec(), true, Some(143)),
                "cut at {cut}"
            );
        }
        let each: Vec<&[u8]> = all.chunks(1).collect();
        assert_eq!(through(&each).2, Some(143), "a byte at a time");
    }

    #[test]
    fn a_look_alike_without_this_runs_nonce_passes_through_untouched() {
        let alike =
            b"\x1elpoco-door 41-8 status 0\n\x1elpoco-door 41-7 status x\n\x1e\x1elpoco-door\n";
        let (out, begun, status) = through(&[alike]);
        assert_eq!((out.as_slice(), begun, status), (&alike[..], false, None));
    }

    #[test]
    fn only_what_may_yet_be_a_mark_is_held_and_comes_out_at_the_end_if_it_was_none() {
        let mut marks = Marks::new(RUN.into());
        assert_eq!(marks.take(b"line\n\x1elpoco-do"), b"line\n");
        assert_eq!(marks.take(b"x"), b"\x1elpoco-dox");
        assert_eq!(marks.take(b"\x1elpoco"), b"");
        assert_eq!(marks.rest(), b"\x1elpoco");
    }

    #[test]
    fn a_status_with_no_end_of_line_yet_is_no_status() {
        let mut marks = Marks::new(RUN.into());
        marks.take(format!("\u{1e}lpoco-door {RUN} status 1").as_bytes());
        assert_eq!(marks.status, None, "it may be 1, 12 or 130");
    }
}
