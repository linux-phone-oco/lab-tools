# storage: the system fills its partition (a first boot can grow the partition and leave the
# filesystem at the image's size), has room, and can be written.
# / is read with `df -Pk /`: POSIX's form, one line for each file system, which busybox and coreutils both answer
# (`df --output=...` is coreutils' alone: busybox refuses it, and walleye's root has no coreutils). Its columns are
# counted from the line's end - 1024-blocks the fifth from it, Capacity the second - since a device's name may hold
# a space. A number that cannot be read is not known, never a failure.
. "${LPOCO_HEALTH_LIB:-/usr/lib/lpoco-health/lib.sh}"
row=$(df -Pk / 2>/dev/null | tail -n1)
kb=$(printf '%s\n' "$row" | awk 'NF >= 6 && $(NF-4) ~ /^[0-9]+$/ { print $(NF-4) }')
use=$(printf '%s\n' "$row" | awk 'NF >= 6 && $(NF-1) ~ /^[0-9]+%$/ { print $(NF-1) + 0 }')
src=$(findmnt -no SOURCE / 2>/dev/null)
dev=$(blockdev --getsize64 "$src" 2>/dev/null || echo 0)
case $dev in '' | *[!0-9]*) dev=0 ;; esac
if [ "$dev" -gt 0 ] && [ -n "$kb" ]; then
	fs=$((kb * 1024))
	check root-fills-its-partition kernel "$([ $((fs * 100 / dev)) -ge 90 ] && echo true)" "the system is $((fs >> 30)) GB on a partition of $((dev >> 30)) GB"
else say root-fills-its-partition kernel skip "the partition under / could not be measured"; fi # its source can be a server's address
if [ -n "$use" ]; then
	check root-has-room kernel "$([ "$use" -lt 90 ] && echo true)" "/ is ${use}% full"
else say root-has-room kernel skip "not known: df -Pk / gave no number"; fi
f=/var/tmp/.lpoco-health-write-test
check root-writable kernel "$(echo ok > $f 2>/dev/null && [ "$(cat $f)" = ok ] && rm -f $f && echo true)" "writing a file under /var"
