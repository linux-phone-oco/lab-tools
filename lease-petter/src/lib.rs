//! The rule of the lease's watchdog petter, shared by every phone (linux-phone-oco/docs item lease-petter-shared;
//! moved from google-walleye-lab's tools/walleye-petter at b9c3b999, its item walleye-ram-boot-held-by-a-host-lease):
//! a RAM boot lives its window, then for as long as the host keeps a lease ahead, and never past the hard limit,
//! where its line has one.
//! With no watchdog held the lease is not read and the window ends the boot: walleye-petter read it then.
//!
//! The lease is one line holding a deadline: whole seconds of the phone's own uptime (CLOCK_BOOTTIME, the first
//! field of /proc/uptime). The host renews it with one write over the shell it already has. A deadline further
//! ahead than `lease_ahead_s` is refused, so a host that goes quiet is followed by the fall back within
//! `lease_ahead_s` and one beat of its last write, whatever it wrote. The hard limit and the window's end are
//! met within one beat too.

pub mod cli;
pub mod klog;
pub mod pair;
pub mod phone;
pub mod watchdog;
pub mod way_back;

/// Where the fall back sends the phone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FallBack {
    /// a plain restart: the bootloader starts what it starts
    Restart,
    /// the word `bootloader` by reboot(2) RESTART2: the phone stops in its bootloader
    Bootloader,
}

impl FallBack {
    /// The word of the invocation: `restart` or `bootloader`.
    pub fn of(word: &str) -> Result<FallBack, String> {
        match word.trim() {
            "restart" => Ok(FallBack::Restart),
            "bootloader" => Ok(FallBack::Bootloader),
            other => Err(format!(
                "--fall-back is restart or bootloader, not {other:?}"
            )),
        }
    }
}

/// The hard limit of the invocation: seconds of uptime, or `none` - a boot that runs for as long as the lease does.
pub fn hard_limit(word: &str) -> Result<Option<u64>, String> {
    // trimmed, as the number was read while argenv read it: a variable with its line end is no new refusal
    match word.trim() {
        "none" => Ok(None),
        seconds => seconds
            .parse()
            .map(Some)
            .map_err(|_| format!("--hard-limit is seconds or none, not {seconds:?}")),
    }
}

/// The furthest a lease may lie ahead in a boot with no hard limit: one write must not hold it for good.
const LONGEST_AHEAD_S: u64 = 3600;

/// The three bounds of a boot, in seconds of uptime. Made only by [`Limits::new`], which refuses a set that
/// could not fall back.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    window_s: u64,
    /// none: the boot lives as long as its lease
    hard_s: Option<u64>,
    lease_ahead_s: u64,
}

impl Limits {
    /// The window: the uptime the boot is held with no lease.
    pub fn window_s(&self) -> u64 {
        self.window_s
    }

    /// The hard limit: the uptime no lease holds the boot past; none where the boot has no end of its own.
    pub fn hard_s(&self) -> Option<u64> {
        self.hard_s
    }

    /// The furthest ahead a lease's deadline may lie.
    pub fn lease_ahead_s(&self) -> u64 {
        self.lease_ahead_s
    }

    /// `window_s`: the boot is held this long with no lease (the image's `self_reboot_window`). `hard_s`: no
    /// lease holds it past this. `lease_ahead_s`: the furthest a lease's deadline may lie ahead.
    pub fn new(window_s: u64, hard_s: Option<u64>, lease_ahead_s: u64) -> Result<Limits, String> {
        if window_s == 0 || lease_ahead_s == 0 {
            return Err("the window and the lease's reach must be at least 1 second".into());
        }
        match hard_s {
            Some(hard_s) if lease_ahead_s >= hard_s => {
                return Err(format!(
                    "the lease's reach ({lease_ahead_s} s) must be short of the hard limit ({hard_s} s)"
                ));
            }
            Some(hard_s) if hard_s <= window_s => {
                return Err(format!(
                    "the hard limit ({hard_s} s) must be past the window ({window_s} s)"
                ));
            }
            None if lease_ahead_s > LONGEST_AHEAD_S => {
                return Err(format!(
                    "with no hard limit the lease's reach ({lease_ahead_s} s) is at most {LONGEST_AHEAD_S} s"
                ));
            }
            _ => {}
        }
        Ok(Limits {
            window_s,
            hard_s,
            lease_ahead_s,
        })
    }
}

