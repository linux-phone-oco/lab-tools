//! The phone's keeper: the one session that owns the phone's flow, taking up its queue (docs: tad q
//! phone-queue) one change at a time. devlab still holds the phone for every change (hold.rs); the lease
//! says which session is the keeper, so that two keepers never run - one taken by a waker that finds the
//! queue with work and no keeper, one started by hand.
//!
//!   devlab keeper take NAME      take the lease (exit 1, saying who holds it, when another keeper is live)
//!   devlab keeper renew NAME     a keeper renews it as it works: one left unrenewed for LAPSE has ended
//!   devlab keeper release NAME   a keeper that ends gives it back: found by its name from any folder, no device.toml needed
//!   devlab keeper status         who holds it, and since when it was renewed; or free
//!
//! The lease is a directory, STATE/keeper.lease (made atomically: two takers cannot both have it),
//! holding the keeper's name; its age is the time since its last renewal.
//!
//! The lab machine's USB is one resource, shared by every phone it keeps: the live lease taken first - of all the
//! phones under devlab's state - has it, and a boot or fastboot step of another phone is refused meanwhile
//! ([`usb_free_for`], held by hold.rs). So two keepers that each hold a lease never block each other. A lease's
//! place in that line is when its `taken` file was written; a lease that lapsed goes to the back.

use crate::device::Device;
use anyhow::{bail, Result};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// A keeper that has not renewed its lease for this long has ended (a session that stopped, or was cut off).
pub const LAPSE: Duration = Duration::from_secs(90 * 60);

/// The file of a lease written when it was taken, and at no renewal of a live one.
const TAKEN: &str = "taken";

fn lease(device: &Device) -> PathBuf {
    device.state_dir().join("keeper.lease")
}

/// When the lease at `dir` was taken; a lease of an older devlab says it by its holder file.
fn taken(dir: &Path) -> Option<SystemTime> {
    [TAKEN, "holder"].iter().find_map(|f| {
        std::fs::metadata(dir.join(f))
            .and_then(|m| m.modified())
            .ok()
    })
}

/// Keeps the place in line of a lease an older devlab took, which wrote no `taken` file: what its holder file says,
/// before a renewal moves that.
fn keep_place(dir: &Path, name: &str) -> Result<()> {
    if dir.join(TAKEN).exists() {
        return Ok(());
    }
    let since = std::fs::metadata(dir.join("holder"))?.modified()?;
    std::fs::write(dir.join(TAKEN), format!("{name}\n"))?;
    std::fs::File::options()
        .write(true)
        .open(dir.join(TAKEN))?
        .set_modified(since)?;
    Ok(())
}

/// The phone whose lease has the lab machine's USB: (codename, keeper, since its last renewal), of the live leases
/// under `root` (one folder per codename) the one taken first; none where no lease is live. `lpoco host follow`
/// holds every lease while it installs, and boots nothing: its leases have no USB.
fn usb_holder(root: &Path, lapse: Duration) -> Option<(String, String, Duration)> {
    std::fs::read_dir(root)
        .ok()?
        .flatten()
        .filter_map(|e| {
            let dir = e.path().join("keeper.lease");
            let (who, age) = holder(&dir)
                .filter(|(who, age)| *age < lapse && who != lpoco_host::follow::LEASE_HOLDER)?;
            let code = e.file_name().to_string_lossy().into_owned();
            Some((taken(&dir)?, code, who, age))
        })
        .min()
        .map(|(_, code, who, age)| (code, who, age))
}

/// The other phone that has the lab machine's USB now, said in words; none where `codename` may use it.
fn usb_taken_from(root: &Path, codename: &str, lapse: Duration) -> Option<String> {
    let (code, who, age) = usb_holder(root, lapse).filter(|(code, ..)| code != codename)?;
    Some(format!(
        "{code} is kept by {who} (renewed {} min ago)",
        age.as_secs() / 60
    ))
}

/// Refused while another phone's lease has the lab machine's USB.
pub fn usb_free_for(device: &Device) -> Result<()> {
    let codename = &device.device.codename;
    if let Some(other) = usb_taken_from(&crate::device::state_root(), codename, LAPSE) {
        bail!(
            "{other}, and both phones share the lab machine's USB: no boot or fastboot step of {codename} until that \
             lease is released or lapses - ask again in a minute (lpoco lab keeper status says it)"
        );
    }
    Ok(())
}

/// Who holds the lease at `dir`, and how long since it was renewed.
fn holder(dir: &Path) -> Option<(String, Duration)> {
    let name = std::fs::read_to_string(dir.join("holder")).ok()?;
    let age = std::fs::metadata(dir.join("holder"))
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| SystemTime::now().duration_since(t).ok())
        .unwrap_or_default();
    Some((name.trim().to_string(), age))
}

fn valid(name: &str) -> Result<()> {
    if name.is_empty()
        || !name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
    {
        bail!("{name:?}: a keeper's name is letters, digits, - _ and . (its session's name)");
    }
    Ok(())
}

