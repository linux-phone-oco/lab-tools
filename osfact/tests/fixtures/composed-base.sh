#!/bin/sh
# SPDX-License-Identifier: MIT OR Apache-2.0
# walleye's own check: the running image is the composed base - the last proven composition plus what this boot adds
# (docs decision 2026-12-01-bringup-on-the-composed-base). It passes when (1) the kernel is walleye's one kernel, built
# from int/walleye/proven/v7.3/N (its release ends in -proven-N), (2) the root says what it composes, in the file osfact
# writes into it (lab-tools backlog osfact-image-says-its-composition): a line "kernel TAG" and one line
# "part NAME RUN" per part, RUN the run that proved it or "unproven", and (3) the kernel line names the same N.
# A part that is unproven is the one this boot brings up: named in the detail, it does not fail the check (one part
# at a time is how the base grows); two or more unproven parts fail it (a bring-up adds one part to the last proven
# composition). That every proven part still works is the parts' own checks and the lab's watch, not this one.
# Fails on every image until osfact writes the file and walleye boots its proven list (items walleye-proven-list,
# walleye-composed-base-health-in-root): the failing test of the composed-base research.
. "${LPOCO_HEALTH_LIB:-/usr/lib/devlab/health/lib.sh}"
root="${LPOCO_HEALTH_ROOT:-}"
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
*-proven-[0-9]*) n=${rel##*-proven-} ;;
esac
if [ -z "$n" ]; then
	say composed-base kernel fail "release $rel is not walleye's one kernel (wanted: ...-proven-N, from int/walleye/proven/v7.3/N)"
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
new=$(grep '^part [^ ]* unproven$' "$file" | cut -d' ' -f2 | tr '\n' ' ')
count=$(grep -c '^part [^ ]* unproven$' "$file")
if [ "$count" -gt 1 ]; then
	say composed-base kernel fail "more than one unproven part on the base: ${new% } (one part at a time; parts: ${parts% })"
	exit 0
fi
say composed-base kernel pass "kernel $tag; parts: ${parts% }${new:+; brought up now: ${new% }}"
