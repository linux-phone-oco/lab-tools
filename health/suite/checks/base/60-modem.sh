# the modem: seen by ModemManager; with a SIM, registered (without one, calls, messages and data
# cannot be shown - unknown, not broken)
# shellcheck disable=SC2154  # modem and modem_* are set by lib.sh's modem_answer
. /usr/lib/lpoco-health/lib.sh
skip_on no-declaration modem-seen modem-data && exit 0
absent modem && { say modem-seen modem-data skip "the manifest says this phone has no modem"; exit 0; }
command -v mmcli >/dev/null || { say modem-seen modem-data skip "no ModemManager on the phone"; exit 0; }
settled=true; modem_answer || settled=false # the condition's own question (lib.sh)
check modem-seen modem-data "$([ -n "$modem" ] && echo true)" "ModemManager: ${modem:-no modem after $MODEM_WAIT_S s}"
[ -n "$modem" ] || exit 0
if ! condition no-sim && ! $settled; then
	say modem-registered modem-data fail "modem state: failed, no reason after waiting $MODEM_WAIT_S s"
elif ! condition no-sim && ! modem_has_no_sim && printf '%s\n' "$modem_info" | grep -q '/SIM/'; then
	check modem-registered modem-data "$(case "$modem_state" in registered|connected|enabled|connecting) echo true;; esac)" "modem state: ${modem_state:-unknown}"
else say modem-registered modem-data skip "no SIM card (modem state: ${modem_state:-unknown}${modem_why:+, $modem_why})"; fi
