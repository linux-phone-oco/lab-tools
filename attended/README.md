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

## The reader a procedure reads with

A lab's steps crate reads device.toml through lpoco-attended and names no `lpoco-manifest` of its own, so it never
holds a second release that reads the same file by other rules than the runner does.

| path | what it is |
|---|---|
| `lpoco_attended::manifest` | all of lpoco-manifest: the reader of device.toml and its types, at the tag `attended/Cargo.toml` names |
| `lpoco_attended::osfact::boot` | `[boot]` as a type (`Boot::from_declaration`), from the osfact that manifest release is built with |

Of osfact, only what lpoco-manifest offers is here: it is never named beside the manifest, which would make a
second pin that has to move with the first. The boot image format (`android_bootimg`) is not offered yet, so a
lab that packs or reads a boot image still pins osfact. `examples/reader.rs` is one to copy.

A lab gets a new lpoco-manifest with the lpoco-attended release that follows attended's own bump.
