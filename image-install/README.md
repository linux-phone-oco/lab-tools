# image-install - a device's image files, put on the device

It takes the image set a run of osfact wrote (`image-set.json`, with the files it lists beside it) and the `[install]` of
the device's declaration (device.toml), makes the plans, runs them and takes the device back when a step fails. It
depends on no osfact and no lpoco crate (`tests/sides`, `tests/boundary.rs`); it has its own version and tag prefix
(`image-install-v*`). The set's types are the crate `image-set`, which both sides use.

    image-install check --device DEVICE.toml [--image NAME] [--plan FILE]
    -> nothing written: [install] reads, its way back has a wait, a plan can be made (of the image named, or of each image that declares a lease), a plan's declaration reads as when it was made and its images are the files whose sha256 it names
    image-install plan now --device DEVICE.toml --set DIR/image-set.json [--dry-run]
    -> DIR/install.toml, and where the device declares [[install.step]], DIR/install-steps.toml and DIR/install-steps-left-to-itself.toml, each with the command that runs it
    image-install run now --plan DIR/install.toml [--dry-run]
    image-install schema --kind install

Of the declaration it reads `[device]` (`codename`, `arch`, `serial_env`), `[boot] back_wait` and `[install]`; every
other table is someone else's and is passed over. The set names the one device its files are for: a set for another
device is refused. The image's name is the set's (`osfact pack --image NAME`), and `[install.lease.NAME]` is its lease.

A plan names each file by its path and sha256. `run now` reads every one of them before it touches the device and
refuses a plan that names other bytes, so make the plan again after every pack.

## The declaration a plan was made from

A plan holds the declaration's values as they were when it was made (the way back, the places written, the waits), so
it names the declaration:

    [install.declaration]
    path = "/lab/device.toml"      # the file `plan --device` named, absolute
    values_sha256 = "..."          # of what image-install reads of it, not of the file's bytes

The sum is of `[device]`, `[boot] back_wait` and `[install]` as JSON with each table's keys in order: a comment, the
order of keys, another table and another key of `[boot]` change nothing. `run now`, before it touches the device, its
dry run and `check --plan` read the file again and say which of these holds:

| the file | what happens |
|---|---|
| reads as when the plan was made | said; the plan runs |
| reads differently, or no longer reads | refused: make the plan again |
| is not there (another host, a removed worktree) | said, **not checked**; the plan runs |
| is not named (a plan made by hand, or by an image-install before this) | said, **not checked**; the plan runs |

An image-install from before this key refuses a plan that names its declaration (a key it does not know), so plan
and run by one release.

## Where `run now` runs

