# osfact: what it is, its boundary, its way out

Decided in linux-phone-oco/docs, decision `2026-11-27-osfact-own-rust-in-lab-tools` (research
`osfact-how-it-stands`, `osfact-image-builders-landscape`); the author's words in session log rows
`2026-11-27-author-image-factory-any-distro` and `2026-11-27-author-os-factory-any-device`.

## Map

| file | what it holds |
|---|---|
| `README.md` | what osfact is, its boundary, its way out |
| [`design.md`](design.md) | the design of what it reads: device, distribution, parts, image - the words, the files, and why they are data |

## What it does

    osfact pack now --device DEVICE.toml --distro DISTRIBUTION.toml --built DIR [--commons DIR] [--with PARTS] [--pins FILE] [--image NAME] --out OUT
    -> OUT/rootfs.img, OUT/root.tar.gz (the root tree gzipped, what a RAM install pushes), OUT/boot.img (the device's boot format), OUT/install.toml, OUT/packages, and one install command

The root says the version of every package it holds: `usr/share/osfact/packages`, one line `package NAME VERSION`,
read from the format's own database once the install ran, and kept beside the images as `OUT/packages`. Kept with a
proven root's other inputs and given back (`--pins FILE`), it makes a later pack install exactly those versions: the
same inputs pack to the same bytes whatever the repositories gained since, and a version no repository holds any more
stops the pack naming it. A pack without `--pins` takes each package's newest, as before. apk installs pins today;
a deb distribution refuses them until its adapter does (docs item osfact-deb-pack-installs-pinned-versions).

Three inputs, one output:

- **the device's declaration** - the tables osfact reads of a device.toml: `[layer]` (kernel, dtbs, firmware,
  initramfs modules, files), `[boot]` (the boot format and its values), `[install]` (the steps that put an image on
  the device). The lab's own tables (connections, procedures, health) are not osfact's and it ignores them.
- **a distribution file** - data, not code: the base's name, its package format (apk, deb, rpm, archlinux), its
  repositories and keys, its init and its package set. No distro is named in osfact's code; a format is.
- **the parts** - what each piece of the system needs, listed once (`parts/NAME.toml`: packages and services by neutral name, files, kernel config, health checks, the run that proved it). The device's proven parts enter by themselves, the lab's and the unproven ones when named (`--with`); composing adds lists, refuses a value set two ways naming both, and pulls a part's `needs` once (design.md section 7). The built kernel, ramdisk and dtb files are `--built DIR`.

Its stages, each a format- or device-neutral step with one adapter per format or per boot format:

