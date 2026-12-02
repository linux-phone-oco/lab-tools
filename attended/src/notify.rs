// SPDX-License-Identifier: MIT OR Apache-2.0
//! The author reached directly: a pending prompt is also published to his ntfy topic (step, what to do, what to
//! check, until when), with a button that posts `ID ok` to the reply topic; a reply on that topic whose first word
//! is the prompt's id is the answer, the rest of it the words (`ID a blank screen`). The server, the two topics and
//! an optional access token (ntfy.sh's public topics need none) are in one mode-600 file on the lab machine,
//! `key: value` lines (server, topic, reply_topic, token), never in a repository. The calls are curl's (ntfy is plain
//! HTTP: docs.ntfy.sh/publish and docs.ntfy.sh/subscribe/api), the token handed over on curl's standard input, never
//! in its arguments.

use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use crate::prompt::{Answer, Prompt};

/// How often the reply topic is asked.
const EVERY: Duration = Duration::from_secs(3);

/// The author told one thing: a message published to his topic. The one writer of ntfy messages in lab-tools:
/// the run's prompts ([`Notify`]) and devlab's watch of a phone's health both publish through it. The file needs
/// server and topic; reply_topic and token are read where they are used.
pub struct Tell {
    server: String,
    topic: String,
    token: Option<String>,
    /// The program that calls the server: curl (a test names a shim that records its arguments).
    curl: PathBuf,
}

impl Tell {
    /// The notify file, or why there is none to use.
    pub fn read(path: &Path) -> Result<Tell, String> {
        let text = read_file(path)?;
        Ok(Tell {
            server: need(&text, path, "server")?
                .trim_end_matches('/')
                .to_string(),
            topic: need(&text, path, "topic")?,
            token: get(&text, "token"),
            curl: "curl".into(),
        })
    }

    /// Publish one message: a one-line title and a body.
    pub fn publish(&self, title: &str, body: &str) -> Result<(), String> {
        let cfg = format!(
            "header = \"Title: {}\"\ndata-raw = \"{}\"\nurl = \"{}/{}\"\n{}",
            quote(&line(title)),
            quote(body),
            self.server,
            self.topic,
            self.auth()
        );
        self.call(&cfg).map(|_| ())
    }

    fn auth(&self) -> String {
        self.token
            .as_ref()
            .map(|t| format!("header = \"Authorization: Bearer {}\"\n", quote(t)))
            .unwrap_or_default()
    }

    /// One curl call, its whole config (url, headers, token, body) on its standard input.
    fn call(&self, cfg: &str) -> Result<String, String> {
        let mut c = Command::new(&self.curl)
            .args([
                "-sS",
                "--fail",
                "--connect-timeout",
                "2",
                "--max-time",
                "5",
                "-K",
                "-",
            ])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| format!("curl: {e}"))?;
        c.stdin
            .take()
            .ok_or("curl: no stdin")?
            .write_all(cfg.as_bytes())
            .map_err(|e| format!("curl: {e}"))?;
        let o = c.wait_with_output().map_err(|e| format!("curl: {e}"))?;
        if o.status.success() {
            Ok(String::from_utf8_lossy(&o.stdout).into_owned())
        } else {
            Err(format!(
                "curl: {}",
                String::from_utf8_lossy(&o.stderr).trim()
            ))
        }
    }
}

/// Where the author is reached, with the reply topic a prompt's answer comes on.
pub struct Notify {
    tell: Tell,
    reply_topic: String,
    asked: Option<Instant>,
    since: u64,
    said: bool,
}

impl Notify {
    /// The notify file, or why there is none to use: the run says it and goes on with the terminal and the answer file.
    pub fn read(path: &Path) -> Result<Notify, String> {
        let text = read_file(path)?;
        Ok(Notify {
            tell: Tell::read(path)?,
            reply_topic: need(&text, path, "reply_topic")?,
            asked: None,
            since: 0,
            said: false,
        })
    }

