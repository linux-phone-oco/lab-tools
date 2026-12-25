//! Composing: a pure function of one distribution and the parts read to one resolved image, or every refusal found
//! (design.md section 7). Lists add up, each item once; a value is set in one place, and anything set twice is refused
//! naming both; `needs` pulls a part in once; the order of everything ordered is derived (needs first, then name).
//! Nothing is built here: the result is the profile the root build reads, and what the parts ask of the kernel.

use crate::declaration::DeclaredPart;
use crate::distro::{self, Names, Profile};
use crate::initsys::{self, Wired, Wiring};
use crate::netsys::{self, Address, Interface, Reader};
use crate::part::{KernelNeeds, PartName};
use crate::pkgformat::Index;
use crate::ramdisk::Ramdisk;
use crate::root_links::{Enable, File};
use crate::tree::Loaded;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// One image's resolved declaration.
#[derive(Debug)]
pub struct Image {
    /// What the root build reads: the distribution with the parts' packages, service links and files added.
    pub profile: Profile,
    /// The parts in the order composing derived: needs first, then name.
    pub parts: Vec<String>,
    pub kernel: KernelNeeds,
    pub health: Vec<String>,
    pub firmware_from_partitions: Vec<String>,
    /// The ramdisk the parts ask for, joined.
    pub ramdisk: Ramdisk,
    /// Each of `parts` with the run that proved it, or none: the unproven part is the one this image brings up.
    pub proving: Vec<(String, Option<String>)>,
    /// What each of `parts` resolved to in the distribution's names, in the same order.
    pub resolved: Vec<Resolved>,
    /// Each service the image runs, by the name its init knows it by, with how it is switched on: the distribution's
    /// own first, then the parts', each place once.
    pub wired: Vec<Service>,
}

/// What one part resolved to in a distribution: its neutral names in the distribution's, and the files it wants.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Resolved {
    /// The part's name.
    pub name: String,
    /// Where the part was found: `device`, `distribution` or `commons`.
    pub origin: String,
    /// The parts it needs, as its file names them: each is composed with it.
    pub needs: Vec<String>,
    /// Each package the part wants, with the distribution's packages for it.
    pub packages: Vec<PackageNames>,
    /// Each service the part wants, with the name the distribution's init knows it by.
    pub services: Vec<ServiceName>,
    /// The paths of the files the part wants in the root, relative to it (a file two parts want alike is in both).
    pub files: Vec<String>,
    /// The health checks that prove the part, by id.
    pub health: Vec<String>,
}

/// A neutral package name and the distribution's packages for it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PackageNames {
    pub neutral: String,
    pub names: Vec<String>,
}

/// A neutral service name, the name the distribution's init knows it by, and the package that init needs for it
/// beside the service's own (OpenRC: the `-openrc` subpackage).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ServiceName {
    pub neutral: String,
    pub name: String,
    pub init_package: Option<String>,
}

/// One service switched on in the image: the name its init knows it by and the link or preset line that does it.
/// A distribution that runs one service at several levels gives one of these per level.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Service {
    pub name: String,
    pub wiring: Wired,
}

/// The image of `profile` with the device's proven parts (those not under `lab/`) and the `named` ones, each with the
/// parts it needs.
pub fn image(profile: Profile, loaded: &[Loaded], named: &[String]) -> Result<Image, Vec<String>> {
    image_declared(profile, loaded, named, &[])
}

