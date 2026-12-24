//! What `hale-install probe` says about this computer.

use hale_ui::{Words, t};
use serde::Deserialize;

use crate::words::{count, list};

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Machine {
    pub firmware: String,
    pub secure_boot: bool,
    pub memory_mb: u64,
    pub cpu: String,
    pub gpus: Vec<Gpu>,
    pub battery: bool,
    pub network: Network,
    pub disks: Vec<Disk>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Gpu {
    pub vendor: String,
    pub name: String,
}

impl Machine {
    /// The name of a disk. Of two with the same name each gets the end of the number that is
    /// printed on its label.
    #[must_use]
    pub fn name_of(&self, disk: &Disk) -> Words {
        const ENOUGH: usize = 6;
        let name = disk.name();
        let same = |other: &&Disk| other.path != disk.path && other.name() == name;
        let mut others = self.disks.iter().filter(same).peekable();
        if others.peek().is_none() {
            return name.into();
        }
        let serial = disk.serial.trim();
        if serial.is_empty() {
            return format!("{name}, {}", disk.short()).into();
        }
        let long = serial.chars().count();
        let end =
            |length: usize| serial.chars().skip(long.saturating_sub(length)).collect::<String>();
        let others: Vec<&str> = others.map(|other| other.serial.trim()).collect();
        let is_clear = |length: &usize| !others.iter().any(|other| other.ends_with(&end(*length)));
        let end = end((ENOUGH..long).find(is_clear).unwrap_or(long));
        let dots = if end.len() < serial.len() { "…" } else { "" };
        t(format!("{name}, seri no {dots}{end}"), format!("{name}, serial number {dots}{end}"))
    }
}

#[derive(Clone, Copy, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Network {
    pub online: bool,
    pub wired: bool,
    pub wifi: bool,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Disk {
    pub path: String,
    /// The plan gives it back: this is the disk that was shown.
    pub mark: String,
    pub model: String,
    pub serial: String,
    pub size: u64,
    pub removable: bool,
    pub usable: bool,
    pub why_not: Option<Words>,
    pub parts: Vec<Part>,
    pub free: Vec<Region>,
}

/// Free space, in bytes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
pub struct Region {
    pub start: u64,
    pub size: u64,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Part {
    pub path: String,
    pub size: u64,
    pub fs: String,
    pub label: String,
    pub os: String,
}

/// What a part of a disk is to a person.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Another system starts from it.
    System,
    /// Somebody's files, as far as one can tell.
    Data,
    /// Only machines care: starting the computer, repair, swap.
    Helper,
    /// Nothing at all.
    Free,
}

/// A piece of a disk as it is shown.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Piece {
    pub kind: Kind,
    pub name: Words,
    pub size: u64,
}

/// Smaller than this, without a system and without a name: nobody keeps files there.
const SMALL: u64 = 3_000_000_000;

impl Part {
    /// Several disks can be used like one. Erasing one of them breaks that.
    fn member(&self) -> Option<&'static str> {
        match self.fs.as_str() {
            "LVM2_member" => Some("LVM"),
            "zfs_member" => Some("ZFS"),
            fs if fs.ends_with("_raid_member") => Some("RAID"),
            _ => None,
        }
    }

    fn piece(&self) -> Piece {
        let fs = self.fs.as_str();
        let label = self.label.trim();
        let locked = matches!(fs, "BitLocker" | "crypto_LUKS");
        let (kind, name) = if !self.os.is_empty() {
            (Kind::System, self.os.clone().into())
        } else if fs == "swap" {
            (Kind::Helper, t("Takas alanı", "Swap space"))
        } else if self.size < SMALL && !locked {
            let name = if label.is_empty() {
                t("Küçük bölüm", "Small partition")
            } else {
                label.to_owned().into()
            };
            (Kind::Helper, name)
        } else if let Some(kind) = self.member() {
            // Its label names the whole, and only for those who built it.
            let name = |words: &str| format!("{words} ({kind})");
            (Kind::Data, t(name("Birleşik bir diskin parçası"), name("Part of a combined disk")))
        } else if !label.is_empty() {
            (Kind::Data, label.to_owned().into())
        } else if fs == "BitLocker" {
            (Kind::Data, t("Şifreli Windows bölümü", "Encrypted Windows partition"))
        } else if fs == "crypto_LUKS" {
            (Kind::Data, t("Şifreli bölüm", "Encrypted partition"))
        } else if fs.is_empty() {
            (Kind::Data, t("Tanınmayan bölüm", "Unknown partition"))
        } else {
            (Kind::Data, t("Adsız veri bölümü", "Unnamed data partition"))
        };
        Piece { kind, name, size: self.size }
    }
}

