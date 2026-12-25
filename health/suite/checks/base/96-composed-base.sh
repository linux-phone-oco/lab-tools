# The running image is the composed base - the last proven composition plus what this boot adds (docs decision
# 2026-12-01-bringup-on-the-composed-base). It passes when (1) the kernel is the proven list's one kernel: its release
# ends in COMPOSED_KERNEL_MARK and a number N (walleye: "-proven-" and 4, from int/walleye/proven/v7.3/4), (2) the root
# says what it composes, in the file osfact writes into it: a line "kernel TAG" and one line "part NAME RUN" per part,
# RUN the run that proved it or "unproven", and (3) the kernel line's tag ends in the same N.
# An unproven part is what this boot brings up: named in the detail, it does not fail the check (one change at a time
# is how the base grows); two or more changes fail it. A part with the parts only it needs is one change: that rule is
# osfact's (osfact/src/brought_up.rs), asked of `lpoco-health brought-up`. That every proven part still works is the
# parts' own checks and the lab's watch, not this one.
# The mark is the device's: [health] composed_kernel_mark in device.toml, COMPOSED_KERNEL_MARK in health.env. A phone
# that gives none declares no composed base: the check skips (not known yet), it never fails for it.
. "${LPOCO_HEALTH_LIB:-/usr/lib/lpoco-health/lib.sh}"
root="${LPOCO_HEALTH_ROOT:-}"
mark="${COMPOSED_KERNEL_MARK:-}"
if [ -z "$mark" ]; then
	say composed-base kernel skip "this phone declares no composed base ([health] composed_kernel_mark in its device.toml)"
	exit 0
fi
file="$root/usr/share/osfact/composition"
rel=$(cat "$root/proc/sys/kernel/osrelease" 2>/dev/null)
if [ -z "$rel" ]; then
	say composed-base kernel skip "no /proc/sys/kernel/osrelease to read (not known yet)"
	exit 0
fi
if [ ! -r "$file" ]; then
	say composed-base kernel fail "the root says no composition (no /usr/share/osfact/composition): not the composed base; release $rel"
	exit 0
fi
n=
case "$rel" in
*"$mark"[0-9]*) n=${rel##*"$mark"} ;;
esac
if [ -z "$n" ]; then
	say composed-base kernel fail "release $rel is not the proven list's kernel (wanted: ...${mark}N)"
	exit 0
fi
tag=$(grep '^kernel ' "$file" | cut -d' ' -f2)
case "$tag" in
*/"$n") ;;
*)
	say composed-base kernel fail "release $rel runs, but the root says it composes kernel ${tag:-none}"
	exit 0
	;;
esac
parts=$(grep '^part ' "$file" | cut -d' ' -f2 | tr '\n' ' ')
# Which unproven parts are one change is lpoco-health's to say (exit 0: one at most; 3: more).
up=$(lpoco-health brought-up 2>/dev/null)
answer=$?
case $answer in
0 | 3) ;;
*) # an lpoco-health that cannot say: each unproven part is a change
	up=$(grep '^part [^ ]* unproven$' "$file" | cut -d' ' -f2 | tr '\n' ' ')
	up=${up% }
	answer=0
	case "$up" in
	*" "*)
		up="$up, what needs what not known (this lpoco-health does not say)"
		answer=3
		;;
	esac
	;;
esac
if [ "$answer" = 3 ]; then
	say composed-base kernel fail "more than one unproven part on the base: $up (one part at a time; parts: ${parts% })"
	exit 0
fi
[ "$up" != none ] || up=
say composed-base kernel pass "kernel $tag; parts: ${parts% }${up:+; brought up now: $up}"
