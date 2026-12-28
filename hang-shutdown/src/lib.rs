//! What the build reads about the module and the kernel it is for. The module itself is `module/`, carried in the
//! program, so that an install from a tag builds it too.

use std::collections::BTreeSet;

pub const SOURCE: &str = include_str!("../module/lpoco_hang_shutdown.c");
pub const KBUILD: &str = include_str!("../module/Kbuild");
pub const NAME: &str = "lpoco_hang_shutdown";

/// The symbols a module asks of the kernel: `nm -u`'s lines.
pub fn asked(nm: &str) -> BTreeSet<&str> {
    nm.lines()
        .filter_map(|l| l.trim().strip_prefix("U "))
        .collect()
}

/// Those of `asked` the kernel of this System.map does not export: it would refuse the module at load.
pub fn not_exported<'a>(asked: &BTreeSet<&'a str>, system_map: &str) -> Vec<&'a str> {
    let exported: BTreeSet<&str> = system_map
        .lines()
        .filter_map(|l| l.split_whitespace().nth(2)?.strip_prefix("__ksymtab_"))
        .collect();
    asked
        .iter()
        .filter(|s| !exported.contains(*s))
        .copied()
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    // lines of `llvm-nm -u` on the built module, and of surya's proven/3 System.map
    const NM: &str =
        "                 U emergency_restart\n                 U register_sys_off_handler\n";
    const MAP: &str = "ffff8000800a33a8 T emergency_restart\n\
                       ffff800081234560 r __ksymtab_emergency_restart\n\
                       ffff8000800a38c8 T register_sys_off_handler\n";

    #[test]
    fn a_symbol_that_is_in_the_kernel_but_not_exported_is_named() {
        assert_eq!(not_exported(&asked(NM), MAP), ["register_sys_off_handler"]);
    }

    #[test]
    fn a_module_the_kernel_exports_all_of_is_passed() {
        let map = format!("{MAP}ffff800081234570 r __ksymtab_register_sys_off_handler\n");
        assert!(not_exported(&asked(NM), &map).is_empty());
    }
}
