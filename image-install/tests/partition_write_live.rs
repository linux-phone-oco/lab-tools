//! A write over the real device's own shell and sockets (`device::Live`), the far end served by the stand-in of
//! tests/common/disk.rs. What only the real shell and a real send can get wrong: a late answer read as the next
//! command's, and a send given up or waited for. The late answer is an independent review's reproduction of
//! ab0ec438 (a look at the receiver's status stalled once 6.4 s under write load; the run then read the old status
//! as the count of bytes, said nothing was written and sent the restart).

mod common;

use common::disk::Stand;
use common::write::{boot_image, root_image, Lab, MIB, SURYA};
use image_install::device::Live;
use image_install::install::{self, Device, Gone, Part, SendLimits, Shell, WayBack};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// The number of the command a mark line ends: the first word after its format.
fn numbered(mark_line: &str) -> String {
    mark_line
        .split("\\n' ")
        .nth(1)
        .and_then(|rest| rest.split_whitespace().next())
        .unwrap_or_else(|| panic!("no number in {mark_line}"))
        .to_string()
}

/// The real device, its image already running: only `fastboot boot` is not sent.
struct Booted(Box<dyn Device + Send>);

impl Device for Booted {
    fn boot(&mut self, _file: &str) -> Result<(), String> {
        Ok(())
    }
    fn connect(&mut self, wait_s: u32) -> Result<(), String> {
        self.0.connect(wait_s)
    }
    fn shell(&mut self, command: &str, wait_s: u32) -> Result<Shell, String> {
        self.0.shell(command, wait_s)
    }
    fn send(&mut self, port: u16, file: &str, wait_s: u32) -> Result<u64, String> {
        self.0.send(port, file, wait_s)
    }
    fn send_part(
        &mut self,
        port: u16,
        file: &str,
        part: Part,
        limits: SendLimits,
        gone: Gone,
    ) -> Result<u64, String> {
        self.0.send_part(port, file, part, limits, gone)
    }
    fn shell_unless(&mut self, command: &str, wait_s: u32, gone: Gone) -> Result<Shell, String> {
        self.0.shell_unless(command, wait_s, gone)
    }
    fn lost(&self) -> bool {
        self.0.lost()
    }
    fn way_back(&mut self, _back: &WayBack) -> Result<(), String> {
        panic!("a way back was sent")
    }
    fn back_on(&mut self, argv: &[String], wait_s: u32) -> Result<(), String> {
        self.0.back_on(argv, wait_s)
    }
    fn second(&mut self) -> Result<Box<dyn Device + Send>, String> {
        Ok(Box::new(Booted(self.0.second()?)))
    }
}

/// The stand-in's shell and receiver on this host's sockets. The `stall`th look at the receiver's status is
/// answered only after 16 s, longer than a look is waited for. At the `dies`th look the device is gone: that
/// connection ends and every other with its next line, as when the machine behind them is killed. Every look at
/// the count of bytes is answered `count_late`.
fn served(
    stand: Arc<Mutex<Stand>>,
    stall: usize,
    dies: Option<usize>,
    count_late: Option<Duration>,
) -> (u16, u16) {
    let shell = TcpListener::bind("127.0.0.1:0").unwrap();
    let image = TcpListener::bind("127.0.0.1:0").unwrap();
    let ports = (
        shell.local_addr().unwrap().port(),
        image.local_addr().unwrap().port(),
    );
    let looks = Arc::new(Mutex::new(0));
    let dead = Arc::new(AtomicBool::new(false));
    let of = stand.clone();
    std::thread::spawn(move || {
        for connection in image.incoming() {
            let mut bytes = Vec::new();
            connection.unwrap().read_to_end(&mut bytes).unwrap();
            of.lock().unwrap().take(bytes);
        }
    });
    std::thread::spawn(move || {
        for connection in shell.incoming() {
            let (stand, looks, dead) = (stand.clone(), looks.clone(), dead.clone());
            std::thread::spawn(move || {
                let mut out = connection.unwrap();
                let mut lines = BufReader::new(out.try_clone().unwrap()).lines();
                while let (Some(Ok(command)), Some(Ok(mark))) = (lines.next(), lines.next()) {
                    // a device takes a moment over each line: a late answer and the next line's arrive apart
                    std::thread::sleep(Duration::from_millis(100));
                    let answer = stand.lock().unwrap().shell(&command, 0).expect("answers");
                    if command.ends_with(".status") && command.starts_with("cat ") {
                        let mut looks = looks.lock().unwrap();
                        *looks += 1;
                        if *looks == stall {
                            std::thread::sleep(Duration::from_secs(16));
                        }
                        if Some(*looks) == dies {
                            dead.store(true, Ordering::SeqCst);
                        }
                    }
                    if command.ends_with(".count") && command.starts_with("cat ") {
                        if let Some(late) = count_late {
                            std::thread::sleep(late);
                        }
                    }
                    if dead.load(Ordering::SeqCst) {
                        break;
                    }

                    let said = format!(
                        "{}\r\n__OSFACT {} {}\r\n",
                        answer.shown(),
                        numbered(&mark),
                        answer.status
                    );
                    if out.write_all(said.as_bytes()).is_err() {
                        break;
                    }
                }
            });
        }
    });
    ports
}

