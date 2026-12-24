//! The disks: what is on them, what is free, and whether Hale can go there.

use std::collections::BTreeSet;

use serde::Serialize;

use super::live::live_disks;
use super::{Block, Firmware, systems};
use crate::files::Files;
use crate::layout::{MIN_SPACE, Region, Table};
use crate::messages as say;
use crate::runner::{Cmd, Runner};
use crate::seen::{self, Shown};
use crate::storage::{MAPPING, WORK};
use crate::text::{Text, plain};

/// More than any maker or person writes, short enough for a line on a screen.
const LONGEST: usize = 64;

#[derive(Clone, Debug, Default, Serialize)]
pub struct Disk {
    /// The name for the plan. It never means another disk, see [`crate::seen`].
    pub path: String,
    /// What the plan has to repeat, see [`crate::seen::mark`].
    pub mark: String,
    pub model: String,
    /// The number on the label of the disk: for telling two of the same kind apart.
    pub serial: String,
    pub size: u64,
    pub removable: bool,
    pub usable: bool,
    /// Said when it is not usable.
    pub why_not: Option<Text>,
    pub parts: Vec<Part>,
    /// Space next to another system that is large enough for Hale. Empty when Hale cannot start
    /// from there, whatever the size.
    pub free: Vec<Region>,
    /// `gpt`, `dos` or nothing.
    #[serde(skip)]
    pub table: String,
    #[serde(skip)]
    pub sector: u64,
    /// The device itself, such as `/dev/sdb`.
    #[serde(skip)]
    pub device: String,
    /// See [`crate::seen::identity`].
    #[serde(skip)]
    pub identity: String,
    /// The person has seen it: a probe has shown it under this name.
    #[serde(skip)]
    pub shown: bool,
}

impl Disk {
    /// A person sees no difference: the same kind and size, no serial number that differs, and the
    /// same on both of them.
    fn is_like(&self, other: &Self) -> bool {
        let looks = |disk: &Self| {
            let look = |p: &Part| (p.size, p.fs.clone(), p.label.clone(), p.os.clone());
            disk.parts.iter().map(look).collect::<Vec<_>>()
        };
        self.size == other.size
            && self.model == other.model
            && self.serial == other.serial
            && looks(self) == looks(other)
    }

    fn refuse(&mut self, why: Text) {
        (self.usable, self.why_not) = (false, Some(why));
        self.free.clear();
    }
}

/// A partition, or the whole disk when a file system lies on it without any partition.
#[derive(Clone, Debug, Default, Serialize)]
pub struct Part {
    pub path: String,
    pub size: u64,
    pub fs: String,
    pub label: String,
    /// The system on it, such as `Windows` or `Ubuntu 24.04 LTS`.
    pub os: String,
    #[serde(skip)]
    pub uuid: String,
    #[serde(skip)]
    pub partuuid: String,
    #[serde(skip)]
    pub kind: String,
}

/// How a disk is in use right now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Use {
    Free,
    /// Only by something that may be let go: swap, a stick somebody opened, an earlier attempt.
    Loose,
    Busy,
}

/// Asks for all block devices, once.
pub fn scan(files: &Files, runner: &mut dyn Runner) -> Result<Vec<Block>, String> {
    let answer = runner.call(&Block::command()).map_err(|e| e.to_string())?;
    let mut blocks = Block::parse(&answer.text)?;
    for block in &mut blocks {
        block.seq = seen::number(files, block.kname());
    }
    Ok(blocks)
}

/// The disks a person can choose from: built-in ones first, then by name.
#[must_use]
pub fn disks(files: &Files, runner: &mut dyn Runner, firmware: Firmware) -> Vec<Disk> {
    let Ok(blocks) = scan(files, runner) else {
        return Vec::new();
    };
    let (live, shown) = (live_disks(files, &blocks), Shown::read(files));
    let mut disks: Vec<Disk> = blocks
        .iter()
        .filter(|b| is_disk(b))
        .map(|b| disk(files, runner, firmware, b, &live, &shown))
        .collect();
    disks.sort_by(|a, b| (a.removable, &a.device).cmp(&(b.removable, &b.device)));
    refuse_twins(&mut disks);
    disks
}

/// Nobody can say which of two disks is meant when they look the same, so neither can be chosen
/// while both are there. One that cannot be used anyway confuses nobody.
fn refuse_twins(disks: &mut [Disk]) {
    let is_twin = |n: &usize| {
        let mut others = disks.iter().enumerate().filter(|(at, other)| at != n && other.usable);
        disks[*n].usable && others.any(|(_, other)| other.is_like(&disks[*n]))
    };
    let twins: Vec<usize> = (0..disks.len()).filter(is_twin).collect();
    for twin in twins {
        disks[twin].refuse(say::disk_twin());
    }
}

/// A real disk with something in it: no memory, no loop device, no empty card reader, and not
/// the small boot areas of an eMMC chip.
fn is_disk(block: &Block) -> bool {
    let name = block.kname();
    let small_area = name.starts_with("mmcblk")
        && ["boot0", "boot1", "rpmb"].iter().any(|end| name.ends_with(end));
    let made_up = ["zram", "ram", "loop", "fd", "nbd", "md", "dm-"]
        .iter()
        .any(|start| name.starts_with(start));
    block.is("disk") && block.size.unwrap_or(0) > 0 && !small_area && !made_up
}

