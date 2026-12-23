//! Remembers which disk a name meant when the person chose it.
//!
//! `/dev/sdb` can be another disk a minute later, after something was plugged in. The probe
//! writes down what the names mean, the installation compares.

use std::collections::BTreeMap;

use crate::files::Files;
use crate::probe::Block;

const FILE: &str = "/run/hale/disks.json";

/// What tells this disk from another one of the same kind.
fn mark(block: &Block) -> String {
    let part = |s: &Option<String>| s.clone().unwrap_or_default().trim().to_owned();
    format!(
        "{}|{}|{}|{}",
        block.size.unwrap_or(0),
        part(&block.model),
        part(&block.serial),
        part(&block.wwn)
    )
}

pub fn remember(files: &Files, blocks: &[Block]) -> std::io::Result<()> {
    let disks: BTreeMap<&str, String> =
        blocks.iter().filter(|b| b.is("disk")).map(|b| (b.path(), mark(b))).collect();
    let json = serde_json::to_vec(&disks).unwrap_or_default();
    files.write(FILE, &json, 0o600)
}

/// Is this still the disk that was offered under its name? Without a note there is nothing to
/// compare, for example when a plan is run by hand.
#[must_use]
pub fn is_same(files: &Files, block: &Block) -> bool {
    let Ok(note) = files.read(FILE) else {
        return true;
    };
    let Ok(disks) = serde_json::from_str::<BTreeMap<String, String>>(&note) else {
        return true;
    };
    disks.get(block.path()) == Some(&mark(block))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Place;

    fn disk(path: &str, serial: &str) -> Block {
        Block {
            path: Some(path.into()),
            kind: Some("disk".into()),
            size: Some(1000),
            serial: Some(serial.into()),
            ..Block::default()
        }
    }

    #[test]
    fn notices_another_disk_under_the_same_name() {
        let place = Place::new();
        let files = place.files();
        files.make_dir("/run/hale", 0o755).unwrap();
        assert!(is_same(&files, &disk("/dev/sda", "A")));
        remember(&files, &[disk("/dev/sda", "A"), disk("/dev/sdb", "B")]).unwrap();
        assert!(is_same(&files, &disk("/dev/sda", "A")));
        assert!(!is_same(&files, &disk("/dev/sda", "B")));
        // A disk that nobody was shown.
        assert!(!is_same(&files, &disk("/dev/sdc", "C")));
    }
}
