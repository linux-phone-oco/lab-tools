# image-install - a device's image files, put on the device

It takes the image set a run of osfact wrote (`image-set.json`, with the files it lists beside it) and the `[install]` of
the device's declaration (device.toml), makes the plans, runs them and takes the device back when a step fails. It
depends on no osfact and no lpoco crate (`tests/sides`, `tests/boundary.rs`); it has its own version and tag prefix
(`image-install-v*`). The set's types are the crate `image-set`, which both sides use.

    image-install check --device DEVICE.toml [--image NAME] [--plan FILE]
    -> nothing written: [install] reads, its way back has a wait, a plan can be made (of the image named, or of each image that declares a lease), a plan's declaration reads as when it was made and its images are the files whose sha256 it names
    image-install plan now --device DEVICE.toml --set DIR/image-set.json [--dry-run]
    -> DIR/install.toml; where the device declares [[install.step]], DIR/install-steps.toml and DIR/install-steps-left-to-itself.toml; where it declares [install.partition_write], DIR/install-write.toml; each with the command that runs it
    image-install plan now --put-back --device DEVICE.toml --set DIR/image-set.json [--dry-run]
    -> only the plans that put a composition back or repair one: DIR/install-steps-put-back.toml and DIR/install-write-put-back.toml ("A plan that puts back goes on", below)
    image-install run now --plan DIR/install.toml [--dry-run]
    image-install probe now --device DEVICE.toml [--json] [--dry-run]
    -> a slot write's own script run on the phone against files the probe makes, never a partition (below)
    image-install schema --kind install|probe

Of the declaration it reads `[device]` (`codename`, `arch`, `serial_env`), `[boot] back_wait`, `[install]`, of
`[procedures.promote]` its `kept_slot` and, with `[install.battery]`, of `[health]` its `battery_floor_mv`; every
other table is someone else's and is passed over. The set names the one device its files are for: a set for another
device is refused. The image's name is the set's (`osfact pack --image NAME`), and `[install.lease.NAME]` is its lease.

A plan names each file by its path and sha256. `run now` reads every one of them before it touches the device and
refuses a plan that names other bytes, so make the plan again after every pack. A plan's first line is `#:schema`, the
JSON Schema of what reads it at the release's tag (`schema/install.schema.json`), so an editor and a check read it.

## The declaration a plan was made from

A plan holds the declaration's values as they were when it was made (the way back, the places written, the waits), so
it names the declaration:

    [install.declaration]
    path = "/lab/device.toml"      # the file `plan --device` named, absolute
    values_sha256 = "..."          # of what image-install reads of it, not of the file's bytes

The sum is of `[device]`, `[boot] back_wait`, `[install]`, `[procedures.promote] kept_slot` (where declared) and,
with `[install.battery]`, `[health] battery_floor_mv`, as JSON with each table's keys in order: a comment, the order of
keys, another table and another key of `[boot]`, `[health]` or `[procedures]` change nothing. `run now`, before it touches the device, its
dry run and `check --plan` read the file again and say which of these holds:

| the file | what happens |
|---|---|
| reads as when the plan was made | said; the plan runs |
| reads differently, or no longer reads | refused: make the plan again |
| is not there (another host, a removed worktree) | said, **not checked**; the plan runs - but a plan of writes, and one that goes on past the battery's floor, is refused |
| is not named (a plan made by hand, or by an image-install before this) | said, **not checked**; the plan runs - but a plan of writes, and one that goes on past the battery's floor, is refused |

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

A `run now` (and a `probe now`) whose output is a caller's pipes then holds its own: a pipe of its own, copied to the
caller by a thread. A caller that dies mid-run changes nothing of the run: the same steps, the same way back, the same
exit status. `install.log` says once that the caller no longer takes the output, and ends a failed run with
`the run failed: ...`, which says what stands on the device. A terminal or a file is not taken. The pipe lasts as long
as the run: a program that inherited it and writes after the run is killed finds nobody there. Proof:
`tests/outlives_its_caller.rs`.

## The battery's floor

A phone whose battery sags during a write to a partition it starts from can be left with half of it. Where the
declaration says which variable of the bootloader answers the battery, every plan holds the device's floor there:

    [health]
    battery_floor_mv = 3700          # the device's one declaration of its floor (the lab's table)

    [install.battery]
    variable = "battery-voltage"     # what `fastboot getvar` of it answers: a decimal number of millivolts

    [install.battery.ok]             # only where the bootloader also says whether the charge is enough
    variable = "battery-soc-ok"      # asked after the voltage
    word = "yes"                     # the answer that says it is: any other is not passed

