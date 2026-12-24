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

## The moments of the write

For every moment it says, as data: what is on the phone now, what it starts if it dies there, how we get back in, what
is said about it and what that rests on. The dry run lists all of them; a run logs each (`row` lines) as it enters it;
the tests hold each logged row to what a stand-in phone then held and to what its modelled bootloader would start.

## The gate, before anything on the phone

1. the plan writes exactly what `writes` names, and nothing else (image-install's plan, read by its library); a slot
   phone's plan writes only, with no `activate`, no `start` and nothing of a hand-over;
2. the judge accepted `candidate` against `default`, and the plan's root is the root it accepted; where the written boot
   image is not the judged one, `word` was accepted by ending in fastboot (`judge word`) and the two images carry the
   same header facts, kernel and ramdisk files but those `join_differs` names;
3. the runs of the write and of the start from storage (a good, a failing and a hanging root), with `word` the image's
   lapse and killed petter, and the two readers of the evidence: records of this very plan, these images and this write
   tool;
4. each file of the way back on two devices with equal sums (a phone with slots keeps its way back on `kept_slot`,
   which must be marked successful and bootable before anything);
5. the root image holds the programs `mark` and `to_bootloader` name.

Just before it changes anything it asks the bootloader for the product and the battery. Every step that changes the
phone runs the gate if it has not passed, and refuses unless the step before it passed in this run.

## The steps

A phone **with slots** (`writes` names `NAME_{other}`): the kept slot made current if our default runs (its two named
writes); image-install writes the other slot from the kept system and reads it back; `set_active`, its tries read back;
one start from storage by the bootloader; the verdict and the comparison; `mark`, read back as `slot-successful`; a
start again. A failure after `set_active` puts back: `set_active` of the kept slot and `mark_kept`, both read back.

A phone **without slots**: image-install writes the boot partition; the written image from memory comes to the
bootloader; image-install writes the root; its writer's lease lapses and the phone starts from storage; the verdict and
the comparison. A failure leaves the phone in its bootloader, by the word where the root runs, and says what the
storage holds. Nothing is written back.

The default is never recorded by the program: `device.toml.default-CANDIDATE` is written beside the log for the lab to
land.

## `[procedures.promote]`

A value is a word or a number (lpoco-manifest takes nothing nested); a list is words apart. A path is from the
device.toml's folder, `~/` the home.

| key | what it says |
|---|---|
| `default` | N, the default now on the phone; absent for the first |
| `candidate` | the accepted composition to write: its `[images.NAME]` |
| `word` | the written boot image's own judgement, where it is not the candidate's |
| `join_differs` | the ramdisk files that may differ between the two (`header` for the header facts) |
| `plan` | the plan of the write: `install-steps.toml` (slots) or `install-write.toml`, kept apart from a lab's other plans |
| `image_install` | the pinned program; `image-install` on the PATH where absent |
| `writes` | every partition written: `boot_{other} system_{other}`, or `boot userdata` |
| `product` | what `fastboot getvar product` answers |
| `kept_slot` | slots: the slot never written |
| `root` | the `[connections.NAME]` of the written root |
| `to_bootloader` | the written root's line that restarts it into its bootloader |
| `mark` | slots: the written root's line that marks its slot |
| `mark_kept` | slots: this machine's command that marks the kept slot once its system is up (`{serial}`) |
| `root_wait`, `verdict_wait`, `fastboot_wait` | seconds |
| `expected` | checks expected to differ from storage |
| `same` | checks whose words must be unchanged: a count a check prints (`IIO sensors: 3 ...`) stands only in its words, so a check that passes with fewer is told only so. Until a health report carries a counted value as a field of its own, a count that fell is caught only for the checks named here |
| `hands` | what a person does to reach the bootloader |
| `no_valid_boot` | what the bootloader does with an unreadable boot partition; said `NOT KNOWN YET` where absent |
| `shown_write`, `shown_good_root`, `shown_failing_root`, `shown_hanging_root`, `read_by` | records |
| `shown_lapse`, `shown_killed_petter` | records, with `word` |
| `way_back` | the way back's file (below); needed without slots |

## Records and the way back's file

A record is TOML of the schema `schema/record.schema.json`, first line
`#:schema https://raw.githubusercontent.com/linux-phone-oco/lab-tools/lpoco-promote-v0.1.0/promote/schema/record.schema.json`:

    kind = "write"                    # good-root | failing-root | hanging-root | lapse | killed-petter | read
    plan_sha256 = "..."               # sha256sum of the plan's file
    write_tool = "image-install 0.2.0"   # image-install --version
    [images]
    boot = "..."
    rootfs = "..."
    [[reader]]                        # kind = "read": the lane's coordinator and the Top Coordinator
    who = "..."
    at = "..."

The way back's file (`schema/way-back.schema.json`): each file with its sum and two copies, each read by a command of
this machine that prints the sum, or by the record of the day it was read where the copy is on a device this lab may
not touch. A command that reaches a device by `adb` or `fastboot` with another serial is refused.

    [[file]]
    sha256 = "..."
    [[file.copy]]
    command = ["sha256sum", "/home/.../way-back.tar.zst"]
    [[file.copy]]
    record = "research/.../way-back-read.md"
    at = "2026-12-24"
    sha256 = "..."

## What it takes from other tools

image-install (the writes, its plan), `lpoco lab` (`fastboot`, the written root over its connection, `judge accepted`,
`judge compare`, and `judge word` for the written image), `lpoco-health verdict` on the written root, `debugfs` for the
root image's programs. A test of it needs `mke2fs` and `debugfs` (e2fsprogs).

A phone without slots needs image-install's `[install.partition_write]`; a default that starts by itself needs
`[boot.root]` in the written image.
