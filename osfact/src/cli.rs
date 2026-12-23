//! osfact's invocation surface, declared once with argenv.
//!
//!   osfact install now --plan FILE [--dry-run]   run an install.toml (boot from RAM, push the root compressed, enter it, the way back on a failure) or an install-steps.toml (the device's declared steps: write to the slot it is not on, read back, activate); --dry-run lists its commands and changes nothing
//!   osfact rootfs now --device FILE --distro FILE [--commons DIR] [--with PARTS] [--pins FILE] [--kept DIR [--kept-tools]] [--image NAME] --out DIR [--size-mib N] [--dry-run]   the root image alone, composed and built as pack does: no [boot] is asked for, no built file read; with OUT/packages, OUT/kept and OUT/image-set.json
//!   osfact rootfs now --distro FILE --arch ARCH --out DIR [--size-mib N] [--dry-run]   a rootless root tree and its ext4 image of a distribution file as it is, for no device: no image set, and none of what composing adds (what makes a device's own files at its first boot, too), built twice and compared
//!   osfact boot now --device FILE --built DIR [--image NAME] --out DIR [--dry-run]   the boot image alone, as pack makes it, and OUT/image-set.json
//!   osfact tree now --distro FILE --arch ARCH --work DIR --tree DIR --tarball FILE [--source DIR]   (run inside the build's user namespace by rootfs, not by hand) the root tree with its packages' scripts run, tidied, and its tar
//!   osfact pack now --device FILE --distro FILE --built DIR [--commons DIR] [--with PARTS] [--pins FILE] [--kept DIR [--kept-tools]] [--image NAME] --out DIR [--size-mib N] [--dry-run]   the root image, the boot image and install.toml of one distribution built for one device from its parts, OUT/image-set.json (each image file with its format, size and sha256, for one device: all that a program which installs them needs of osfact), OUT/packages (the version of every package the root holds; given back as --pins, a later pack installs exactly those) and OUT/kept (those packages' files and their SHA256SUMS; given back as --kept, the later pack installs from them and from no repository)
//!   osfact init now (--device NAME | --distribution NAME) --out DIR   write the tree of a new device or distribution: its file, parts/core.toml, each with its #:schema line; refuses a file that exists
//!   osfact schema --kind KIND   print the JSON Schema of a kind of file (declaration, distro, install, part, composition, image-set), projected from the types that read or write it
//!   osfact ramdisk now --device FILE --distro FILE --release RELEASE --out DIR [--commons DIR] [--with PARTS]   write DIR/ramdisk.spec (gen_init_cpio lines) and DIR/early-modules.list from the composed parts' ramdisk needs
//!   osfact check [--device FILE] [--distro FILE] [--plan FILE] [--built DIR] [--commons DIR] [--index FILES]   check each file given: it is read and what it refers to exists, and the parts beside the device and the distribution and in the commons read, resolve their needs and compose; a device's [[composition]] of a distribution that is neither one osfact carries nor the one --distro gives is refused, naming the known ones; with --index (the unpacked index of every repository the distribution takes packages from) a package no index holds is refused; changes nothing
//!   osfact compose --device FILE --distro FILE [--commons DIR] [--with PARTS] --format json   print the resolved composition of the device, the distribution and the parts as data (schema: osfact schema --kind composition); composes as pack does, builds and changes nothing
//!   osfact verify --root DIR|TARBALL (--composition FILE | --device FILE --distro FILE [--commons DIR] [--with PARTS])   check a built root against its composition (the JSON compose prints, or composed here): each package in the format's database, each service switched on in the init's shape, each file, the os-release; prints pass|fail lines, changes nothing

use argenv_resolve::*;

#[derive(Clone, Copy, PartialEq, Eq, Debug, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Command {
    Install,
    Rootfs,
    Boot,
    Tree,
    Pack,
    Init,
    Schema,
    Check,
    Ramdisk,
    Compose,
    Verify,
}