/// The image as `image` makes it, with the parts the device's declaration lists for this distribution: each is taken
/// (with what it needs) and has the run the declaration gives it. A run the part's own file gives too must be the same.
pub fn image_declared(
    profile: Profile,
    loaded: &[Loaded],
    named: &[String],
    declared: &[DeclaredPart],
) -> Result<Image, Vec<String>> {
    let index: BTreeMap<&PartName, &Loaded> = loaded.iter().map(|l| (&l.name, l)).collect();
    let mut refused = distro::only_the_distro(&profile);
    base_packages_are_no_parts(&profile, loaded, &mut refused);
    let named: Vec<String> = named
        .iter()
        .cloned()
        .chain(declared.iter().map(|d| d.name.as_str().to_string()))
        .collect();
    let order = selection(&index, loaded, &named, &mut refused);
    let mut image = Image {
        profile,
        parts: Vec::new(),
        kernel: KernelNeeds::default(),
        health: Vec::new(),
        firmware_from_partitions: Vec::new(),
        ramdisk: Ramdisk::default(),
        proving: Vec::new(),
        resolved: Vec::new(),
        wired: Vec::new(),
    };
    let mut files = Files::of(&image.profile);
    let mut wires = Wires::default();
    base_services(&mut image.profile, &mut wires, &mut refused);
    for l in &order {
        add_part(&mut image, &mut files, &mut wires, l, &mut refused);
    }
    network(&mut image, &mut files, &mut wires, &order, &mut refused);
    first_boot_files(&mut image.profile, &mut files, &mut refused);
    preset_file(&mut image.profile, &wires, &mut refused);
    services_off(&mut image.profile, &wires, &mut refused);
    image.wired = wires.wired;
    declared_runs(&mut image, declared, &index, &mut refused);
    // the names are spent: the written profile holds the packages, links and files they resolved to
    image.profile.names = Names::default();
    if refused.is_empty() {
        Ok(image)
    } else {
        Err(refused)
    }
}

/// The runs the declaration gives, set on the parts they name. A run is set in one place: the part's own `proven` that
/// differs from the declaration's is refused naming both (the same run twice is the same run).
fn declared_runs(
    image: &mut Image,
    declared: &[DeclaredPart],
    index: &BTreeMap<&PartName, &Loaded>,
    refused: &mut Vec<String>,
) {
    for d in declared {
        let Some(run) = &d.run else { continue };
        let Some(slot) = image.proving.iter_mut().find(|(n, _)| n == d.name.as_str()) else {
            continue; // a name no tree holds: refused by the selection
        };
        match (&slot.1, index.get(&d.name)) {
            (Some(own), Some(l)) if own != run => refused.push(format!(
                "part {} has its run set two ways: {own} by the part ({}) and {run} by the device's declaration",
                d.name.as_str(),
                l.file
            )),
            _ => slot.1 = Some(run.clone()),
        }
    }
}

/// A package has one home: a part's package in the distribution's base set too is a device's or a lab's value in the
/// distribution, refused naming both.
fn base_packages_are_no_parts(profile: &Profile, loaded: &[Loaded], refused: &mut Vec<String>) {
    for l in loaded {
        for p in l
            .part
            .packages
            .iter()
            .filter(|p| profile.distro.packages.contains(p))
        {
            refused.push(format!(
                "package {p} is in the {} distribution's base set and wanted by part {} ({}): a part's package is the part's, not the distribution's",
                profile.distro.name,
                l.name.as_str(),
                l.file
            ));
        }
    }
}

/// The parts the image holds, in derived order; a name that is not there, an unknown need and a loop are refusals.
fn selection<'a>(
    index: &BTreeMap<&PartName, &'a Loaded>,
    loaded: &'a [Loaded],
    named: &[String],
    refused: &mut Vec<String>,
) -> Vec<&'a Loaded> {
    let mut wanted: BTreeSet<&PartName> = loaded
        .iter()
        .filter(|l| {
            l.origin == "device" && l.part.proven.is_some() && !l.name.as_str().starts_with("lab/")
        })
        .map(|l| &l.name)
        .collect();
    for n in named {
        match PartName::new(n)
            .ok()
            .and_then(|n| index.get_key_value(&n).map(|(k, _)| *k))
        {
            Some(known) => {
                wanted.insert(known);
            }
            None => refused.push(format!("part {n} is named but is in no parts tree")),
        }
    }
    // pull in what is needed, once each
    let mut all: BTreeSet<&PartName> = BTreeSet::new();
    let mut queue: Vec<&PartName> = wanted.into_iter().collect();
    while let Some(name) = queue.pop() {
        if !all.insert(name) {
            continue;
        }
        for need in &index[name].part.needs {
            match index.get_key_value(need) {
                Some((known, _)) => queue.push(known),
                None => refused.push(format!(
                    "part {} ({}) needs {}, which is in no parts tree",
                    name.as_str(),
                    index[name].file,
                    need.as_str()
                )),
            }
        }
    }
    // needs first, ties by name: take, each round, the first part whose needs are all placed
    let mut placed: Vec<&PartName> = Vec::new();
    let mut left: BTreeSet<&PartName> = all;
    while !left.is_empty() {
        let ready = left.iter().copied().find(|n| {
            index[*n]
                .part
                .needs
                .iter()
                .all(|need| placed.contains(&need) || !index.contains_key(need))
        });
        match ready {
            Some(n) => {
                left.remove(n);
                placed.push(n);
            }
            None => {
                refused.push(needs_loop(index, &left));
                break;
            }
        }
    }
    placed.into_iter().map(|n| index[n]).collect()
}