pub fn take_at(dir: &Path, name: &str, lapse: Duration) -> Result<String> {
    valid(name)?;
    std::fs::create_dir_all(dir.parent().unwrap_or(Path::new(".")))?;
    for _ in 0..2 {
        if std::fs::create_dir(dir).is_ok() {
            std::fs::write(dir.join(TAKEN), format!("{name}\n"))?;
            std::fs::write(dir.join("holder"), format!("{name}\n"))?;
            return Ok(format!("{name} keeps the phone"));
        }
        match holder(dir) {
            // a lapsed lease of one's own is taken anew below, at the back of the line
            Some((who, age)) if who == name && age < lapse => {
                keep_place(dir, name)?;
                std::fs::write(dir.join("holder"), format!("{name}\n"))?;
                return Ok(format!(
                    "{name} keeps the phone (it held the lease already)"
                ));
            }
            Some((who, age)) if age < lapse => {
                bail!(
                    "{who} keeps the phone (renewed {} min ago) - one keeper at a time",
                    age.as_secs() / 60
                )
            }
            // lapsed, or a lease half made: it is taken away, and taken
            _ => {
                let _ = std::fs::remove_dir_all(dir);
            }
        }
    }
    bail!("the lease could not be taken")
}

pub fn renew_at(dir: &Path, name: &str) -> Result<String> {
    match holder(dir) {
        Some((who, age)) if who == name => {
            if age >= LAPSE {
                std::fs::write(dir.join(TAKEN), format!("{name}\n"))?;
            } else {
                keep_place(dir, name)?;
            }
            std::fs::write(dir.join("holder"), format!("{name}\n"))?;
            Ok(format!("{name} keeps the phone (renewed)"))
        }
        Some((who, _)) => bail!("{who} holds the lease, not {name}"),
        None => bail!("nobody holds the lease: devlab keeper take {name}"),
    }
}

/// What giving back one lease came to.
enum Gave {
    Mine,
    NotMine { who: String, age: Duration },
    Nobody,
}

/// Gives back the lease at `dir` when `name` holds it. The lease is renamed to a tombstone of its own
/// before its holder is read for good: a keeper that takes the lapsed lease in between has its live lease
/// (or its half-made one) put back, never deleted. `between` runs after the first read and before the
/// rename (a test's interleaving). Not closed: in the instant the lease is moved aside a third keeper may
/// take the path; the restore then fails, and the error names the tombstone that still holds the live lease.
/// A crash between the rename and the removal leaves a tombstone beside the lease path; nothing sweeps it.
fn give_back(dir: &Path, name: &str, between: &dyn Fn()) -> Result<Gave> {
    match std::fs::read_to_string(dir.join("holder")) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Gave::Nobody),
        Err(e) => bail!("cannot read the holder of {}: {e}", dir.display()),
        Ok(_) => {}
    }
    let (who, age) = match holder(dir) {
        Some((who, _)) if who.is_empty() => return Ok(Gave::Nobody),
        Some(held) => held,
        None => return Ok(Gave::Nobody),
    };
    if who != name {
        return Ok(Gave::NotMine { who, age });
    }
    between();
    let nanos = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let tombstone = dir.with_extension(format!("released-{}-{nanos}", std::process::id()));
    match std::fs::rename(dir, &tombstone) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Gave::Nobody),
        Err(e) => bail!("cannot move {} aside: {e}", dir.display()),
    }
    let seen = holder(&tombstone);
    if matches!(&seen, Some((who, _)) if who == name) {
        std::fs::remove_dir_all(&tombstone).map_err(|e| {
            anyhow::anyhow!(
                "the lease is given back but its tombstone {} could not be removed: {e}",
                tombstone.display()
            )
        })?;
        return Ok(Gave::Mine);
    }
    // not ours after all (a take slipped in): the live or half-made lease goes back where it was
    std::fs::rename(&tombstone, dir).map_err(|e| {
        anyhow::anyhow!(
            "another keeper's lease was moved aside and could not be put back ({e}): it lies at {}",
            tombstone.display()
        )
    })?;
    Ok(match seen {
        Some((who, age)) if !who.is_empty() => Gave::NotMine { who, age },
        _ => Gave::Nobody,
    })
}

/// Gives back every lease under `root` (one folder per codename) that `name` holds. Nobody holding one is
/// not an error (a second release finds nothing to do); it is an error only when other keepers hold leases
/// (each named `codename: holder`, a lapsed one marked), or when a lease could not be given back (what was
/// released and what failed are both said). No device.toml is needed, and `--device` is ignored.
pub fn release_named_at(root: &Path, name: &str) -> Result<String> {
    release_with(root, name, LAPSE, &|| {})
}

