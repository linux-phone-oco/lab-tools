# shell-logic: phone-side
# The hand-over ([boot] hand_over): `switch_root ROOT COMMAND [ARG...]` in this image's shell leaves its words in
# /run/handover/ask; this init, PID 1, answers and, where the root can be started, hands over to it. A refusal
# leaves it as it was. Nothing here may end PID 1: the checks run in a subshell.

# why ROOT COMMAND cannot be handed over to, on standard output, and status 1; nothing and 0 when it can
handover_why() {
    [ $# -ge 2 ] || { echo "wants ROOT and COMMAND"; return 1; }
    case $1 in /?*) ;; *) echo "ROOT $1 is not an absolute folder"; return 1 ;; esac
    case $2 in /?*) ;; *) echo "COMMAND $2 is not an absolute path"; return 1 ;; esac
    # what busybox's switch_root ends on, and the end of PID 1 is a panic: no applet, no file /init, a ROOT that is
    # not a mount point of another filesystem than /
    /bin/busybox --list | grep -qx switch_root || { echo "this busybox has no switch_root"; return 1; }
    [ -f /init ] || { echo "there is no file /init here, which switch_root asks for"; return 1; }
    { mountpoint -q "$1" && [ "$(stat -c %d "$1")" != "$(stat -c %d /)" ]; } || { echo "$1 is not a mount point"; return 1; }
    root=$(readlink -f "$1")
    case $root in /proc/*|/sys/*|/dev/*) echo "$1 is inside /proc, /sys or /dev, which are moved into it"; return 1 ;; esac
    options=
    while read -r _ at _ found _; do [ "$at" != "$root" ] || options=$found; done < /proc/mounts
    case ,$options, in *,noexec,*) echo "$1 is mounted noexec: nothing in it can be started"; return 1 ;; esac
    for m in proc sys dev; do
        [ -d "$1/$m" ] || mkdir "$1/$m" || { echo "$1/$m is not there and cannot be made"; return 1; }
    done
    # this busybox and the probe, seen from inside the root; under its /sys, which is moved over later
    mount --bind /bin "$1/sys" || { echo "cannot look into $1"; return 1; }
    chroot "$1" /sys/busybox sh /sys/handover-probe /sys/busybox /sys/busybox "$2"
    status=$?
    umount "$1/sys"
    return $status
}

handover_answer() {
    printf '%s\n%s\n' "$1" "$2" > /run/handover/answer.new && mv /run/handover/answer.new /run/handover/answer
}

# the ramdisk's services and shells are ended; the programs of [[boot.start]] live on
handover_stop() {
    killall udhcpd telnetd 2>/dev/null
    [ -z "$SHELL_LOOP" ] || kill "$SHELL_LOOP" 2>/dev/null
    [ -z "$WINDOW_LOOP" ] || kill "$WINDOW_LOOP" 2>/dev/null
    # every shell on a telnet session's terminal or on the serial port, with what it runs: by standard input alone, so
    # what was started from a shell to read something else (a sender of /dev/kmsg) stays
    for p in /proc/[0-9]*; do
        case $(readlink "$p/fd/0" 2>/dev/null) in /dev/pts/*|/dev/ttyGS0) kill -9 "${p#/proc/}" 2>/dev/null ;; esac
    done
}

handover() {
    if ! why=$(handover_why "$@" 2>&1); then
        why=$(printf '%s' "$why" | tr '\n' ' ') # one line: the answer is read by lines
        say "switch_root $*: refused, this init stays: $why"
        handover_answer 2 "this init stays: $why"
        return
    fi
    say "switch_root $*: handing over - udhcpd, telnetd and the shells are ended, /proc, /sys and /dev moved"
    handover_answer 0 "handing over to $*"
    # the shell that asked hears its answer before it is ended, and a program that enters ROOT on a beat of its own
    # has had one (lpoco-lease-petter's is 2 s)
    sleep 3
    handover_stop
    for m in proc sys dev; do
        mount --move "/$m" "$1/$m" && continue
        for back in proc sys dev; do
            [ "$back" = "$m" ] && break
            mount --move "$1/$back" "/$back"
        done
        say "mount --move /$m $1/$m failed: this init stays, its services ended"
        return
    done
    cd /
    exec /bin/busybox switch_root "$@"
}

say "ready"
while :; do
    if mv /run/handover/ask /run/handover/taken 2>/dev/null; then
        set --
        while IFS= read -r word; do set -- "$@" "$word"; done < /run/handover/taken
        handover "$@"
    fi
    sleep 1
done