/// Where each file of the image came from, so a second place that sets it differently is refused naming both.
struct Files {
    by_path: BTreeMap<String, (String, File)>,
    /// The ramdisk's paths (files and links) to who set them and to what: a source and mode, or a link target.
    ramdisk: BTreeMap<String, (String, String)>,
}

impl Files {
    fn of(profile: &Profile) -> Files {
        Files {
            ramdisk: BTreeMap::new(),
            by_path: profile
                .file
                .iter()
                .map(|f| (f.path.clone(), ("the distribution".to_string(), f.clone())))
                .collect(),
        }
    }
}

/// Puts a file WHO wants in the profile, once: whether it is there as WHO wants it. One that another set another way is
/// refused naming both.
fn place(
    profile: &mut Profile,
    files: &mut Files,
    who: &str,
    file: &File,
    refused: &mut Vec<String>,
) -> bool {
    match files.by_path.get(&file.path) {
        Some((other, there)) if there.content != file.content || there.mode != file.mode => {
            refused.push(format!(
                "file {} is set two ways: by {other} and by {who}",
                file.path
            ));
            false
        }
        Some(_) => true,
        None => {
            files
                .by_path
                .insert(file.path.clone(), (who.to_string(), file.clone()));
            profile.file.push(file.clone());
            true
        }
    }
}

/// What has the distribution's service make the files a root is packed without (ssh host keys): they are taken out of
/// every root, so a device that does not make them has none.
fn first_boot_files(profile: &mut Profile, files: &mut Files, refused: &mut Vec<String>) {
    let Some(service) = profile.distro.made_at_first_boot_by.clone() else {
        return;
    };
    let init = match initsys::for_init(&profile.distro.init) {
        Ok(init) => init,
        Err(e) => return refused.push(format!("{}: {e}", profile.distro.name)),
    };
    if let Err(e) = init.refuses_name(&service) {
        return refused.push(format!("{}: {e}", profile.distro.name));
    }
    let file = init.runs_without(&service, &profile.distro.made_at_first_boot);
    if let Some(file) = file {
        place(profile, files, "the distribution", &file, refused);
    }
}

/// The addresses the parts say, set by the program the distribution names: its files, and the service that reads them. An
/// interface two parts give different addresses is refused naming both, and so is an address in a distribution that
/// names no program or does not run it.
fn network(
    image: &mut Image,
    files: &mut Files,
    wires: &mut Wires,
    order: &[&Loaded],
    refused: &mut Vec<String>,
) {
    let mut said: BTreeMap<&Interface, (String, &Address)> = BTreeMap::new();
    for l in order {
        for address in &l.part.network {
            let who = format!("part {} ({})", l.name.as_str(), l.file);
            match said.get(&address.interface) {
                Some((other, first)) if *first != address => refused.push(format!(
                    "interface {} is given two addresses: by {other} and by {who}",
                    address.interface.as_str()
                )),
                Some(_) => {}
                None => {
                    said.insert(&address.interface, (who, address));
                }
            }
        }
    }
    if said.is_empty() {
        return;
    }
    let who: Vec<&str> = said.values().map(|(who, _)| who.as_str()).collect();
    let who = who.join(", ");
    let distro = &image.profile.distro;
    let Some(name) = distro.network.clone() else {
        refused.push(format!(
            "{who} says an address, and the {} distribution names no program that sets one ([distro] network)",
            distro.name
        ));
        return;
    };
    let system = match netsys::for_network(&name) {
        Ok(system) => system,
        Err(e) => {
            refused.push(format!("{}: {e}", distro.name));
            return;
        }
    };
    let addresses: Vec<Address> = said.values().map(|(_, a)| (*a).clone()).collect();
    let setting = system.set(&addresses);
    for set in &setting.files {
        if !place(&mut image.profile, files, &who, &set.file, refused) {
            continue;
        }
        for part in order {
            let gives = |a: &Address| set.of.contains(&a.interface);
            let of_it = |r: &&mut Resolved| r.name == part.name.as_str();
            if part.part.network.iter().any(gives) {
                let resolved = image.resolved.iter_mut().find(of_it);
                resolved
                    .expect("every part of the order is resolved")
                    .files
                    .push(set.file.path.clone());
            }
        }
    }
    match setting.reader {
        Reader::TheDistributions(service) => {
            if !wires.by_service.contains_key(service) {
                refused.push(format!(
                    "{who} says an address, which {name} sets when service {service} runs it: the {} distribution runs none ([services])",
                    image.profile.distro.name
                ));
            }
        }
        Reader::SwitchedOn {
            service,
            package,
            off,
        } => {
            let wiring = initsys::for_init(&image.profile.distro.init)
                .and_then(|init| init.enable(service, package, initsys::PART_LEVEL));
            match wiring {
                Ok(wiring) => {
                    wires.wire(service, &who, false, &wiring, refused);
                    add_wiring(&mut image.profile, wires, wiring);
                }
                Err(e) => refused.push(format!("{who}: {e}")),
            }
            wires.off.entry(off.to_string()).or_insert(who);
        }
    }
}

