//! Which disk did a name mean when the person saw it?
//!
//! `/dev/sdb` can be another disk a minute later: something was plugged in, or another card lies in
//! the reader. The kernel gives a new number to every disk that appears and at every change of a
//! medium, so the probe can write down exactly what it showed under which name. A name stays with
//! the disk it was first shown for. Another disk that gets it later is offered by its number, as
//! udev links it. So a plan can only mean the disk that the person saw, however often the screens
//! have looked again since.
//!
//! The plan repeats the mark of its disk as well. A name alone can be guessed or be left over from
//! another computer; the mark only comes from the probe that showed this disk, as it is now.

use std::collections::BTreeMap;

use sha2::{Digest, Sha256};

use crate::files::Files;
use crate::probe::{Block, Disk};

const FILE: &str = "/run/hale/disks.json";

/// The names the screens know, with the disks they were shown for.
#[derive(Default)]
pub struct Shown(BTreeMap<String, String>);

impl Shown {
    /// A note that is missing or broken knows no disk, and then none is accepted.
    #[must_use]
    pub fn read(files: &Files) -> Self {
        let note = files.read(FILE).unwrap_or_default();
        Self(serde_json::from_str(&note).unwrap_or_default())
    }

    /// The name for this disk, and whether it was already shown under it.
    #[must_use]
    pub fn name(&self, block: &Block) -> (String, bool) {
        let usual = block.path().to_owned();
        let numbered = block.seq.map(|n| format!("/dev/disk/by-diskseq/{n}"));
        let identity = identity(block);
        for name in [Some(&usual), numbered.as_ref()].into_iter().flatten() {
            if self.0.get(name) == Some(&identity) {
                return (name.clone(), true);
            }
        }
        let taken = self.0.contains_key(&usual);
        (numbered.filter(|_| taken).unwrap_or(usual), false)
    }
}

/// Remembers what the screens get to see.
pub fn show(files: &Files, disks: &[Disk]) -> std::io::Result<()> {
    let mut shown = Shown::read(files);
    shown.0.extend(disks.iter().map(|d| (d.path.clone(), d.identity.clone())));
    files.write(FILE, &serde_json::to_vec(&shown.0).unwrap_or_default(), 0o600)
}

/// What tells this disk from every other one, whatever is written on it.
#[must_use]
pub fn identity(block: &Block) -> String {
    let part = |s: &Option<String>| s.as_deref().unwrap_or_default().trim().to_owned();
    let number = |n: Option<u64>| n.map(|n| n.to_string()).unwrap_or_default();
    [
        number(block.seq),
        number(block.size),
        part(&block.model),
        part(&block.serial),
        part(&block.wwn),
    ]
    .join("|")
}

/// What a plan has to repeat: this very disk, with the partition table it has now. It is a hash,
/// so a plan does not tell anybody the serial number.
#[must_use]
pub fn mark(block: &Block) -> String {
    let table = [&block.pttype, &block.ptuuid].map(|s| s.as_deref().unwrap_or_default());
    let whole = format!("{}|{}", identity(block), table.join("|"));
    Sha256::digest(whole.as_bytes())[..16].iter().map(|byte| format!("{byte:02x}")).collect()
}

