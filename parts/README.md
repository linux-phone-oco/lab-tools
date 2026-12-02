# parts: osfact parts shared by many phones

One file is one **part** - what one piece of an image needs, listed once - and its name is its path here without `.toml`
(`qcom/modem-userland` is `qcom/modem-userland.toml`). A device's own parts are in its lab's `parts/`; osfact looks a name up in
the device's folder, then the distribution's, then this one (`--commons`), and refuses a name found in two.
The words and the rules: [`osfact/docs/design.md`](../osfact/docs/design.md); check a tree with `osfact check`.

| folder | what it holds |
|---|---|
| `qcom/` | parts shared by Qualcomm phones: `modem-userland` (the IPC router, the remote file system, TFTP for the DSPs) |
| `console/` | parts every device with a panel can take: `readable` (the console font chosen at boot from the panel's own size: kbd, Terminus, modetest and the `lpoco-console-scale` service) |
| `health/` | the health suite any device carries: `suite` (the `lpoco-health` runner and its generic checks, run once after boot by its service); `awake` (the keep-awake service: the kernel wake lock `lpoco-awake` held always - a systemd unit, or under OpenRC the script `lpoco-awake` of the `-openrc` subpackage) |