fn add_part(
    image: &mut Image,
    files: &mut Files,
    wires: &mut Wires,
    l: &Loaded,
    refused: &mut Vec<String>,
) {
    let who = format!("part {}", l.name.as_str());
    image.parts.push(l.name.as_str().to_string());
    image
        .proving
        .push((l.name.as_str().to_string(), l.part.proven.clone()));
    let dist = image.profile.distro.name.clone();
    let mut resolved = Resolved {
        name: l.name.as_str().to_string(),
        origin: l.origin.to_string(),
        needs: l
            .part
            .needs
            .iter()
            .map(|n| n.as_str().to_string())
            .collect(),
        packages: Vec::new(),
        services: Vec::new(),
        files: Vec::new(),
        health: l.part.health.clone(),
    };
    for p in &l.part.packages {
        if image.profile.distro.unpackaged.contains(p) {
            refused.push(format!(
                "{who} ({}) wants {p}; {dist} neither maps it nor has it ([distro] unpackaged)",
                l.file
            ));
        } else {
            let names = image.profile.names.packages_of(p);
            for own in &names {
                push_once(&mut image.profile.distro.packages, own);
            }
            resolved.packages.push(PackageNames {
                neutral: p.clone(),
                names,
            });
        }
    }
    for s in &l.part.services {
        if !plain_name(s) {
            refused.push(format!(
                "{who} ({}) has service '{s}': not a plain name",
                l.file
            ));
            continue;
        }
        resolved
            .services
            .extend(service(image, wires, &who, &l.file, s, refused));
    }
    // an init osfact has no adapter for is refused once, below
    let init = initsys::for_init(&image.profile.distro.init).ok();
    for s in &l.part.services_off {
        let name = image.profile.names.service_of(s);
        if !(plain_name(s) && plain_name(name)) {
            refused.push(format!(
                "{who} ({}) keeps service '{s}' off, which {dist} names '{name}': not a plain name",
                l.file
            ));
        } else if let Some(Err(e)) = init.as_ref().map(|init| init.refuses_name(name)) {
            refused.push(format!("{who} ({}) keeps service '{s}' off: {e}", l.file));
        } else {
            wires
                .off
                .entry(name.to_string())
                .or_insert_with(|| format!("{who} ({})", l.file));
        }
    }
    // an init osfact has no adapter for is refused once, here: its files cannot be judged
    let reads = initsys::Reads::of(&image.profile.distro.init)
        .map_err(|e| refused.push(format!("{dist}: {e}")))
        .ok();
    for f in &l.part.file {
        if !crate::root_links::plain(&f.path) {
            refused.push(format!(
                "{who} ({}) has file '{}': not a path of plain names relative to the root",
                l.file, f.path
            ));
            continue;
        }
        if let Some(other) = reads.as_ref().and_then(|r| r.only_another(&f.path)) {
            refused.push(format!(
                "{who} ({}) has file {}: only {other} reads it, and {dist}'s init is {}, which never does",
                l.file, f.path, image.profile.distro.init
            ));
            continue;
        }
        let network = image.profile.distro.network.as_deref();
        if let Some((own, other)) =
            network.and_then(|own| Some((own, netsys::only_another(own, &f.path)?)))
        {
            refused.push(format!(
                "{who} ({}) has file {}: only {other} reads it, and {dist} sets its network with {own}: say the address as [[network]] interface and address, in no file",
                l.file, f.path
            ));
            continue;
        }
        if place(
            &mut image.profile,
            files,
            &format!("{who} ({})", l.file),
            f,
            refused,
        ) {
            resolved.files.push(f.path.clone());
        }
    }
    image.resolved.push(resolved);
    if let Some(r) = &l.part.ramdisk {
        add_ramdisk(image, files, &who, &l.file, r, refused);
    }
    if let Some(k) = &l.part.kernel {
        for t in &k.topics {
            push_once(&mut image.kernel.topics, t);
        }
        for c in &k.config {
            push_once(&mut image.kernel.config, c);
        }
        for o in &k.overlays {
            push_once(&mut image.kernel.overlays, o);
        }
    }
    for h in &l.part.health {
        push_once(&mut image.health, h);
    }
    if let Some(f) = &l.part.firmware {
        for p in &f.from_partitions {
            push_once(&mut image.firmware_from_partitions, p);
        }
    }
}

