//! Boot images, header v0: packed byte for byte as mkbootimg writes them, read back, and counted against what
//! the device's declaration ([boot]) says they must be.
//!
//! The header layer is abootimg-oxide (parse and write). It writes v0 header bytes exactly as mkbootimg does,
//! but two things are ours: the header's id - mkbootimg's v0 id is
//! a SHA-1 over kernel, ramdisk and second, each followed by its size, where the crate's helper hashes five
//! parts - and the padding after the last part, which the crate's full_write only seeks to.

use crate::boot::{os_words, Boot, BootFormat, Finding, Verdict};
use crate::{avb, fdt};
use abootimg_oxide::{Header, HeaderV0, HeaderV0Versioned, OsVersionPatch};
use sha1::{Digest, Sha1};
use sha2::Digest as _;
use std::io::{Cursor, Write};

pub const MAGIC: &[u8; 8] = b"ANDROID!";
const CMDLINE_MAX: usize = 1535;

pub fn pad_to(out: &mut Vec<u8>, page: usize) {
    let r = out.len() % page;
    if r != 0 {
        out.resize(out.len() + page - r, 0);
    }
}

/// The kernel as `[boot]` kernel_compression (`declared`) says it goes into the image, before a device tree is
/// appended: `gzip` compresses it with no name and no time, so equal kernels give equal bytes; a kernel that is
/// already gzipped (RFC 1952's magic) and a declaration with no word are left as they are. [`pack`] takes the
/// parts as they are: this is for a caller that holds an uncompressed kernel.
pub fn compress_kernel(kernel: &[u8], declared: Option<&str>) -> Result<Vec<u8>, String> {
    match declared {
        None => Ok(kernel.to_vec()),
        Some("gzip") if kernel.starts_with(&[0x1f, 0x8b]) => Ok(kernel.to_vec()),
        Some("gzip") => {
            let mut e =
                flate2::GzBuilder::new().write(Vec::new(), flate2::Compression::new(9));
            e.write_all(kernel).map_err(|e| e.to_string())?;
            e.finish().map_err(|e| e.to_string())
        }
        Some(other) => Err(format!(
            "[boot] kernel_compression {other:?} is not one this tool compresses a kernel with (gzip)"
        )),
    }
}

/// The image mkbootimg would write for these parts and these header facts (no second image).
pub fn pack(boot: &Boot, kernel: &[u8], ramdisk: &[u8]) -> Result<Vec<u8>, String> {
    if boot.header_version != 0 {
        return Err(format!(
            "header_version {} is not supported yet: this tool packs header v0",
            boot.header_version
        ));
    }
    if ![2048, 4096, 8192, 16384].contains(&boot.pagesize) {
        return Err(format!(
            "pagesize {} is not one of 2048, 4096, 8192, 16384",
            boot.pagesize
        ));
    }
    if boot.cmdline.len() > CMDLINE_MAX {
        return Err(format!(
            "the command line is {} bytes; the header holds {CMDLINE_MAX}",
            boot.cmdline.len()
        ));
    }
    let addr = |off: u32, what: &str| {
        boot.base
            .checked_add(off)
            .ok_or_else(|| format!("base + {what} does not fit 32 bits"))
    };
    let mut cmdline = Box::new([0u8; 1536]);
    cmdline[..boot.cmdline.len()].copy_from_slice(boot.cmdline.as_bytes());
    let id = v0_id(kernel, ramdisk, &[]);
    let mut header = HeaderV0 {
        kernel_size: kernel.len() as u32,
        kernel_addr: addr(boot.kernel_offset, "kernel_offset")?,
        ramdisk_size: ramdisk.len() as u32,
        ramdisk_addr: addr(boot.ramdisk_offset, "ramdisk_offset")?,
        // no second image: mkbootimg writes size 0 and address 0 whatever second_offset says
        second_bootloader_size: 0,
        second_bootloader_addr: 0,
        tags_addr: addr(boot.tags_offset, "tags_offset")?,
        page_size: boot.pagesize,
        osversionpatch: OsVersionPatch(boot.os_word()?),
        board_name: [0; 16],
        cmdline,
        hash_digest: id,
        versioned: HeaderV0Versioned::V0,
    };
    stamp(&mut header)?;
    let page = boot.pagesize as usize;
    let mut out = Vec::new();
    Header::V0(header.clone())
        .write(&mut out)
        .map_err(|e| format!("cannot write the header: {e}"))?;
    pad_to(&mut out, page);
    out.extend_from_slice(kernel);
    pad_to(&mut out, page);
    out.extend_from_slice(ramdisk);
    pad_to(&mut out, page);
    debug_assert_eq!(out.len(), header.boot_image_size());
    if boot.avb_footer {
        return with_footer(out, boot);
    }
    Ok(out)
}

