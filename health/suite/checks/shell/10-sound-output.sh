# the shell's sound: a sound server runs, and its default output is a real card - not a loopback or
# dummy (once, a loopback card became the default at boot and nothing was heard)
. /usr/lib/lpoco-health/lib.sh
skip_on no-declaration default-output audio-speaker && exit 0
[ -n "$(session_user)" ] || { say default-output audio-speaker skip "no graphical session: the base alone"; exit 0; }
sink=$(as_user pactl get-default-sink)
# a sink's name can hold a Bluetooth address, a USB device's serial number or a network host: one of the board's
# own is said by its name, any other by its kind
sink_said() {
	case $1 in
	alsa_output.platform-* | alsa_output.pci-* | auto_null) echo "$1" ;;
	bluez*) echo "a Bluetooth output" ;;
	alsa_output.usb-*) echo "a USB output" ;;
	*) echo "an output not of the board (name not said)" ;;
	esac
}
case $sink in
	"") say default-output audio-speaker fail "a session runs, but no sound server answers" ;;
	*aloop*|*dummy*|*null*|*Loopback*) say default-output audio-speaker fail "the default output is a loopback or a dummy: $(sink_said "$sink")" ;;
	*) say default-output audio-speaker pass "$(sink_said "$sink")" ;;
esac
