//! lpoco-lease-petter's invocation surface, declared once with argenv. The init's line gives the image's values.

use argenv_resolve::*;

contract! {
    WINDOW: u64 = Input {
        key: "window",
        ty: Type::Uint,
        arg: Some(Arg { value_name: "SECONDS", ..Arg::long("window") }),
        env: Some(Env::new("LEASE_PETTER_WINDOW")),
        summary: "Uptime the boot is held with no lease: the image's self_reboot_window (required).",
        ..Input::EMPTY
    };

    HARD_LIMIT: String = Input {
        key: "hard_limit",
        ty: Type::String,
        arg: Some(Arg { value_name: "SECONDS|none", ..Arg::long("hard-limit") }),
        env: Some(Env::new("LEASE_PETTER_HARD_LIMIT")),
        summary: "Uptime past which no lease holds the boot (required; past the window), or none: a default boot has no end of its own.",
        ..Input::EMPTY
    };

    FALL_BACK: String = Input {
        key: "fall_back",
        ty: Type::String,
        arg: Some(Arg { value_name: "restart|bootloader", ..Arg::long("fall-back") }),
        env: Some(Env::new("LEASE_PETTER_FALL_BACK")),
        summary: "Where the fall back sends the phone: a plain restart (the default), or the bootloader by the word, through reboot(2).",
        ..Input::EMPTY
    };

    LEASE_AHEAD: u64 = Input {
        key: "lease_ahead",
        ty: Type::Uint,
        arg: Some(Arg { value_name: "SECONDS", ..Arg::long("lease-ahead") }),
        env: Some(Env::new("LEASE_PETTER_LEASE_AHEAD")),
        summary: "The furthest ahead a lease's deadline may lie: a quiet host is followed by the fall back within this (required).",
        ..Input::EMPTY
    };

    LEASE: String = Input {
        key: "lease",
        ty: Type::String,
        arg: Some(Arg { value_name: "FILE", ..Arg::long("lease") }),
        env: Some(Env::new("LEASE_PETTER_LEASE")),
        summary: "The lease: one line, a deadline in whole seconds of CLOCK_BOOTTIME uptime, read in the ramdisk and, once entered, in the root (required).",
        ..Input::EMPTY
    };

    ROOT: String = Input {
        key: "root",
        ty: Type::String,
        arg: Some(Arg { value_name: "FOLDER", ..Arg::long("root") }),
        env: Some(Env::new("LEASE_PETTER_ROOT")),
        summary: "Where the install mounts the pushed root (device.toml [install.root] path); entered once mounted. None: the petter stays in the ramdisk.",
        ..Input::EMPTY
    };

    BEAT: u64 = Input {
        key: "beat",
        ty: Type::Uint,
        arg: Some(Arg { value_name: "SECONDS", ..Arg::long("beat") }),
        env: Some(Env::new("LEASE_PETTER_BEAT")),
        default: Some(2),
        summary: "Seconds between pets (default 2, as the inits' loop).",
        ..Input::EMPTY
    };

    WATCHDOG: String = Input {
        key: "watchdog",
        ty: Type::String,
        arg: Some(Arg { value_name: "DEVICE", ..Arg::long("watchdog") }),
        env: Some(Env::new("LEASE_PETTER_WATCHDOG")),
        summary: "The watchdog to pet, the only one opened (required).",
        ..Input::EMPTY
    };

    WATCHDOG_DRIVER: String = Input {
        key: "watchdog_driver",
        ty: Type::String,
        arg: Some(Arg { value_name: "NAME", ..Arg::long("watchdog-driver") }),
        env: Some(Env::new("LEASE_PETTER_WATCHDOG_DRIVER")),
        summary: "The driver sysfs must name for --watchdog, or nothing is opened: the last name of /sys/class/watchdog/watchdogN/device/driver, as qcom_wdt or pm8916-wdt, not the identity text (required).",
        ..Input::EMPTY
    };

    HELP: bool = Input {
        key: "help",
        ty: Type::Bool,
        arg: Some(Arg { short: Some('h'), ..Arg::long("help") }),
        summary: "Print this usage and stop.",
        ..Input::EMPTY
    };

    VERSION: bool = Input {
        key: "version",
        ty: Type::Bool,
        default: Some(false),
        arg: Some(Arg::long("version")),
        summary: "Print the version and stop.",
        ..Input::EMPTY
    };
}

