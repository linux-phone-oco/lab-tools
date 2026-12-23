//! The author reached about the phone's health: one message to his ntfy topic when it changes (decision
//! 2026-11-28-ask-author-through-ntfy-by-curl). The server, topic and optional access token are in the one
//! mode-600 file lpoco-attended also reads (`key: value` lines: server, topic, token; reply_topic is its own),
//! never in a repository. The call is curl's, its whole config - the token too - on curl's standard input,
//! never in its arguments.

use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::{Command, Stdio};

/// Where the author is reached.
pub struct Notify {
    server: String,
    topic: String,
    token: Option<String>,
    /// The program that calls the server: curl (a test names a shim that records its arguments).
    curl: std::path::PathBuf,
}

impl Notify {
    /// The notify file, or why there is none to use: the watch says it once and keeps its journal.
    pub fn read(path: &Path) -> Result<Notify, String> {
        let meta =
            std::fs::metadata(path).map_err(|_| format!("no notify file at {}", path.display()))?;
        if meta.permissions().mode() & 0o077 != 0 {
            return Err(format!(
                "{} is readable by others (it holds a token): chmod it to mode 600",
                path.display()
            ));
        }
        let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let get = |key: &str| {
            text.lines()
                .find_map(|l| l.strip_prefix(key)?.strip_prefix(':'))
                .map(|v| v.trim().to_string())
                .filter(|v| !v.is_empty())
        };
        let need = |key: &str| get(key).ok_or(format!("{} has no {key}", path.display()));
        Ok(Notify {
            server: need("server")?.trim_end_matches('/').to_string(),
            topic: need("topic")?,
            token: get("token"),
            curl: "curl".into(),
        })
    }

    /// Publish one message: a one-line title and a body.
    pub fn publish(&self, title: &str, body: &str) -> Result<(), String> {
        let auth = self
            .token
            .as_ref()
            .map(|t| format!("header = \"Authorization: Bearer {}\"\n", quote(t)))
            .unwrap_or_default();
        let cfg = format!(
            "header = \"Title: {}\"\ndata-raw = \"{}\"\nurl = \"{}/{}\"\n{auth}",
            quote(&line(title)),
            quote(body),
            self.server,
            self.topic
        );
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
            .stdout(Stdio::null())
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
            Ok(())
        } else {
            Err(format!(
                "curl: {}",
                String::from_utf8_lossy(&o.stderr).trim()
            ))
        }
    }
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

#[cfg(test)]
pub mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Read};
    use std::net::TcpListener;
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

    #[test]
    fn a_message_is_published_with_its_title_and_the_token_never_in_the_arguments() {
        let (port, seen) = serve();
        let n = Notify::read(&file("publish", port, "token: tk_secret\n")).unwrap();
        n.publish(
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

    /// Publishes through a shim this test has just written. Another test's thread may fork a child at that moment,
    /// and until that child execs it holds a copy of the descriptor the shim was written through: the kernel then
    /// refuses to run the shim, ETXTBSY (execve(2): "was open for writing by one or more processes"). That passes
    /// within the other child's fork-to-exec, so the publish is tried again for up to 5 s; any other error fails.
    fn published_once_the_shim_can_be_run(n: &Notify) {
        let busy = std::io::Error::from_raw_os_error(26).to_string(); // ETXTBSY, errno(3)
        for _ in 0..500 {
            match n.publish("t", "b") {
                Err(e) if e.contains(&busy) => {
                    std::thread::sleep(std::time::Duration::from_millis(10))
                }
                other => return other.unwrap(),
            }
        }
        panic!("the shim stayed busy for 5 s");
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
        let mut n = Notify::read(&f).unwrap();
        n.curl = shim;
        published_once_the_shim_can_be_run(&n);
        let said = std::fs::read_to_string(argv).unwrap();
        assert!(!said.contains("tk_secret"), "{said}");
    }

    /// The cause of a run of these tests that failed with "curl: Text file busy" (twice on 2026-12-23, docs item
    /// devlab-notify-test-text-file-busy), made on purpose: while anything holds the shim open for writing, running
    /// it is refused; once that is closed, the publish that was tried again goes through.
    #[test]
    fn a_shim_still_open_for_writing_is_waited_for_not_failed_on() {
        let f = file("busy", 1, "");
        let shim = f.with_file_name("curl");
        std::fs::write(&shim, "#!/bin/sh\ncat > /dev/null\n").unwrap();
        std::fs::set_permissions(&shim, std::fs::Permissions::from_mode(0o755)).unwrap();
        let held = std::fs::OpenOptions::new().write(true).open(&shim).unwrap();
        let mut n = Notify::read(&f).unwrap();
        n.curl = shim;
        let refused = n.publish("t", "b").unwrap_err();
        assert!(refused.contains("Text file busy"), "{refused}");
        let closes = std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(200));
            drop(held);
        });
        published_once_the_shim_can_be_run(&n);
        closes.join().unwrap();
    }

    #[test]
    fn a_file_others_can_read_or_one_that_is_missing_is_said() {
        let f = file("open", 1, "");
        std::fs::set_permissions(&f, std::fs::Permissions::from_mode(0o644)).unwrap();
        assert!(Notify::read(&f).err().unwrap().contains("mode 600"));
        assert!(Notify::read(Path::new("/nonexistent/notify"))
            .err()
            .unwrap()
            .contains("no notify file"));
    }
}
