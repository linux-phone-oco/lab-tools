# lpoco-hang-shutdown

A test fault, never part of a system: the kernel module `lpoco_hang_shutdown`, whose platform device's `.shutdown`,
when armed, never returns, so `device_shutdown()` hangs. A lab loads it into a running root to see whether anything
ends a hung restart or power-off. First made for walleye (google-walleye-lab research walleye-hang-module); the second
phone, surya, made it shared.

    lpoco-hang-shutdown --linux CLONE --source TAG --config FILE --system-map FILE --vermagic TEXT --out DIR

It takes the source by `git archive` (no branch of the clone is switched), builds out of tree with clang, refuses a
module whose vermagic is not the kernel's or that asks a symbol the System.map does not export, strips the debug
sections and prints the sha256 and the path. The bytes depend on `--out`: a lab holds the module it built by its
sha256. Needs `git`, `make`, clang/LLVM and `modinfo`; no phone. The crate's tests need no cross compiler and no
kernel tree: they read captured `nm` and System.map lines, so none of them is skipped anywhere. Building a module is the
program's work, not a test's.

## The module

| parameter | default | |
|---|---|---|
| `armed` | 0 | `.shutdown` never returns; it says `still in shutdown after N s` every second |
| `backstop_s` | 0 | armed: `emergency_restart()` this long after a restart or power-off began, whatever hangs. Set by a reboot notifier, so before any device's shutdown |
| `poweroff_restarts` | 0 | a power-off that gets past every `.shutdown` restarts instead |

It says `loaded, armed=A backstop_s=N poweroff_restarts=P` only when it is bound (so it is shut down) and the guards
asked for are registered; else it does not load. Registered last, it is shut down first.

**What the guards are not.** `emergency_restart()` runs no reboot notifier. A kernel whose PMIC is told at a power-off
to switch off when the SoC resets (`pm8941-pwrkey`) has been told by then: there such a restart may switch the device
off. Neither guard can undo that.