/// Where each service is wired, so a part's service wired another way than the distribution's is refused naming both,
/// and the lines of the preset file.
#[derive(Default)]
struct Wires {
    /// The init's name of a service to who wired it and where (a distribution may wire one at several levels).
    by_service: BTreeMap<String, Vec<(String, String)>>,
    presets: BTreeSet<String>,
    /// The init's name of each service a part keeps off, to the first part that says so.
    off: BTreeMap<String, String>,
    /// Each service at each place it is wired, in the order composing met them.
    wired: Vec<Service>,
}

/// A part's service: wired by the distribution's init at the part level, with the package the init needs for it.
/// A service the distribution runs elsewhere is refused naming both. Returns the names it resolved to, or none when refused.
fn service(
    image: &mut Image,
    wires: &mut Wires,
    by: &str,
    file: &str,
    neutral: &str,
    refused: &mut Vec<String>,
) -> Option<ServiceName> {
    let who = format!("{by} ({file})");
    let dist = image.profile.distro.name.clone();
    let name = image.profile.names.service_of(neutral).to_string();
    if !plain_name(&name) {
        refused.push(format!(
            "{who} has service {neutral}, which {dist} names '{name}': not a plain name"
        ));
        return None;
    }
    let Some(package) = image.profile.names.packages_of(neutral).into_iter().next() else {
        refused.push(format!(
            "{who} has service {neutral}, whose package {dist} maps to none"
        ));
        return None;
    };
    let init = match initsys::for_init(&image.profile.distro.init) {
        Ok(init) => init,
        Err(e) => {
            refused.push(format!("{who} has service {neutral} ({dist}): {e}"));
            return None;
        }
    };
    match init.enable(&name, &package, initsys::PART_LEVEL) {
        Ok(wiring) => {
            let resolved = ServiceName {
                neutral: neutral.to_string(),
                name: name.clone(),
                init_package: wiring.package.clone(),
            };
            wires.wire(&name, &who, false, &wiring, refused);
            add_wiring(&mut image.profile, wires, wiring);
            Some(resolved)
        }
        Err(e) => {
            refused.push(format!("{who} has service {neutral} ({dist}): {e}"));
            None
        }
    }
}

/// The distribution's base services by runlevel, wired by its init; its `[services]` table is then spent (the
/// written profile holds the links). The init's package for each is the distribution's own base set's to list.
fn base_services(profile: &mut Profile, wires: &mut Wires, refused: &mut Vec<String>) {
    let services = std::mem::take(&mut profile.services);
    if services.is_empty() {
        return;
    }
    let dist = format!("the {} distribution", profile.distro.name);
    let init = match initsys::for_init(&profile.distro.init) {
        Ok(init) => init,
        Err(e) => {
            refused.push(format!("{dist}: {e}"));
            return;
        }
    };
    for (level, names) in services {
        for name in names {
            match init.enable(&name, &name, &level) {
                Ok(mut w) => {
                    w.package = None; // the distribution's base set lists what its own services need
                    wires.wire(&name, &dist, true, &w, refused);
                    add_wiring(profile, wires, w);
                }
                Err(e) => refused.push(format!("{dist}: {e}")),
            }
        }
    }
}

