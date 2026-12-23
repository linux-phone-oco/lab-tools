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

    osfact pack now --device DEVICE.toml --distro DISTRIBUTION.toml --built DIR [--commons DIR] [--with PARTS] [--pins FILE] [--kept DIR] [--image NAME] --out OUT
    -> OUT/rootfs.img, OUT/root.tar.gz (the root tree gzipped, what a RAM install pushes), OUT/boot.img (the device's boot format), OUT/image-set.json, OUT/install.toml, OUT/packages, OUT/kept, and one install command

The root and the boot image can each be made alone, byte for byte as a pack makes them:

    osfact rootfs now --device DEVICE.toml --distro DISTRIBUTION.toml [--commons DIR] [--with PARTS] [--pins FILE] [--kept DIR] [--image NAME] --out OUT
    -> OUT/rootfs.img, OUT/image-set.json, OUT/packages, OUT/kept; no [boot] is asked for
    osfact boot now --device DEVICE.toml --built DIR [--image NAME] --out OUT
    -> OUT/boot.img, OUT/image-set.json

`image-set.json` is what a run hands to whatever puts its files on a device: each file's name, format, size and sha256,
the one device they are for (`compatible`, its codename), and the packages in them that may not be passed on
(`may_not_be_passed_on`, the set's version 2; `../README.md`, "A package that is only a file of the lab"). Nothing else
of osfact is needed to install them, and it says nothing of where a file goes. It is written last, and an earlier one is removed before a file it lists is written
again, so a set that is there is whole; it lists what its own run made and no other file of the folder, and two runs at once into one folder are not provided for. Its form is
`schema/image-set.schema.json` (`src/image_set.rs`); a reader refuses a version it does not know. Proof:
`tests/image_set.rs`, `tests/pack_kept_packages.rs` (a real build).

How a device is brought back is no fact of its images. A declaration that has neither `[install]` nor `[boot] back_wait`
is packed without a plan, which the pack says; one that has `[install]` must say `back_wait`, as before.

An image of the device may declare the sum of its root, beside its boot image's: `[images.NAME] root_sha256` of the
lab's `[images]` (the only key of that table osfact reads), the sha256 of `OUT/rootfs.img` - the raw ext4 image file
as it is, the file a `[[install.step]] write = "rootfs"` puts on its partition; not `root.tar.gz`'s. `pack --image NAME`
says the sum before it builds (a dry run too: it names the sum it will hold the root to) and, once the root is built,
refuses a root of another sum naming the image, the declared sum and the packed one, removing that `rootfs.img` and
writing no plan. Where no sum is declared for the image, or the pack names no image, it says the root's sum is not
declared and packs as before. Proof: `tests/pack_root_sum.rs`.

The root says the version of every package it holds: `usr/share/osfact/packages`, one line `package NAME VERSION`,
read from the format's own database once the install ran, and kept beside the images as `OUT/packages`. Of a package
installed from a file of the lab it says `file NAME SHA256 may-be-passed-on|may-not-be-passed-on` besides, and given
back as pins it holds the pack to that file. Kept with a
proven root's other inputs and given back (`--pins FILE`), it makes a later pack install exactly those versions: the
same inputs pack to the same bytes whatever the repositories gained since, and a version no repository holds any more
stops the pack naming it. A pack without `--pins` takes each package's newest, as before. A deb root is pinned by date
instead: its file starts with `date YYYYMMDDTHHMMSSZ`, a pack given it takes the archive of that date, and what apt
lists there is held to the pins before anything is installed.

An archive drops a version when the next one comes, so a pack also keeps the package files its root was installed
from, each as the archive served it, with their `SHA256SUMS` (`sha256sum -c` reads it), as `OUT/kept`: exactly the
files of the packages the root holds. apk downloads no package of installed size 0 while it installs (a package with
no files of its own, like `alpine-base`), so once the root is made the files are fetched from its repositories at its
versions (`apk fetch --recursive NAME=VERSION...`), and each is held to a trusted key and to the checksum the root's
own database records for it. An archive that moved on in between fails the pack, naming the package, and nothing is
kept. `--pins FILE --kept DIR` installs from such a folder and from no repository. The
folder holds each pinned package's file under the name the archive serves it (apk: `NAME-VERSION.apk`) and no other
file, each a regular file listed in its `SHA256SUMS`; whatever is missing, extra, not the file listed or no regular file
is named, all at once, before anything is built. Then `apk verify` holds each file whole to the keys the distribution
and its `[[repository]]` entries trust, and its architecture must be the root's or `noarch`. apk installs from a
repository, so one is made of the folder under `OUT/work/source` the way Alpine makes its own (`apk index
--rewrite-arch`), signed with a key that lives for that one pack - the root it makes is the bytes the archive's install
makes. It needs `openssl` on the host.

The archive drops the pinned build tools (apk.static, the keys package, the emulator) too. They are not the root's
packages, so `OUT/kept` holds them in `tools/`, with a `SHA256SUMS` of its own. A pack given `--kept` takes each one it
holds, checked against the distribution's pin as a download is; one it does not hold is fetched as before (from the
mirror or the pin's `kept` address), and the pack says so.

A deb root is kept by the same rules, with three differences (`src/deb.rs`). Its install reads the files from a
folder, so osfact fetches each one itself and holds it to the sha256 the archive's signed index says before anything
reads it: what is kept is those files, nothing is fetched after the builds, and there is no record in the root to
hold them to beyond their names and versions. Its folder also holds the signed `InRelease` and `Packages.xz` it was
resolved from (`N.SUITE.InRelease`, `N.SUITE.COMPONENT.ARCH.Packages.xz`), so apt reads it as it read the archive:
no index is made and no key of ours signs one. And its `tools/` holds the whole tool folder - the base, every package
added to it, the keys package, the emulator - with `tools.toml`, the list that names them. A pack given `--kept` is
held to the distribution's `[tools]` pins: where the list names other files it is refused, naming them, unless
`--kept-tools` asks for the kept ones, which the pack then says.

The kept folder may be the only copy of a dropped version, so one already in OUT is never changed. A pack into an OUT
that has one is refused before anything is built unless its `--pins` name exactly those files (and, with `--kept`, its
`SHA256SUMS` lists the same ones): a pack without `--pins` needs another OUT. A new one is written through
`OUT/kept.partial`, renamed when whole, once every image is made and the root held to its declared sum: a refused pack
keeps nothing. Proof: `tests/pack_kept_packages.rs`.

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
   Once an activation is read back the bootloader is asked the tries it gives the slot - `fastboot getvar
   slot-retry-count:SLOT`, `slot-unbootable:SLOT`, `slot-successful:SLOT` - and the run says them (`slot a after
   set_active: retry count 1, unbootable no, successful no`; the log holds the bootloader's own lines). They are
   said, never judged: how many tries a `set_active` gives is the device's own, and one the bootloader does not
   name is said `not known` (what a phone printed: tests/fixtures/slot).
   The ways are the ones google-walleye-lab proved by hand first (its procedures/install-rootfs-on-the-pixel-2 and
   install-boot-on-the-pixel-2); what those check beyond this - the battery, a stored backup, the GPT read before
   and after a slot switch - stays the lab's, run around the plan.
   A failing step - and a good run with `after = "way-back"` - sets the slot the device ran from active again once
   an activation was sent, reads that back, restarts the device and confirms `back_on`; where the slot cannot be set
   back nothing is restarted and the error says what to do by hand. Without `[install.android]` the steps are read
   and no plan is made, and pack says so.
7. **the start from the slot written** (`src/slot_start.rs`): a last declared step `start = "{other}"` (after the
   `activate`, `via = "fastboot"`) sends the device out of its bootloader once the bootloader names the slot
   written; its image must answer on `[install.connection]`, and from that answer the plan keeps the lease of the
   image packed (`[install.lease.IMAGE]`, `--image`). The answer says nothing of which slot the image started from,
   and a bootloader that fell back to the other one would have the root entered on the partition written while the
   old slot's image runs: `[install.connection]` may declare `started_slot`, one shell line (`sh -c`) the started
   image's own shell runs once it answers, before anything of the root's entry is sent, that prints the slot it
   started from as a suffix, `_a` or `_b` (read as Android's `ro.boot.slot_suffix` is). It must name the slot
   written and activated: another slot, an answer that names none or a line that ends with another status than 0
   ends the run there with both slots (or what was said) in the error, and the way back is the one for any failed
   entry. How an image says it is the device's own fact (a kernel's command line, a device tree), so the line is
   declared, never osfact's; where it is not, the dry run says the slot is not asked (not known). A start that
   hands nothing over (`hand_over = false`), a boot from RAM and a plan without a `start` refuse the key.
   `[install.partition_root]` (`partition`, a place a step wrote;
   `path`; `overlay_size_mib`; `command`; `check`; `check_wait`) then enters the root on that partition: found by
   the name the kernel says (`PARTNAME=` in `/sys/class/block/*/uevent`: a ramdisk has no udev), mounted read-only
   at `PATH.lower` under an overlay whose upper layer is a tmpfs at `PATH.overlay` - nothing is written to the
   device beyond the declared writes - and handed over to by switch-root; the check answers over
   `[install.root_connection]`. The handover is the line `switch_root PATH COMMAND` in the image's shell, in the
   foreground with its words kept; a pushed root's switch-root is the same line. One that fails at once - no
   `COMMAND` in the root - ends the run there with its status and what it said: the root's sshd is not waited
   for, and the way back is the one from before the handover. One that hands over takes the shell with it, and
   its lost answer is no failure. What walleye's image said to each: tests/fixtures/switch-root.
   A restart alone would start the slot written again, so the way back first brings the device to its bootloader: `[install.way_back.to_bootloader]` (`file`, `sha256`, `to`, `command`) is a tool
   of the device's lab (the host's file is held to its sha256 before anything is written, and `command` runs the
   file at `to`), sent over the root's ssh, checked there by sha256 and run, the lease kept until then; then the slot is set back, read
   back, and the device restarted and confirmed by `back_on`. The table may also declare a receiver, `port` and
   `receive` together (as an `[install.root]` push does: `receive = "nc -l -p 9002"`, its standard output written to
   `to`): the tool is then sent through the started image's own shell - the receiver started there, the file sent
   to its port, `sha256sum` read back and held to the declared one, `chmod +x`, the command run - where the root has
   not taken over (a partition not named, a mount that fails: the device ends in its bootloader, the slot set back
   and read back, and is restarted), and after the root's ssh did not take where a handover was sent and did not
   happen (a handover that did not happen leaves the image's shell alive; the error names both failures if both
   fail). With a receiver the table needs no `[install.partition_root]`. Where no receiver is declared, the root has
   not taken over, the tool cannot be sent or the bootloader does not answer, nothing is restarted and the error
   says the hand step; `after = "way-back"` is refused without the table. What these tables say belongs to a plan
   with a `start` and is refused in one without.
   A start that says `hand_over = false` (in the device's `[[install.step]]`, and so in the plan's
   `[[install.slot_step]]`) starts the device the same way, hears its image answer on `[install.connection]` and
   then leaves it to itself: no lease is kept, no root entered, nothing sent - the dry run lists it as `start from
   {other} with no hand-over`. Its plan carries none of a hand-over's tables (`[install.lease]`,
   `[install.root_connection]`, `[install.partition_root]`, `[install.way_back.to_bootloader]`: each is refused
   by its name in a plan; pack leaves a declared lease and root connection out and refuses the other two) and its
   `after` is "stay"; a start that fails says the hand step, as one with no tool declared does. A boot left to end
   by the image's own means - a slot's fall-back by its retry count - is shown with it (asked by
   google-walleye-lab, whose procedure made such a plan by hand).
   One declaration says both installs of a device: a start step that hands over and says `also_left_to_itself =
   true` packs a second plan, `install-steps-left-to-itself.toml`, beside `install-steps.toml` - the same writes,
   activation and start, the start with `hand_over = false`, none of a hand-over's tables and `after` "stay",
   whatever the declaration's `after` says of the hand-over (`plan::left_to_itself_plan_text`; the pack names the
   file). `--image` does not reach it: no lease is kept, so an image whose init reads one ends its boot by itself. The key is a start's, reaches no plan, and is refused beside `hand_over = false` (that start is left to
   itself already); `hand_over = false` beside a declared `[install.partition_root]` stays refused.
   Not known yet, a phone's keeper run says them: that the started image answers as after a boot
   from RAM, that its busybox mounts the overlay as written, and how long each wait is. Not carried out: a chroot
   into the partition, a root written to the partition's overlay, and a proof from the image itself of which slot
   it started from (its connection answering is the sign today).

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
