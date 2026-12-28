# Where these texts come from

What a real write's scripts and a slot plan's dry run read at tag `image-install-v0.5.0` (ca9c13b6e4e2d63efdb479b879728ca766b3f1ea),
before `probe` was added. A lab's review of its pack rests on them, so they stay byte for byte: `src/slot.rs`
(tests `the_scripts_of_a_write_are_those_of_0_5_0`, `the_dry_run_of_a_slot_plan_is_that_of_0_5_0`) holds it.

Each was captured on 2026-12-28 by a test that called the tag's own functions and printed what they gave, run in a
worktree at that commit; the captured text, not a typed stand-in.

- `write-script-N-blocks.txt`, `read-back-script-N-blocks.txt`: `write_script(node, staged, sha, N)` and
  `read_back_script(node, N)` with node `/dev/block/by-name/system_a`, staged `/data/local/tmp/rootfs.img`, sha
  `ab` 32 times; 1 block is one piece, 8705 blocks are two pieces and a short one. A newline ends each file.
- `slot-plan.toml`: `plan::steps_plan_text` of the tests' walleye declaration with the images
  `/lab/pack/{rootfs.img,boot.img,root.tar.gz}` and the sums `1`, `2`, `3` 64 times.
- `slot-plan-dry-run.txt`: `install::commands_for` of that plan, one line each.