impl Wires {
    /// Records that WHO wired SERVICE at the wiring's place. A part's wiring of a service the distribution wires
    /// elsewhere is refused naming both; the same place again is the same wiring.
    fn wire(&mut self, name: &str, who: &str, base: bool, w: &Wiring, refused: &mut Vec<String>) {
        let at = w.how.place();
        let wired = self.by_service.entry(name.to_string()).or_default();
        if wired.iter().any(|(_, place)| *place == at) {
            return;
        }
        if let (false, Some((other, place))) = (base, wired.first()) {
            refused.push(format!(
                "service {name} is set two ways: {other} runs it at {place} and {who} at {at}"
            ));
        }
        wired.push((who.to_string(), at));
        self.wired.push(Service {
            name: name.to_string(),
            wiring: w.how.clone(),
        });
    }
}

/// Puts a wiring in the profile: its link, its preset line and the package its init needs, each once.
fn add_wiring(profile: &mut Profile, wires: &mut Wires, w: Wiring) {
    match w.how {
        Wired::Link { path, target } => {
            if !profile.enable.iter().any(|e| e.path == path) {
                profile.enable.push(Enable { path, target });
            }
        }
        Wired::Preset { line, .. } => {
            wires.presets.insert(line);
        }
    }
    if let Some(p) = w.package {
        push_once(&mut profile.distro.packages, &p);
    }
}

/// The services the parts keep off, by the init's names, into the profile the root build reads. One that is switched on
/// too is refused naming both: a service is on or off, whichever part is composed first.
fn services_off(profile: &mut Profile, wires: &Wires, refused: &mut Vec<String>) {
    for (name, who) in &wires.off {
        if let Some((other, place)) = wires.by_service.get(name).and_then(|on| on.first()) {
            refused.push(format!(
                "service {name} is set two ways: {other} runs it at {place} and {who} keeps it off"
            ));
        }
    }
    profile.service_off = wires.off.keys().cloned().collect();
}

/// The preset file of the image: one line per service, in name order, as the init's own file. A part that places
/// a file at the same path is refused: the path has one owner.
fn preset_file(profile: &mut Profile, wires: &Wires, refused: &mut Vec<String>) {
    if wires.presets.is_empty() {
        return;
    }
    if profile.file.iter().any(|f| f.path == initsys::PRESET_FILE) {
        refused.push(format!(
            "file {} is set two ways: by the init's presets and by a file of a part or the distribution",
            initsys::PRESET_FILE
        ));
        return;
    }
    let content: String = wires.presets.iter().map(|l| format!("{l}\n")).collect();
    profile.file.push(File {
        path: initsys::PRESET_FILE.to_string(),
        content,
        mode: 0o644,
    });
}

fn push_once(list: &mut Vec<String>, item: &str) {
    if !list.iter().any(|i| i == item) {
        list.push(item.to_string());
    }
}

/// What `osfact check` holds of a tree: every part composed alone (with its needs) into the distribution when one is
/// given, else only read with its needs found. Every refusal is returned.
pub fn each(profile: Option<Profile>, loaded: &[Loaded]) -> Result<(), Vec<String>> {
    let mut refused = Vec::new();
    let index: BTreeMap<&PartName, &Loaded> = loaded.iter().map(|l| (&l.name, l)).collect();
    for l in loaded {
        let name = vec![l.name.as_str().to_string()];
        match &profile {
            Some(p) => {
                if let Err(e) = image(p.clone(), loaded, &name) {
                    refused.extend(e);
                }
            }
            None => {
                for need in &l.part.needs {
                    if !index.contains_key(need) {
                        refused.push(format!(
                            "part {} ({}) needs {}, which is in no parts tree",
                            l.name.as_str(),
                            l.file,
                            need.as_str()
                        ));
                    }
                }
            }
        }
    }
    if refused.is_empty() {
        Ok(())
    } else {
        let mut seen = BTreeSet::new();
        refused.retain(|r| seen.insert(r.clone()));
        Err(refused)
    }
}

