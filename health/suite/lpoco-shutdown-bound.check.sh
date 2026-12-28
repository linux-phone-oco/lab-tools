# shellcheck shell=sh
# A shutdown that ends in time. The parts shutdown-ends/sysrq and shutdown-ends/watchdog place this file, not the
# package: a root that takes neither carries no such line. With the sysrq leg, the hook and the sysrq trigger are there,
# and the kernel's record and the count of earlier starts say whether the bound had to end a shutdown; with the watchdog
# leg, systemd holds a watchdog time the driver takes. Which, and why, is `lpoco-health shutdown-bound check`'s to say
# (health/src/shutdown_bound.rs, health/src/restart_watchdog.rs). An lpoco-health from before that verb fails here:
# nothing is checked then, and a sysrq hook would arm nothing when the shutdown comes.
# shellcheck source=/dev/null
. "${LPOCO_HEALTH_LIB:-/usr/lib/lpoco-health/lib.sh}"
lpoco-health shutdown-bound check ||
    say shutdown-bound power fail "lpoco-health shutdown-bound check did not run: the installed lpoco-health may not \
have it (releases after 0.66.9 do); this root's shutdown legs are not checked, and a sysrq hook would arm nothing"
