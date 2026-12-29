# A phone's day by itself (part health/day): while a run is marked (`lpoco-health day start`), one boot and no silence,
# memory, temperature, the charger and the charge level (a run on the cable), and the way home, each by the lab's
# declared limits (health.env, DAY_*). With no run marked, or nothing read, a line says not known yet and is skipped.
# Which, and why, is `lpoco-health day check`'s to say (src/day.rs). Nothing is changed.
lpoco-health day check