A plan carries these, as `[install.battery]` `variable`, `floor_mv` and `ok`. As soon as the device answers in
fastboot, before anything else is read from it or sent to it - at each arrival: the first, and each one after a step
in Android - the run asks `fastboot getvar VARIABLE`. At or above the floor, and with the declared word where `ok` is
declared, it goes on (the log holds the bootloader's lines). Under the floor, with another word, or where no answer in
time has the line `VARIABLE: VALUE`, the floor is not passed and the run refuses: nothing more is written, the error
says the answer or that it is not known, what it was held to and what was written, and the way back is taken (a plan
of writes whose way back ends in the bootloader is sent no restart). One form is read, the one a bootloader was
captured giving of its voltage (tests/fixtures/slot): another, as `3812mV`, is not known. No output of
`battery-soc-ok` is captured yet (SOURCES.md there). The dry run says what it asks, against what, and which of the two
the plan does with an answer that does not pass.

The way back's own trips to the bootloader ask nothing: a refusal there would leave the slot written the active one;
what it writes is the slot's flag, no partition. The voltage is read on arrival, not during a write: the floor is the
margin for the writes that follow. Without `[install.battery]` nothing is asked, a `[health]` floor alone included.

### A plan that puts back goes on

A phone whose storage is half written is worse off refused than tried on a battery that is low or not known. So a plan
that puts a composition back, or repairs one, says so:

    [install.battery]
    variable = "battery-voltage"
    floor_mv = 3700
    not_passed = "goes on"           # left out, it is "refuses"

Only `image-install plan now --device FILE --set FILE --put-back` writes it. It makes
`install-steps-put-back.toml` and `install-write-put-back.toml` of the set and no other plan; without `--put-back` no
plan says it, and no declaration can. A declaration without `[install.battery]` holds no floor, so `--put-back` is
refused of it: its plain plans put back as they are. The word is under the sum of the declaration the plan holds: a
hand that writes it in, or takes it out, is told `[install.battery] not_passed was changed after the plan was made`,
and a going-on plan whose declaration cannot be read again is not run.

Such a run asks as any other and refuses for no answer. It says each in its words and in `install.log` - `battery: the
bootloader says 4367 mV, at or above the floor of 3700 mV`, or `the battery is under the floor: ...; the plan says
[install.battery] not_passed = "goes on": the run goes on`, or `the battery's voltage is not known (...)` with the same
end - so a log says which of the two a run was.

An image-install from before this refuses a declaration or a plan that has the table or these keys, naming it.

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
   A phone that runs a system - Android, or a root of the lab's own that its commands reach; the table's name is from the first - is brought to fastboot before step 1 when `[install.from_android]` declares how (`probe`, `reboot`, `fastboot`: host commands as argv, `{serial}` the serial; `wait` seconds for fastboot after `reboot`; `probe_wait`, optional, 1 to 120: seconds one run of `probe` may take before it is ended, for a probe that is slow to answer - not said, 5 where the run looks once for where the phone is, 10 for each try of a wait for the system to answer): a phone already in fastboot is left, one the probe answers on is sent to its bootloader and waited for, one that answers neither - or never reaches fastboot within `wait` - stops the run before any boot, naming the command that did not answer and the time it had (nothing was booted, so no way back runs).
2. **the declared steps**: `install-steps.toml`, beside `install.toml`, where the device declares `[[install.step]]`
   and `[install.android]` (`stage`, `by_name`, `wait`, `write_wait`, `stall_wait`), `[install.from_android]` and the way back's
   `back_on`. `install.toml` tries the images from RAM and writes nothing; this plan writes them
   (`[[install.slot_step]]`, `src/slot.rs`): each declared `write` of an output to `NAME_{other}` - a partition of the
   slot the device is NOT on, the only place that parses - by `android-dd` (staged on Android, written by `dd` as
   root) or `fastboot` (`fastboot flash`), and `activate = "{other}"` (`fastboot set_active`). `{other}` is read at the
   run by the bootloader and by Android, and nothing is written before the two agree; every write is read back from
   the device by sha256 (a flash from Android, after a restart) and an activation by the bootloader's own current
   slot.
   `write_wait` holds each send whole (`adb push`, `fastboot flash`: neither says how far it is). A script on the
   phone that hashes, writes or reads back has no total: it says each 16 MiB it has done, is given up once it
   finishes no further one for `stall_wait` seconds (60 where not said; the measure is under the writes below), and
   how far it is is said every 10 s while it goes on. At its default neither this key nor `read_stall_wait` is
   written into a plan, so a plan that says nothing of them is byte for byte one without them.
   Before anything of an image is sent, the device says how large the partition is - `blockdev --getsize64` in
   Android for `android-dd`, `fastboot getvar partition-size:NAME` in the bootloader for `fastboot` - and an image
   larger than that is refused with both sizes and the partition named, nothing written to it; one as large as the
   partition is written, and a size the device does not say refuses too; an Android sparse image is refused:
   `fastboot flash` would write what it expands to, which its file's size does not measure, and `dd` the sparse file's
   own bytes, which are not the image. Every step's image is held to its partition before the first write - a
   `fastboot` step's size asked while the bootloader is read for the slot, an `android-dd` step's once the device is in
   Android - so a later image that does not fit writes nothing at all; each step asks again as it comes, and a
   `fastboot` step holds its file to the plan's sha256 again right before the flash, which opens it anew.
   A step that fails says what the run wrote before it, partition by partition (`new`, `as before`, or `not known`
   where a write was sent and not read back as the image) and whether a `set_active` was sent.
   (`[install.partition_write]` holds the same by the declared size: the image is no larger than it, and the
   device's partition is exactly it.)
   **Which slot may be written** is refused by the run, before anything is pushed or written. A plan of slot steps
   names `target_slot`, or it is not run: the device is asked nothing; its dry run says so first and fails, and
   `check --plan` and lpoco-promote refuse it when they read it. The other refusals come after the slot is read, which
   restarts a device found in Android to its bootloader and back.
   (`[install.partition_write]` writes no slot's partition at all: a partlabel ending `_a` or `_b` is refused.)
   - `[install] target_slot = "a"` (or `"b"`), the slot the plan writes, is in the plan: the run is refused where the
     device runs from that slot, so a plan made to write `a` from `b` does not write `b` when `a` runs.
   - `[procedures.promote] kept_slot` (the declaration's, the same one lpoco-promote reads; the plan carries it as
     `[install] kept_slot`) is never written: a run whose `{other}` is that slot is refused, and a `target_slot` equal
     to it makes no plan and reads no plan.
   - A current slot that cannot be read, or that the bootloader and Android name differently, refuses too.
   The refusal names the plan's target, the slot the device runs from and the kept slot. Changing `kept_slot` in the
   declaration makes the plan's sum differ, so the plan is made again - as is one an earlier release made from a
   declaration with a kept slot. Where the declaration is read again, a plan of slot steps whose `target_slot` or
   `kept_slot` is not the declaration's is refused; where it is not read (gone, or a plan that names none), the run
   holds only what the plan itself says.
   `tests/slot_write_vm.rs` runs walleye's declared steps on a virtual machine's disk laid out as walleye's (GPT,
   partition labels, `boot_*` 32 MiB, `system_*` 2684354560 bytes): a wrong name and an image one block larger than
   `boot_a` write nothing to it, one as large is written and read back by either way, and the slot run from is byte
   for byte untouched. Stood in there, so not shown: `adb` and `fastboot`, the bootloader's own `getvar` and `flash`,
   and Android's toybox and mksh.
   Not covered: a slot's writes are held no time before the first. An `android-dd` or a `fastboot` step asks no room
   under a lease's `hard_limit`, as a write by name does (below); its script is given up only where it stands still
   (`stall_wait`), its send only past `write_wait`.
   Once an activation is read back the bootloader is asked the tries it gives the slot - `fastboot getvar
   slot-retry-count:SLOT`, `slot-unbootable:SLOT`, `slot-successful:SLOT` - and the run says them (`slot a after
   set_active: retry count 1, unbootable no, successful no`; the log holds the bootloader's own lines). They are
   said, never judged: how many tries a `set_active` gives is the device's own, and one the bootloader does not
   name is said `not known` (what a phone printed: tests/fixtures/slot).
   The ways are the ones google-walleye-lab proved by hand first (its procedures/install-rootfs-on-the-pixel-2 and
   install-boot-on-the-pixel-2); what those check beyond this - a stored backup, the GPT read before and after a slot
   switch, the battery where no `[install.battery]` asks for it ([its floor](#the-batterys-floor)) - stays the lab's,
   run around the plan.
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
   the name the kernel says (`PARTNAME=` in `/sys/class/block/*/uevent`: a ramdisk has no udev), its node set
   read-only (`blockdev --setro`; where that fails nothing is mounted and the run stops there, naming it) and only
   then mounted `-t ext4 -o ro,noload` at `PATH.lower` under an overlay whose upper layer is a tmpfs at
   `PATH.overlay` - nothing is written to the device beyond the declared writes. "Read-only" alone writes: `ro`
   still replays an ext4 journal that needs it (`noload` leaves it), and with `noload` too ext4 cleans up orphan
   inodes on a read-only mount unless the block device itself is read-only (the image needs a `blockdev`, as
   busybox has). The root there is ext4 (a plan carries `rootfs` as ext4 only and enters only a root it wrote), and
   another type is not mounted. It is then handed over to by switch-root; the check answers over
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

4. **a phone without slots** (`src/partition_write.rs`, `src/partition_run.rs`): `[install.partition_write]` makes its
   own plan, `install-write.toml`, run when the storage is to be written - a boot from RAM (`install.toml`) writes
   nothing. One run writes one partition, asked for by name, in the declared order:

       image-install run now --plan install-write.toml --partition boot
       # ... the lab starts the written boot image from memory and judges it ...
       image-install run now --plan install-write.toml --partition userdata

   A partition is written only where every one declared before it already holds the plan's image (read back past
   the cache), so the order is held by what is on the phone. One plan, not one per partition: the order and the
   allow-list stand in one file, and the dry run shows them together.

       [install.partition_write]
       allow = ["boot", "userdata"]   # the only partlabels a write may name here
       port = 9001          # the port images are streamed to; not the shell's, nor the root's ssh
       send_wait = 300      # seconds one image's send may take
       stall_wait = 60      # seconds a send may stand still
       wait = 300           # seconds the clearing, again what follows the send, and again a clearing anew, may take
       read_stall_wait = 60 # optional (60): seconds a long read-back may stand still; it has no total
       read_back_piece_ms = 2000   # optional (11000): what a 16 MiB piece of a read-back takes, as measured here
       ready_log = "lpoco-lease-petter: GUARDED: "   # optional: in the kernel log before anything is written
       restart_word = "bootloader"   # optional: a failed check restarts into the bootloader
       way_back_files = [   # each puts back one partition written
         { file = "/lab/way-back/boot.img", sha256 = "...", partlabel = "boot" },
         { file = "/lab/way-back/old.img", sha256 = "...", partlabel = "userdata" },
       ]

       [install.partition_write.writer]   # started from memory, takes the images, written nowhere
       file = "/lab/small-image/boot-writer.img"
       sha256 = "..."
       lease = "writer"     # [install.lease.writer]: a write is never made without one

       [[install.partition_write.partition]]   # in the order written
       write = "boot"       # an image of the set
       partlabel = "boot"   # the GPT name; never a path
       size = 134217728     # bytes, as read off the device

       [[install.partition_write.partition]]
       write = "rootfs"
       partlabel = "userdata"
       size = 112556126208
       discard = true       # discarded first, and its last MiB cleared beside its first
       ext4_label = "debian"   # required of a root: held on the lab machine first, said by blkid after the read-back
       # nothing_puts_it_back = true   # instead of a way back file of this partition

   **A limit notices something that stopped.** A long read-back (an earlier partition's, what follows the first
   MiB, the whole) reads in pieces of 16 MiB and says each, so it has no total and `read_stall_wait` gives it up
   once no further piece is finished, whatever else it prints; how far it is is said every 10 s while it goes on. A
   read that a `dd` fails, or whose line ends with any status but 0, is said as not read, with the device's own words:
   whether the partition holds its image is then not known, and a read fault is no reason to write it again. One fault
   may pass as another image: inside a piece's last block it may leave `dd` short with status 0 (busybox's
   `full_read`, from memory, not checked). It fails closed, the write not going on, but says the partition differs.
   A flush, a discard, a clearing, the first block's write and the short reads say nothing while they run: the lines of one stage (the clearing, what follows the send, a clearing anew) share
   one total, `wait`, which the read-backs take nothing from. A failure names a limit (its whole value and what had
   used it) only where that limit is what cut the line; a shell that closed or a phone that left is said as that, and
   where the uptime it said before the write and the time since are past the lease's `hard_limit`, that is said too:
   no boot is held past it. Measured with
   512 MiB: on surya (a disk in memory) the send 13.6 s, the two read-backs 4.4 s and 4.0 s, the whole step 29 s,
   and its storage reads 512 MiB in 1.97 s; emulated, a quiet host 127, 116 and 114 s, a busy one 248, 166 and
   some 332 s, a piece then some 11 s: 60 s is more than five times that. The one total over a read-back is the
   lease's `hard_limit`, and the room under it is asked before the first write: each piece of the two read-backs
   after that look is reckoned to take `read_back_piece_ms`, so a write whose read-backs the lease cannot hold changes
   nothing.

   **How long a piece may stand still and how long it takes are two questions.** `read_stall_wait` says when a read
   that shows no progress is given up, and stays generous. `read_back_piece_ms` says what the whole read-back is
   reckoned to need under the lease: it is a fact of the device. Not declared, it is 11000, for a phone nobody has
   measured (the slowest measured, the 332 s for the 32 pieces of 512 MiB above; `read_stall_wait` where that is
   less). A lab measures it from a real run's `install.log`, each line of which says the seconds since the run began:
   the time from a read-back's line (`> ... while [ $i -lt N ] ... | sha256sum`) to its answer (`<`), divided by N, is
   what a piece took. It declares some times the slowest, in milliseconds, and names the run's log as its source (on
   surya's 4.0 to 4.4 s for 512 MiB a piece took some 0.14 s). A value of 0 or above `read_stall_wait` is refused.

   A write no start of the writer could hold is refused before anything is booted, by `check` and by a dry run (which
   lists its lines and then fails): every partition of the plan is asked, with what a run that writes it does before it
   asks for the room - the reading back of the partitions declared before it, at the same time a piece - and refused
   where the two together reach `hard_limit`. What the check cannot know is the uptime the phone has when the run
   starts: the run's own room check is what refuses then, before THAT partition's write - so "none is written" is true
   per partition, and across a two-write plan only as far as the plan check reckons. With surya's 1485 s of line
   limits, `hard_limit = 4500` and 11 s a piece, an image of 64 MiB is given 1573 s, one of 2 GiB 4301 s, one of 3 GiB
   5709 s and is refused; at a declared 2000 the same 3 GiB is given 2253 s. A root after a 64 MiB boot image has 44 s
   of that boot's reading back before its own. The refusal, and the dry run's line about the room, say the time
   reckoned with and whether the device's facts declare it. A lab that meets it measures and declares that time, raises
   `[install.lease] hard_limit` (the writer's own limit with it), or splits what is written into smaller images.

   **At every moment a partition holds a whole image or none.** The image's first MiB is staged in the writer's RAM
   and checked there; the partition's first block is cleared by itself, then the rest of its first MiB (a write cut
   short never leaves the old header over blocks already cleared), then it is discarded where declared and its
   first and last MiB cleared again; what follows the first MiB is streamed onto it, flushed and read back; the
   first MiB behind its first block is written, flushed and read back; only then the first 4 KiB, last of all. A
   write ended anywhere leaves nothing that reads as an image. Where the writer's busybox has no `blkdiscard`, or
   it fails, the run says so and clears both ends all the same: the old bytes between them stay where the new image
   does not reach, unreferenced by its filesystem (a root's backup superblocks among them); a `blkdiscard` that
   does not answer within `wait` fails the write, for it may still be running. The order (`boot` before
   `userdata`) is known only to the phone: asked out of order, the writer is booted, finds the earlier partition
   not holding its image before anything is cleared, and restarts.

   **Where a failed check leaves the phone.** While nothing is written, the writer is restarted by
   `sync; echo b > /proc/sysrq-trigger`, into whatever the storage holds, and a refused `fastboot boot` is followed
   by `fastboot reboot`. Where that may not come back by itself - an empty `boot`, a system that hangs - a plan
   says `restart_word = "bootloader"`: the line is
   `sync; restart2 --command bootloader & sleep 25; echo b > /proc/sysrq-trigger` (`restart2`, the package
   `lpoco-restart2`, in the writer; the plain restart follows where the call hangs), the way back is confirmed by
   `fastboot getvar product` (`[install.from_android] fastboot` where declared) instead of `back_on`, and after a
   failed `fastboot boot` nothing is sent: the report says the phone is in its bootloader only where that question
   is answered, and else that where it is is not known.
   `restart2` can be looked for only once the writer runs: a writer without it is refused before anything is sent,
   and that restart is then the plain one, 25 s later; one not heard about it is refused too, and said as not asked.
   Where the bootloader does not answer after the line, the report says that it restarts plain after 25 s, so the
   phone may be in what its storage holds. Two cases still restart plain, into the storage: a writer whose shell never
   answers, and one whose host is gone - its lease lapses and it restarts by itself.

   **A write runs no shell line of the lab's.** It takes no receiver, and its restart is image-install's own
   (one of the two above, whatever `[install.way_back] command` says of a boot from RAM); the lease
   is a file under `/run` or `/tmp`. What a write can name is held by the types: the only input of a line that
   touches a partition is a node, made only by looking a declared partlabel up on the device; a declared partition
   comes only from a declaration or a plan, and a plan is held to its declaration where it is run. Beside the
   allow-list no partlabel value names what nobody writes: calibration, identity and radio (`persist`,
   `modemst1`, `modemst2`, `fsg`, `fsc`, `modem`, `bluetooth`, `dsp`, `devinfo`, `cdt`, `ddr`, `limits`,
   `keystore`, `secdata`, `ssd`, `spunvm`, `uefivarstore`) and the boot chain, by how a name begins (`xbl*`,
   `abl*`, `tz*`, `hyp*`, `rpm*`, `aop*`, `keymaster*`, `cmnlib*`, `devcfg*`, `apdp*`, `pmic*`, `storsec*`,
   `msadp*`, `lockbooter*`, `mdtp*`, `multiimg*`, `qupfw*`, `imagefv*`, `toolsfv*`, `uefisecapp*`). That list is a
   second guard, not a full one: a phone may name another of these otherwise, and `allow` is what bounds a write.
   The lab's own host commands (`from_android`, `back_on`) are its own.

   Refused, in this order:

   | when | what |
   |---|---|
   | the plan is made or read | a partlabel not on `allow`, one nobody writes, a path, a slot's (`_a`, `_b`), written twice, or of a size under 1 MiB; no way back file, a written partition no file puts back and that does not say `nothing_puts_it_back`, or a root with no `ext4_label`; an archive (`root.tar.gz`); the writer's own image written anywhere; no lease, or one outside `/run` and `/tmp`; `port` one a shell listens on; `[[install.step]]` beside it |
   | before anything is booted | a plan whose declaration is not named, not there or reads differently, or that is not the plan its declaration makes now, compared whole (a plan of writes is never run unchecked, nor changed by hand - but for its image entries, which the declaration does not name: each is held to its sum, its size and what it must be); a way back file or the writer not the declared one; an image not the planned one, larger than its partition, 4 KiB or less, a `boot` that is no Android boot image, or a root not the labelled ext4; no `--partition`; a write of any partition of the plan not under `hard_limit`, counting the reading back of those declared before it |
   | before the first byte to storage | the writer not ready; with `restart_word`, no `restart2` on it, or its answer not heard; a partlabel on no partition, on two, on one of another size, no block device, mounted, held, a swap or behind a loop; a tool the reads or the write need not there (each asked by name, `head` for `-c` and `dd` for its flags); an earlier partition not holding its image, or not read; the lease not being written; less left before its `hard_limit` than every total of the write's lines (seven looks of 15 s, the receiver's and the send's `wait` of the connection, `send_wait`, `stall_wait`, three times `wait`: 1485 s with surya's values; and `read_back_piece_ms` for each piece of 16 MiB of its two read-backs: at its default 11 s, 704 s more for an image of 512 MiB); the node not flushed; the port taken, or the receiver not listening |
   | each write | the bytes that arrived counted (a short write is named; a look that is slow to answer is asked again); `fsync` (the storage writes its own cache to the medium) and the kernel's copy dropped before every read-back; the sha256 of what follows the first MiB, then of the first MiB behind its first block, and only then is that block written; then the whole, and `blkid` where a label is declared |

   A failure of the stream's receiver or of a read-back says what the device's own tools wrote to standard error (an
   I/O error of `dd`), as one line of at most 300 characters. A refusal of this plan names `install-write.toml`.
   While nothing on the storage changed, a failure takes the way back, as any step's. **From the clearing on a
   failure takes nothing back and sends no restart**: the report says which partition is not proven, what was
   written before and, partition by partition, what puts each changed one back, and the run **holds** the device in
   the writer with its lease
   still written, to be repaired from a shell of one's own. The run's own shell may be busy with the line that
   failed, or gone, so it is not what ends the hold: the lease's `hard_limit` does, or a lease that has not been
   taken for its `reach` (the device has then restarted by itself). Stopping image-install ends the lease, and the
   writer then restarts within that `reach`. A run whose output nobody reads any more goes on. Where the phone left,
   the hold says that whether it is still in the writer is not known.

   **A phone that left is said at once, by name** - "the phone stopped answering N s into the send of userdata":
   every wait of the write, and the send itself, gives up once the lease has not been taken for `stall_wait` (never
   less than two of the lease's `period` and the 10 s one write may take) or the shell's connection has ended,
   rather than sitting out `send_wait`, `wait` or `read_stall_wait`. A command given up ends its telnet session: the next is told on
   a new one, never typed into a shell that may still be stuck in the last (a receiver left in the background goes
   on; the machine test asks busybox so).

   **The report says of the partition only what is known.** Before its first block was sent: it holds no image or
   part of one. After that line was sent and not heard back: nothing that reads as an image, or the whole image.
   After the write of it ended and the read-back was not heard: **written whole and not proven**, with the line that
   reads it back on the device (`fsync N && blockdev --flushbufs N && head -c LENGTH N | sha256sum`, and the sum it
   must say). Where the device **said** the write, the flush or the read-back failed, the first block is zeroed and
   flushed again and it is said ("boot's header is cleared again: it holds no image"), so no restart boots a header
   over bytes that are not the image; what a bootloader does with a partition so cleared is not known. Where that
   clearing fails too, that is said. It is success only after the whole read-back and `blkid`.

   Proven on a virtual machine with disks laid out as surya's (`tests/partition_write_vm.rs`), with the write
   killed at each stage, and the mount of a written root over an ext4 with an orphan, byte for byte. It needs QEMU,
   `sfdisk`, `cpio`, `mke2fs`, `dumpe2fs`, `modprobe`, a kernel with its modules (`VM_KERNEL` and `VM_MODULES`, else
   the host's under `/usr/lib/modules`; `shell.nix` names one) and a static busybox (`BUSYBOX_X86_64`), and fails
   naming what is missing (CI, which has none, ignores it: `--cfg lpoco_no_vm`). Not known yet, a phone's run says
   them: how long each write takes over its cable, that its busybox takes each line as the machine's did, and that its storage keeps what
   `fsync` was told (a virtual disk cannot show a lost cache).

5. **the root on a partlabel** (a phone without slots): `[install.partition_root]` names the partition by its
   partlabel - `partition = "userdata"`, never a device node and never a slot by its letter - and `plan` makes
   `install-partition-root.toml` of it:

       [install.partition_root]
       partition = "userdata"   # the partlabel [install.partition_write] writes rootfs to
       path = "/mm"
       overlay_size_mib = 256
       command = "/sbin/init"
       check = "test -e /sbin/init"

   **A plan without slots, as a whole**: the writes first, once, by name (`install-write.toml`, above); then, each
   time the default is wanted, `run now --plan install-partition-root.toml` - the set's `boot` image booted from RAM,
   its lease kept, the partition found by its partlabel (exactly one; refused where the image has it mounted already),
   its node set read-only, mounted `-t ext4 -o ro,noload` under a tmpfs overlay, handed over to by switch-root, and
   the root's check over ssh. Nothing is written. **Where `[install.lease]` is declared the root entered does not
   last**: once the run ends nothing writes the lease, and the phone then restarts by itself. It needs
   `[install.connection]`, `[install.root_connection]` and `[install.way_back]`
   (`command`, `root_command`, `back_on`); `after = "way-back"` restarts the phone, which then starts what its own
   storage holds - after `boot` was written, the written default, so a `back_on` that asks for the system from
   before the write no longer holds.

   Refused: a partlabel `[install.partition_write]` writes no `rootfs` to (so no partition but the declared one can
   be named); a path, a name nobody writes, a slot's (`_a`, `_b`); `[[install.step]]` beside it (a phone with slots
   enters `NAME_{other}`, as before); a check that looks at `path`, which is `/` once the root has taken over.

## Trying a write's script on the phone

    image-install probe now --device DEVICE.toml            # the serial in $CODENAME_SERIAL, as for a run
    image-install probe now --device DEVICE.toml --json     # schema/probe.schema.json
    image-install probe now --device DEVICE.toml --dry-run  # each adb command and script, nothing asked

A slot write by `android-dd` is a root script run by Android's own shell and tools. `probe` runs that script - the
functions a run calls, not a copy - against files it makes, so it is seen to work on that Android before it first
writes storage. It needs `[install.android]` and `[install.from_android]` of the declaration and takes no argument that
names a target: every path is in the folder `image-install-probe` it makes in `[install.android] stage` and removes
however it ends. Where that folder is there already it stops and touches nothing. A stage folder under `/dev`, `/proc`,
`/sys` or `/config`, as written or as the phone resolves it, is refused, and so is a `serial_env` that is no variable's
name. It reaches Android as a run does (`adb root`, which restarts adbd as root and leaves it so), reboots nothing and
needs a phone that is already in Android. It sends some 73 MiB and needs up to 105 MiB of room in the stage folder.

A status is not believed alone. adb without the shell protocol ends every command with 0, so the folder is taken as made
or removed only where the line says `probe-made` or `probe-removed`. adb that loses the phone under a line ends with
255, and adb that reaches none says `adb: ...` or `error: ...`: a case ended so is `not-shown` and the later ones are
not run (AOSP adb, `client/commandline.cpp`).

The image is 36 MiB and 4 KiB, two whole pieces and a short one; its bytes and the sums expected are made on the host.

| case | holds where |
|---|---|
| `short-input` | a staged copy of one block is refused, nothing written |
| `other-sum` | a staged copy of another sha256 is refused, nothing written |
| `missing-target` | a node that is not there is refused and not made |
| `write` | status 0, 9 `PIECE` lines on descriptor 3, the answer line the image's sha256, nothing on standard error |
| `bytes-past-the-image` | the whole target's sha256 is the image followed by what it held past the image: every piece in its place, its length and the rest as they were |
| `read-back` | the read-back script alone says the same sum, nothing on standard error |
| `write-dd-fails` | under `ulimit -f`, a `dd` of the write fails part way and the script stops there, saying no sum, and the file holds the bytes of the pieces it said (`not-shown` where the limit stopped nothing) |
| `sum-dd-fails` | where a `dd` inside a sum reads nothing (the read-back of a folder), status 0 and a sum that is not the image's (`not-shown` where no sum is said) |

The last one is a weakness of the script, said in the answer as `sums_past_a_failed_dd`: `sh` takes a pipeline's status
from its last command, so a `dd` that fails while the script sums does not stop it - it says the sum of what was read
and ends with status 0. A write is refused then only because a run compares that sum with the image's.

A run takes as a script's answer the last line, trimmed, of its standard output followed by its standard error
(`src/device.rs` `Apart::joined`, `src/slot.rs` `sum_said`): a line on standard error after a script that went well is
taken for the sum, and the step fails. So the probe keeps the two apart, says for each case how many lines came on
standard error with the first five as they came and which line a run would take and on which stream, and fails `write`
and `read-back` for any.

The answer says each case as `holds`, `fails` or `not-shown`, with the line run, its status, the pieces said, what it
printed and the constructs of the script it exercises - the loop over `FIRST:COUNT` words, `${p%:*}`, `${p#*:}`,
`dd skip=`, `dd seek=` and `echo PIECE >&3` past a pipe and `$( )` - and the command ends with another status than 0
unless every case holds and nothing is left.

**What it does not show**: a file is not a partition. No size is asked of `blockdev`, `blockdev --flushbufs` on a file
does nothing that is checked, no by-name node is looked up, nothing is written to UFS by block, and `conv=fsync` is of
the stage folder's filesystem, not of the partition. A read or write fault of the storage is not made. `fastboot`'s way
and the restart and slot steps of a run are not tried. A probe ended by force (its host killed) can leave its folder:
the next probe stops and names the line that removes it.

## Install a release

Each release `image-install-vX.Y.Z` carries the x86_64 binary and its hash (`.github/workflows/assets.yml`):

    gh release download image-install-vX.Y.Z --repo linux-phone-oco/lab-tools --pattern 'image-install-x86_64*' --dir DIR
    (cd DIR && sha256sum -c image-install-x86_64.sha256) && install -m 755 DIR/image-install-x86_64 ~/.local/bin/image-install
    image-install run now --plan install.toml --dry-run

A keeper pins the version and checks the sha256 before it runs the binary.