#[test]
fn a_late_answer_over_the_real_shell_is_not_read_as_the_next_commands() {
    let boot = boot_image(0x5eed_0002, MIB + 5);
    let mut stand = Stand::surya();
    // the look for room, then a look near the lease's hard limit: a run that wrongly holds the device ends
    stand.uptimes = vec![100, 4400];
    let stand = Arc::new(Mutex::new(stand));
    // the second look at the status is the one after what follows the first MiB was streamed to the partition
    let (shell, port) = served(stand.clone(), 2, None, None);
    let lab = Lab::new("late-answer");
    let declaration = format!("{SURYA}{}", lab.table(port))
        .replace("address = \"172.16.44.1\"", "address = \"127.0.0.1\"")
        .replacen(
            "shell_port = 23\nwait = 60",
            &format!("shell_port = {shell}\nwait = 10"),
            1,
        );
    lab.declare(&declaration);
    lab.images(&root_image(1, 2 * MIB, "debian"), &boot);
    let plan = install::read(&lab.write_plan()).expect("the plan reads");
    let live = Live::new("none".into(), plan.install.connection.clone());
    let mut device = Booted(Box::new(live));
    let mut told = Vec::new();
    install::run_partition(&plan, "boot", &mut device, &mut |l| {
        told.push(l.to_string())
    })
    .unwrap_or_else(|e| panic!("{e}\n{told:?}\n{}", stand.lock().unwrap().said()));
    let mut stand = stand.lock().unwrap();
    assert_eq!(stand.disk("boot").read(0, boot.len() as u64), boot);
}

/// surya's harness found the run sitting out `wait` for a phone that had left (its `send_wait` 300 s): a device
/// whose connections end while the run waits on the receiver is said so at once, by name.
#[test]
fn a_phone_whose_connections_end_is_said_at_once_not_after_the_waits() {
    let stand = Arc::new(Mutex::new(Stand::surya()));
    // the second look at the status is the one after what follows the first MiB was streamed
    let (shell, port) = served(stand.clone(), 0, Some(2), None);
    let lab = Lab::new("left");
    let declaration = format!("{SURYA}{}", lab.table(port))
        .replace("address = \"172.16.44.1\"", "address = \"127.0.0.1\"")
        .replacen(
            "shell_port = 23\nwait = 60",
            &format!("shell_port = {shell}\nwait = 10"),
            1,
        )
        // a lease that is given up soon once nothing takes it
        .replace(
            "reach = 115\nperiod = 10\nhard_limit = 4500",
            "reach = 13\nperiod = 1\nhard_limit = 4500",
        );
    lab.declare(&declaration);
    lab.images(&root_image(1, 2 * MIB, "debian"), &boot_image(2, MIB + 5));
    let plan = install::read(&lab.write_plan()).expect("the plan reads");
    let live = Live::new("none".into(), plan.install.connection.clone());
    let began = Instant::now();
    let e = install::run_partition(&plan, "boot", &mut Booted(Box::new(live)), &mut |_| {})
        .expect_err("gone");
    assert!(
        began.elapsed() < Duration::from_secs(90),
        "{:?}: {e}",
        began.elapsed()
    );
    for word in [
        "the phone stopped answering",
        "into the send of boot",
        "its shell's connection ended",
        "boot is not proven: it holds no image or part of one",
    ] {
        assert!(e.contains(word), "no `{word}` in: {e}");
    }
}

/// surya's harness: every answer for the count of bytes 5.5 s late (a device busy flushing) ended a good write as
/// "short write: an unknown number of bytes arrived", with boot left without its first block.
#[test]
fn a_count_of_bytes_answered_late_fails_no_good_write() {
    let boot = boot_image(0x5eed_0002, MIB + 5);
    let stand = Arc::new(Mutex::new(Stand::surya()));
    let (shell, port) = served(stand.clone(), 0, None, Some(Duration::from_millis(5500)));
    let lab = Lab::new("late-count");
    let declaration = format!("{SURYA}{}", lab.table(port))
        .replace("address = \"172.16.44.1\"", "address = \"127.0.0.1\"")
        .replacen(
            "shell_port = 23\nwait = 60",
            &format!("shell_port = {shell}\nwait = 10"),
            1,
        );
    lab.declare(&declaration);
    lab.images(&root_image(1, 2 * MIB, "debian"), &boot);
    let plan = install::read(&lab.write_plan()).expect("the plan reads");
    let live = Live::new("none".into(), plan.install.connection.clone());
    install::run_partition(&plan, "boot", &mut Booted(Box::new(live)), &mut |_| {})
        .unwrap_or_else(|e| panic!("{e}\n{}", stand.lock().unwrap().said()));
    let mut stand = stand.lock().unwrap();
    assert_eq!(stand.disk("boot").read(0, boot.len() as u64), boot);
}

