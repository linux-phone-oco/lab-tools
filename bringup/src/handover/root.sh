# shell-logic: phone-side
# [boot.root]: the root is found by @FINDER@
# With the gadget and the network up, the finder looks for a whole root of ours on the partition, serves its line on
# the port and takes the word there; a root is entered on its status 0 alone. Before anything is mounted the node is
# set read-only here and asked back: ro,noload alone can still write, since ext4 cleans up orphan inodes on a
# read-only mount unless the block device itself is read-only. The finder sets its node too; that is not leant on.
# A tmpfs overlay goes over it and the init hands over (handover above). Any other status, any step that fails: no
# root, and the word.
root_give_up() {
    say "no root entered: $*: to the bootloader"
    @RESTART2@ --command bootloader &
    sleep @GIVE@
    echo s > /proc/sysrq-trigger
    sleep 1
    echo b > /proc/sysrq-trigger
    sleep 5
    reboot -f
    # still here: this kernel has no sysrq and reboot -f came back. PID 1's end is a panic, and the panic restarts
    [ "$(cat /proc/sys/kernel/panic 2>/dev/null)" -gt 0 ] && exit 1
    while :; do sleep 3600; done # with no panic to come, PID 1 does not end
}

root_enter() {
    # no root where the lab machine could not say no to it: the gadget bound and usb0 holding its address. init.sh
    # has waited for both as long as it does; where they are still not there the word is given, not waited for
    n=0
    while [ -z "$(cat "$G/UDC" 2>/dev/null)" ] && [ $n -lt @BOUND@ ]; do sleep 1; n=$((n+1)); done
    [ -n "$(cat "$G/UDC" 2>/dev/null)" ] || root_give_up "the gadget is not bound"
    ifconfig usb0 2>/dev/null | grep -q 'inet ' || root_give_up "usb0 is not up with its address"
    found=$(@FINDER@ --partition @PARTLABEL@ --label @LABEL@ --for-entry --wait @FINDERWAIT@ --port @PORT@ --listen-for @LISTEN@ --word bootloader)
    status=$?
    [ $status = 0 ] || root_give_up "the finder ended $status"
    node=${found#*'"verdict":"root","device":"'}
    [ "$node" != "$found" ] || node=
    node=${node%%'"'*}
    case $node in '' | . | .. | */*) root_give_up "the finder named no node" ;; esac
    node=/dev/$node
    blockdev --setro "$node" || root_give_up "$node cannot be set read-only"
    [ "$(blockdev --getro "$node")" = 1 ] || root_give_up "$node is not read-only"
    mkdir -p /run/root/lower /run/root/over @PATH@ || root_give_up "no folders to mount in"
    mount -t ext4 -o ro,noload "$node" /run/root/lower || root_give_up "$node cannot be mounted"
    mount -t tmpfs tmpfs /run/root/over || root_give_up "no tmpfs for the overlay"
    mkdir /run/root/over/upper /run/root/over/work || root_give_up "no folders for the overlay"
    mount -t overlay -o lowerdir=/run/root/lower,upperdir=/run/root/over/upper,workdir=/run/root/over/work overlay @PATH@ || root_give_up "no overlay over the root"
    handover @PATH@ @COMMAND@
    root_give_up "the hand-over did not happen"
}

say "ready"
root_enter
