# Lines 7, 18-21, 96 and 114 of walleye's run-82 run.sh (2026-12-28), as they stood; the rest is left out.
WT=$1; M=$2; N=$3; SD=$4; KIND=$5; P=$HOME/Projects/walleye-build/debian-root/root/8bd721c750ec
KEY="$HOME/lab-material/walleye/walleye-test-image-ed25519"
H=${READINGS_HOST:-172.16.43.1}
SSH=${SSH_CMD:-"ssh -i $KEY -o BatchMode=yes -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o ConnectTimeout=8 -o LogLevel=ERROR root@$H"}
cd "$WT"
sh "$SD/host-readings.sh" "$M" "$SD" "$R" "$KIND" > "$M/host-readings.out" 2>&1 &
      timeout 20 $SSH 'sync; echo b > /proc/sysrq-trigger' < /dev/null > "$M/way-back-ssh.txt" 2>&1