    /// Publish the prompt once, under its id; the answer it says it wants goes to the reply topic.
    pub fn publish(&mut self, id: &str, p: &Prompt, until: &str) -> Result<(), String> {
        let t = &self.tell;
        let body = format!(
            "do: {}\ncheck: {}\nuntil: {until}\nreply: {id} ok, or {id} and what you saw instead",
            p.to_do, p.to_check
        );
        let button = format!(
            "http, ok, {}/{}, method=POST, body={id} ok, clear=true",
            t.server, self.reply_topic
        );
        let cfg = format!(
            "header = \"Title: {}\"\nheader = \"Actions: {}\"\ndata-raw = \"{}\"\nurl = \"{}/{}\"\n{}",
            quote(&line(p.step)),
            quote(&button),
            quote(&body),
            t.server,
            t.topic,
            t.auth()
        );
        let sent = t.call(&cfg)?;
        // replies are asked for from the server's own stamp of the publish, never the lab clock
        self.since = serde_json::from_str::<serde_json::Value>(&sent)
            .ok()
            .and_then(|m| m.get("time")?.as_u64())
            .unwrap_or_else(crate::prompt::now);
        Ok(())
    }

    /// The reply for this prompt, when one has come: asked at most every few seconds.
    pub fn reply(&mut self, id: &str) -> Option<Answer> {
        if self.asked.is_some_and(|t| t.elapsed() < EVERY) {
            return None;
        }
        self.asked = Some(Instant::now());
        let cfg = format!(
            "url = \"{}/{}/json?poll=1&since={}\"\n{}",
            self.tell.server,
            self.reply_topic,
            self.since,
            self.tell.auth()
        );
        let lines = match self.tell.call(&cfg) {
            Ok(l) => l,
            Err(e) => {
                if !std::mem::replace(&mut self.said, true) {
                    eprintln!("  (the reply topic cannot be read: {e})");
                }
                return None;
            }
        };
        lines.lines().find_map(|l| {
            let m: serde_json::Value = serde_json::from_str(l).ok()?;
            if m.get("event")?.as_str()? != "message" {
                return None;
            }
            let text = m.get("message")?.as_str()?.trim();
            let (first, rest) = text.split_once(char::is_whitespace).unwrap_or((text, ""));
            (first == id && !rest.trim().is_empty()).then(|| Answer {
                text: rest.trim().to_string(),
                who: "ntfy".into(),
            })
        })
    }
}

/// The file's text, when it is there and only its owner can read it (it holds a token).
fn read_file(path: &Path) -> Result<String, String> {
    let meta =
        std::fs::metadata(path).map_err(|_| format!("no notify file at {}", path.display()))?;
    if meta.permissions().mode() & 0o077 != 0 {
        return Err(format!(
            "{} is readable by others (it holds a token): chmod it to mode 600",
            path.display()
        ));
    }
    std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))
}

/// The value of a `key: value` line, when it has one.
fn get(text: &str, key: &str) -> Option<String> {
    text.lines()
        .find_map(|l| l.strip_prefix(key)?.strip_prefix(':'))
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
}

fn need(text: &str, path: &Path, key: &str) -> Result<String, String> {
    get(text, key).ok_or(format!("{} has no {key}", path.display()))
}

/// A header value is one line: control characters become spaces.
fn line(s: &str) -> String {
    s.chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect()
}

/// A value inside curl's double quotes, as curl's config file reads them.
fn quote(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('\n', "\\n")
}

/// A stand-in ntfy server and a lab's notify file, for tests of what publishes (attended's and devlab's): never
/// a real topic. Built only for a test or with the `stand-in` feature.
#[cfg(any(test, feature = "stand-in"))]
#[doc(hidden)]
pub mod stand_in {
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::TcpListener;
    use std::os::unix::fs::PermissionsExt;
    use std::sync::{Arc, Mutex};

    /// What a stand-in ntfy server saw: each publish as (path, headers, body) - docs.ntfy.sh/publish:
    /// POST /TOPIC with the message as the body, the title in a Title header.
    pub type Seen = Arc<Mutex<Vec<(String, String, String)>>>;

