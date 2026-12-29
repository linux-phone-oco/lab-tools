# lpoco-promote: the one procedure that makes a judged candidate a phone's default

It is the only step of the flow that writes a phone's storage, once, and every phone runs the same one. A lab's
procedure is three lines that name its phone (`examples/promote.rs`, kept as `procedures/promote.rs`); everything else
is `[procedures.promote]` of its device.toml. `lpoco attended check` dry-runs it, so it runs in each lab's CI.
Design: docs research `bringup/2026-12-23/one-flow-and-lab-layout.md` sections 6 (c) and (d), 13 to 15; decision
`2026-12-23-the-gate-to-the-first-write-is-quality`.

## What the one start from storage is held to

The gate takes only a candidate the judge accepted against the declared N (or as the first N where none is declared):
three starts from memory, the hour, healthy with 0 fail, no check worse than N. So at the one start from storage the
procedure asks `lpoco-health verdict` (healthy, 0 fail) and `lpoco lab judge compare`: every check that passed in the
candidate's start from memory passes, but for those `expected` names; after it the default is **written, not yet
proven from storage**.

## The table

Every step that changes the phone has a row, and a step cannot run without one: each call that changes the phone
takes a token that only entering a row gives (`src/entered.rs`, `src/rows.rs`); that it is the right row, the tests
on the stand-in check. The reads take none, and a check of `checks` runs what the lab wrote. A row says, for the
start, the middle and the end of the step: where the phone is now, what a restart would start, the way back where
the run was killed there, and where that was shown; `HANDS` where only a person at the phone can end that moment. It
also says how the run ends after Ctrl-C or a hang-up, and, where it is another, the way back of a step that fails
(`failure`).

**Hands.** Every plan has such moments: a written system may hang, and a marked slot has no tries left to fall
through. The run says them before anything, and the gate refuses without `--hands` - the word that somebody is at
the phone for the whole run and can use its buttons (`hands` in the declaration says what they do). Nothing is
written without it; a run nobody attends, at night, has no hands.

    lpoco-promote table [--device FILE]          # in words; --device: that lab's plan, its slots and words
    lpoco-promote table --json [--device FILE]   # the same, of schema/table.schema.json

The plans: two slots; no slots, the boot partition and the root's; no slots, the root's alone (`kept_boot`).

**Shown.** A cell is shown on the phone, from memory on the phone, or in a virtual machine. `by the stand-in`,
`inferred`, `by design` and `not known` are not shown. A lab gives a cell its evidence in `evidence`, pointing at a
record's id; it is the lab's word, printed as it is and not looked up. No plan passes a cell whose way back is not
known, whatever its evidence: the gate refuses, naming the step and moment.

The dry run lists the rows of the declared plan; a run logs each (`row` lines) as it enters it. `tests/walk.rs` stops a
run on a stand-in phone at the start, middle and end of every row of every plan and ends it there by Ctrl-C, by a
hang-up, by `kill -9` and, for a write, by a lost cable: the phone must hold what the row's cell says, and the cell's
way back must bring it back. The stand-in is a program: it shows that the procedure and the table agree, not what a
phone's bootloader does.

## The gate, before anything on the phone

