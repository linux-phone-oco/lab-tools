#!/bin/sh
# shell-logic: phone-side
# switch_root in this image's shell. It asks the init, which is PID 1, to hand over; it never switches by itself:
# busybox's switch_root works only as PID 1.
#   switch_root ROOT COMMAND [ARG...]
# 0: the init takes it, and ends this shell with the ramdisk's services. 2: the init stays, and says why here and on
# the kernel log. 1: nothing was handed over, the init did not take the ask.
d=/run/handover
[ $# -ge 2 ] || { echo "switch_root: wants ROOT COMMAND [ARG...]" >&2; exit 2; }
nl='
'
for word; do
    case $word in *"$nl"*) echo "switch_root: a word holds a line break" >&2; exit 2 ;; esac
done
rm -f "$d/answer"
{ printf '%s\n' "$@" > "$d/ask.new" && mv "$d/ask.new" "$d/ask"; } || { echo "switch_root: cannot ask the init" >&2; exit 1; }
n=0
while [ ! -f "$d/answer" ]; do
    # the init takes an ask by renaming it: whichever renames it first has it, so an ask withdrawn here is never
    # acted on, and one the init has is waited for
    if [ $n -ge 45 ] && mv "$d/ask" "$d/withdrawn" 2>/dev/null; then
        echo "switch_root: the init did not take the ask" >&2
        exit 1
    fi
    sleep 1
    n=$((n+1))
done
{ read -r status; read -r why; } < "$d/answer"
echo "switch_root: $why" >&2
exit "$status"