    pub fn serve() -> (u16, Seen) {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        let seen: Seen = Arc::default();
        let s = seen.clone();
        std::thread::spawn(move || {
            for conn in l.incoming().flatten() {
                let mut r = BufReader::new(conn.try_clone().unwrap());
                let mut first = String::new();
                r.read_line(&mut first).unwrap();
                let (mut headers, mut len) = (String::new(), 0usize);
                loop {
                    let mut h = String::new();
                    r.read_line(&mut h).unwrap();
                    if h.trim().is_empty() {
                        break;
                    }
                    if let Some(v) = h.to_lowercase().strip_prefix("content-length:") {
                        len = v.trim().parse().unwrap();
                    }
                    headers.push_str(&h);
                }
                let mut body = vec![0; len];
                r.read_exact(&mut body).unwrap();
                let path = first.split_whitespace().nth(1).unwrap().to_string();
                s.lock().unwrap().push((
                    path,
                    headers,
                    String::from_utf8_lossy(&body).into_owned(),
                ));
                let mut c = conn;
                write!(
                    c,
                    "HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{{}}"
                )
                .unwrap();
            }
        });
        (port, seen)
    }

    /// A notify file of a lab, mode 600, in a fresh folder.
    pub fn file(name: &str, port: u16, tail: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("lpoco-watch-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let f = d.join("notify");
        std::fs::write(
            &f,
            format!("server: http://127.0.0.1:{port}\ntopic: health\nreply_topic: reply\n{tail}"),
        )
        .unwrap();
        std::fs::set_permissions(&f, std::fs::Permissions::from_mode(0o600)).unwrap();
        f
    }
}

#[cfg(test)]
mod tests {
    use super::stand_in::{file, serve};
    use super::*;

    #[test]
    fn a_title_is_one_line_whatever_the_step_says() {
        assert_eq!(line("a\r\nX-Injected: 1\tb"), "a  X-Injected: 1 b");
    }

    #[test]
    fn a_message_is_told_with_its_title_and_the_token_never_in_the_arguments() {
        let (port, seen) = serve();
        let t = Tell::read(&file("publish", port, "token: tk_secret\n")).unwrap();
        t.publish(
            "xiaomi-surya: unhealthy",
            "r: UNHEALTHY: 1 failing - wifi/x",
        )
        .unwrap();
        let s = seen.lock().unwrap();
        assert_eq!(s.len(), 1);
        assert_eq!(s[0].0, "/health");
        assert!(
            s[0].1.contains("Title: xiaomi-surya: unhealthy"),
            "{}",
            s[0].1
        );
        assert!(s[0].1.contains("Bearer tk_secret"), "{}", s[0].1);
        assert_eq!(s[0].2, "r: UNHEALTHY: 1 failing - wifi/x");
    }

    #[test]
    fn the_token_is_on_curls_standard_input_never_in_its_arguments() {
        let f = file("argv", 1, "token: tk_secret\n");
        let shim = f.with_file_name("curl");
        let argv = f.with_file_name("argv");
        std::fs::write(
            &shim,
            format!(
                "#!/bin/sh\necho \"$@\" > {}\ncat > /dev/null\n",
                argv.display()
            ),
        )
        .unwrap();
        std::fs::set_permissions(&shim, std::fs::Permissions::from_mode(0o755)).unwrap();
        let mut t = Tell::read(&f).unwrap();
        t.curl = shim;
        // another test's fork may hold the shim's write end for a moment: exec says "Text file busy" then
        let mut told = t.publish("t", "b");
        for _ in 0..50 {
            if !told
                .as_ref()
                .err()
                .is_some_and(|e| e.contains("Text file busy"))
            {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
            told = t.publish("t", "b");
        }
        told.unwrap();
        let said = std::fs::read_to_string(argv).unwrap();
        assert!(!said.contains("tk_secret"), "{said}");
    }

    #[test]
    fn a_file_others_can_read_or_one_that_is_missing_is_said() {
        let f = file("open", 1, "");
        std::fs::set_permissions(&f, std::fs::Permissions::from_mode(0o644)).unwrap();
        assert!(Tell::read(&f).err().unwrap().contains("mode 600"));
        assert!(Tell::read(Path::new("/nonexistent/notify"))
            .err()
            .unwrap()
            .contains("no notify file"));
    }

    #[test]
    fn a_file_without_a_reply_topic_tells_but_does_not_ask() {
        let f = file("noreply", 1, "");
        let text = std::fs::read_to_string(&f)
            .unwrap()
            .replace("reply_topic: reply\n", "");
        std::fs::write(&f, text).unwrap();
        assert!(Tell::read(&f).is_ok());
        assert!(Notify::read(&f).err().unwrap().contains("no reply_topic"));
    }
}
