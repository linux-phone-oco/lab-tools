# SPDX-License-Identifier: MIT OR Apache-2.0
# The text console is readable: one row of tty1 is at least 2.2 mm tall on the glass, computed from the device's own
# data - the panel's physical size as its DRM connector reports it (modetest -c, libdrm-tests; the panel driver's
# width_mm/height_mm) and the rows tty1 has (stty size). A row is the console font's cell, so this is the glyph
# height as one sees it. 2.2 mm is what the chosen scale rule gives at its loosest: phoc's ceil(dpi/180) keeps a
# 16 px cell at no more than 180 px per inch, 16/180 in = 2.26 mm (docs decision
# 2026-12-01-console-scale-from-the-panels-own-size-at-boot). The Pixel 2 (62x110 mm): 8x16 gives 120 rows, 0.9 mm;
# Terminus 16x32 gives 60 rows, 1.8 mm - both fail; 24x48 gives 40 rows, 2.7 mm.
# What cannot be read is not known yet, never a failure: no panel, no modetest, a panel that reports 0x0 mm, no tty1.
. "${LPOCO_HEALTH_LIB:-/usr/lib/lpoco-health/lib.sh}"
root="${LPOCO_HEALTH_ROOT:-}"
if absent display; then
	say console-readable display-panel skip "the manifest says this phone has no panel"
	exit 0
fi
if ! command -v modetest > /dev/null 2>&1; then
	say console-readable display-panel skip "no modetest (libdrm-tests) to read the panel's physical size: not known yet"
	exit 0
fi
size=$(modetest -c 2> /dev/null | awk '$3 == "connected" { print $5; exit }')
w=${size%x*}
h=${size#*x}
case "$w$h" in
"" | *[!0-9]*)
	say console-readable display-panel skip "no connected panel with a size in modetest -c: not known yet"
	exit 0
	;;
esac
if [ "$w" -eq 0 ] || [ "$h" -eq 0 ]; then
	say console-readable display-panel skip "the panel reports no physical size (${w}x${h} mm): its driver or device tree gives none, not known yet"
	exit 0
fi
rows=$(stty -F /dev/tty1 size 2> /dev/null | cut -d' ' -f1)
case "$rows" in
"" | 0 | *[!0-9]*)
	say console-readable display-panel skip "tty1 has no rows to read (no text console): not known yet"
	exit 0
	;;
esac
# fbcon turned a quarter: its rows run along the panel's width
side=$h
case "$(cat "$root/sys/class/graphics/fbcon/rotate" 2> /dev/null)" in
1 | 3) side=$w ;;
esac
tenths=$((side * 10 / rows))
check console-readable display-panel "$([ "$tenths" -ge 22 ] && echo true)" \
	"a row of tty1 is $((tenths / 10)).$((tenths % 10)) mm tall ($rows rows on $side mm of ${w}x${h} mm; at least 2.2 mm wanted)"