/// Why a written lease was not taken.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refused {
    /// not one whole number of seconds
    NotADeadline(String),
    /// already passed when read
    Passed { deadline: u64 },
    /// further ahead than the lease may reach
    TooFar { deadline: u64, furthest: u64 },
}

impl std::fmt::Display for Refused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Refused::NotADeadline(text) => {
                write!(f, "{text:?} is not a deadline in whole seconds of uptime")
            }
            Refused::Passed { deadline } => write!(f, "deadline {deadline} s has passed"),
            Refused::TooFar { deadline, furthest } => write!(
                f,
                "deadline {deadline} s is further ahead than a lease may reach ({furthest} s now)"
            ),
        }
    }
}

/// The deadline a lease's text gives at `now_s`, or why it is refused.
pub fn deadline_of(text: &str, now_s: u64, limits: Limits) -> Result<u64, Refused> {
    let text = text.trim();
    let deadline: u64 = text
        .parse()
        .map_err(|_| Refused::NotADeadline(text.to_string()))?;
    let furthest = now_s.saturating_add(limits.lease_ahead_s);
    if deadline <= now_s {
        Err(Refused::Passed { deadline })
    } else if deadline > furthest {
        Err(Refused::TooFar { deadline, furthest })
    } else {
        Ok(deadline)
    }
}

/// One place the lease is written (the ramdisk's file, the root's), as the petter reads it beat after beat. A
/// text that was refused is never weighed again: a deadline written too far ahead does not become a lease by
/// waiting, so the reach holds from the host's last write, whatever it wrote.
#[derive(Debug, Default)]
pub struct Written {
    refused: Option<String>,
}

impl Written {
    /// The deadline the file gives now: none when it is unreadable, empty (half-written) or the text already
    /// refused; the refusal the first time a text is refused, but for a passed deadline, which is only the
    /// last lease still lying there.
    pub fn read(
        &mut self,
        text: Option<&str>,
        now_s: u64,
        limits: Limits,
    ) -> Result<Option<u64>, Refused> {
        let Some(text) = text.filter(|t| !t.trim().is_empty()) else {
            return Ok(None);
        };
        if self.refused.as_deref() == Some(text) {
            return Ok(None);
        }
        match deadline_of(text, now_s, limits) {
            Ok(deadline) => {
                self.refused = None;
                Ok(Some(deadline))
            }
            Err(refused) => {
                self.refused = Some(text.to_string());
                match refused {
                    Refused::Passed { .. } => Ok(None),
                    told => Err(told),
                }
            }
        }
    }
}

/// The lease as the petter holds it between beats: the furthest deadline it took. A lease is only moved
/// ahead; a host that wants the boot to end sooner runs its way back.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Held(Option<u64>);

impl std::fmt::Display for Held {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self.0 {
            Some(deadline) => write!(f, "held until {deadline} s"),
            None => write!(f, "no lease"),
        }
    }
}

impl Held {
    pub fn extended(self, deadline: Option<u64>) -> Held {
        Held(self.0.max(deadline))
    }
}

/// Whether a watchdog guards the boot. A boot with none has no last way back should the petter die or the kernel
/// stall, so no lease extends it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Guard {
    Held,
    Unguarded,
}

/// Why the petter stops petting and restarts the phone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Why {
    /// the window ended and no lease was ever taken
    NoLease,
    /// the window ended with no watchdog held
    Unguarded,
    /// the last lease's deadline passed with no renewal
    LeaseLapsed { deadline: u64 },
    /// no lease holds a boot past the hard limit
    HardLimit,
    /// the uptime could not be read: a deadman that cannot tell the time does not hold
    NoClock,
    /// the process that restarts the phone should the petting one end has itself ended (pair.rs)
    Unwatched,
}

