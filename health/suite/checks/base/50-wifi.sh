# Wi-Fi: an interface, joined with an address, and the gateway answers
. /usr/lib/lpoco-health/lib.sh
skip_on no-declaration wifi-interface wifi && exit 0
absent wifi && { say wifi-interface wifi skip "the manifest says this phone has no Wi-Fi"; exit 0; }
w=$(ls /sys/class/net | grep -E '^wl' | head -n1)
said=$(iface_said "$w")
check wifi-interface wifi "$([ -n "$w" ] && echo true)" "interface ${said:-none}"
[ -n "$w" ] || exit 0
st=$(cat "/sys/class/net/$w/operstate" 2>/dev/null); ad=$(ip -4 addr show "$w" 2>/dev/null | awk '/inet /{print $2; exit}')
has="no IPv4 address"; [ -z "$ad" ] || has="an IPv4 address"
if [ "$st" = up ] && [ -n "$ad" ]; then say wifi-connected wifi pass "$said up, with $has"
elif [ ! -s /etc/NetworkManager/system-connections/* ] 2>/dev/null && ! ls /etc/NetworkManager/system-connections/* >/dev/null 2>&1; then
	say wifi-connected wifi skip "no network is configured on the phone"
else say wifi-connected wifi fail "$said ${st:-absent}, with $has"; fi
gw=$(ip route 2>/dev/null | awk -v w="$w" '/^default/ && $0 ~ w {print $3; exit}')
if [ -n "$gw" ]; then check wifi-reaches-gateway wifi "$(ping -c 1 -W 2 "$gw" >/dev/null 2>&1 && echo true)" "one ping to the gateway of the default route through $said"
else say wifi-reaches-gateway wifi skip "no route through $said"; fi