A run holds a phone, so it does not wait behind builds. A host may keep the agents' processes to some of its CPUs
(lab-machine's `systemd/agents.slice`, or an affinity set on the app running). A `run now` so held first takes its own
place in a scope of its own, `systemd-run --user --scope --slice=app.slice`, with `taskset` on every CPU online, and
says so in one line. Its process id and group, input, output, exit status, signals and environment are as before
(but systemd's `INVOCATION_ID`, the new scope's, and `IMAGE_INSTALL_STEPPED_OUT`, its own mark against doing it
twice). A stop of whatever started it by its cgroup no longer reaches it; a signal to its process id or group does.
Where it cannot (no user systemd, as in a container) it says
`cannot step outside (why)` and runs where it is. A run that is not held stays, a `devlab job`'s unit included, and so
do `--dry-run`, `check`, `plan`, `schema` and `--help`. Proof: `tests/outside.rs`.

## Coming from osfact's install (lab-tools, landing 4 of the cut)

What changes in a lab's procedures and scripts:

| before | now |
|---|---|
| `osfact pack now ... --out OUT` packed the images and wrote the plans | `osfact pack now ... --out OUT`, which ends with `pack folder: DIR` (a folder in OUT named by its content), then `image-install plan now --device DEVICE.toml --set DIR/image-set.json` |
| `osfact install now --plan FILE [--dry-run]` | `image-install run now --plan FILE [--dry-run]` |
| `osfact pack` refused a bad `[install]` before it built | ask `image-install check --device DEVICE.toml [--image NAME]` before the pack; the pack reads no `[install]` |
| every `osfact pack` wrote the plans again, so a plan never fell behind device.toml | make the plan again after every pack and after every change to what image-install reads of device.toml: `run now` refuses the plan until then ([the declaration a plan was made from](#the-declaration-a-plan-was-made-from)) |
| a plan was made only from a device.toml `osfact check` passes | `image-install plan` reads `[install]` alone: ask `osfact check --device DEVICE.toml` too, as before a pack |
| `osfact pack` refused to go on without `--image` where a lease is declared | `image-install plan` refuses, after the pack: give the pack its `--image` |
| `osfact compose`, `verify`, `ramdisk`, `rootfs` and `boot` refused a bad `[install]` | they read none of it |
| `osfact install now` took the plan's sums as they were | `image-install run now` first reads each image of the plan and refuses one that is not the file named |
| `osfact check --device F` read `[install]` too; `osfact check --plan F` | `image-install check --device F [--plan F]` |
| `osfact schema --kind install` | `image-install schema --kind install` |
| `osfact/schema/declaration.schema.json` described `[install]` | it does not; `manifest/device.schema.json` (lpoco-manifest's) does |

What stays: device.toml as it is, the plan files byte for byte (but for `[install.declaration]`, added since), what a
dry run lists, what a run does on the device, and `install.log` beside the plan. A lab gets the binary as it got osfact's, from the release `image-install-vX.Y.Z`.

## What a plan does

1. **the boot from RAM**: `install.toml` - with `[install.connection]`, `[install.root]` and `[install.way_back]` declared: the boot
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
2. **the declared steps**: `install-steps.toml`, beside `install.toml`, where the device declares `[[install.step]]`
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
   and no plan is made, and `plan` says so.
3. **the start from the slot written** (`src/slot_start.rs`): a last declared step `start = "{other}"` (after the
   `activate`, `via = "fastboot"`) sends the device out of its bootloader once the bootloader names the slot
   written; its image must answer on `[install.connection]`, and from that answer the plan keeps the lease of the
   image (`[install.lease.IMAGE]`, by the name the set gives the image). The answer says nothing of which slot the image started from,
   and a bootloader that fell back to the other one would have the root entered on the partition written while the
   old slot's image runs: `[install.connection]` may declare `started_slot`, one shell line (`sh -c`) the started
   image's own shell runs once it answers, before anything of the root's entry is sent, that prints the slot it
   started from as a suffix, `_a` or `_b` (read as Android's `ro.boot.slot_suffix` is). It must name the slot
   written and activated: another slot, an answer that names none or a line that ends with another status than 0
   ends the run there with both slots (or what was said) in the error, and the way back is the one for any failed
   entry. How an image says it is the device's own fact (a kernel's command line, a device tree), so the line is
   declared, never image-install's; where it is not, the dry run says the slot is not asked (not known). A start that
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
   by its name in a plan; `plan` leaves a declared lease and root connection out and refuses the other two) and its
   `after` is "stay"; a start that fails says the hand step, as one with no tool declared does. A boot left to end
   by the image's own means - a slot's fall-back by its retry count - is shown with it (asked by
   google-walleye-lab, whose procedure made such a plan by hand).
   One declaration says both installs of a device: a start step that hands over and says `also_left_to_itself =
   true` makes a second plan, `install-steps-left-to-itself.toml`, beside `install-steps.toml` - the same writes,
   activation and start, the start with `hand_over = false`, none of a hand-over's tables and `after` "stay",
   whatever the declaration's `after` says of the hand-over (`plan::left_to_itself_plan_text`; `plan` names the
   file). The image's name does not reach it: no lease is kept, so an image whose init reads one ends its boot by itself. The key is a start's, reaches no plan, and is refused beside `hand_over = false` (that start is left to
   itself already); `hand_over = false` beside a declared `[install.partition_root]` stays refused.
   Not known yet, a phone's keeper run says them: that the started image answers as after a boot
   from RAM, that its busybox mounts the overlay as written, and how long each wait is. Not carried out: a chroot
   into the partition, a root written to the partition's overlay, and a proof from the image itself of which slot
   it started from (its connection answering is the sign today).


## Install a release

Each release `image-install-vX.Y.Z` carries the x86_64 binary and its hash (`.github/workflows/assets.yml`):

    gh release download image-install-vX.Y.Z --repo linux-phone-oco/lab-tools --pattern 'image-install-x86_64*' --dir DIR
    (cd DIR && sha256sum -c image-install-x86_64.sha256) && install -m 755 DIR/image-install-x86_64 ~/.local/bin/image-install
    image-install run now --plan install.toml --dry-run

A keeper pins the version and checks the sha256 before it runs the binary.
