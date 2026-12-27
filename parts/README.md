# parts: osfact parts shared by many phones

One file is one **part** - what one piece of an image needs, listed once - and its name is its path here without `.toml`
(`qcom/modem-userland` is `qcom/modem-userland.toml`). A device's own parts are in its lab's `parts/`; osfact looks a name up in
the device's folder, then the distribution's, then this one (`--commons`), and refuses a name found in two.
The words and the rules: [`osfact/docs/design.md`](../osfact/docs/design.md); check a tree with `osfact check`.

A lab may give osfact this whole tree as its commons, and `osfact check` then composes every part here into that lab's
distribution: a part with a file only one init reads (`etc/systemd/` under OpenRC) is refused, so it does not belong here.

| folder | what it holds |
|---|---|
| (here) | `stays-as-built` (a Debian root stays as it was built: five timers its packages switch on, which upgrade packages, back up dpkg's database or discard blocks, are masked) |
| `qcom/` | parts shared by Qualcomm phones: `modem-userland` (the IPC router, the remote file system, TFTP for the DSPs) |
| `boot/` | parts that speak to the bootloader: `mark-and-restart` (the root can mark its own slot good, `qbootctl -m`, and restart into the bootloader by a word, `restart2 --command bootloader`; it marks nothing by itself: qbootctl's own service is kept off. On Debian the lab names the `lpoco-restart2` .deb in `[package_files]`, `health/README.md`); `mark-when-well` (the root marks its booted slot successful by itself, only after it came up well from storage, `lpoco-mark.timer`; systemd only) |
| `console/` | parts every device with a panel can take: `readable` (the console font chosen at boot from the panel's own size: kbd, Terminus, modetest and the `lpoco-console-scale` service) |
| `health/` | the health suite any device carries: `suite` (the `lpoco-health` runner and its generic checks, run once after boot by its service); `awake` (the keep-awake service: the kernel wake lock `lpoco-awake` held always - a systemd unit, or under OpenRC the script `lpoco-awake` of the `-openrc` subpackage); `up` (a root with no lab machine beside it writes the petter's lease itself while it is well: `lpoco-up.timer`, what the phone says in its own part; systemd only, [`health/README.md`](../health/README.md)) |
