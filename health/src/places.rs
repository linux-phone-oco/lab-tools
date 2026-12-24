//! Where the suite's files are on the phone. Each is under LPOCO_HEALTH_ROOT, which is empty on the phone
//! itself and a made-up phone's folder in a test.

use std::path::{Path, PathBuf};

pub struct Places {
    /// The phone's root: `/` on the phone itself.
    pub root: PathBuf,
    /// The checks and conditions.
    pub lib: PathBuf,
    /// The reports.
    pub out: PathBuf,
    /// What the phone is expected to have.
    pub env: PathBuf,
    /// The tests switched off.
    pub switches: PathBuf,
    /// The kernel's name of this start.
    pub boot_id: PathBuf,
}

impl Places {
    pub fn under(root: &str) -> Places {
        let root = Path::new(if root.is_empty() { "/" } else { root });
        let at = |p: &str| root.join(p.trim_start_matches('/'));
        Places {
            root: root.to_path_buf(),
            lib: at("/usr/lib/lpoco-health"),
            out: at("/var/lib/lpoco-health"),
            env: at("/etc/lpoco-health/health.env"),
            switches: at(crate::switches::FILE),
            boot_id: at("/proc/sys/kernel/random/boot_id"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn on_the_phone_the_places_are_its_own_and_a_made_up_root_holds_them_all() {
        let p = Places::under("");
        assert_eq!(p.out, Path::new("/var/lib/lpoco-health"));
        assert_eq!(p.lib, Path::new("/usr/lib/lpoco-health"));
        assert_eq!(p.env, Path::new("/etc/lpoco-health/health.env"));
        assert_eq!(p.switches, Path::new("/etc/lpoco-health/switches"));
        assert_eq!(p.boot_id, Path::new("/proc/sys/kernel/random/boot_id"));
        assert_eq!(
            Places::under("/x").out,
            Path::new("/x/var/lib/lpoco-health")
        );
    }
}