/// The usage `--help` prints, read from the declaration above.
pub fn usage() -> String {
    let mut out = String::from(
        "Usage: lpoco-lease-petter --window SECONDS --hard-limit SECONDS|none --lease-ahead SECONDS --lease FILE --watchdog DEVICE --watchdog-driver NAME [--root FOLDER] [--beat SECONDS] [--fall-back restart|bootloader]\n\nPet the watchdog while the window is open or the lease's deadline is ahead; else, or at the hard limit where the line has one, restart the phone.\nRenew the lease from the host, with N short of --lease-ahead: mkdir -p FOLDER && echo $(( $(cut -d. -f1 /proc/uptime) + N )) > FILE\n(the root's /run is new when its init mounts it, so the folder is made by the write's own command).\n",
    );
    out.push_str(&format!(
        "A watchdog of another driver, one sysfs cannot name (mount /proc, /sys and /dev before the petter starts) or one that is not there is not opened:\nno watchdog guards the boot, {} and the window ends the boot.\nThe kernel log says which, at every change and once a minute: \"{}: DEVICE DRIVER NODE\" or \"{}: WHY ...\".\n\nArguments:\n",
        crate::klog::LEASE_NOT_READ,
        crate::klog::GUARDED,
        crate::klog::UNGUARDED
    ));
    for r in &Contract::records() {
        let sig = r.usage();
        if !sig.is_empty() {
            out.push_str(&format!(
                "  {sig:<24} {}\n",
                r.summary.clone().unwrap_or_default()
            ));
        }
    }
    out
}

/// What one petter line says, its one default (the beat) filled in: the answer the entry acts on, and the one a check of an
/// init's line asks for ([`line`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    pub limits: crate::Limits,
    /// Seconds between pets.
    pub beat_s: u64,
    /// The lease's file, in the ramdisk and in the root.
    pub lease: String,
    /// Where the install mounts the root; none: the petter stays where it started.
    pub root: Option<String>,
    pub watchdog: String,
    /// The driver sysfs must name for it.
    pub watchdog_driver: String,
    /// Where the fall back sends the phone.
    pub fall_back: crate::FallBack,
}

impl Line {
    /// The line of a resolved invocation; one that lacks a required value, or whose bounds could not fall
    /// back, is refused. The entry asks this before it opens anything.
    pub fn of(r: &Resolution) -> Result<Line, String> {
        let window = Contract::WINDOW.get_from(r);
        let hard = Contract::HARD_LIMIT.get_from(r);
        let ahead = Contract::LEASE_AHEAD.get_from(r);
        let lease = Contract::LEASE.get_from(r);
        let watchdog = Contract::WATCHDOG.get_from(r);
        let driver = Contract::WATCHDOG_DRIVER.get_from(r);
        let missing: Vec<&str> = [
            ("--window", window.is_none()),
            ("--hard-limit", hard.is_none()),
            ("--lease-ahead", ahead.is_none()),
            ("--lease", lease.is_none()),
            ("--watchdog", watchdog.is_none()),
            ("--watchdog-driver", driver.is_none()),
        ]
        .into_iter()
        .filter_map(|(flag, gone)| gone.then_some(flag))
        .collect();
        let (Some(window), Some(hard), Some(ahead), Some(lease), Some(watchdog), Some(driver)) =
            (window, hard, ahead, lease, watchdog, driver)
        else {
            return Err(format!("required and not given: {}", missing.join(", ")));
        };
        // the kernel log's GUARDED line is three fields with single spaces between
        if [&watchdog, &driver]
            .iter()
            .any(|value| value.contains(char::is_whitespace))
        {
            return Err("--watchdog and --watchdog-driver take no white space".into());
        }
        let fall_back = match Contract::FALL_BACK.get_from(r) {
            Some(word) => crate::FallBack::of(&word)?,
            None => crate::FallBack::Restart,
        };
        Ok(Line {
            fall_back,
            limits: crate::Limits::new(window, crate::hard_limit(&hard)?, ahead)?,
            beat_s: Contract::BEAT.get_from(r).unwrap_or(2).max(1),
            lease,
            root: Contract::ROOT.get_from(r),
            watchdog,
            watchdog_driver: driver,
        })
    }
}

/// No variable at all: a line read for a check is read by its arguments alone.
struct NoEnv;

impl EnvSource for NoEnv {
    fn get(&self, _: &str) -> Option<String> {
        None
    }
    fn names(&self) -> Vec<String> {
        Vec::new()
    }
}

/// Read the arguments of a petter line as the program itself would (the same declaration), without running it:
/// what an image's check asks of an init's line. An argument the program would refuse is refused here.
pub fn line(args: &[String]) -> Result<Line, String> {
    let records = Contract::records();
    let r = Invocation { args, env: &NoEnv }.resolve(&records);
    let errors: Vec<String> = lint(&records, &r)
        .iter()
        .filter(|f| f.severity() == Severity::Error)
        .map(ToString::to_string)
        .collect();
    if !errors.is_empty() {
        return Err(errors.join("; "));
    }
    Line::of(&r)
}
