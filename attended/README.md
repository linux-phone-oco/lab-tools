# attended - lpoco attended: a lane's attended procedure as a plain list of named steps that each stop the run, with --dry-run and a log

A Rust crate of the lpoco family; how to use it is in the repository README, its changes in CHANGELOG.md.

A procedure's real run holds a phone, so it does not wait behind builds. A host may keep the agents' processes to some
of its CPUs (lab-machine's `systemd/agents.slice`, or an affinity set on the app running). A real run so held takes its
own place, before it has done anything, in a scope of its own, `systemd-run --user --scope --slice=app.slice`, with
`taskset` on every CPU online, and says so in one line. Its process id and group, input, output, exit status, signals
and environment are as before, so the way backs run as before (the environment but for systemd's `INVOCATION_ID`, the
new scope's, and `LPOCO_ATTENDED_STEPPED_OUT`, its own mark against doing it twice). A stop of whatever started it by
its cgroup no longer reaches it; a signal to its process id or group does.
Where it cannot (no user systemd, as in a container) it says `cannot step outside (why)` and runs where it is. A run
that is not held stays, a `devlab job`'s unit included, and so do `--dry-run`, `--export` and `--help`. A procedure
pinned to a release from before this has none of it. Proof: `tests/outside.rs`.

## What does not end a run half way

A way back depends on nothing around the run (`tests/way_back_holds.rs`).

- **The terminal.** What a run says is written by one thread that may fail or hang without the run failing or hanging:
  a closed pipe, a closed terminal, a dropped connection or a paused pager is noted in the log once, and the log is
  the record. A panic is said the same way (the runner sets the panic hook). A procedure and a lab's steps crate say with `lpoco_attended::say!` and `say_err!` (or
  `terminal_out()`, `terminal_err()` for bytes), never with `println!`, which panics on a closed stream.
  For a lab's own steps and way backs: under a closed terminal a `println!` in a way back stops that way back.
- **The caller.** A real run holds its standard output and error itself where they are a caller's pipes: a pipe of
  its own, copied to the caller by a thread of its own, set up after the step outside. A caller that dies mid-run (an
  app oomd kills) leaves the run going on as it would: what a lab's own `println!` prints and what a program started
  with the run's output writes cannot fail or end by `SIGPIPE`, and the log says once that the caller took it no more.
  A terminal or a file is not taken. A caller that is alive but takes nothing is waited for 5 s at the run's end, and
  the log says so. The pipe lasts as long as the run: a program that inherited it and writes after the run is gone
  (killed, ended by a third signal, or left running on purpose) finds nobody there, so one meant to outlive the run
  redirects its output to a file. Proof: `tests/outlives_its_caller.rs`.
- **Signals.** SIGINT, SIGTERM, SIGHUP and SIGQUIT end a run through its way backs. From then on the calls made
  through the runner (`host`, `phone()`, the step types) are in a process group of their own, so a signal to the
  run's group does not reach them; a program a way back starts by itself is not. A third SIGINT, SIGTERM or SIGQUIT
  still ends a way back that hangs; a hang-up is never counted. SIGTSTP, SIGTTOU and SIGTTIN are ignored, by the
  run and by what it starts: a run held still would hold whatever writes the phone, and a read of the terminal from
  the background fails instead.
- **Started in the background** (`&`). SIGTTIN being ignored, the first prompt's read of the terminal is an error:
  where the prompt has no time limit the run says "nobody answered" and runs its way backs.
- **A step hung in its own Rust code** (no call, no wait, no prompt) reads no signal: Ctrl-C and Ctrl-\ are noted
  and never looked at, Ctrl-Z is ignored, and only `kill -9` ends the run - with no way back.
- **A panic.** A way back that panics is one that failed, and the ones owed before it still run; a panic in the entry
  file's own code runs the way backs owed (exit 101).
- **A cut nothing stops** (`kill -9`, the power). `record_synced(kind, name, lines)` puts lines on the disk, the file
  and its folder, before it returns: say there what puts the phone back before the first write, and write nothing
  where it returns an error.
- **A program a signal must not cut.** A step that runs one (a writer) starts it in a process group of its own and
  waits for it; `signalled()` names the signal that came meanwhile, to say why it still waits.

## The reader a procedure reads with

A lab's steps crate reads device.toml through lpoco-attended and names no `lpoco-manifest` of its own, so it never
holds a second release that reads the same file by other rules than the runner does.

| path | what it is |
|---|---|
| `lpoco_attended::manifest` | all of lpoco-manifest: the reader of device.toml and its types, at the tag `attended/Cargo.toml` names |
| `lpoco_attended::osfact::boot` | `[boot]` as a type (`Boot::from_declaration`), from the osfact that manifest release is built with |
| `lpoco_attended::osfact::android_bootimg` | a phone's boot image, `pack` and `read`, from the same osfact |

Of osfact, only what lpoco-manifest offers is here: it is never named beside the manifest, which would make a
second pin that has to move with the first. `examples/reader.rs` is one to copy.

A lab gets a new lpoco-manifest with the lpoco-attended release that follows attended's own bump.
