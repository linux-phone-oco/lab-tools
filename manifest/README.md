# manifest - lpoco manifest: device.toml declared once - the types every lpoco program reads, unknown fields refused, its JSON Schema projected

A Rust crate of the lpoco family; how to use it is in the repository README, its changes in CHANGELOG.md.

Of osfact it hands on what device.toml's readers use: `boot` and `layer`, whose types are tables of the file, and
`android_bootimg`, the boot image `[boot]` describes (`pack`, `read`). Who takes them here names no osfact of its own.

## Changing device.toml's form

A lab reads its device.toml with two releases at once: the one its first line pins, and the newest. A change that
makes the newest refuse what the pinned one reads leaves that lab no form both read, and every change of it is
refused until its pins move by hand (google-walleye-lab #1892, after #771). So a form a breaking release replaces
is read one breaking release more, with a warning: `lpoco-lab manifest check` passes and says which form, what
replaced it and which release refuses it. The lab moves its pin first, its file after.

The forms still read are entries of `image_install::previous_form` (for image-install's tables); each ends by itself at the
release it names. A change that replaces a form adds its entry and the old form's reader in the same change, with a
test that starts from the old form as a lab wrote it.