fn disk(
    files: &Files,
    runner: &mut dyn Runner,
    firmware: Firmware,
    block: &Block,
    live: &BTreeSet<String>,
    shown: &Shown,
) -> Disk {
    let size = block.size.unwrap_or(0);
    let is_live = live.contains(block.kname());
    let why_not = if is_live {
        Some(say::disk_is_live())
    } else if block.ro == Some(true) {
        Some(say::disk_read_only())
    } else if uses(block) == Use::Busy {
        Some(say::disk_busy())
    } else if size < MIN_SPACE {
        Some(say::disk_too_small(size, MIN_SPACE))
    } else if firmware == Firmware::Bios && block.sector.unwrap_or(512) != 512 {
        Some(say::disk_needs_uefi())
    } else {
        None
    };
    let table = block.pttype.clone().unwrap_or_default();
    let mut free = Vec::new();
    if why_not.is_none() && table == "gpt" && firmware == Firmware::Uefi {
        let answer = runner.call(&table_command(block.path()));
        if let Some(table) = answer.ok().and_then(|a| Table::parse(&a.text).ok()) {
            free = table.free();
            free.retain(|region| region.size >= MIN_SPACE);
        }
    }
    // Without partitions a file system can lie on the disk itself. It is no less somebody's data.
    let bare = block.children.is_empty() && !block.fs().is_empty();
    let blocks = if bare { std::slice::from_ref(block) } else { &block.children };
    let mut parts: Vec<Part> = blocks.iter().map(part).collect();
    if !is_live {
        systems::find(files, runner, block, blocks, &mut parts);
    }
    let (path, shown) = shown.name(block);
    Disk {
        path,
        mark: seen::mark(block),
        model: plain(&model(files, block), LONGEST),
        serial: plain(block.serial.as_deref().unwrap_or_default(), LONGEST),
        size,
        removable: is_removable(files, block),
        usable: why_not.is_none(),
        why_not,
        parts,
        free,
        table,
        sector: block.sector.unwrap_or(512),
        device: block.path().to_owned(),
        identity: seen::identity(block),
        shown,
    }
}

/// Reads the partition table of a disk.
#[must_use]
pub fn table_command(disk: &str) -> Cmd {
    Cmd::look("sfdisk").args(["--json", disk])
}

/// Is a file system on this disk in use, or something built on top of its partitions?
#[must_use]
pub fn uses(disk: &Block) -> Use {
    let mut found = Use::Free;
    for block in disk.all() {
        let plain = ["disk", "part"].iter().any(|kind| block.is(kind));
        let ours = block.name.as_deref() == Some(MAPPING);
        if !plain && !ours {
            return Use::Busy;
        }
        if ours {
            found = Use::Loose;
        }
        for mount in block.mounts() {
            if !is_loose(mount) {
                return Use::Busy;
            }
            found = Use::Loose;
        }
    }
    found
}

fn is_loose(mount: &str) -> bool {
    mount == "[SWAP]"
        || ["/run/media", "/media", "/mnt", WORK]
            .iter()
            .any(|base| mount == *base || mount.starts_with(&format!("{base}/")))
}

fn is_removable(files: &Files, block: &Block) -> bool {
    block.rm == Some(true)
        || block.hotplug == Some(true)
        || block.tran.as_deref() == Some("usb")
        || is_card(files, block)
}

/// An SD card in a built-in slot. The kernel calls it as little removable as a soldered eMMC chip.
fn is_card(files: &Files, block: &Block) -> bool {
    let kind = files.line(&format!("/sys/block/{}/device/type", block.kname()));
    block.kname().starts_with("mmcblk") && kind.is_some_and(|kind| kind.starts_with("SD"))
}

fn part(block: &Block) -> Part {
    let text = |s: &Option<String>| s.as_deref().unwrap_or_default().trim().to_owned();
    // Names that partitioning tools give to everything say nothing to a person.
    const GENERIC: [&str; 4] =
        ["Basic data partition", "Microsoft reserved partition", "primary", "Linux filesystem"];
    let mut label = text(&block.label);
    if label.is_empty() {
        label = text(&block.partlabel);
    }
    if GENERIC.contains(&label.as_str()) {
        label.clear();
    }
    Part {
        path: block.path().to_owned(),
        size: block.size.unwrap_or(0),
        fs: block.fs().to_owned(),
        label: plain(&label, LONGEST),
        os: String::new(),
        uuid: text(&block.uuid),
        partuuid: text(&block.partuuid).to_lowercase(),
        kind: text(&block.parttype).to_lowercase(),
    }
}

/// What is printed on the disk, as far as it says.
fn model(files: &Files, block: &Block) -> String {
    let tidy = |s: &str| {
        let words: Vec<&str> = s.split(|c: char| c.is_whitespace() || c == '_').collect();
        words.into_iter().filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ")
    };
    let model = tidy(block.model.as_deref().unwrap_or_default());
    // For SATA the "vendor" is always ATA; for USB and SCSI it is the brand.
    let vendor = tidy(block.vendor.as_deref().unwrap_or_default());
    let name = block.kname();
    if model.is_empty() {
        let chip = files.line(&format!("/sys/block/{name}/device/name"));
        return match chip.filter(|c| !c.is_empty() && name.starts_with("mmcblk")) {
            Some(chip) if is_card(files, block) => format!("SD {chip}"),
            Some(chip) => format!("eMMC {chip}"),
            None if name.starts_with("vd") => "VirtIO".into(),
            None => vendor,
        };
    }
    if vendor.is_empty() || vendor == "ATA" || model.starts_with(&vendor) {
        model
    } else {
        format!("{vendor} {model}")
    }
}