impl FromRaw for Command {
    fn from_raw(s: &str) -> Option<Command> {
        match s.trim() {
            "install" => Some(Command::Install),
            "rootfs" => Some(Command::Rootfs),
            "boot" => Some(Command::Boot),
            "tree" => Some(Command::Tree),
            "pack" => Some(Command::Pack),
            "init" => Some(Command::Init),
            "schema" => Some(Command::Schema),
            "check" => Some(Command::Check),
            "ramdisk" => Some(Command::Ramdisk),
            "compose" => Some(Command::Compose),
            "verify" => Some(Command::Verify),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Verb {
    Now,
}

impl FromRaw for Verb {
    fn from_raw(s: &str) -> Option<Verb> {
        match s.trim() {
            "now" => Some(Verb::Now),
            _ => None,
        }
    }
}

/// The form `compose` prints in.
#[derive(Clone, Copy, PartialEq, Eq, Debug, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Format {
    Json,
}

impl FromRaw for Format {
    fn from_raw(s: &str) -> Option<Format> {
        match s.trim() {
            "json" => Some(Format::Json),
            _ => None,
        }
    }
}

contract! {
    COMMAND: Command = Input {
        key: "command",
        ty: Type::Enum,
        allowed: &["install", "rootfs", "boot", "tree", "pack", "init", "schema", "check", "ramdisk", "compose", "verify"],
        arg: Some(Arg::positional(0)),
        summary: "What to do (install: put an image on the device; rootfs: make the root file system image alone; boot: make the boot image alone; pack, ramdisk, init, schema, check, compose, verify: see the usage above).",
        ..Input::EMPTY
    };

    VERB: Verb, Command = Input {
        key: "verb",
        ty: Type::Enum,
        allowed: &["now"],
        subcommands: &[Command::Install, Command::Rootfs, Command::Boot, Command::Tree, Command::Pack, Command::Init, Command::Ramdisk],
        arg: Some(Arg::positional(0)),
        summary: "now: say it means to act (a command that changes state needs an explicit verb).",
        ..Input::EMPTY
    };

    PLAN: String, Command = Input {
        key: "plan",
        ty: Type::String,
        subcommands: &[Command::Install, Command::Check],
        arg: Some(Arg { value_name: "FILE", ..Arg::long("plan") }),
        summary: "install, check: the install.toml of the image.",
        ..Input::EMPTY
    };

    // `required` is not declared for device, distro, arch and parts: they are required by pack, rootfs or check in
    // different ways (check needs one of several); main.rs refuses a missing one naming the flag.
    DISTRO: String, Command = Input {
        key: "distro",
        ty: Type::String,
        subcommands: &[Command::Rootfs, Command::Tree, Command::Pack, Command::Check, Command::Ramdisk, Command::Compose, Command::Verify],
        arg: Some(Arg { value_name: "FILE", ..Arg::long("distro") }),
        summary: "rootfs, pack, check, ramdisk, compose, verify: the distribution file (its package format, repositories, base packages and services); init: the new distribution's name.",
        ..Input::EMPTY
    };

    ARCH: String, Command = Input {
        key: "arch",
        ty: Type::String,
        subcommands: &[Command::Rootfs, Command::Tree],
        arg: Some(Arg { value_name: "ARCH", ..Arg::long("arch") }),
        summary: "rootfs: the machine kind of the image's packages (e.g. aarch64), where no --device says it.",
        ..Input::EMPTY
    };

    WORK: String, Command = Input {
        key: "work",
        ty: Type::String,
        subcommands: &[Command::Tree],
        arg: Some(Arg { value_name: "DIR", ..Arg::long("work") }),
        summary: "tree: the build's work folder (the unpacked tools and emulator are in it).",
        ..Input::EMPTY
    };

    TREE: String, Command = Input {
        key: "tree",
        ty: Type::String,
        subcommands: &[Command::Tree],
        arg: Some(Arg { value_name: "DIR", ..Arg::long("tree") }),
        summary: "tree: the folder the root tree is made in.",
        ..Input::EMPTY
    };

    TARBALL: String, Command = Input {
        key: "tarball",
        ty: Type::String,
        subcommands: &[Command::Tree],
        arg: Some(Arg { value_name: "FILE", ..Arg::long("tarball") }),
        summary: "tree: the tar the root tree is written to, with the owners the scripts set.",
        ..Input::EMPTY
    };

    OUT: String, Command = Input {
        key: "out",
        ty: Type::String,
        required: true,
        subcommands: &[Command::Rootfs, Command::Boot, Command::Pack, Command::Init, Command::Ramdisk],
        arg: Some(Arg { value_name: "DIR", ..Arg::long("out") }),
        summary: "rootfs, boot, pack, ramdisk: the folder that gets the images (and the work of the build); init: the folder the new tree is written in.",
        ..Input::EMPTY
    };

    SIZE_MIB: u64, Command = Input {
        key: "size_mib",
        ty: Type::Uint,
        subcommands: &[Command::Rootfs, Command::Pack],
        default: Some(512),
        arg: Some(Arg { value_name: "N", ..Arg::long("size-mib") }),
        summary: "rootfs, pack: the root image's size in MiB (default 512, sparse).",
        ..Input::EMPTY
    };

    DEVICE: String, Command = Input {
        key: "device",
        ty: Type::String,
        subcommands: &[Command::Pack, Command::Rootfs, Command::Boot, Command::Check, Command::Init, Command::Ramdisk, Command::Compose, Command::Verify],
        arg: Some(Arg { value_name: "FILE", ..Arg::long("device") }),
        summary: "pack, rootfs, boot, check, ramdisk, compose, verify: the device's declaration (its [device], [boot] and the way its images are installed; rootfs asks for no [boot]); init: the new device's name.",
        ..Input::EMPTY
    };

    BUILT: String, Command = Input {
        key: "built",
        ty: Type::String,
        subcommands: &[Command::Pack, Command::Boot, Command::Check],
        arg: Some(Arg { value_name: "DIR", ..Arg::long("built") }),
        summary: "pack, boot, check: the folder of the built files (kernel, ramdisk and the declaration's dtb path).",
        ..Input::EMPTY
    };

    DISTRIBUTION: String, Command = Input {
        key: "distribution",
        ty: Type::String,
        subcommands: &[Command::Init],
        arg: Some(Arg { value_name: "NAME", ..Arg::long("distribution") }),
        summary: "init: the new distribution's name (a tree with distribution.toml and parts/).",
        ..Input::EMPTY
    };

    COMMONS: String, Command = Input {
        key: "commons",
        ty: Type::String,
        subcommands: &[Command::Pack, Command::Rootfs, Command::Check, Command::Ramdisk, Command::Compose, Command::Verify],
        arg: Some(Arg { value_name: "DIR", ..Arg::long("commons") }),
        summary: "pack, rootfs, check, ramdisk, compose, verify: the folder whose parts/ holds the parts shared by many phones (looked in after the device's and the distribution's).",
        ..Input::EMPTY
    };

    WITH: String, Command = Input {
        key: "with",
        ty: Type::String,
        subcommands: &[Command::Pack, Command::Rootfs, Command::Ramdisk, Command::Compose, Command::Verify],
        arg: Some(Arg { value_name: "PARTS", ..Arg::long("with") }),
        summary: "pack, rootfs, ramdisk, compose, verify: part names (comma-separated) added to the device's proven ones: an unproven part, the lab's, the distribution's own.",
        ..Input::EMPTY
    };

    PINS: String, Command = Input {
        key: "pins",
        ty: Type::String,
        subcommands: &[Command::Pack, Command::Rootfs],
        arg: Some(Arg { value_name: "FILE", ..Arg::long("pins") }),
        summary: "pack, rootfs: the packages file of an earlier pack (its OUT/packages, the root's usr/share/osfact/packages): the root installs exactly those versions, so the same inputs pack to the same bytes later.",
        ..Input::EMPTY
    };

    KEPT: String, Command = Input {
        key: "kept",
        ty: Type::String,
        subcommands: &[Command::Pack, Command::Rootfs],
        arg: Some(Arg { value_name: "DIR", ..Arg::long("kept") }),
        summary: "pack, rootfs: the kept package files of an earlier pack (its OUT/kept, with SHA256SUMS): every package --pins names is installed from them, each held to its sha256 and to the keys the distribution trusts, and nothing is taken from a repository. Needs --pins.",
        ..Input::EMPTY
    };

    KEPT_TOOLS: bool, Command = Input {
        key: "kept_tools",
        ty: Type::Bool,
        subcommands: &[Command::Pack, Command::Rootfs],
        arg: Some(Arg::long("kept-tools")),
        summary: "pack, rootfs: with --kept, make the root with the tool folder the kept folder lists (kept/tools/tools.toml) where it is not the one the distribution pins: said, with each file that differs. Without it such a folder is refused.",
        ..Input::EMPTY
    };

    SOURCE: String, Command = Input {
        key: "source",
        ty: Type::String,
        subcommands: &[Command::Tree],
        arg: Some(Arg { value_name: "DIR", ..Arg::long("source") }),
        summary: "tree: the source made of kept package files, installed from in place of the repositories.",
        ..Input::EMPTY
    };

    IMAGE: String, Command = Input {
        key: "image",
        ty: Type::String,
        subcommands: &[Command::Pack, Command::Rootfs, Command::Boot],
        arg: Some(Arg { value_name: "NAME", ..Arg::long("image") }),
        summary: "pack, rootfs, boot: the image's name, as the device names its images: the image set says it, and a root is held to that image's declared root_sha256. pack: the plan carries that image's boot lease ([install.lease.NAME] of the device's declaration), or none where it declares none; needed where an image of the device declares a lease.",
        ..Input::EMPTY
    };

    INDEX: String, Command = Input {
        key: "index",
        ty: Type::String,
        subcommands: &[Command::Check],
        arg: Some(Arg { value_name: "FILES", ..Arg::long("index") }),
        summary: "check: the unpacked index (deb: Packages; apk: APKINDEX) of every repository the distribution takes packages from, ours included, comma-separated: a package the composition installs that none of them holds is refused. Needs --distro; read, never fetched.",
        ..Input::EMPTY
    };

    RELEASE: String, Command = Input {
        key: "release",
        ty: Type::String,
        subcommands: &[Command::Ramdisk],
        arg: Some(Arg { value_name: "RELEASE", ..Arg::long("release") }),
        summary: "ramdisk: the kernel release the modules sit under (lib/modules/RELEASE) in the ramdisk.",
        ..Input::EMPTY
    };

    KIND: String, Command = Input {
        key: "kind",
        ty: Type::String,
        subcommands: &[Command::Schema],
        arg: Some(Arg { value_name: "KIND", ..Arg::long("kind") }),
        summary: "schema: the kind whose JSON Schema is printed (declaration, distro, install, part, composition or image-set).",
        ..Input::EMPTY
    };

    FORMAT: Format, Command = Input {
        key: "format",
        ty: Type::Enum,
        allowed: &["json"],
        subcommands: &[Command::Compose],
        arg: Some(Arg { value_name: "FORMAT", ..Arg::long("format") }),
        summary: "compose: the form the composition is printed in (json).",
        ..Input::EMPTY
    };

    ROOT: String, Command = Input {
        key: "root",
        ty: Type::String,
        subcommands: &[Command::Verify],
        arg: Some(Arg { value_name: "ROOT", ..Arg::long("root") }),
        summary: "verify: the built root, a folder or a tar of one (pack's root.tar.gz).",
        ..Input::EMPTY
    };

    COMPOSITION: String, Command = Input {
        key: "composition",
        ty: Type::String,
        subcommands: &[Command::Verify],
        arg: Some(Arg { value_name: "FILE", ..Arg::long("composition") }),
        summary: "verify: the composition the root is checked against, as compose --format json printed it; without it the composition is made from --device and --distro.",
        ..Input::EMPTY
    };

    HELP: bool = Input {
        key: "help",
        ty: Type::Bool,
        default: Some(false),
        arg: Some(Arg { short: Some('h'), ..Arg::long("help") }),
        summary: "Print this usage and stop.",
        ..Input::EMPTY
    };

    VERSION: bool = Input {
        key: "version",
        ty: Type::Bool,
        default: Some(false),
        arg: Some(Arg::long("version")),
        summary: "Print the version and stop.",
        ..Input::EMPTY
    };

    DRY_RUN: bool, Command = Input {
        key: "dry_run",
        ty: Type::Bool,
        subcommands: &[Command::Install, Command::Rootfs, Command::Boot, Command::Pack],
        arg: Some(Arg::long("dry-run")),
        summary: "install, rootfs, boot, pack: only list the commands; nothing is run or written.",
        ..Input::EMPTY
    };
}

/// The usage `--help` prints: every declared argument with its summary.
pub fn usage(name: &str, about: &str) -> String {
    let mut out = format!("Usage: {name} [OPTIONS] [ARGS]\n\n{about}\n\nArguments:\n");
    for r in Contract::records() {
        let sig = r.usage();
        if !sig.is_empty() {
            out.push_str(&format!(
                "  {sig:<22} {}\n",
                r.summary.clone().unwrap_or_default()
            ));
        }
    }
    out
}
