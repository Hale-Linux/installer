//! Where the partitions of Hale go. Only arithmetic: nothing here touches a disk.

use std::fmt::Write;

use serde::{Deserialize, Serialize};

pub const MIB: u64 = 1 << 20;
pub const GIB: u64 = 1 << 30;

/// The least space Hale is installed into, on a whole disk or next to another system.
pub const MIN_SPACE: u64 = 30_000_000_000;
/// What the system itself needs in that space: two versions of it, and room to work.
pub const SYSTEM_SPACE: u64 = 12_000_000_000;
/// Space for starting the computer, not available for the system.
pub const OVERHEAD: u64 = MIB + ESP_SIZE + BOOT_SIZE;

const BIOS_SIZE: u64 = MIB;
const ESP_SIZE: u64 = GIB;
const BOOT_SIZE: u64 = 2 * GIB;

/// Partition types, <https://uapi-group.org/specifications/specs/discoverable_partitions_specification/>.
pub const TYPE_ESP: &str = "C12A7328-F81F-11D2-BA4B-00A0C93EC93B";
const TYPE_BIOS: &str = "21686148-6449-6E6F-744E-656564454649";
const TYPE_BOOT: &str = "BC13C2FF-59E6-4262-A352-B275FD6F7172";
const TYPE_ROOT: &str = "4F68BCE3-E8CD-4DB1-96E7-FBCAF984B709";

/// A piece of a disk, in bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Region {
    pub start: u64,
    pub size: u64,
}

impl Region {
    #[must_use]
    pub fn end(&self) -> u64 {
        self.start + self.size
    }
}

/// The partition table as `sfdisk --json` prints it.
#[derive(Clone, Debug, Deserialize)]
pub struct Table {
    pub label: String,
    #[serde(default)]
    pub firstlba: u64,
    #[serde(default)]
    pub lastlba: u64,
    #[serde(default = "usual_sector")]
    pub sectorsize: u64,
    #[serde(default)]
    pub partitions: Vec<Entry>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Entry {
    pub node: String,
    /// In sectors, like `size`.
    pub start: u64,
    pub size: u64,
    #[serde(rename = "type", default)]
    pub kind: String,
    #[serde(default)]
    pub uuid: String,
}

fn usual_sector() -> u64 {
    512
}

impl Table {
    pub fn parse(json: &str) -> Result<Self, String> {
        #[derive(Deserialize)]
        struct Outer {
            partitiontable: Table,
        }
        let table = serde_json::from_str::<Outer>(json)
            .map_err(|e| format!("sfdisk's answer is not understood: {e}"))?
            .partitiontable;
        if !table.sectorsize.is_power_of_two() || !(512..=65536).contains(&table.sectorsize) {
            return Err(format!("strange sector size {}", table.sectorsize));
        }
        Ok(table)
    }

    #[must_use]
    pub fn is_gpt(&self) -> bool {
        self.label == "gpt"
    }

    /// The gaps between the partitions, cut to whole MiB. Only for GPT: a gap in an old table may
    /// lie in or outside of an extended partition, and Hale does not go there.
    #[must_use]
    pub fn free(&self) -> Vec<Region> {
        if !self.is_gpt() || self.lastlba <= self.firstlba {
            return Vec::new();
        }
        let mut used: Vec<(u64, u64)> =
            self.partitions.iter().map(|p| (p.start, p.start.saturating_add(p.size))).collect();
        used.sort_unstable();
        used.push((self.lastlba + 1, u64::MAX));
        let mut free = Vec::new();
        let mut at = self.firstlba;
        for (start, end) in used {
            if start > at {
                free.extend(self.gap(at, start));
            }
            at = at.max(end);
        }
        free
    }

    fn gap(&self, from: u64, to: u64) -> Option<Region> {
        let start = from.checked_mul(self.sectorsize)?.div_ceil(MIB) * MIB;
        let end = to.checked_mul(self.sectorsize)? / MIB * MIB;
        (end > start).then(|| Region { start, size: end - start })
    }