1. the plan writes exactly what `writes` names, and nothing else (image-install's plan, read by its library), for the
   device.toml's codename, and the images it writes are still the files it was made of; a slot phone's plan writes
   only, with no `activate`, no `start` and nothing of a hand-over;
2. the judge accepted `candidate` against `default`, and the plan's root is the root it accepted; where the written boot
   image is not the judged one, `word` was accepted by ending in fastboot (`judge word`) and the two images carry the
   same header facts, kernel and ramdisk files but those `join_differs` names;
3. the runs of the write and of the start from storage (a good, a failing and a hanging root), with `word` the image's
   lapse and killed petter: records of this lane, this plan, these images and this write tool, each with the run's own
   log, off which the gate reads that the run passed;
4. the way back (needed without slots; a phone with slots keeps it on `kept_slot`, which must be marked successful and
   bootable before anything): each file in two places, both summed today, and a dry run of today of the program that
   puts it back, saying it writes exactly what the plan's way back is;
5. the root image holds the programs `mark` and `to_bootloader` name (each is one program with plain arguments,
   run as written: no `;`, `|`, `$`, quote or redirection);
6. the lane's coordinator and the Top Coordinator, each in a session of its own, list by sum every file the gate read
   above: device.toml, the plan, both images, the judge's report, the records, their logs, the way back's file, its dry
   run's log;
7. what `checks` names holds on the phone, read over the `root` connection. A check that cannot be read refuses.

A dry run and an `--export` reach no phone: the export logs each check's script, and says the check is not read.

Just before it changes anything it asks the bootloader for the product and the battery. Every step that changes the
phone runs the gate if it has not passed, and refuses unless the step before it passed in this run. Before each write
the plan's file is summed again: one that changed since the gate is not written further. A phone without slots is
written only where its boot partition has a way back.

**What it cannot tell.** A reading says which bytes a reader names as read; that somebody read them, and with care, is
the reader's word. A log is a file: the gate holds it to its sum and reads it, it cannot tell who wrote it, so **a log
typed by hand is not told from a run's**. The way
back's dry run is read by what it says it writes, not by which program wrote the log. Two phones of one codename are
told apart by the lane the lab declares and the serial its device.toml reaches, never by the plan.

## The steps

A phone **with slots** (`writes` names `NAME_{other}`): the kept slot made current if our default runs (its two named
writes); image-install writes the other slot from the kept system and reads it back; `set_active`, its tries read back,
refused where the slot is still marked successful; one start from storage by the bootloader; the verdict and the
comparison; `mark`, read back as `slot-successful`; a start again. A failure after the write began puts back in two
parts: `set_active` of the kept slot and `mark_kept`, both read back; then the **previous composition** is written back
to the other slot from the pack `previous_plan` names, started once, marked and started again. Without that pack, its
sums right, nothing is written. The put-back is said in one line before it begins: what it writes, where, and that
how long its write takes is not measured.

**The battery's floor holds a write from being begun, and stops no put-back.** A write and its activation are refused
under `[health] battery_floor_mv`; the put-back's activation says the reading and goes on. Where the declaration has
image-install ask the battery (`[install.battery]`, its README), `previous_plan` is the put-back plan made in the
previous pack with `image-install plan now ... --put-back` (`install-steps-put-back.toml`), which goes on whatever the
bootloader answers: a plan there that asks and would refuse is refused before anything is written, as is a put-back
plan given as `plan`. The write tool is also asked for a dry run of `previous_plan` before the first write: one it
cannot read, or would refuse for its declaration, stops the run while nothing is written.

**Once the written slot's mark is read back, the default is settled.** Ctrl-C or a hang-up from there on writes and
sends nothing more: the run ends as "marked, its own restart not seen", and the next run of the same plan only looks
(a root answers and the written slot's boot partition holds the plan's boot image: the default holds; the phone in
its bootloader with the slot current and marked: it says the command that starts it). A restart that could not be
sent ends the same way: the default was not tried. A failure there is another thing - the marked default does not come up - and is not settled: the
way back above is taken, by hands first where the phone answers nothing. What the next run knows of the mark is a
file of this computer (`$XDG_STATE_HOME/lpoco-promote/LANE.marked`, `~/.local/state` where unset); where it is lost,
the next run begins as any other, on the kept slot, and writes the composition again.

A phone **without slots**: image-install writes the boot partition; the written image from memory comes to the
bootloader; image-install writes the root; its writer's lease lapses and the phone starts from storage; the verdict and
the comparison. A plan of the root alone keeps the boot partition: its sum, read by the root the phone runs, must be
the plan's boot image before the write and after the start. A failure after a write began says each partition's
way-back file, its sum and the `put_back` command, leaves the phone in its bootloader, by the word where the root runs,
and says what the storage holds. Nothing is written back by the procedure.

Where the kept system does not come up, or cannot be given its mark, the procedure says so and **DO NOT RESTART**: each
restart spends a try. So too where a system does not come up after a way back's restart.

After the start from storage it says what was counted was judged only for the checks `same` names. The serial is shown
as `{serial}` in all the procedure prints and logs; the lane names the phone. (image-install's own `install.log` is its
own and is not this program's.)

The default is never recorded by the program: it says and logs the one line of device.toml for the lab to change and
land. No copy of device.toml is written, since it holds the serial.

## What a run that is cut leaves

A write that began is finished and read back, or its way back runs.

- **The terminal.** A closed terminal, a dropped connection, a dead pipe or a paused pager changes nothing: the log is
  the record, and it says once that the terminal was lost.
- **Ctrl-C, Ctrl-\, a hang-up, `kill`, mid-write.** image-install runs in a process group of its own, so none of them
  reaches it. The run says it waits, lets the write come to its end by image-install's own waits, then runs the way
  back (exit 128 and the signal's number). Once the way back runs, more of them do not cut it; a third Ctrl-C ends one
  that hangs (`attended/README.md`). After a signal no further write is begun but the way back's own, and none at all
  once the written slot's mark was read back.
- **A signal while the phone is between two states.** A kept slot being made the default again is finished by the way
  back (made active, its system started, marked); a phone on its way to the bootloader is waited for there; a system
  still starting is waited for before the put-back tells it anything; and a wait for a system that the signal ended
  is not taken for that system's failure.
- **A hang.** `root_wait`, `verdict_wait` and `fastboot_wait` are seconds by the clock: an ask that hangs is cut at
  the wait's end. What image-install left holding its output after it ended is not waited for.
- **`kill -9`.** The run takes no way back, but **a write under way runs on**: image-install has a process group of
  its own. The way back begins only once it has ended: `pgrep -af 'image-install run now'` names nothing. Before the
  first write the commands that put the phone back are written to the log and synced to the disk, the file and its
  folder; where that fails, nothing is written to the phone. Read the last `put-back` lines of the log, with `{serial}`
  as device.toml's `[fastboot] serial`, and the row of the last step the log entered.
- **The power, the cable.** A write is left part done: the row's middle says what the phone holds and the way back.
- **`--stage`.** A run of one stage shows no kind of run (`shown` refuses), so its log is no proof for the gate.

## `[procedures.promote]`

A value is a word or a number (lpoco-manifest takes nothing nested); a list is words apart. A path is from the
device.toml's folder, `~/` the home.

| key | what it says |
|---|---|
| `lane` | the lab's name of this phone, never its serial: said in the output and bound into every record |
| `default` | N, the default now on the phone; absent for the first |
| `candidate` | the accepted composition to write: its `[images.NAME]` |
| `word` | the written boot image's own judgement, where it is not the candidate's |
| `join_differs` | the ramdisk files that may differ between the two (`header` for the header facts) |
| `plan` | the plan of the write: `install-steps.toml` (slots) or `install-write.toml`, kept apart from a lab's other plans |
| `image_install` | the pinned program, a path to a file named `image-install`; `image-install` on the PATH where absent |
| `writes` | every partition written: `boot_{other} system_{other}`, `boot userdata`, or `userdata` alone |
| `kept_boot` | a write of the root alone: the boot partition kept, whose sum is read before and after; its image is the plan's `[images.word]` or the candidate's |
| `previous_plan` | slots: image-install's plan that writes the previous composition back to the written slot after a failed write; `install-steps-put-back.toml` where image-install asks the battery |
| `evidence` | cells shown, words apart: `STEP/moment=kind:pointer`, a moment `start`, `middle` or `end`, a kind `phone`, `memory`, `vm`, `inferred` or `design`, the pointer a record's id (`tad q row --id ID`), never a run's folder |
| `product` | what `fastboot getvar product` answers |
| `kept_slot` | slots: the slot never written; the declaration names the other one as `[install] target_slot`, without which image-install runs no slot plan |
| `root` | the `[connections.NAME]` of the written root |
| `to_bootloader` | the written root's line that restarts it into its bootloader: one program and plain arguments |
| `mark` | slots: the written root's line that marks its slot: one program and plain arguments |
| `mark_kept` | slots: this machine's command that marks the kept slot once its system is up: `adb -s {serial} COMMAND ...` or `fastboot -s {serial} COMMAND ...`, with no option before the command and no second serial |
| `put_back` | without slots: the command that puts the written partitions back, printed after a failed write; its program, where it is a path, must be on this machine; no serial in it |
| `checks` | what must be so on the phone before the first write (below) |
| `root_wait`, `verdict_wait`, `fastboot_wait` | seconds |
| `expected` | checks expected to differ from storage |
| `same` | checks whose words must be unchanged: a count a check prints (`IIO sensors: 3 ...`) stands only in its words, so a check that passes with fewer is told only so. Until a health report carries a counted value as a field of its own, a count that fell is caught only for the checks named here |
| `hands` | what a person does to reach the bootloader |
| `no_valid_boot` | what the bootloader does with an unreadable boot partition; said `NOT KNOWN YET` where absent |
| `shown_write`, `shown_good_root`, `shown_failing_root`, `shown_hanging_root`, `read_by` | records |
| `shown_lapse`, `shown_killed_petter` | records, with `word` |
| `way_back` | the way back's file (below); needed without slots |

## The declared checks

`checks` is words apart, each one of

    NAME=zero:PARTITION                  # every byte of the partition is zero
    NAME=bytes:PARTITION:OFFSET:HEX      # it holds these bytes at that byte

read over the `[connections.NAME]` that `root` names, after all else the gate asks and before the first write. A check
that does not hold, a partition that is not found or a phone that does not answer refuses, by the check's name. A phone
whose first write starts from its bootloader answers no connection there: such a write is refused while `checks` names
one, so it is started from a system that answers `root`, or the check is not declared.

## Records and the way back's file

A path in them is from the device.toml's folder, `~/` the home; a sum is 64 lower-case hex digits. A record is TOML of
the schema `schema/record.schema.json`, first line
`#:schema https://raw.githubusercontent.com/linux-phone-oco/lab-tools/lpoco-promote-v0.1.0/promote/schema/record.schema.json`.
A run's:

    kind = "write"                    # good-root | failing-root | hanging-root | lapse | killed-petter
    lane = "..."                      # [procedures.promote] lane
    plan_sha256 = "..."               # sha256sum of the plan's file
    write_tool = "image-install 0.2.0"   # image-install --version
    images = { boot = "...", rootfs = "..." }
    report = { file = "vm/write.log", sha256 = "..." }   # the run's own log

The reading's, `kind = "read"`: the same head without `report`, and one `[[reader]]` for each of the two:

    [[reader]]
    role = "lane-coordinator"         # and top-coordinator
    session = "..."                   # its session's id: the two differ, however they are cased
    at = "2026-12-24T10:00:00+01:00"
    read = [{ file = "set/boot.img", sha256 = "..." }, ...]   # every file the gate read

A file that changes after it was read no longer counts as read.

**The runs' logs.** A run that a record names is an `lpoco-attended` program: its log is its report. It calls
`lpoco_promote::shown(records::Kind::Write, plan)` once (refused in a run asked for one `--stage`), and it passed only
where the log ends `end : all steps passed` with no step failed or skipped. A log is appended to: only its last run, from its last `start` line, is judged.

**The way back's file** (`schema/way-back.schema.json`), each file with its sum, what it holds where it is an archive
(tar; plain, gzip, xz or one zstd frame, listed by the gate), and two copies in two places. A copy on this machine is
summed by the gate, and two such copies are on two disks (none in memory); one on a device this lab may not touch is
read the day of the write and kept in a record of its own that holds the sum and the day.

    lane = "..."
    [[file]]
    sha256 = "..."
    holds = ["...", "..."]            # the sums of the files of the way back inside it
    [[file.copy]]
    place = "the lab machine"
    file = "~/.../way-back.tar.zst"
    [[file.copy]]
    place = "..."
    record = "research/.../way-back-read.md"
    on = "2026-12-24"
    sha256 = "..."
    [dry_run]                         # needed without slots
    file = "vm/put-back-dry.log"
    sha256 = "..."

The dry run is the log of today's `--dry-run` of the program `put_back` names, an `lpoco-attended` program that calls
`lpoco_promote::puts_back(partition, file)` for every partition it writes, outside any step; the gate holds those lines
to the plan's way back, no more and no less.

## What it takes from other tools

image-install (the writes, its plan), `lpoco lab` (`fastboot`, the written root over its connection, `judge accepted`,
`judge compare`, and `judge word` for the written image), `lpoco-health verdict` on the written root, `debugfs` for the
root image's programs. A test of it needs `mke2fs` and `debugfs` (e2fsprogs).

A phone without slots needs image-install's `[install.partition_write]`; a default that starts by itself needs
`[boot.root]` in the written image.