/// What `osfact check --index` adds to [`each`]: every package the distribution installs by itself, and every one a
/// part composed alone adds, that INDEX does not hold - each refusal naming who wants it, the distribution and the
/// index files read. A part that does not compose says nothing here: `each` has refused it.
pub fn not_in_index(profile: &Profile, loaded: &[Loaded], index: &Index) -> Vec<String> {
    let dist = &profile.distro.name;
    let lacks = |own: &str| format!("{dist}'s index ({}) holds no package {own}", index.files());
    let mut refused = Vec::new();
    for own in profile.distro.packages.iter().filter(|p| !index.holds(p)) {
        refused.push(format!("{dist}: [distro] packages: {}", lacks(own)));
    }
    let mut said: BTreeSet<String> = profile.distro.packages.iter().cloned().collect();
    for l in loaded {
        let Ok(image) = image(profile.clone(), loaded, &[l.name.as_str().to_string()]) else {
            continue;
        };
        for part in &image.resolved {
            let of_packages = part.packages.iter().flat_map(|p| {
                let wants = format!("wants {}", p.neutral);
                p.names.iter().map(move |own| (wants.clone(), own))
            });
            let of_services = part.services.iter().filter_map(|s| {
                let own = s.init_package.as_ref()?;
                Some((format!("has service {}, whose init needs", s.neutral), own))
            });
            for (why, own) in of_packages.chain(of_services) {
                if !index.holds(own) && said.insert(own.clone()) {
                    refused.push(format!("part {} {why}: {}", part.name, lacks(own)));
                }
            }
        }
        // what composing added by another way than a part's own names (a tool the distribution's tables name)
        for own in &image.profile.distro.packages {
            if !index.holds(own) && said.insert(own.clone()) {
                refused.push(format!(
                    "the composition of part {} installs {own}: {}",
                    l.name.as_str(),
                    lacks(own)
                ));
            }
        }
    }
    refused
}

/// A service name: one plain word (the init's script name), never a path.
fn plain_name(word: &str) -> bool {
    !word.is_empty()
        && !word.starts_with('.')
        && word
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '@'))
}

/// The loop in the parts left unplaced, as it is: walk needs among them from the first until a part repeats, and name
/// each part of the loop with its file.
fn needs_loop(index: &BTreeMap<&PartName, &Loaded>, left: &BTreeSet<&PartName>) -> String {
    let mut walk: Vec<&PartName> = Vec::new();
    let mut at = *left.iter().next().expect("a loop has parts");
    while !walk.contains(&at) {
        walk.push(at);
        at = index[at]
            .part
            .needs
            .iter()
            .find(|n| left.contains(n))
            .expect("an unplaced part needs an unplaced part");
    }
    let from = walk.iter().position(|n| *n == at).unwrap_or(0);
    let cycle: Vec<String> = walk[from..]
        .iter()
        .map(|n| format!("{} ({})", n.as_str(), index[*n].file))
        .collect();
    format!("needs loop: {} -> {}", cycle.join(" -> "), at.as_str())
}

/// A part's ramdisk needs joined into the image's: modules once each in the order met, a path set once - the same
/// again is the same, another source, mode or target is refused naming both parts.
fn add_ramdisk(
    image: &mut Image,
    files: &mut Files,
    who: &str,
    file: &str,
    r: &Ramdisk,
    refused: &mut Vec<String>,
) {
    if let Err(e) = crate::ramdisk::check(r) {
        refused.push(format!("{who} ({file}): {e}"));
        return;
    }
    for m in &r.modules {
        push_once(&mut image.ramdisk.modules, m);
    }
    // true when the path is new
    let mut set = |path: &str, what: String, refused: &mut Vec<String>| -> bool {
        match files.ramdisk.get(path) {
            Some((other, existing)) if *existing != what => {
                refused.push(format!(
                    "ramdisk path {path} is set two ways: by {other} ({existing}) and by {who} ({file}: {what})"
                ));
                false
            }
            Some(_) => false,
            None => {
                files
                    .ramdisk
                    .insert(path.to_string(), (who.to_string(), what));
                true
            }
        }
    };
    for f in &r.file {
        let mode = f.mode.unwrap_or(crate::ramdisk::DEFAULT_MODE);
        if set(&f.path, format!("{} mode {mode:o}", f.from), refused) {
            image.ramdisk.file.push(f.clone());
        }
    }
    for l in &r.link {
        if set(&l.path, format!("link to {}", l.target), refused) {
            image.ramdisk.link.push(l.clone());
        }
    }
}