fn release_with(root: &Path, name: &str, lapse: Duration, between: &dyn Fn()) -> Result<String> {
    valid(name)?;
    let mut codenames: Vec<String> = match std::fs::read_dir(root) {
        // one folder per phone; the files beside them (usb.lock) are no phone's
        Ok(d) => d
            .flatten()
            .filter(|e| e.path().is_dir())
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect(),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Vec::new(),
        Err(e) => bail!("cannot read the leases under {}: {e}", root.display()),
    };
    codenames.sort();
    let (mut mine, mut failed, mut held) = (Vec::new(), Vec::new(), Vec::new());
    for code in codenames {
        match give_back(&root.join(&code).join("keeper.lease"), name, between) {
            Ok(Gave::Mine) => mine.push(code),
            Ok(Gave::NotMine { who, age }) if age < lapse => held.push(format!("{code}: {who}")),
            Ok(Gave::NotMine { who, age }) => held.push(format!(
                "{code}: {who} (lapsed {} min ago)",
                age.saturating_sub(lapse).as_secs() / 60
            )),
            Ok(Gave::Nobody) => {}
            Err(e) => failed.push(format!("{code}: {e}")),
        }
    }
    if !failed.is_empty() {
        bail!(
            "released: {}; failed: {}",
            if mine.is_empty() {
                "none".into()
            } else {
                mine.join(", ")
            },
            failed.join("; ")
        );
    }
    if !mine.is_empty() {
        return Ok(format!("{name} gave back the lease of {}", mine.join(", ")));
    }
    if held.is_empty() {
        return Ok(format!("{name}: nobody held a lease"));
    }
    bail!("{name} holds no lease; leases held: {}", held.join("; "))
}

pub fn status_at(dir: &Path, lapse: Duration) -> String {
    match holder(dir) {
        Some((who, age)) if age < lapse => {
            format!("kept by {who}, renewed {} min ago", age.as_secs() / 60)
        }
        Some((who, age)) => format!(
            "free: {who}'s lease lapsed {} min ago",
            age.saturating_sub(lapse).as_secs() / 60
        ),
        None => "free".into(),
    }
}

pub fn take(device: &Device, name: &str) -> Result<String> {
    take_at(&lease(device), name, LAPSE)
}
pub fn renew(device: &Device, name: &str) -> Result<String> {
    renew_at(&lease(device), name)
}
pub fn release(name: &str) -> Result<String> {
    release_named_at(&crate::device::state_root(), name)
}
pub fn status(device: &Device) -> String {
    let own = status_at(&lease(device), LAPSE);
    let root = crate::device::state_root();
    // said first: a procedure that takes `kept by NAME,` at the start for its go-ahead then stops before it sends
    // the phone anywhere it could not be brought back from
    match usb_taken_from(&root, &device.device.codename, LAPSE) {
        Some(other) => format!("USB: {other}: a boot or fastboot step here waits\n{own}"),
        None => own,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_keeper_that_takes_the_lapsed_lease_while_it_is_released_keeps_it() {
        let dir = std::env::temp_dir().join(format!("devlab-keeper-race-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let l = dir.join("a-phone/keeper.lease");
        take_at(&l, "old-keeper", Duration::from_secs(3600)).unwrap();
        // the release has read old-keeper as the holder; a new keeper takes the lapsed lease before it moves it
        let taker = || {
            take_at(&l, "new-keeper", Duration::ZERO).unwrap();
        };
        let said = release_with(&dir, "old-keeper", Duration::from_secs(3600), &taker)
            .unwrap_err()
            .to_string();
        assert!(said.contains("a-phone: new-keeper"), "{said}");
        assert!(status_at(&l, Duration::from_secs(3600)).starts_with("kept by new-keeper"));
        assert!(
            !std::fs::read_dir(dir.join("a-phone"))
                .unwrap()
                .flatten()
                .any(|e| e.file_name().to_string_lossy().contains("released-")),
            "a tombstone was left"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn one_keeper_at_a_time_and_a_lapsed_one_gives_way() {
        let dir = std::env::temp_dir().join(format!("devlab-keeper-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let l = dir.join("a-phone/keeper.lease");
        let hour = Duration::from_secs(3600);
        assert_eq!(status_at(&l, hour), "free");
        assert!(take_at(&l, "keeper-1", hour).is_ok());
        let no = take_at(&l, "keeper-2", hour).unwrap_err().to_string();
        assert!(no.contains("keeper-1 keeps the phone"), "{no}");
        assert!(
            take_at(&l, "keeper-1", hour).is_ok(),
            "taking it again is renewing"
        );
        assert!(renew_at(&l, "keeper-2").is_err());
        assert!(
            release_named_at(&dir, "keeper-2").is_err(),
            "others hold a lease"
        );
        assert!(status_at(&l, hour).starts_with("kept by keeper-1"));
        // a lease not renewed within the lapse is taken by the next keeper
        assert!(take_at(&l, "keeper-2", Duration::ZERO).is_ok());
        assert!(status_at(&l, hour).starts_with("kept by keeper-2"));
        assert!(release_named_at(&dir, "keeper-2").is_ok());
        assert_eq!(status_at(&l, hour), "free");
        assert!(take_at(&l, "../x", hour).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
