# A lab phone does not idle-suspend: sxmo's autosuspend loop (sxmo_autosuspend.sh -> rtcwake -m mem) drops
# USB and Wi-Fi and the phone looks hung. It cannot suspend while the kernel wake lock `lpoco-awake` is held,
# and the service holding it (lpoco-awake, from this package: lpoco-health awake - a systemd unit or an OpenRC
# script, service_state asks whichever the phone has) must run.
# Reads only. skip: autosleep is deliberately allowed (/etc/lpoco/allow-autosleep), where the lock follows the
# USB port and the gates the manifest names - the service being active is then all that is asked.
. "${LPOCO_HEALTH_LIB:-/usr/lib/lpoco-health/lib.sh}"
# the lock is for a phone the lab keeps: with no declaration nothing says this machine is one
skip_on no-declaration awake-wakelock-held deep-sleep && { skip_on no-declaration awake-service-active deep-sleep; exit 0; }
R="${LPOCO_HEALTH_ROOT:-}"
act=$(service_state lpoco-awake)
if [ -e "$R/etc/lpoco/allow-autosleep" ]; then
	check awake-service-active deep-sleep "$([ "$act" = active ] && echo true)" "lpoco-awake: ${act:-unknown}"
	say awake-wakelock-held deep-sleep skip "/etc/lpoco/allow-autosleep present: idle suspend allowed on purpose"
	exit 0
fi
held=$(grep -qE "(^| )lpoco-awake( |$)" "$R/sys/power/wake_lock" 2>/dev/null && echo true)
check awake-wakelock-held deep-sleep "$held" "wake lock lpoco-awake in /sys/power/wake_lock: $(cat "$R/sys/power/wake_lock" 2>&1)"
check awake-service-active deep-sleep "$([ "$act" = active ] && echo true)" "lpoco-awake: ${act:-unknown}"
