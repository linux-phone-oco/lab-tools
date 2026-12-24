//! lpoco-lease-petter: the ramdisk's deadman. It reads its line, opens the way back and splits in two (pair.rs):
//! one process waits, the other pets. Every beat that one does: enter the root once it is mounted, take the
//! watchdog if it is not held yet, read the lease only if one is held, and by the rule (lib.rs) pet or restart the
//! phone. It ends only by the restart.

use argenv_resolve::InputResolveExt;
use lpoco_lease_petter::cli::{self, Contract as C, Line};

use lpoco_lease_petter::pair::{self, Side, Waiter};
use lpoco_lease_petter::phone::{LeaseFiles, Phone, Standing};
use lpoco_lease_petter::way_back::WayBack;
use lpoco_lease_petter::{beat, klog, watchdog, Beat, Guard, Held, Limits, Why, Written};

fn main() {
    let r = C::parse_and_lint(argenv_resolve::OnProblems::FailOnError);
    if C::HELP.get_from(&r).unwrap_or(false) {
        print!("{}", cli::usage());
        return;
    }
    if C::VERSION.get_from(&r).unwrap_or(false) {
        println!("lpoco-lease-petter {}", env!("CARGO_PKG_VERSION"));
        return;
    }
    let line = Line::of(&r).unwrap_or_else(|why| refuse(&why));
    let way_back = WayBack::open(line.fall_back, klog::KERNEL_LOG.as_ref());
    match pair::split(&way_back) {
        Side::Waits(petter) => petter.wait_then_restart(&way_back),
        Side::Pets(waiter) => pet(line, way_back, waiter),
    }
}

/// The petting process: beat after beat until the end is decided.
fn pet(line: Line, way_back: WayBack, waiter: Waiter) -> ! {
    let limits = line.limits;
    let pause = std::time::Duration::from_secs(line.beat_s);
    let mut standing = match line.root {
        Some(root) => Standing::Ramdisk { root: root.into() },
        None => Standing::Root,
    };
    let mut lease = LeaseFiles::at(line.lease.into());
    let mut phone = Phone::open(
        line.watchdog.into(),
        line.watchdog_driver,
        watchdog::SYS.into(),
        way_back,
    );
    let mut written = [Written::default(), Written::default()];
    let mut held = Held::default();
    loop {
        standing = entered(standing, &mut phone);
        let guard = phone.guard();
        let texts = match guard {
            Guard::Held => read(&mut lease, &mut phone),
            Guard::Unguarded => Default::default(), // the lease is not read: the window ends the boot
        };
        let now = phone.uptime_s(); // after the read: a deadline written at the reach's end is not a second too far
        held = taken(held, &mut written, &texts, now, limits, &mut phone);
        let said = if waiter.gone() {
            Beat::FallBack(Why::Unwatched)
        } else {
            beat(now, held, guard, limits)
        };
        match said {
            Beat::Pet => phone.pet(),
            Beat::FallBack(why) => {
                phone.say(&format!("falling back at {} s: {why}", now.unwrap_or(0)));
                phone.fall_back();
                // not restarted: the waiting process backstops it, and the watchdog, no longer petted, bites
                std::process::exit(pair::FELL_BACK);
            }
        }
        waiter.pause(pause);
    }
}

/// A petter that cannot start says so and ends 2: the init's line is wrong, and the image's tests read it.
fn refuse(why: &str) -> ! {
    eprintln!("lpoco-lease-petter: {why}\n\n{}", cli::usage());
    std::process::exit(2);
}

fn entered(standing: Standing, phone: &mut Phone) -> Standing {
    let was_outside = matches!(standing, Standing::Ramdisk { .. });
    match standing.entered_once_mounted() {
        Ok(Standing::Root) if was_outside => {
            phone.say(
                "entered the root: the lease's place is there now, and in the ramdisk while it is there",
            );
            Standing::Root
        }
        Ok(standing) => standing,
        Err((standing, e)) => {
            phone.say(&format!(
                "the root is mounted and could not be entered: {e}"
            ));
            standing
        }
    }
}

/// What the lease's places say now; a place that is no file is said once.
fn read(lease: &mut LeaseFiles, phone: &mut Phone) -> [Option<String>; 2] {
    let (texts, not_a_file) = lease.texts();
    if let Some(line) = not_a_file {
        phone.say(&line);
    }
    texts
}

/// Take what the lease's places say now; the first lease and every refusal are said.
fn taken(
    held: Held,
    written: &mut [Written; 2],
    texts: &[Option<String>; 2],
    now: Option<u64>,
    limits: Limits,
    phone: &mut Phone,
) -> Held {
    let Some(now) = now else {
        return held;
    };
    let mut after = held;
    for (place, text) in written.iter_mut().zip(texts) {
        match place.read(text.as_deref(), now, limits) {
            Ok(deadline) => after = after.extended(deadline),
            Err(why) => phone.say(&format!("lease not taken: {why}")),
        }
    }
    if held == Held::default() && after != held {
        phone.say(&format!("lease taken at {now} s: {after}"));
    }
    after
}
