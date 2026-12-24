//! Copies the log to a USB stick, so that somebody else can read what went wrong.

use hale_install::files::Files;
use hale_install::probe::{Block, scan};
use hale_install::report::LOG;
use hale_install::runner::{Cmd, Runner};

use super::runner;
use crate::world::Refusal;

const POINT: &str = "/run/hale/stick";
const NAME: &str = "hale-install.log";
/// What a stick is formatted with, and the name of the driver that writes it.
const KNOWN: [(&str, &str); 6] = [
    ("vfat", "vfat"),
    ("exfat", "exfat"),
    ("ntfs", "ntfs3"),
    ("ext4", "ext4"),
    ("btrfs", "btrfs"),
    ("xfs", "xfs"),
];

/// The partitions a file can be written to. Never those of the medium this system runs from.
fn sticks(blocks: &[Block]) -> Vec<&Block> {
    let mut found = Vec::new();
    for disk in blocks {
        let outside = disk.tran.as_deref() == Some("usb")
            || disk.rm == Some(true)
            || disk.hotplug == Some(true);
        let all = disk.all();
        let medium = all
            .iter()
            .any(|b| b.fs() == "iso9660" || b.mounts().any(|m| m.starts_with("/run/initramfs")));
        if !outside || medium {
            continue;
        }
        let known =
            |b: &&Block| KNOWN.iter().any(|(fs, _)| *fs == b.fs()) && b.mounts().next().is_none();
        found.extend(all.into_iter().filter(known));
    }
    found.sort_by_key(|b| std::cmp::Reverse(b.size));
    found
}

pub fn save(files: &Files) -> Result<String, Refusal> {
    let log = files.read(LOG).map_err(|_| Refusal::Other)?;
    let mut runner = runner();
    let blocks = scan(files, &mut runner).map_err(|_| Refusal::NoStick)?;
    let sticks = sticks(&blocks);
    if sticks.is_empty() {
        return Err(Refusal::NoStick);
    }
    files.make_dir(POINT, 0o700).map_err(|_| Refusal::Other)?;
    for stick in sticks {
        let driver =
            KNOWN.iter().find(|(fs, _)| *fs == stick.fs()).map_or("auto", |(_, driver)| driver);
        let mount =
            Cmd::act("mount").args(["--types", driver, "--options", "rw,nosuid,nodev,noexec"]);
        if runner.call(&mount.args([stick.path(), POINT])).is_err() {
            continue;
        }
        let written = files.write(&format!("{POINT}/{NAME}"), log.as_bytes(), 0o644);
        // Unmounting writes everything out; only then it is really there.
        let closed = runner.call(&Cmd::act("umount").arg(POINT));
        if written.is_ok() && closed.is_ok() {
            let label = stick.label.as_deref().unwrap_or_default().trim();
            return Ok(if label.is_empty() { stick.path().to_owned() } else { label.to_owned() });
        }
    }
    Err(Refusal::StickRefused)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_foreign_sticks_count() {
        let text = r#"{"blockdevices":[
            {"name":"nvme0n1","path":"/dev/nvme0n1","type":"disk","tran":"nvme","size":500,"children":[
                {"name":"nvme0n1p1","path":"/dev/nvme0n1p1","type":"part","fstype":"ntfs","size":400}]},
            {"name":"sda","path":"/dev/sda","type":"disk","tran":"usb","size":8,"fstype":"iso9660","children":[
                {"name":"sda2","path":"/dev/sda2","type":"part","fstype":"vfat","size":1}]},
            {"name":"sdb","path":"/dev/sdb","type":"disk","tran":"usb","size":32,"children":[
                {"name":"sdb1","path":"/dev/sdb1","type":"part","fstype":"exfat","label":"DISKIM","size":31}]},
            {"name":"sdc","path":"/dev/sdc","type":"disk","tran":"usb","size":4,"fstype":"vfat"}]}"#;
        let blocks = Block::parse(text).unwrap();
        let found: Vec<&str> = sticks(&blocks).iter().map(|b| b.path()).collect();
        assert_eq!(found, ["/dev/sdb1", "/dev/sdc"]);
    }
}