/// A send that would stand for a minute is given up as soon as the device is said to be gone.
#[test]
fn a_send_is_given_up_once_the_device_is_gone() {
    let never_reads = |connection: std::net::TcpStream| {
        std::thread::sleep(Duration::from_secs(20));
        drop(connection);
    };
    let began = Instant::now();
    let gone = move || (began.elapsed() > Duration::from_secs(2)).then(|| "it left".to_string());
    let e = send_to("left", 64 * MIB as u64, never_reads, limits(60, 120), gone).expect_err("left");
    assert!(e.contains("was given up: it left"), "{e}");
    assert!(
        began.elapsed() < Duration::from_secs(15),
        "{:?}",
        began.elapsed()
    );
}

/// A command given up ends its session: the next one is told on another, never typed into a shell that may still be
/// stuck in the last line (an independent review saw two given-up commands go down one connection).
#[test]
fn a_command_given_up_ends_its_session_and_the_next_is_told_on_another() {
    let shell = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = shell.local_addr().unwrap().port();
    let (told, heard) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let session = || {
            let (out, _) = shell.accept().unwrap();
            let mut lines = BufReader::new(out.try_clone().unwrap()).lines();
            let command = lines.next().unwrap().unwrap();
            let number = numbered(&lines.next().unwrap().unwrap());
            (out, lines, command, number)
        };
        // the first is never answered
        let (_first, mut rest, ..) = session();
        let (mut second, _, command, number) = session();
        second
            .write_all(format!("9\r\n__OSFACT {number} 0\r\n").as_bytes())
            .unwrap();
        // what else the first session was told: nothing, and it was ended
        told.send((command, rest.next().map(Result::unwrap)))
            .unwrap();
        std::thread::sleep(Duration::from_secs(2));
    });
    let mut device = Live::new(
        "none".into(),
        Some(install::Connection {
            address: "127.0.0.1".into(),
            shell_port: port,
            wait: 5,
            started_slot: None,
        }),
    );
    device.connect(5).unwrap();
    assert!(device.shell("cat status", 1).is_err(), "given up");
    let said = device.shell("cat count", 5).expect("answered");
    assert_eq!((said.status, said.shown().trim()), (0, "9"));
    let (second, more_on_the_first) = heard
        .recv_timeout(Duration::from_secs(5))
        .expect("the server's word");
    assert_eq!(second, "cat count");
    assert_eq!(more_on_the_first, None);
}

/// A port that takes a connection and then does `take` with it, and a sparse file of `length` bytes to send.
fn send_to(
    name: &str,
    length: u64,
    take: impl FnOnce(std::net::TcpStream) + Send + 'static,
    limits: SendLimits,
    mut gone: impl FnMut() -> Option<String>,
) -> Result<u64, String> {
    let image = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = image.local_addr().unwrap().port();
    std::thread::spawn(move || take(image.accept().unwrap().0));
    let file = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("send-{name}"));
    std::fs::File::create(&file)
        .unwrap()
        .set_len(length)
        .unwrap();
    let mut device = Live::new(
        "none".into(),
        Some(install::Connection {
            address: "127.0.0.1".into(),
            shell_port: port,
            wait: 5,
            started_slot: None,
        }),
    );
    let sent = device.send_part(
        port,
        file.to_str().unwrap(),
        Part { offset: 0, length },
        limits,
        &mut gone,
    );
    std::fs::remove_file(&file).unwrap();
    sent
}

fn limits(stall_s: u32, total_s: u32) -> SendLimits {
    SendLimits {
        connect_s: 5,
        stall_s,
        total_s,
    }
}

#[test]
fn a_send_that_stands_still_past_its_declared_limit_is_given_up_and_a_shorter_stop_is_waited_out() {
    let never_reads = |connection: std::net::TcpStream| {
        std::thread::sleep(Duration::from_secs(8));
        drop(connection);
    };
    let e = send_to(
        "stalls",
        64 * MIB as u64,
        never_reads,
        limits(1, 30),
        || None,
    )
    .expect_err("stalls");
    assert!(e.contains("stood still for 1 s"), "{e}");
    // 12 s is past the 10 s the older push waits, and within the 20 s declared here
    let late = |mut connection: std::net::TcpStream| {
        std::thread::sleep(Duration::from_secs(12));
        std::io::copy(&mut connection, &mut std::io::sink()).unwrap();
    };
    let sent = send_to("waited", 64 * MIB as u64, late, limits(20, 60), || None);
    assert_eq!(sent, Ok(64 * MIB as u64));
}

#[test]
fn a_send_that_does_not_end_within_its_declared_time_is_given_up() {
    let slowly = |mut connection: std::net::TcpStream| {
        let mut buffer = vec![0; 64 * 1024];
        while connection.read(&mut buffer).is_ok_and(|n| n > 0) {
            std::thread::sleep(Duration::from_millis(100));
        }
    };
    let e = send_to("slow", 64 * MIB as u64, slowly, limits(10, 2), || None).expect_err("slow");
    assert!(e.contains("did not end within 2 s"), "{e}");
}
