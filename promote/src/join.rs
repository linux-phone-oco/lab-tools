//! The join of the two judgements where the written boot image is not the one the root was judged through: the two
//! carry the same kernel and the same ramdisk files by their bytes, so that what differs is only where the root
//! comes from. The files that may differ are the lab's to name (`[procedures.promote] join_differs`).

use std::collections::{BTreeMap, BTreeSet};
use std::io::Read;

/// The bytes of two Android boot images, held to each other; Ok with what was found equal.
pub fn join(written: &[u8], judged: &[u8], differs: &[String]) -> Result<String, String> {
    let read = |what: &str, bytes| {
        lpoco_bringup::image::read(bytes).map_err(|e| format!("{what} is no boot image: {e}"))
    };
    let (w, j) = (
        read("the written boot image", written)?,
        read("the judged boot image", judged)?,
    );
    // the header facts: the load addresses and the command line the bootloader hands the kernel
    let facts = |info: Result<String, String>| -> Result<Vec<String>, String> {
        Ok(info?
            .lines()
            .filter(|l| !l.starts_with('#'))
            .map(str::to_string)
            .collect())
    };
    if facts(w.info())? != facts(j.info())? && !differs.iter().any(|d| d == "header") {
        return Err("the written boot image and the judged one differ in their header facts (load addresses, command line): name `header` in join_differs if they are meant to".into());
    }
    if w.kernel != j.kernel {
        return Err("the written boot image and the judged one carry different kernels".into());
    }
    if w.second != j.second {
        return Err(
            "the written boot image and the judged one carry different second stages".into(),
        );
    }
    let (w, j) = (files(w.ramdisk)?, files(j.ramdisk)?);
    let names: BTreeSet<&String> = w.keys().chain(j.keys()).collect();
    let apart: Vec<&str> = names
        .iter()
        .filter(|n| w.get(**n) != j.get(**n))
        .map(|n| n.as_str())
        .filter(|n| !differs.iter().any(|d| d == n))
        .collect();
    if !apart.is_empty() {
        return Err(format!(
            "the written boot image and the judged one differ in files [procedures.promote] join_differs does not name: {}",
            apart.join(", ")
        ));
    }
    let same = names.iter().filter(|n| w.get(**n) == j.get(**n)).count();
    Ok(format!(
        "the written boot image and the judged one carry the same kernel and {same} equal ramdisk files; they differ only in what join_differs names"
    ))
}

/// Every entry of a ramdisk by its name: its mode and bytes. Concatenated archives are read in order, the later
/// entry standing, as the kernel unpacks them.
fn files(ramdisk: &[u8]) -> Result<BTreeMap<String, (u32, Vec<u8>)>, String> {
    let raw = unpacked(ramdisk)?;
    let mut out = BTreeMap::new();
    let mut at = 0usize;
    const HEADER: usize = 110;
    let bad = || "the ramdisk is no newc cpio archive".to_string();
    while at < raw.len() {
        // zeros pad an archive to its block size
        if raw[at] == 0 {
            at += 1;
            continue;
        }
        let header = raw.get(at..at + HEADER).ok_or_else(bad)?;
        if &header[..6] != b"070701" && &header[..6] != b"070702" {
            return Err(bad());
        }
        let field = |n: usize| {
            std::str::from_utf8(&header[6 + 8 * n..14 + 8 * n])
                .ok()
                .and_then(|h| u32::from_str_radix(h, 16).ok())
                .ok_or_else(bad)
        };
        let (mode, size, name_size) = (field(1)?, field(6)? as usize, field(11)? as usize);
        let name_end = at + HEADER + name_size;
        let name = raw
            .get(at + HEADER..name_end.saturating_sub(1))
            .ok_or_else(bad)?;
        let data_at = at + (HEADER + name_size).next_multiple_of(4);
        let data = raw.get(data_at..data_at + size).ok_or_else(bad)?;
        at = data_at + size.next_multiple_of(4);
        let name = String::from_utf8_lossy(name).into_owned();
        if name != "TRAILER!!!" {
            out.insert(name, (mode, data.to_vec()));
        }
    }
    if out.is_empty() {
        return Err(bad());
    }
    Ok(out)
}

fn unpacked(ramdisk: &[u8]) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    let said = |e: std::io::Error| format!("the ramdisk does not unpack: {e}");
    match ramdisk {
        [0x1f, 0x8b, ..] => {
            flate2::read::MultiGzDecoder::new(ramdisk)
                .read_to_end(&mut out)
                .map_err(said)?;
        }
        [0xfd, b'7', b'z', b'X', b'Z', ..] => {
            xz2::read::XzDecoder::new_multi_decoder(ramdisk)
                .read_to_end(&mut out)
                .map_err(said)?;
        }
        other => out.extend_from_slice(other),
    }
    Ok(out)
}