impl Disk {
    /// The name on the box, or at least where it is.
    #[must_use]
    pub fn name(&self) -> String {
        if self.model.is_empty() { self.path.clone() } else { self.model.clone() }
    }

    /// `nvme0n1`
    fn short(&self) -> &str {
        self.path.trim_start_matches("/dev/")
    }

    /// It works together with other disks, and their files may be lost with it.
    #[must_use]
    pub fn is_member(&self) -> bool {
        self.parts.iter().any(|part| part.member().is_some())
    }

    /// The largest space next to other systems, when there is one.
    #[must_use]
    pub fn space(&self) -> Option<Region> {
        self.free.iter().copied().max_by_key(|region| region.size)
    }

    /// What is on it from left to right. Neighbours that only machines care about become one.
    #[must_use]
    pub fn pieces(&self) -> Vec<Piece> {
        let mut pieces: Vec<Piece> = Vec::new();
        let mut helpers = 0;
        for part in &self.parts {
            let piece = part.piece();
            match pieces.last_mut() {
                Some(last) if last.kind == Kind::Helper && piece.kind == Kind::Helper => {
                    helpers += 1;
                    last.size += piece.size;
                    last.name =
                        count(helpers, "küçük bölüm", "small partition", "small partitions");
                    continue;
                }
                _ => helpers = 1,
            }
            pieces.push(piece);
        }
        let used: u64 = self.parts.iter().map(|p| p.size).sum();
        let left = self.size.saturating_sub(used);
        if left > SMALL.min(self.size / 50) {
            pieces.push(Piece { kind: Kind::Free, name: t("Boş", "Free space"), size: left });
        }
        pieces
    }

    /// What a person would miss: systems and files by name, the rest as a number. Empty for an
    /// empty disk.
    #[must_use]
    pub fn contents(&self) -> Words {
        const NAMED: usize = 3;
        let pieces: Vec<Piece> = self.parts.iter().map(Part::piece).collect();
        let mut named: Vec<Words> = Vec::new();
        for kind in [Kind::System, Kind::Data] {
            for piece in pieces.iter().filter(|p| p.kind == kind) {
                if !named.contains(&piece.name) {
                    named.push(piece.name.clone());
                }
            }
        }
        let shown = named.len().min(NAMED);
        let covered = pieces.iter().filter(|p| named[..shown].contains(&p.name)).count();
        named.truncate(shown);
        let rest = pieces.len() - covered;
        if rest > 0 {
            named.push(if named.is_empty() {
                count(rest, "bölüm", "partition", "partitions")
            } else {
                count(rest, "bölüm daha", "more partition", "more partitions")
            });
        }
        list(&named)
    }

