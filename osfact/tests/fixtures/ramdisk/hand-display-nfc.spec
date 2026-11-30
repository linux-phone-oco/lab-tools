dir /bin 755 0 0
dir /sbin 755 0 0
dir /etc 755 0 0
dir /dev 755 0 0
dir /proc 755 0 0
dir /sys 755 0 0
dir /tmp 755 0 0
dir /run 755 0 0
dir /lib 755 0 0
slink /bin/sh busybox 777 0 0
nod /dev/console 600 0 0 c 5 1
nod /dev/null 666 0 0 c 1 3
file /bin/busybox busybox 755 0 0
file /bin/display-load display-load 755 0 0
file /bin/walleye-switch-root walleye-switch-root 755 0 0
file /bin/walleye-handover walleye-handover 755 0 0
file /init init 755 0 0
file /etc/udhcpd.conf udhcpd.conf 644 0 0
file /bin/walleye-nfc-up walleye-nfc-up 755 0 0
file /display-delay display-delay 644 0 0
file /display-modules.list display-modules.list 644 0 0
dir /lib/modules 755 0 0
