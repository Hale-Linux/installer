//! Which systems are already on a disk? Partitions are opened read-only, without repairing them,
//! and closed again at once.

use super::Block;
use super::disks::Part;
use crate::files::Files;
use crate::layout::TYPE_ESP;
use crate::runner::{Cmd, Runner};
use crate::storage::WORK;
use crate::text::plain;

const MAX_OS_RELEASE: u64 = 64 << 10;

/// `parts` describe the `blocks`, which lie on the `disk`.
pub fn find(
    files: &Files,
    runner: &mut dyn Runner,
    disk: &Block,
    blocks: &[Block],
    parts: &mut [Part],
) {
    let mut windows = false;
    for (block, part) in blocks.iter().zip(parts.iter_mut()) {
        // Never a second mount of something that is open already.
        if block.mounts().next().is_some() {
            continue;
        }
        let is_esp = part.kind.eq_ignore_ascii_case(TYPE_ESP);
        let options = match block.fs() {
            "vfat" if is_esp => "ro",
            "ext2" => "ro",
            "ext3" | "ext4" => "ro,noload",
            "xfs" => "ro,norecovery",
            "btrfs" => "ro,rescue=nologreplay",
            "apfs" | "hfsplus" => {
                part.os = "macOS".into();
                continue;
            }
            _ => continue,
        };
        let found = opened(files, runner, block, options, |files, root| {
            if is_esp {
                windows |= files.is_file(&format!("{root}/EFI/Microsoft/Boot/bootmgfw.efi"));
                None
            } else {
                linux(files, root)
            }
        });
        part.os = found.unwrap_or_default();
    }
    // Windows starts from the EFI partition but lives on its largest NTFS or BitLocker volume.
    // An old disk without EFI partition has the hidden files of its start on the volume itself,
    // there the file system alone has to do.
    let largest = parts
        .iter_mut()
        .filter(|p| ["ntfs", "BitLocker"].contains(&p.fs.as_str()))
        .max_by_key(|p| p.size);
    if let Some(volume) = largest
        && (windows || disk.pttype.as_deref() == Some("dos"))
    {
        volume.os = "Windows".into();
    }
}

/// Opens a partition read-only for a moment.
pub fn opened<T>(
    files: &Files,
    runner: &mut dyn Runner,
    block: &Block,
    options: &str,
    look: impl FnOnce(&Files, &str) -> Option<T>,
) -> Option<T> {
    let point = format!("{WORK}/look");
    files.make_dir(&point, 0o700).ok()?;
    let mut mount = Cmd::look("mount");
    mount = mount.args(["--types", block.fs(), "--options"]);
    mount = mount.arg(format!("{options},nosuid,nodev,noexec"));
    runner.call(&mount.args([block.path(), &point])).ok()?;
    let found = look(files, &point);
    let _ = runner.call(&Cmd::look("umount").arg(&point));
    found
}

/// The name of a Linux system, from its root, a usual subvolume or its newest deployment.
fn linux(files: &Files, root: &str) -> Option<String> {
    let mut roots = vec![root.to_owned()];
    for subvolume in ["@", "root", "@rootfs"] {
        roots.push(format!("{root}/{subvolume}"));
    }
    let stateroots = format!("{root}/ostree/deploy");
    for stateroot in files.list(&stateroots) {
        let deploy = format!("{stateroots}/{stateroot}/deploy");
        roots.extend(files.list(&deploy).iter().map(|d| format!("{deploy}/{d}")));
    }
    roots.iter().find_map(|root| {
        ["usr/lib/os-release", "etc/os-release"]
            .iter()
            .find_map(|file| name(files, root, &format!("{root}/{file}")))
    })
}

fn name(files: &Files, root: &str, path: &str) -> Option<String> {
    use std::io::Read;
    // A link that leads out of the partition would name the live system itself.
    let place = std::fs::canonicalize(files.at(path)).ok()?;
    // Reading a pipe with this name would never end.
    if !place.starts_with(std::fs::canonicalize(files.at(root)).ok()?) || !place.is_file() {
        return None;
    }
    let mut text = String::new();
    let file = std::fs::File::open(place).ok()?;
    file.take(MAX_OS_RELEASE).read_to_string(&mut text).ok()?;
    let value = |key: &str| {
        text.lines()
            .find_map(|line| line.strip_prefix(key)?.strip_prefix('='))
            .map(|v| v.trim().trim_matches(['"', '\'']).to_owned())
            .filter(|v| !v.is_empty())
    };
    let name = plain(&value("PRETTY_NAME").or_else(|| value("NAME"))?, 60);
    // `Fedora Linux 44 (Workstation Edition)`
    Some(name.split(" (").next().unwrap_or_default().trim().to_owned())
}
