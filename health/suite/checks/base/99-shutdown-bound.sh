# A root whose shutdown ends in time, by either leg or both: with shutdown-ends/sysrq, the hook and the sysrq trigger
# are there, and what the pstore holds of the shutdowns before this start says whether the bound had to end one; with
# shutdown-ends/watchdog, systemd holds a watchdog time the driver takes. A root without a part is skipped on its
# lines. Which, and why, is `lpoco-health shutdown-bound check`'s to say (src/shutdown_bound.rs,
# src/restart_watchdog.rs). It keeps the count of the firings it has seen.
lpoco-health shutdown-bound check
