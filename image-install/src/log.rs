//! The run's log: every operation an install run asks of the device - each shell line sent and the device's answer
//! with its status, the push, the boot, the way back - written to one file as it happens, each with the seconds
//! since the run began. A run that stops says which file to read (osfact's second phone run could not tell why its
//! check was not true: the device's side of it was kept nowhere).

use crate::install::{Device, Shell, WayBack};
use std::io::Write;
use std::ops::DerefMut;
use std::sync::{Arc, Mutex};
use std::time::Instant;

/// A device whose every operation is written to `out` before its result is handed back. `D` holds the device: lent
/// (the run's), or owned (its second connection, whose lines are marked with `who` in the same file).
pub struct Logged<D> {
    inner: D,
    out: Arc<Mutex<Box<dyn Write + Send>>>,
    began: Instant,
    who: &'static str,
}

impl<'a> Logged<&'a mut dyn Device> {
    pub fn new(inner: &'a mut dyn Device, out: Box<dyn Write + Send>) -> Self {
        Logged {
            inner,
            out: Arc::new(Mutex::new(out)),
            began: Instant::now(),
            who: "",
        }
    }
}

impl<D> Logged<D>
where
    D: DerefMut,
    D::Target: Device,
{
    fn note(&mut self, text: &str) -> Result<(), String> {
        let at = self.began.elapsed().as_secs_f32();
        let who = self.who;
        // one line, one lock: the lines of the two connections never mix inside a line
        let mut out = self
            .out
            .lock()
            .map_err(|_| "the run's log: its writer failed")?;
        writeln!(out, "[{at:7.1} s] {who}{text}")
            .and_then(|()| out.flush())
            .map_err(|e| format!("the run's log: {e}"))
    }

    /// An operation's result noted, then returned as it was: a result that failed is noted with its error.
    fn after<T>(
        &mut self,
        done: &str,
        r: Result<T, String>,
        show: impl Fn(&T) -> String,
    ) -> Result<T, String> {
        match &r {
            Ok(v) => self.note(&format!("{done} {}", show(v)))?,
            Err(e) => self.note(&format!("{done} failed: {e}"))?,
        }
        r
    }
}

impl<D> Device for Logged<D>
where
    D: DerefMut,
    D::Target: Device,
{
    fn second(&mut self) -> Result<Box<dyn Device + Send>, String> {
        self.note("> open a second connection")?;
        let r = self.inner.second();
        let own = self.after("< second connection", r, |_| "opened".into())?;
        Ok(Box::new(Logged {
            inner: own,
            out: self.out.clone(),
            began: self.began,
            who: "second: ",
        }))
    }

    fn boot(&mut self, file: &str) -> Result<(), String> {
        self.note(&format!("> fastboot boot {file}"))?;
        let r = self.inner.boot(file);
        self.after("< boot", r, |()| "ended".into())
    }

    fn connect(&mut self, wait_s: u32) -> Result<(), String> {
        self.note(&format!("> connect (up to {wait_s} s)"))?;
        let r = self.inner.connect(wait_s);
        self.after("< connect", r, |()| "answered".into())
    }

    fn shell(&mut self, command: &str, wait_s: u32) -> Result<Shell, String> {
        self.note(&format!("> {command}"))?;
        let r = self.inner.shell(command, wait_s);
        let r = self.after(&format!("< (up to {wait_s} s) shell"), r, |s| {
            format!("status {}", s.status)
        });
        if let Ok(s) = &r {
            for line in s.text.lines().filter(|l| !l.trim().is_empty()) {
                self.note(&format!("< {}", line.trim_end()))?;
            }
        }
        r
    }

    fn send(&mut self, port: u16, file: &str, wait_s: u32) -> Result<u64, String> {
        self.note(&format!("> send {file} to port {port} (up to {wait_s} s)"))?;
        let r = self.inner.send(port, file, wait_s);
        self.after("< send", r, |n| format!("{n} bytes"))
    }

    fn way_back(&mut self, back: &WayBack) -> Result<(), String> {
        self.note("> way back")?;
        let r = self.inner.way_back(back);
        self.after("< way back", r, |()| "sent".into())
    }

    fn back_on(&mut self, argv: &[String], wait_s: u32) -> Result<(), String> {
        self.note(&format!("> back on: {} (up to {wait_s} s)", argv.join(" ")))?;
        let r = self.inner.back_on(argv, wait_s);
        self.after("< back on", r, |()| "answered".into())
    }

    fn host(&mut self, argv: &[String], wait_s: u32) -> Result<(), String> {
        self.note(&format!("> host: {} (up to {wait_s} s)", argv.join(" ")))?;
        let r = self.inner.host(argv, wait_s);
        self.after("< host", r, |()| "ended with status 0".into())
    }

    fn once(&mut self, argv: &[String], limit_s: u32) -> Result<(), String> {
        self.note(&format!(
            "> host once: {} (up to {limit_s} s)",
            argv.join(" ")
        ))?;
        let r = self.inner.once(argv, limit_s);
        self.after("< host once", r, |()| "ended with status 0".into())
    }

    fn said(&mut self, argv: &[String], limit_s: u32) -> Result<Shell, String> {
        self.note(&format!("> host: {} (up to {limit_s} s)", argv.join(" ")))?;
        let r = self.inner.said(argv, limit_s);
        let r = self.after("< host", r, |s| format!("status {}", s.status));
        if let Ok(s) = &r {
            for line in s.text.lines().filter(|l| !l.trim().is_empty()) {
                self.note(&format!("< {}", line.trim_end()))?;
            }
        }
        r
    }

    fn connect_root(&mut self, wait_s: u32) -> Result<(), String> {
        self.note(&format!(
            "> connect to the root over ssh (up to {wait_s} s)"
        ))?;
        let r = self.inner.connect_root(wait_s);
        self.after("< connect root", r, |()| "answered".into())
    }

    fn root_send(&mut self, file: &str, to: &str, wait_s: u32) -> Result<(), String> {
        self.note(&format!("> ssh: send {file} as {to} (up to {wait_s} s)"))?;
        let r = self.inner.root_send(file, to, wait_s);
        self.after("< ssh send", r, |()| "written".into())
    }

    fn root_shell(&mut self, command: &str, wait_s: u32) -> Result<Shell, String> {
        self.note(&format!("> ssh: {command}"))?;
        let r = self.inner.root_shell(command, wait_s);
        let r = self.after(&format!("< (up to {wait_s} s) ssh"), r, |s| {
            format!("status {}", s.status)
        });
        if let Ok(s) = &r {
            for line in s.text.lines().filter(|l| !l.trim().is_empty()) {
                self.note(&format!("< {}", line.trim_end()))?;
            }
        }
        r
    }
}