1. **root tree**: the format's own installer, run as the root of a user namespace of the build (`unshare --map-auto --map-root-user --mount`, the user's subordinate ids), so the packages' own install scripts and triggers run - `apk --root --initdb` (apk.static) first; when the root is for another machine kind the namespace mounts its own binfmt_misc (Linux 6.7 and later) and registers the profile's pinned user-mode emulator (`[[emulator]]`, flag F), nothing on the host; a profile's own repositories (`[[repository]]`: https address and public key, given to apk as `-X` with the key added to a copy of the keys dir it trusts) install packages Alpine does not have;
2. **tidy**: what the scripts leave that names the build or one machine goes - the tools' backup files, the build records, the profile's `per_machine` files emptied or removed (`per_machine_form`), the shadow file's last-change day fixed - and what the profile declares is made: service links (`[[enable]]`), files (`[[file]]`), links of a list (`[[link_list]]`, for a package whose scripts cannot run), then - for an init that switches a unit on by a preset - the image's preset applied to the units it names and no other, and each then asked to be on (`systemctl --root TREE preset --preset-mode=enable-only UNIT...`, `is-enabled UNIT`: the root's machine id is left empty, so its boot is not a first boot and applies no preset itself; the host's `systemctl` is asked for before the install), and the paths the root must have (`required_paths`);
3. **file system**: the tar of the tree is written inside the namespace (the owners are the scripts'), `mke2fs -d` reads it, fixed times and UUID, built twice and compared;
4. **boot artifact**: the device's boot format - `android-bootimg` (header, appended dtb, AVB footer), `efi`;
5. **install**: `install.toml` - with `[install.connection]`, `[install.root]` and `[install.way_back]` declared: the boot
   from RAM, the push of `root.tar.gz` (its sha256 checked on the device) and its entry by chroot, nothing written to the
   device; without them the boot alone (its fastboot way back is confirmed too when `[install.way_back]` declares only `back_on`). Each step a write of one output to one named place by one transport, the
   device's `[install]` with the output's sha256 - and the command that runs it.
   The way back is confirmed, not only sent: `[install.way_back] back_on` is a host command (argv, `{serial}` the
   device's serial) tried until it ends with status 0 within the way back's `wait`; a run whose way back was sent and
   not answered says so, naming it. Every value that reaches a device shell line is one literal word: paths are
   quoted, a command (`receive`, `command`) is split by shell quoting rules and each word quoted (a `;` or
   `$(...)` in it is an argument), and a value that cannot be quoted (a line break, a NUL, an unclosed quote) does not
   read. Two values are one shell line, run as written: the way back's `command` (a restart line, `sync; echo b > ...`)
   and the `check` (told to the device as `sh -c LINE`, so `&&`, `||` and a pipe join commands; refused at read when empty,
   with a control character or with a quote that does not close).
   The root's kernel filesystems are declared too: `[install.root] binds = ["proc", "sys", "dev"]` (also `dev-pts`, `run`) are mounted into it, in that order, after it is unpacked and before the chroot (a services-running root needs them); a mount that fails stops the step naming it. The way back restarts the phone, which ends them.
   After every step succeeded the run leaves the phone where `[install] after` says: `"stay"` (the default; a real install stays, and the run says the root stays) or `"way-back"`, which needs `[install.connection]` (a way back via shell; a boot-only plan is refused) (a test run returns: the way back is sent - over the root connection after a switch-root - and confirmed by `back_on`, else the run fails naming it).
   A phone that is in Android is brought to fastboot before step 1 when `[install.from_android]` declares how (`probe`, `reboot`, `fastboot`: host commands as argv, `{serial}` the serial; `wait` seconds for fastboot after `reboot`): a phone already in fastboot is left, one in Android is sent to its bootloader and waited for, one that answers neither - or never reaches fastboot within `wait` - stops the run before any boot, naming it (nothing was booted, so no way back runs).
6. **the declared steps**: `install-steps.toml`, beside `install.toml`, where the device declares `[[install.step]]`
   and `[install.android]` (`stage`, `by_name`, `wait`, `write_wait`), `[install.from_android]` and the way back's
   `back_on`. `install.toml` tries the images from RAM and writes nothing; this plan writes them
   (`[[install.slot_step]]`, `src/slot.rs`): each declared `write` of an output to `NAME_{other}` - a partition of the
   slot the device is NOT on, the only place that parses - by `android-dd` (staged on Android, one `dd` as root) or
   `fastboot` (`fastboot flash`), and `activate = "{other}"` (`fastboot set_active`). `{other}` is read at the run by
   the bootloader and by Android, and nothing is written before the two agree; every write is read back from the
   device by sha256 (a flash from Android, after a restart) and an activation by the bootloader's own current slot.
   The ways are the ones google-walleye-lab proved by hand first (its procedures/install-rootfs-on-the-pixel-2 and
   install-boot-on-the-pixel-2); what those check beyond this - the battery, a stored backup, the GPT read before
   and after a slot switch - stays the lab's, run around the plan.
   A failing step - and a good run with `after = "way-back"` - sets the slot the device ran from active again once
   an activation was sent, reads that back, restarts the device and confirms `back_on`; where the slot cannot be set
   back nothing is restarted and the error says what to do by hand. Without `[install.android]` the steps are read
   and no plan is made, and pack says so. Not carried out yet: a start from the slot written and the entry of a
   root on a partition (docs item osfact-starts-from-the-slot-it-wrote) - a plan of slot steps has no other step.

## The boundary

osfact depends on no lpoco crate, in any dependency section (`tests/boundary.rs` reads `cargo tree`). What it
needs of today's lpoco crates moves into it and lpoco takes it from here: the device-neutral tables of
lpoco-manifest (`[layer]`, `[boot]`), lpoco-layer's per-format packing, lpoco-bringup's boot image and AVB
writers. Lab work stays in lpoco: reaching a device, its keeper's lease, attended procedures (a lab's install
procedure reads osfact's `install.toml`), Nix fixed-output caching (`lpoco bringup ensure` wraps an osfact build).

## Its way out: when osfact leaves for grenudi/os-factory

It moves to its own repository, history kept (`git filter-repo --path osfact/`), when one of these is true:

- a second user outside linux-phone-oco builds an image with it (another project, a device that is not ours);
- a device that is not a phone is served by it (a board, a laptop), so its users are no longer lab-tools' users;
- the author says so.

Until then it lives here to use lab-tools' conveyor (CI, release-plz, land, the records) instead of a second one.

## Install a release

Each release `osfact-vX.Y.Z` carries the x86_64 binary and its hash (`.github/workflows/assets.yml`):

    gh release download osfact-vX.Y.Z --repo linux-phone-oco/lab-tools --pattern 'osfact-x86_64*' --dir DIR
    (cd DIR && sha256sum -c osfact-x86_64.sha256) && install -m 755 DIR/osfact-x86_64 ~/.local/bin/osfact
    osfact install now --plan install.toml --dry-run

A keeper pins the version and checks the sha256 before it runs the binary.
