# Where these texts come from

What a phone said of its slot, read by `osfact::slot` and by tests/install_slot_steps.rs.

- `fastboot-slots-on-b.txt`: the Pixel 2's slot lines as its lab kept them from `fastboot getvar` on 2026-11-23, the
  phone on slot b: google-walleye-lab research/walleye-bootimage/2026-11-23/slots-before.txt (at 598e0eec), copied whole.
  fastboot's own line is `current-slot: b` (its source prints `NAME: VALUE` on standard error); that form is read too
  and is not captured here: not known yet as this phone prints it.
- `android-slot-suffix-on-b.txt`: what `getprop ro.boot.slot_suffix` prints on stock Android on slot b: lab-tools
  attended/tests/fixtures/slot-suffix-on-b.txt (its SOURCES.md names the research file), copied whole.
