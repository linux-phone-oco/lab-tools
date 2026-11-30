# parts: osfact parts shared by many phones

One file is one **part** - what one piece of an image needs, listed once - and its name is its path here without `.toml`
(`qcom/modem-userland` is `qcom/modem-userland.toml`). A device's own parts are in its lab's `parts/`; osfact looks a name up in
the device's folder, then the distribution's, then this one (`--commons`), and refuses a name found in two.
The words and the rules: [`osfact/docs/design.md`](../osfact/docs/design.md); check a tree with `osfact check`.

| folder | what it holds |
|---|---|
| `qcom/` | parts shared by Qualcomm phones: `modem-userland` (the IPC router, the remote file system, TFTP for the DSPs) |
