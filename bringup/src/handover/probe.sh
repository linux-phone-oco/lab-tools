#!/bin/sh
# shell-logic: phone-side
# Can this kernel start COMMAND? Run by the init inside the root (chroot), before anything of the ramdisk is let go:
# once busybox's switch_root has begun there is no way back, and an init that cannot be started is a kernel panic.
#   probe RUNNER REFERENCE COMMAND
# RUNNER runs a busybox applet (the ramdisk's busybox, bound into the root for this); REFERENCE is a program this
# kernel runs, whose ELF class, byte order and machine COMMAND's must equal (that busybox again). COMMAND's links,
# its script's interpreter and its loader are followed as the root has them; the loader is asked to find every
# library and symbol version, which runs the loader and not the program. Says why not on standard output, and ends 1.
run=$1
reference=$2

# the number of $1 bytes at offset $2 of $file
num() { $run od -An -t "u$1" -j "$2" -N "$1" "$file" | $run tr -d ' '; }
# $2 bytes of $1 from offset $3, in hex with nothing between
hex() { $run od -An -t x1 -j "$3" -N "$2" "$1" | $run tr -d ' \n'; }

check() {
    file=$1
    depth=$2
    [ -f "$file" ] || { echo "$file is not there"; return 1; }
    [ -x "$file" ] || { echo "$file is not executable"; return 1; }
    case $(hex "$file" 4 0) in
        2321*) # a script: its interpreter is what the kernel starts
            [ "$depth" -lt 4 ] || { echo "$file: interpreters of interpreters without end"; return 1; }
            read -r line < "$file"
            line=${line#??}
            # spaces and tabs alone part the words, as for the kernel: a CR is part of the name
            line=${line#"${line%%[![:blank:]]*}"}
            check "${line%%[[:blank:]]*}" $((depth+1))
            return ;;
        7f454c46) ;;
        *) echo "$file is neither a program nor a script"; return 1 ;;
    esac
    # byte 4 the class, 5 the byte order, 18 and 19 the machine (System V ABI, ELF header)
    is="$(hex "$file" 2 4) $(hex "$file" 2 18)"
    runs="$(hex "$reference" 2 4) $(hex "$reference" 2 18)"
    [ "$is" = "$runs" ] || { echo "$file is built for another machine (ELF class, order and machine $is; this kernel runs $runs)"; return 1; }
    # where the program headers are: their offset, size and count, and where in one its bytes are said
    case $(hex "$file" 1 4) in
        02) table=$(num 4 32) size=$(num 2 54) count=$(num 2 56) at=8 length=32 ;;
        *) table=$(num 4 28) size=$(num 2 42) count=$(num 2 44) at=4 length=16 ;;
    esac
    i=0
    while [ "$i" -lt "$count" ]; do
        header=$((table + i * size))
        if [ "$(num 4 "$header")" = 3 ]; then # PT_INTERP: the loader's path, with its closing zero
            loader=$($run dd if="$file" bs=1 skip="$(num 4 $((header + at)))" count=$(($(num 4 $((header + length))) - 1)) 2>/dev/null)
            [ -x "$loader" ] || { echo "its loader $loader is not there"; return 1; }
            # glibc's loader ends 0 when a library lacks a symbol version: "not found" says it
            if said=$("$loader" --list "$file" 2>&1); then
                case $said in *"not found"*) ;; *) return 0 ;; esac
            fi
            echo "its loader $loader cannot load $file: $said" | $run tr '\n' ' '
            echo
            return 1
        fi
        i=$((i+1))
    done
}

check "$3" 0