/// The word by which a running image is told from every other: `lpoco.image=` on the header's command line. An image
/// asks for it by writing the word with any value (`lpoco.image=auto`); whoever packs it here puts the image's own
/// value there, so a value copied from another image never stays. The kernel hands the line on in /proc/cmdline and
/// knows no such parameter.
pub const IMAGE_WORD: &str = "lpoco.image=";

/// Every `lpoco.image=` word of the line given `value`; the line as it is where it has none.
fn with_word(cmdline: &str, value: &str) -> String {
    cmdline
        .split(' ')
        .map(|word| {
            if word.starts_with(IMAGE_WORD) {
                format!("{IMAGE_WORD}{value}")
            } else {
                word.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// The line with the word's value taken out: what two images are compared by beside their parts.
pub fn unstamped(cmdline: &str) -> String {
    with_word(cmdline, "")
}

/// This image's value of the word: 16 hex digits of a SHA-256 over the header's id (kernel, ramdisk and second) and
/// the command line with the word's value taken out. The id leaves the command line out, so the value can stand in it.
pub fn image_word(id: &[u8; 32], cmdline: &str) -> String {
    let digest = sha2::Sha256::new()
        .chain_update(id)
        .chain_update(unstamped(cmdline).as_bytes())
        .finalize();
    digest[..8]
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// Puts the image's own value into the header's word, where the command line asks for one.
pub fn stamp(header: &mut HeaderV0) -> Result<(), String> {
    let cmdline = cmdline_of(header)?;
    if !cmdline.split(' ').any(|word| word.starts_with(IMAGE_WORD)) {
        return Ok(());
    }
    let stamped = with_word(&cmdline, &image_word(&header.hash_digest, &cmdline));
    if stamped.len() > CMDLINE_MAX {
        return Err(format!(
            "the command line with its {IMAGE_WORD} value is {} bytes; the header holds {CMDLINE_MAX}",
            stamped.len()
        ));
    }
    header.cmdline.fill(0);
    header.cmdline[..stamped.len()].copy_from_slice(stamped.as_bytes());
    Ok(())
}

/// The image grown to the boot partition with the AVB hash footer (algorithm NONE, sha256 digest). The salt is the
/// image's own digest, so the same inputs give the same bytes (avbtool draws a random one).
fn with_footer(image: Vec<u8>, boot: &Boot) -> Result<Vec<u8>, String> {
    let partition = boot
        .partition_size
        .ok_or("avb_footer = true needs partition_size: the footer sits at the partition's end")?;
    let salt = sha2::Sha256::digest(&image).to_vec();
    let footer = avb::Footer {
        original: image.len(),
        partition: "boot".into(),
        salt,
        hash_algorithm: "sha256".into(),
        rollback_index: 0,
        do_not_use_ab: false,
        props: vec![],
        held: vec![],
        described: 0,
        release: "osfact".into(),
    };
    avb::add_footer(&image, partition as usize, &footer)
}

/// A boot image read back: its header and its parts.
pub struct Image<'a> {
    pub header: HeaderV0,
    pub kernel: &'a [u8],
    pub ramdisk: &'a [u8],
    pub second: &'a [u8],
    pub len: usize,
}

pub fn read(bytes: &[u8]) -> Result<Image<'_>, String> {
    if bytes.get(..8) != Some(&MAGIC[..]) {
        return Err("not a boot image: no ANDROID! magic".into());
    }
    let header = match Header::parse(&mut Cursor::new(bytes)).map_err(|e| format!("header: {e}"))? {
        Header::V0(h) if h.header_version() == 0 => h,
        Header::V0(h) => {
            return Err(format!(
                "header version {} is not supported yet: this tool reads header v0",
                h.header_version()
            ))
        }
        Header::V3(h) => {
            return Err(format!(
                "header version {} is not supported yet: this tool reads header v0",
                h.header_version()
            ))
        }
    };
    let part = |pos: usize, size: u32| {
        bytes.get(pos..pos + size as usize).ok_or_else(|| {
            format!(
                "the image is cut short: a part of {size} bytes at {pos} runs past its {} bytes",
                bytes.len()
            )
        })
    };
    Ok(Image {
        kernel: part(header.kernel_position(), header.kernel_size)?,
        ramdisk: part(header.ramdisk_position(), header.ramdisk_size)?,
        second: part(
            header.second_bootloader_position(),
            header.second_bootloader_size,
        )?,
        len: bytes.len(),
        header,
    })
}

/// The header's command line, as written: it goes into a declaration and is held against one.
pub fn cmdline_of(h: &HeaderV0) -> Result<String, String> {
    let end = h
        .cmdline
        .iter()
        .position(|&c| c == 0)
        .unwrap_or(h.cmdline.len());
    std::str::from_utf8(&h.cmdline[..end])
        .map(str::to_string)
        .map_err(|_| "the header's cmdline is not text (UTF-8)".to_string())
}

impl Image<'_> {
    /// The header's facts as a `[boot]` table, as a declaration would say them (the header holds addresses, so
    /// they are shown as offsets from base 0).
    pub fn info(&self) -> Result<String, String> {
        let h = &self.header;
        let (v, p) = os_words(h.osversionpatch.0);
        let mut s = String::from("[boot]\nheader_version = 0\nbase = 0x0\n");
        s += &format!("kernel_offset = {:#x}\n", h.kernel_addr);
        s += &format!("ramdisk_offset = {:#x}\n", h.ramdisk_addr);
        if h.second_bootloader_size != 0 {
            s += &format!("second_offset = {:#x}\n", h.second_bootloader_addr);
        }
        s += &format!("tags_offset = {:#x}\n", h.tags_addr);
        s += &format!("pagesize = {}\n", h.page_size);
        if let Some(v) = v {
            s += &format!("os_version = \"{v}\"\n");
        }
        if let Some(p) = p {
            s += &format!("os_patch_level = \"{p}\"\n");
        }
        s += &format!("cmdline = {:?}\n", cmdline_of(h)?);
        s += &format!(
            "# kernel {} bytes, ramdisk {} bytes, second {} bytes; the image is {} bytes\n",
            self.kernel.len(),
            self.ramdisk.len(),
            self.second.len(),
            self.len
        );
        if let Some((at, total)) = fdt::appended(self.kernel) {
            s += &format!("# a device tree of {total} bytes is appended to the kernel at {at}\n");
            if let Some(id) = fdt::root_property(&self.kernel[at..], "qcom,msm-id") {
                let cells: Vec<String> = id.iter().map(|c| format!("{c:#x}")).collect();
                s += &format!("msm_id = [{}]\n", cells.join(", "));
            }
        }
        Ok(s)
    }

    /// Where the appended device tree starts in the kernel blob, if one is.
    pub fn dtb(&self) -> Option<&[u8]> {
        fdt::appended(self.kernel).map(|(at, _)| &self.kernel[at..])
    }
}

fn eq<T: PartialEq + std::fmt::Debug>(
    name: &'static str,
    got: T,
    want: T,
    show: impl Fn(&T) -> String,
) -> Finding {
    let verdict = if got == want {
        Verdict::Ok(show(&got))
    } else {
        Verdict::Fail(format!("got {}, want {}", show(&got), show(&want)))
    };
    Finding { name, verdict }
}

fn hex(v: &u32) -> String {
    format!("{v:#x}")
}

/// What a boot image must be for the device whose declaration says `boot`: magic, header v0, the size within the
/// partition, the offsets, the page size, the os words, the command line, and the appended device tree with its
/// qcom,msm-id. Returns the findings; a magic that is wrong ends the list there.
pub fn check(bytes: &[u8], boot: &Boot) -> Vec<Finding> {
    let magic_ok = bytes.get(..8) == Some(&MAGIC[..]);
    let mut out = vec![Finding {
        name: "magic",
        verdict: if magic_ok {
            Verdict::Ok("ANDROID!".into())
        } else {
            Verdict::Fail("got no ANDROID! at the start".into())
        },
    }];
    let img = match read(bytes) {
        Ok(i) if magic_ok => i,
        Ok(_) => return out,
        Err(e) => {
            out.push(Finding {
                name: "header version",
                verdict: Verdict::Fail(e),
            });
            return out;
        }
    };
    let h = &img.header;
    out.push(eq("header version", h.header_version(), 0, |v| {
        v.to_string()
    }));
    out.push(match boot.partition_size {
        Some(max) => Finding {
            name: "size within partition",
            verdict: if img.len as u64 <= max {
                Verdict::Ok(format!("{} of {max} bytes", img.len))
            } else {
                Verdict::Fail(format!("got {} bytes, the partition holds {max}", img.len))
            },
        },
        None => Finding {
            name: "size within partition",
            verdict: Verdict::NotMeasured("[boot] has no partition_size".into()),
        },
    });
    let want = |off: u32| boot.base.wrapping_add(off);
    out.push(eq(
        "kernel offset",
        h.kernel_addr,
        want(boot.kernel_offset),
        hex,
    ));
    out.push(eq(
        "ramdisk offset",
        h.ramdisk_addr,
        want(boot.ramdisk_offset),
        hex,
    ));
    out.push(eq("tags offset", h.tags_addr, want(boot.tags_offset), hex));
    // an image without a second part carries 0 here (mkbootimg writes 0 whatever second_offset says)
    let second_want = if h.second_bootloader_size == 0 {
        0
    } else {
        want(boot.second_offset)
    };
    out.push(eq(
        "second address",
        h.second_bootloader_addr,
        second_want,
        hex,
    ));
    out.push(eq("page size", h.page_size, boot.pagesize, |v| {
        v.to_string()
    }));
    out.push(match boot.os_word() {
        Ok(w) => eq("os words", h.osversionpatch.0, w, |v| {
            let (a, b) = os_words(*v);
            format!(
                "{} {}",
                a.unwrap_or("none".into()),
                b.unwrap_or("none".into())
            )
        }),
        Err(e) => Finding {
            name: "os words",
            verdict: Verdict::Fail(format!("the declaration: {e}")),
        },
    });
    out.push(match cmdline_of(h) {
        Ok(cmdline) => {
            // where the declaration asks for the image's word, the value is the one of the parts as they are
            let want = if boot.cmdline.contains(IMAGE_WORD) {
                let id = v0_id(img.kernel, img.ramdisk, img.second);
                with_word(&boot.cmdline, &image_word(&id, &boot.cmdline))
            } else {
                boot.cmdline.clone()
            };
            eq("cmdline", cmdline, want, |s| format!("{s:?}"))
        }
        Err(why) => Finding {
            name: "cmdline",
            verdict: Verdict::Fail(why),
        },
    });
    if boot.avb_footer {
        out.push(match avb::verify(bytes) {
            Ok(true) => Finding {
                name: "avb footer",
                verdict: Verdict::Ok("the hash descriptor matches the image".into()),
            },
            Ok(false) => Finding {
                name: "avb footer",
                verdict: Verdict::Fail("the hash descriptor does not match the image".into()),
            },
            Err(e) => Finding {
                name: "avb footer",
                verdict: Verdict::Fail(e),
            },
        });
    }
    match img.dtb() {
        Some(dtb) => {
            out.push(Finding {
                name: "appended dtb",
                verdict: Verdict::Ok(format!("{} bytes after the kernel", dtb.len())),
            });
            out.push(match &boot.msm_id {
                Some(want) => {
                    let got = fdt::root_property(dtb, "qcom,msm-id").unwrap_or_default();
                    eq("qcom,msm-id", got, want.clone(), |v| {
                        v.iter().map(hex).collect::<Vec<_>>().join(" ")
                    })
                }
                None => Finding {
                    name: "qcom,msm-id",
                    verdict: Verdict::NotMeasured("[boot] has no msm_id".into()),
                },
            });
        }
        None => out.push(Finding {
            name: "appended dtb",
            verdict: Verdict::Fail("no device tree ends the kernel blob".into()),
        }),
    }
    out
}

/// mkbootimg's v0 id: a SHA-1 over kernel, ramdisk and second, each followed by its size, in the header's
/// 32 bytes.
pub fn v0_id(kernel: &[u8], ramdisk: &[u8], second: &[u8]) -> [u8; 32] {
    let mut sha = Sha1::new();
    for part in [kernel, ramdisk, second] {
        sha.update(part);
        sha.update((part.len() as u32).to_le_bytes());
    }
    let mut id = [0u8; 32];
    id[..20].copy_from_slice(&sha.finalize());
    id
}

/// The android-bootimg format as a [`BootFormat`]: header v0 (see [`pack`], [`check`]).
pub struct AndroidBootimg;

impl AndroidBootimg {
    pub const NAME: &'static str = "android-bootimg";
}

impl BootFormat for AndroidBootimg {
    fn pack(&self, boot: &Boot, kernel: &[u8], ramdisk: &[u8]) -> Result<Vec<u8>, String> {
        pack(boot, kernel, ramdisk)
    }
    fn check(&self, image: &[u8], boot: &Boot) -> Vec<Finding> {
        check(image, boot)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn boot(cmdline: &str) -> Boot {
        let mut declared: Boot = toml::from_str(
            "kernel_offset = 0x8000\nramdisk_offset = 0x1000000\ntags_offset = 0x100\npagesize = 4096\ncmdline = \"\"\n",
        )
        .unwrap();
        declared.cmdline = cmdline.into();
        declared
    }

    fn cmdline_in(image: &[u8]) -> String {
        cmdline_of(&read(image).unwrap().header).unwrap()
    }

    #[test]
    fn a_packed_image_that_asks_for_its_word_carries_one_of_its_own() {
        let declared = boot("rootwait lpoco.image=auto quiet");
        let image = pack(&declared, b"kernel", b"ramdisk").unwrap();
        let said = cmdline_in(&image);
        let word = said
            .strip_prefix("rootwait lpoco.image=")
            .and_then(|rest| rest.strip_suffix(" quiet"))
            .unwrap_or_else(|| panic!("{said}"));
        assert_eq!(word.len(), 16, "{said}");
        assert_eq!(word, image_word(&v0_id(b"kernel", b"ramdisk", &[]), &said));
        let failed: Vec<String> = check(&image, &declared)
            .into_iter()
            .filter(|f| matches!(f.verdict, Verdict::Fail(_)) && f.name == "cmdline")
            .map(|f| format!("{:?}", f.verdict))
            .collect();
        assert_eq!(failed, Vec::<String>::new());

        // another ramdisk, or another word beside it, is another image
        let other = cmdline_in(&pack(&declared, b"kernel", b"ramdisk2").unwrap());
        assert_ne!(other, said);
        let worded = boot("rootwait lpoco.image=auto quiet debug");
        let worded = cmdline_in(&pack(&worded, b"kernel", b"ramdisk").unwrap());
        assert!(!worded.contains(word), "{worded}");
        // a value copied from another image does not stay
        let copied = boot(&said);
        assert_eq!(
            cmdline_in(&pack(&copied, b"kernel", b"ramdisk2").unwrap()),
            other
        );
    }

    #[test]
    fn a_packed_image_that_asks_for_no_word_has_its_command_line_as_declared() {
        let image = pack(&boot("rootwait  quiet"), b"kernel", b"ramdisk").unwrap();
        assert_eq!(cmdline_in(&image), "rootwait  quiet");
    }

    #[test]
    fn a_cmdline_that_is_no_text_is_refused_never_said_changed() {
        // header v0 (AOSP bootimg.h): the magic, page_size at byte 36, the cmdline from byte 64
        let mut image = vec![0u8; 4096];
        image[..8].copy_from_slice(&MAGIC[..]);
        image[36..40].copy_from_slice(&2048u32.to_le_bytes());
        image[64..66].copy_from_slice(b"a=");
        let said = read(&image).unwrap().info().unwrap();
        assert!(said.contains("cmdline = \"a=\""), "{said}");
        image[66] = 0x80;
        let why = read(&image).unwrap().info().expect_err("0x80 is no UTF-8");
        assert!(why.contains("cmdline"), "{why}");
    }
}
