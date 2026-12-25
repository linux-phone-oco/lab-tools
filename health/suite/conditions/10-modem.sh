# Detected conditions are worked out on the phone at every run, never typed into docs or settings: a line
# "NAME detail" says a condition holds right now; what needs it says "skip: detail" - unknown, not broken.
. /usr/lib/lpoco-health/lib.sh
absent modem && exit 0
command -v mmcli >/dev/null || { echo "no-modem no ModemManager"; exit 0; }
modem_answer # not settled: a failed modem that gives no reason makes no claim below
[ -n "$modem" ] || { echo "no-modem no modem seen by ModemManager"; exit 0; }
if modem_has_no_sim; then echo "no-sim no SIM card"; fi
