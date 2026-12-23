# the other components, as far as the kernel exposes them: NFC, USB role switch, headset jack, fingerprint
# reader, camera sensors (motion, light and proximity: 87-sensors.sh) - each absent component named in the manifest is skipped
. /usr/lib/lpoco-health/lib.sh
component() { # component NAME TEST COMPONENT CONDITION DETAIL
	skip_on no-declaration "$2" "$3" && return 0
	if absent "$1"; then say "$2" "$3" skip "the manifest says this phone has no $1"; else check "$2" "$3" "$4" "$5"; fi
}
nfc=$(ls /sys/class/nfc 2>/dev/null | tr '\n' ' ')
component nfc nfc-device nfc "$([ -n "$nfc" ] && echo true)" "${nfc:-no NFC device}"
r=$(ls /sys/class/usb_role 2>/dev/null | head -n1)
component usb-otg usb-role usb-otg "$([ -n "$r" ] && echo true)" "${r:-no USB role switch}"
jk=$(grep -c 'Headset Jack' /proc/bus/input/devices 2>/dev/null)
component jack jack-detector audio-headphone "$([ "${jk:-0}" -ge 1 ] && echo true)" "headset jack detectors: ${jk:-0} (sound through it is a witnessed test)"
fp=$(ls /dev /sys/bus/platform/devices 2>/dev/null | grep -ciE 'goodix|fingerprint|fpc1|_fp$')
component fingerprint reader-exposed fingerprint "$([ "${fp:-0}" -ge 1 ] && echo true)" "fingerprint reader devices: ${fp:-0}"
is=0; for d in /sys/class/video4linux/v4l-subdev*; do [ -e "$d/name" ] || continue; case "$(cat "$d/name")" in msm_*|*csiphy*|*csid*|*vfe*|*ispif*) ;; *) is=$((is + 1)) ;; esac; done
for c in camera-rear camera-front; do component camera image-sensor $c "$([ "$is" -ge 1 ] && echo true)" "image sensors bound: $is"; done
# the lab's own: on USB to a host, the phone holds a wake lock (lpoco-awake, once devlab-usb-awake) - else every
# suspend attempt drops the link
R="${LPOCO_HEALTH_ROOT:-}"
if [ "$(cat "$R"/sys/class/udc/*/state 2>/dev/null | head -n1)" = configured ] && { [ -x "$R/usr/local/bin/devlab-usb-awake" ] || systemctl is-enabled lpoco-awake.service >/dev/null 2>&1; }; then
	skip_on no-declaration usb-awake usb-otg ||
		check usb-awake usb-otg "$(grep -qE "(^| )(devlab-usb|lpoco-awake)( |$)" "$R/sys/power/wake_lock" 2>/dev/null && echo true)" "on USB to a host; wake locks: $(cat "$R/sys/power/wake_lock" 2>/dev/null)"
fi
