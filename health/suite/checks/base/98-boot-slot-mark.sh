# A root that marks its own boot slot (part boot/mark-when-well): the slot it booted and whether it is marked
# successful; an unmarked one passes, since the mark waits for this report. A root without the part is skipped.
# Which, and why, is `lpoco-health mark-when-well check`'s to say (src/mark.rs). Nothing is changed.
lpoco-health mark-when-well check
