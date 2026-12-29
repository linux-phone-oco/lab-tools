# osfact: what it is, its boundary, its way out

Decided in linux-phone-oco/docs, decision `2026-11-27-osfact-own-rust-in-lab-tools` (research
`osfact-how-it-stands`, `osfact-image-builders-landscape`); the author's words in session log rows
`2026-11-27-author-image-factory-any-distro` and `2026-11-27-author-os-factory-any-device`.

## Map

| file | what it holds |
|---|---|
| `README.md` | what osfact is, its boundary, its way out |
| [`design.md`](design.md) | the design of what it reads: device, distribution, parts, image - the words, the files, and why they are data |

## What it does

    osfact pack now --device DEVICE.toml --distro DISTRIBUTION.toml --built DIR [--commons DIR] [--with PARTS] [--pins FILE] [--kept DIR] [--image NAME] --out OUT
    -> DIR/rootfs.img, DIR/root.tar.gz (the root tree gzipped, what a RAM install pushes), DIR/boot.img (the device's boot format), DIR/image-set.json, DIR/packages, DIR/kept; DIR is OUT/SHA12, and the last line is `pack folder: DIR`

**A pack has a folder of its own, named by its content** (`pack_folder`): `--out` is where a device's packs go, and a
pack lands in `OUT/SHA12`, the first 12 hex digits of its `image-set.json`'s sha256. The same images give the same
folder and other images another; a finished folder is never written again, so what a plan names stays what the plan was
made of. A pack builds in `OUT/.packing-PID` and gets its name once it is whole; one that stops leaves that folder, and
says where. Packed again, a folder that is there and is its set is left as it is (`the same images were packed
before`); one that is not (a file changed by hand) stops the pack and neither is touched. An `--out` that holds an
image set is a pack's folder, or one a plan was made from, and is refused by name before anything is built. osfact
knows no plan and depends on no program that makes one: every plan is made from a set (the crate `image-set`), so the
set is what marks a folder. A dry run names the folder's form, not its name, which only the built images give. Proof:
`tests/pack_folder.rs`, and the real builds of `tests/pack_pins_versions.rs`.

The root and the boot image can each be made alone, byte for byte as a pack makes them. They write into `OUT` itself,
and are refused where `OUT` is the finished folder of a pack:

    osfact rootfs now --device DEVICE.toml --distro DISTRIBUTION.toml [--commons DIR] [--with PARTS] [--pins FILE] [--kept DIR] [--image NAME] --out OUT
    -> OUT/rootfs.img, OUT/image-set.json, OUT/packages, OUT/kept; no [boot] is asked for
    osfact boot now --device DEVICE.toml --built DIR [--image NAME] --out OUT
    -> OUT/boot.img, OUT/image-set.json

`image-set.json` is what a run hands to whatever puts its files on a device: each file's name, format, size and sha256,
the one device they are for (`compatible`, its codename), and the packages in them that may not be passed on
(`may_not_be_passed_on`, the set's version 2; `../README.md`, "A package that is only a file of the lab"). Nothing else
of osfact is needed to install them, and it says nothing of where a file goes. It is written last, and an earlier one is removed before a file it lists is written
again, so a set that is there is whole; it lists what its own run made and no other file of the folder, and two runs at once into one folder are not provided for. Its form is
`schema/image-set.schema.json` (the types are the crate `image-set`, `../../image-set/src/lib.rs`); a reader refuses a version it does not know. Proof:
`tests/image_set.rs`, `tests/pack_kept_packages.rs` (a real build).

How a device is installed or brought back is no fact of its images: osfact reads neither `[install]` nor `[boot]
back_wait`, and packs a declaration whatever it says of them.

`--image NAME` names one of the lab's `[images.NAME]`; a name the declaration does not declare is refused. osfact
reads two keys of an image: `kernel_tag` and `root_sha256`. The `kernel TAG` line of the root's composition is the
image's `kernel_tag` where it has one, else `[layer.kernel] tag`. A pack or a root of more than one unproven change is
refused before anything is built (`../README.md`, "What a packed root says of itself, and what it brings up"). Proof:
`tests/composition.rs`.

An image of the device may declare the sum of its root, beside its boot image's: `[images.NAME] root_sha256`, the
sha256 of `OUT/rootfs.img` - the raw ext4 image file
as it is, the file a `[[install.step]] write = "rootfs"` puts on its partition; not `root.tar.gz`'s. `pack --image NAME`
says the sum before it builds (a dry run too: it names the sum it will hold the root to) and, once the root is built,
refuses a root of another sum naming the image, the declared sum and the packed one, removing that `rootfs.img` and
writing no image set. Where no sum is declared for the image, or the pack names no image, it says the root's sum is not
declared and packs as before. Proof: `tests/pack_root_sum.rs`.

The root says the version of every package it holds: `usr/share/osfact/packages`, one line `package NAME VERSION`,
read from the format's own database once the install ran, and kept beside the images as `OUT/packages`. Of a package
installed from a file of the lab it says `file NAME SHA256 may-be-passed-on|may-not-be-passed-on` besides, and given
back as pins it holds the pack to that file. Kept with a
proven root's other inputs and given back (`--pins FILE`), it makes a later pack install exactly those versions: the
same inputs pack to the same bytes whatever the repositories gained since, and a version no repository holds any more
stops the pack naming it. A pack without `--pins` takes each package's newest, as before. A deb root is pinned by date
instead: its file starts with `date YYYYMMDDTHHMMSSZ`, a pack given it takes the archive of that date, and what apt
lists there is held to the pins before anything is installed.

An archive drops a version when the next one comes, so a pack also keeps the package files its root was installed
from, each as the archive served it, with their `SHA256SUMS` (`sha256sum -c` reads it), as `OUT/kept`: exactly the
files of the packages the root holds. apk downloads no package of installed size 0 while it installs (a package with
no files of its own, like `alpine-base`), so once the root is made the files are fetched from its repositories at its
versions (`apk fetch --recursive NAME=VERSION...`), and each is held to a trusted key and to the checksum the root's
own database records for it. An archive that moved on in between fails the pack, naming the package, and nothing is
kept. `--pins FILE --kept DIR` installs from such a folder and from no repository. The
folder holds each pinned package's file under the name the archive serves it (apk: `NAME-VERSION.apk`) and no other
file, each a regular file listed in its `SHA256SUMS`; whatever is missing, extra, not the file listed or no regular file
is named, all at once, before anything is built. Then `apk verify` holds each file whole to the keys the distribution
and its `[[repository]]` entries trust, and its architecture must be the root's or `noarch`. apk installs from a
repository, so one is made of the folder under `OUT/work/source` the way Alpine makes its own (`apk index
--rewrite-arch`), signed with a key that lives for that one pack - the root it makes is the bytes the archive's install
makes. It needs `openssl` on the host.

The archive drops the pinned build tools (apk.static, the keys package, the emulator) too. They are not the root's
packages, so `OUT/kept` holds them in `tools/`, with a `SHA256SUMS` of its own. A pack given `--kept` takes each one it
holds, checked against the distribution's pin as a download is; one it does not hold is fetched as before (from the
mirror or the pin's `kept` address), and the pack says so.

A deb root is kept by the same rules, with three differences (`src/deb.rs`). Its install reads the files from a
folder, so osfact fetches each one itself and holds it to the sha256 the archive's signed index says before anything
reads it: what is kept is those files, nothing is fetched after the builds, and there is no record in the root to
hold them to beyond their names and versions. Its folder also holds the signed `InRelease` and `Packages.xz` it was
resolved from (`N.SUITE.InRelease`, `N.SUITE.COMPONENT.ARCH.Packages.xz`), so apt reads it as it read the archive:
no index is made and no key of ours signs one. And its `tools/` holds the whole tool folder - the base, every package
added to it, the keys package, the emulator - with `tools.toml`, the list that names them. A pack given `--kept` is
held to the distribution's `[tools]` pins: where the list names other files it is refused, naming them, unless
`--kept-tools` asks for the kept ones, which the pack then says.

The kept folder may be the only copy of a dropped version, so one already in OUT is never changed. A pack has a folder
of its own, so it finds none; `rootfs now` into an OUT that has one is refused before anything is built unless its
`--pins` name exactly those files (and, with `--kept`, its `SHA256SUMS` lists the same ones): without `--pins` it needs
another OUT. A new one is written through `OUT/kept.partial`, renamed when whole, once every image is made and the root
held to its declared sum: a refused run keeps nothing. Proof: `tests/pack_kept_packages.rs`.

Three inputs, one output:

- **the device's declaration** - the tables osfact reads of a device.toml: `[layer]` (kernel, dtbs, firmware,
  initramfs modules, files), `[boot]` (the boot format and its values). `[install]` is
  `image-install`'s. The lab's own tables (connections, procedures, health) are not osfact's and it ignores them.
- **a distribution file** - data, not code: the base's name, its package format (apk, deb, rpm, archlinux), its
  repositories and keys, its init and its package set. No distro is named in osfact's code; a format is.
- **the parts** - what each piece of the system needs, listed once (`parts/NAME.toml`: packages and services by neutral name, files, kernel config, health checks, the run that proved it). The device's proven parts enter by themselves, the lab's and the unproven ones when named (`--with`); composing adds lists, refuses a value set two ways naming both, and pulls a part's `needs` once (design.md section 7). The built kernel, ramdisk and dtb files are `--built DIR`.

Its stages, each a format- or device-neutral step with one adapter per format or per boot format:

1. **root tree**: the format's own installer, run as the root of a user namespace of the build (`unshare --map-auto --map-root-user --mount`, the user's subordinate ids), so the packages' own install scripts and triggers run - `apk --root --initdb` (apk.static) first; when the root is for another machine kind the namespace mounts its own binfmt_misc (Linux 6.7 and later) and registers the profile's pinned user-mode emulator (`[[emulator]]`, flag F), nothing on the host; a profile's own repositories (`[[repository]]`: https address and public key, given to apk as `-X` with the key added to a copy of the keys dir it trusts) install packages Alpine does not have;
2. **tidy**: what the scripts leave that names the build or one machine goes - the tools' backup files, the build records, the profile's `per_machine` files emptied or removed (`per_machine_form`), the shadow file's last-change day fixed - and what the profile declares is made: service links (`[[enable]]`), files (`[[file]]`), links of a list (`[[link_list]]`, for a package whose scripts cannot run), then - for an init that switches a unit on by a preset - the image's preset applied to the units it names and no other, and each then asked to be on (`systemctl --root=/ preset --preset-mode=enable-only UNIT...`, `is-enabled UNIT`, the root's own `systemctl` run inside the tree, under the emulator for another machine kind: the links it makes differ by version, and the host's is never asked; the root's machine id is left empty, so its boot is not a first boot and applies no preset itself), and the paths the root must have (`required_paths`);
3. **file system**: the tar of the tree is written inside the namespace (the owners are the scripts'), `mke2fs -d` reads it, fixed times and UUID, built twice and compared;
4. **boot artifact**: the device's boot format - `android-bootimg` (header, appended dtb, AVB footer), `efi`;

Putting the images on the device - the boot from RAM, the declared steps, the way back - is `image-install`'s
(`../../image-install/README.md`), which reads the set and `[install]`; osfact reads neither.

## The boundary

osfact depends on no lpoco crate, in any dependency section (`tests/boundary.rs` reads `cargo tree`). What it
needs of today's lpoco crates moves into it and lpoco takes it from here: the device-neutral tables of
lpoco-manifest (`[layer]`, `[boot]`), lpoco-layer's per-format packing, lpoco-bringup's boot image and AVB
writers. Lab work stays in lpoco: reaching a device, its keeper's lease, attended procedures (a lab's install
procedure reads image-install's `install.toml`), Nix fixed-output caching (`lpoco bringup ensure` wraps an osfact build).

## Its way out: when osfact leaves for grenudi/os-factory

It moves to its own repository, history kept (`git filter-repo --path osfact/`), when one of these is true:

- a second user outside linux-phone-oco builds an image with it (another project, a device that is not ours);
- a device that is not a phone is served by it (a board, a laptop), so its users are no longer lab-tools' users;
- the author says so.

Until then it lives here to use lab-tools' conveyor (CI, release-plz, land, the records) instead of a second one.

## Install a release

Each release `osfact-vX.Y.Z` carries the x86_64 binary and its hash (`.github/workflows/assets.yml`):

    gh release download osfact-vX.Y.Z --repo linux-phone-oco/lab-tools --pattern 'osfact-x86_64*' --dir DIR
    (cd DIR && sha256sum -c osfact-x86_64.sha256) && install -m 755 DIR/osfact-x86_64 ~/.local/bin/osfact
    osfact pack now --help

A keeper pins the version and checks the sha256 before it runs the binary.