impl std::fmt::Display for Why {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Why::NoLease => write!(f, "the window ended and no lease was taken"),
            Why::Unguarded => write!(
                f,
                "the window ended with no watchdog held: {}",
                klog::LEASE_NOT_READ
            ),
            Why::LeaseLapsed { deadline } => {
                write!(f, "the lease lapsed at {deadline} s with no renewal")
            }
            Why::HardLimit => write!(f, "the hard limit"),
            Why::NoClock => write!(f, "the uptime cannot be read"),
            Why::Unwatched => write!(f, "the process that waits for this one has ended"),
        }
    }
}

/// What one beat does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Beat {
    Pet,
    FallBack(Why),
}

/// The rule, asked before every pet: inside the window, pet; past it, pet only while a watchdog is held and the
/// held lease is ahead; at the hard limit or with no clock, never.
pub fn beat(now_s: Option<u64>, held: Held, guard: Guard, limits: Limits) -> Beat {
    let Some(now_s) = now_s else {
        return Beat::FallBack(Why::NoClock);
    };
    if limits.hard_s.is_some_and(|hard_s| now_s >= hard_s) {
        return Beat::FallBack(Why::HardLimit);
    }
    if now_s < limits.window_s {
        return Beat::Pet;
    }
    if guard == Guard::Unguarded {
        return Beat::FallBack(Why::Unguarded);
    }
    match held.0 {
        None => Beat::FallBack(Why::NoLease),
        Some(deadline) if deadline > now_s => Beat::Pet,
        Some(deadline) => Beat::FallBack(Why::LeaseLapsed { deadline }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One lab's values: the window every composed image declares (device.toml self_reboot_window = 180), an
    /// hour's hard limit and a lease that reaches 60 s.
    fn limits() -> Limits {
        Limits::new(180, Some(3600), 60).unwrap()
    }

    /// A default boot: no hard limit, and its lease still ends it.
    #[test]
    fn with_no_hard_limit_a_boot_lives_exactly_as_long_as_its_lease() {
        let endless = Limits::new(300, None, 660).unwrap();
        let far = 100 * 24 * 3600;
        let held = Held::default().extended(Some(far + 600));
        assert_eq!(beat(Some(far), held, Guard::Held, endless), Beat::Pet);
        assert_eq!(
            beat(Some(far + 600), held, Guard::Held, endless),
            Beat::FallBack(Why::LeaseLapsed {
                deadline: far + 600
            })
        );
        // one write cannot hold it for good
        assert!(Limits::new(300, None, 3601).is_err());
        assert!(deadline_of(&(far + 661).to_string(), far, endless).is_err());
    }

    fn held(text: &str, now_s: u64) -> Held {
        Held::default().extended(
            Written::default()
                .read(Some(text), now_s, limits())
                .unwrap(),
        )
    }

    fn at(now_s: u64, held: Held) -> Beat {
        beat(Some(now_s), held, Guard::Held, limits())
    }

    /// Unguarded, the lease is not weighed: a lease renewed every second, ahead at the window's end, does not hold
    /// the boot past it.
    #[test]
    fn unguarded_a_renewed_lease_does_not_hold_the_boot_past_the_window() {
        let mut file = Written::default();
        let mut h = Held::default();
        for now_s in 1..=180 {
            let text = (now_s + 60).to_string();
            h = h.extended(file.read(Some(&text), now_s, limits()).unwrap());
            let said = beat(Some(now_s), h, Guard::Unguarded, limits());
            if now_s < 180 {
                assert_eq!(said, Beat::Pet, "at {now_s} s");
            } else {
                assert_eq!(said, Beat::FallBack(Why::Unguarded));
            }
        }
        assert_eq!(at(180, h), Beat::Pet, "the same lease holds a guarded boot");
        assert!(Why::Unguarded.to_string().contains(klog::LEASE_NOT_READ));
    }

    #[test]
    fn limits_that_could_not_fall_back_are_refused() {
        assert!(Limits::new(180, Some(180), 60).is_err());
        assert!(Limits::new(0, Some(3600), 60).is_err());
        assert!(Limits::new(180, Some(3600), 0).is_err());
        assert!(Limits::new(180, Some(3600), 3600).is_err());
    }

    #[test]
    fn with_no_lease_the_boot_lives_its_window_and_no_longer() {
        assert_eq!(at(179, Held::default()), Beat::Pet);
        assert_eq!(at(180, Held::default()), Beat::FallBack(Why::NoLease));
    }

    #[test]
    fn a_lease_ahead_holds_the_boot_past_the_window() {
        assert_eq!(at(400, held("450\n", 400)), Beat::Pet);
    }

    #[test]
    fn a_quiet_host_is_followed_by_the_fall_back_when_the_deadline_passes() {
        let h = held("450", 400);
        assert_eq!(at(449, h), Beat::Pet);
        assert_eq!(
            at(450, h),
            Beat::FallBack(Why::LeaseLapsed { deadline: 450 })
        );
    }

    #[test]
    fn a_lease_that_lapses_inside_the_window_does_not_cut_the_window() {
        assert_eq!(at(100, held("60", 20)), Beat::Pet);
        assert_eq!(
            at(180, held("60", 20)),
            Beat::FallBack(Why::LeaseLapsed { deadline: 60 })
        );
    }

    #[test]
    fn no_lease_holds_a_boot_past_the_hard_limit() {
        assert_eq!(at(3600, held("3650", 3599)), Beat::FallBack(Why::HardLimit));
    }

    #[test]
    fn a_petter_with_no_clock_falls_back() {
        assert_eq!(
            beat(None, held("450", 400), Guard::Held, limits()),
            Beat::FallBack(Why::NoClock)
        );
    }

    #[test]
    fn a_deadline_further_than_the_lease_reaches_is_refused_once() {
        let mut file = Written::default();
        assert_eq!(
            file.read(Some("999999"), 410, limits()),
            Err(Refused::TooFar {
                deadline: 999999,
                furthest: 470
            })
        );
        assert_eq!(file.read(Some("999999"), 412, limits()), Ok(None));
    }

    /// The host wrote 289 at 229 (taken), then 300 at 230 (too far: 290 is the furthest) and went quiet. At 240
    /// the same text would be in reach; weighed again it would hold the boot 70 s past the last write.
    #[test]
    fn a_refused_deadline_does_not_become_a_lease_by_waiting() {
        let mut file = Written::default();
        let h = Held::default().extended(file.read(Some("289"), 229, limits()).unwrap());
        assert!(file.read(Some("300"), 230, limits()).is_err());
        let h = h.extended(file.read(Some("300"), 240, limits()).unwrap());
        assert_eq!(
            at(289, h),
            Beat::FallBack(Why::LeaseLapsed { deadline: 289 })
        );
    }

    #[test]
    fn a_half_written_or_unreadable_lease_keeps_the_one_held() {
        let mut file = Written::default();
        let h = held("450", 400);
        assert_eq!(h.extended(file.read(Some(""), 410, limits()).unwrap()), h);
        assert_eq!(h.extended(file.read(None, 410, limits()).unwrap()), h);
        assert_eq!(
            file.read(Some("soon"), 410, limits()),
            Err(Refused::NotADeadline("soon".into()))
        );
        // "4" read while "450" was being written is a passed deadline, said to no one; the whole text is then taken
        assert_eq!(file.read(Some("4"), 410, limits()), Ok(None));
        assert_eq!(file.read(Some("450"), 410, limits()), Ok(Some(450)));
    }

    #[test]
    fn a_passed_deadline_is_refused() {
        assert_eq!(
            deadline_of("400", 400, limits()),
            Err(Refused::Passed { deadline: 400 })
        );
        assert_eq!(deadline_of(" 460\n", 400, limits()), Ok(460));
    }

    #[test]
    fn a_renewal_moves_the_deadline_ahead_and_never_back() {
        let h = held("450", 400).extended(Some(500));
        assert_eq!(at(460, h), Beat::Pet);
        assert_eq!(h.extended(Some(470)), h);
    }

    #[test]
    fn the_furthest_reach_does_not_wrap() {
        assert_eq!(
            deadline_of("5", u64::MAX - 1, limits()),
            Err(Refused::Passed { deadline: 5 })
        );
    }
}