    /// The number `sfdisk --append` gives to the next partition.
    #[must_use]
    pub fn next_number(&self, disk: &str) -> u32 {
        self.partitions.iter().filter_map(|p| number(disk, &p.node)).max().map_or(1, |n| n + 1)
    }
}

/// The part of the free space the plan asks for. `size` 0 means all of it from `start` on.
#[must_use]
pub fn region(free: &[Region], start: u64, size: u64) -> Option<Region> {
    let around = free.iter().find(|f| (f.start..f.end()).contains(&start))?;
    let end = match size {
        0 => around.end(),
        _ => start.checked_add(size).filter(|end| *end <= around.end())?,
    };
    let (start, end) = (start.div_ceil(MIB) * MIB, end / MIB * MIB);
    (end > start).then(|| Region { start, size: end - start })
}

/// `/dev/sda` and 1 are `/dev/sda1`; `/dev/nvme0n1` and 1 are `/dev/nvme0n1p1`.
#[must_use]
pub fn node(disk: &str, number: u32) -> String {
    let p = if disk.ends_with(|c: char| c.is_ascii_digit()) { "p" } else { "" };
    format!("{disk}{p}{number}")
}

/// The number of a partition of this disk, the reverse of [`node`].
#[must_use]
pub fn number(disk: &str, node: &str) -> Option<u32> {
    let rest = node.strip_prefix(disk)?;
    let digits =
        if disk.ends_with(|c: char| c.is_ascii_digit()) { rest.strip_prefix('p')? } else { rest };
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    digits.parse().ok()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    /// Where GRUB keeps itself on computers without UEFI.
    Bios,
    Esp,
    Boot,
    Root,
}

impl Role {
    fn kind(self) -> (&'static str, &'static str) {
        match self {
            Self::Bios => (TYPE_BIOS, "BIOS boot"),
            Self::Esp => (TYPE_ESP, "EFI system"),
            Self::Boot => (TYPE_BOOT, "Hale boot"),
            Self::Root => (TYPE_ROOT, "Hale"),
        }
    }
}

/// A partition that will be made.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct New {
    pub role: Role,
    pub number: u32,
    pub region: Region,
    /// The unique id it gets, so that it is found again without doubt.
    pub uuid: String,
}

/// All partitions that will be made on a disk.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Layout {
    pub disk: String,
    pub sector: u64,
    /// True when the disk gets a new partition table.
    pub erase: bool,
    pub new: Vec<New>,
}

impl Layout {
    /// The whole disk: BIOS boot, EFI, /boot, and the rest for the system.
    #[must_use]
    pub fn erase(disk: &str, size: u64, sector: u64, id: &mut dyn FnMut() -> String) -> Self {
        // The last MiB stays free for the second copy of the partition table.
        let all = Region { start: MIB, size: (size / MIB * MIB).saturating_sub(2 * MIB) };
        let parts = [(Role::Bios, BIOS_SIZE), (Role::Esp, ESP_SIZE), (Role::Boot, BOOT_SIZE)];
        Self { disk: disk.into(), sector, erase: true, new: fill(all, &parts, 1, id) }
    }

    /// Free space next to another system. The EFI partition is made only when none can be shared.
    #[must_use]
    pub fn alongside(
        disk: &str,
        table: &Table,
        space: Region,
        own_esp: bool,
        id: &mut dyn FnMut() -> String,
    ) -> Self {
        let parts: &[(Role, u64)] = if own_esp {
            &[(Role::Esp, ESP_SIZE), (Role::Boot, BOOT_SIZE)]
        } else {
            &[(Role::Boot, BOOT_SIZE)]
        };
        Self {
            disk: disk.into(),
            sector: table.sectorsize,
            erase: false,
            new: fill(space, parts, table.next_number(disk), id),
        }
    }

    /// The input of `sfdisk`: every start and size written out, in sectors of this disk.
    #[must_use]
    pub fn script(&self) -> String {
        let mut script = String::new();
        if self.erase {
            script.push_str("label: gpt\n");
        }
        for part in &self.new {
            let (kind, name) = part.role.kind();
            let _ = writeln!(
                script,
                "start={}, size={}, type={kind}, uuid={}, name=\"{name}\"",
                part.region.start / self.sector,
                part.region.size / self.sector,
                part.uuid
            );
        }
        script
    }

    #[must_use]
    pub fn get(&self, role: Role) -> Option<&New> {
        self.new.iter().find(|p| p.role == role)
    }

    /// The device of a partition that will be made.
    #[must_use]
    pub fn node(&self, role: Role) -> Option<String> {
        self.get(role).map(|p| node(&self.disk, p.number))
    }
}

/// Lays partitions of the given sizes one after another, the rest is for the system.
fn fill(
    space: Region,
    parts: &[(Role, u64)],
    first: u32,
    id: &mut dyn FnMut() -> String,
) -> Vec<New> {
    let mut at = space.start;
    let mut new = Vec::with_capacity(parts.len() + 1);
    let used: u64 = parts.iter().map(|(_, size)| size).sum();
    let rest = (Role::Root, space.size.saturating_sub(used));
    for (&(role, size), number) in parts.iter().chain([&rest]).zip(first..) {
        let region = Region { start: at, size };
        at = region.end();
        new.push(New { role, number, region, uuid: id().to_uppercase() });
    }
    new
}

#[cfg(test)]
#[path = "layout_tests.rs"]
mod tests;