/// The kernel's number for the disk that has this name (`sdb`) right now.
#[must_use]
pub fn number(files: &Files, kname: &str) -> Option<u64> {
    files.line(&format!("/sys/block/{kname}/diskseq"))?.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Place;

    fn block(path: &str, serial: &str, seq: u64) -> Block {
        Block {
            path: Some(path.into()),
            kind: Some("disk".into()),
            size: Some(1000),
            serial: Some(serial.into()),
            seq: Some(seq),
            ..Block::default()
        }
    }

    /// What a probe does with the disks it finds. Gives back their names.
    fn probe(files: &Files, blocks: &[Block]) -> Vec<String> {
        let shown = Shown::read(files);
        let disks: Vec<Disk> = blocks
            .iter()
            .map(|b| Disk { path: shown.name(b).0, identity: identity(b), ..Disk::default() })
            .collect();
        show(files, &disks).unwrap();
        disks.into_iter().map(|d| d.path).collect()
    }

    fn place() -> Place {
        let place = Place::new();
        place.files().make_dir("/run/hale", 0o755).unwrap();
        place
    }

    #[test]
    fn a_name_stays_with_the_disk_it_was_shown_for() {
        let place = place();
        let files = place.files();
        let (full, empty) = (block("/dev/sda", "FULL", 5), block("/dev/sdb", "EMPTY", 6));
        assert_eq!(Shown::read(&files).name(&empty), ("/dev/sdb".into(), false));
        assert_eq!(probe(&files, &[full, empty.clone()]), ["/dev/sda", "/dev/sdb"]);
        assert_eq!(Shown::read(&files).name(&empty), ("/dev/sdb".into(), true));

        // Both were pulled out and came back the other way round. However often the screens look,
        // `/dev/sdb` never means the full disk.
        let (empty, full) = (block("/dev/sda", "EMPTY", 7), block("/dev/sdb", "FULL", 8));
        let numbered = "/dev/disk/by-diskseq/8";
        assert_eq!(Shown::read(&files).name(&full), (numbered.into(), false));
        for _ in 0..2 {
            let names = probe(&files, &[empty.clone(), full.clone()]);
            assert_eq!(names, ["/dev/disk/by-diskseq/7", numbered]);
            assert_eq!(Shown::read(&files).name(&full), (numbered.into(), true));
        }
    }

    #[test]
    fn two_cards_in_one_reader_are_two_disks() {
        let place = place();
        let files = place.files();
        // Same size, same name, same serial number: that of the reader.
        probe(&files, &[block("/dev/sdb", "READER", 6)]);
        let other = block("/dev/sdb", "READER", 7);
        assert_eq!(Shown::read(&files).name(&other), ("/dev/disk/by-diskseq/7".into(), false));
    }

    #[test]
    fn without_a_readable_note_no_disk_was_shown() {
        let place = place();
        let files = place.files();
        let disk = block("/dev/sda", "A", 5);
        assert!(!Shown::read(&files).name(&disk).1);
        for broken in ["{\"/dev/sd", "", "[]", "{\"/dev/sda\": 5}"] {
            files.write(FILE, broken.as_bytes(), 0o600).unwrap();
            assert!(!Shown::read(&files).name(&disk).1);
        }
        probe(&files, std::slice::from_ref(&disk));
        assert!(Shown::read(&files).name(&disk).1);
    }

    #[test]
    fn the_mark_changes_with_the_disk_and_with_its_table() {
        let disk = Block { ptuuid: Some("0a1b".into()), ..block("/dev/sda", "S6XYNG0R", 5) };
        assert_eq!(mark(&disk).len(), 32);
        assert!(!mark(&disk).contains("S6XYNG0R"));
        // The name does not matter, everything else does.
        let renamed = Block { path: Some("/dev/sdb".into()), ..disk.clone() };
        assert_eq!(mark(&renamed), mark(&disk));
        for other in [
            Block { serial: Some("S6XYNG0S".into()), ..disk.clone() },
            Block { size: Some(1001), ..disk.clone() },
            Block { model: Some("X".into()), ..disk.clone() },
            Block { wwn: Some("0x5".into()), ..disk.clone() },
            Block { ptuuid: Some("0a1c".into()), ..disk.clone() },
            Block { ptuuid: None, ..disk.clone() },
            Block { seq: Some(6), ..disk.clone() },
        ] {
            assert_ne!(mark(&other), mark(&disk), "{other:?}");
        }
    }

    #[test]
    fn reads_the_number_of_the_kernel() {
        let place = place();
        place.put("/sys/block/sdb/diskseq", "14\n");
        assert_eq!(number(&place.files(), "sdb"), Some(14));
        assert_eq!(number(&place.files(), "sdc"), None);
    }
}