    /// The other systems on it, by name.
    #[must_use]
    pub fn systems(&self) -> Vec<Words> {
        let mut found: Vec<Words> = Vec::new();
        for piece in self.parts.iter().map(Part::piece).filter(|p| p.kind == Kind::System) {
            if !found.contains(&piece.name) {
                found.push(piece.name);
            }
        }
        found
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn part(size: u64, fs: &str, label: &str, os: &str) -> Part {
        Part { path: String::new(), size, fs: fs.into(), label: label.into(), os: os.into() }
    }

    fn windows() -> Disk {
        Disk {
            size: 512_000_000_000,
            parts: vec![
                part(104_857_600, "vfat", "SYSTEM", ""),
                part(16_777_216, "", "", ""),
                part(250_000_000_000, "ntfs", "", "Windows 11"),
                part(700_000_000, "ntfs", "", ""),
                part(120_000_000_000, "ntfs", "Belgeler", ""),
            ],
            ..Disk::default()
        }
    }

    #[test]
    fn a_disk_is_told_like_a_person_would() {
        assert_eq!(windows().contents().tr, "Windows 11, Belgeler ve 3 bölüm daha");
        assert_eq!(windows().contents().en, "Windows 11, Belgeler and 3 more partitions");
        assert!(Disk::default().contents().is_empty());
        let raw = Disk { parts: vec![part(8_000_000_000_000, "ext4", "", "")], ..Disk::default() };
        assert_eq!(raw.contents().tr, "Adsız veri bölümü");
    }

    #[test]
    fn a_part_of_a_combined_disk_does_not_look_empty() {
        for (fs, name) in [
            ("linux_raid_member", "Birleşik bir diskin parçası (RAID)"),
            ("isw_raid_member", "Birleşik bir diskin parçası (RAID)"),
            ("LVM2_member", "Birleşik bir diskin parçası (LVM)"),
            ("zfs_member", "Birleşik bir diskin parçası (ZFS)"),
        ] {
            let part = Part {
                fs: fs.into(),
                size: 500_000_000_000,
                label: "nas:0".into(),
                ..Part::default()
            };
            let disk = Disk { size: 500_000_000_000, parts: vec![part], ..Disk::default() };
            assert_eq!(disk.contents().tr, name);
            assert_eq!(disk.pieces()[0].kind, Kind::Data);
            assert!(disk.is_member());
        }
    }

    #[test]
    fn two_disks_of_one_kind_have_different_names() {
        let disk = |path: &str, model: &str, serial: &str| Disk {
            path: path.into(),
            model: model.into(),
            serial: serial.into(),
            ..Disk::default()
        };
        let names = |disks: Vec<Disk>| {
            let machine = Machine { disks, ..Machine::default() };
            let names = machine.disks.iter().map(|d| machine.name_of(d).tr.into_owned());
            names.collect::<Vec<_>>()
        };
        let (a, b) = ("Samsung SSD 990 PRO 2TB", "WD Blue");
        assert_eq!(
            names(vec![
                disk("/dev/nvme0n1", a, "S6XYNG0R100123A"),
                disk("/dev/nvme1n1", a, "S6XYNG0R100124B"),
                disk("/dev/sda", b, "WD-1"),
            ]),
            [&format!("{a}, seri no …00123A"), &format!("{a}, seri no …00124B"), b]
        );
        // The same end, a number that is no longer, and none at all.
        assert_eq!(
            names(vec![disk("/dev/sda", b, "A1-000001"), disk("/dev/sdb", b, "B2-000001")]),
            ["WD Blue, seri no …1-000001", "WD Blue, seri no …2-000001"]
        );
        assert_eq!(
            names(vec![disk("/dev/sda", b, "12"), disk("/dev/sdb", b, "")]),
            ["WD Blue, seri no 12", "WD Blue, sdb"]
        );
    }

    #[test]
    fn small_partitions_become_one_piece() {
        let pieces = windows().pieces();
        let names: Vec<&str> = pieces.iter().map(|p| &*p.name.tr).collect();
        assert_eq!(names, ["2 küçük bölüm", "Windows 11", "Küçük bölüm", "Belgeler", "Boş"]);
        assert_eq!(pieces.iter().map(|p| p.size).sum::<u64>(), 512_000_000_000);
    }

    #[test]
    fn a_locked_partition_is_never_called_small() {
        let disk = Disk {
            size: 2_000_000_000,
            parts: vec![part(2_000_000_000, "crypto_LUKS", "", "")],
            ..Disk::default()
        };
        assert_eq!(disk.contents().en, "Encrypted partition");
    }

    #[test]
    fn reads_what_the_engine_writes() {
        let text = r#"{"firmware":"uefi","secure_boot":false,"memory_mb":15900,"cpu":"x","gpus":[{"vendor":"AMD","name":"Radeon"}],
            "battery":true,"network":{"online":true,"wired":true,"wifi":true},"disks":[{"path":"/dev/sda","model":"","size":10,
            "removable":true,"usable":false,"why_not":{"tr":"Küçük.","en":"Small."},"parts":[],"free":[{"start":1,"size":2}]}]}"#;
        let machine: Machine = serde_json::from_str(text).unwrap();
        assert!(machine.network.online && machine.battery);
        assert_eq!(machine.disks[0].name(), "/dev/sda");
        assert_eq!(machine.disks[0].why_not.as_ref().unwrap().tr, "Küçük.");
        assert_eq!(machine.disks[0].space().unwrap().size, 2);
    }
}
