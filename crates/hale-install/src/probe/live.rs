//! Which disk does the running system come from? That one is never offered.

use std::collections::BTreeSet;

use super::Block;
use crate::files::Files;

struct Mount {
    number: String,
    point: String,
    source: String,
}

/// Mount points of the live system itself.
fn is_own(point: &str) -> bool {
    ["/", "/usr", "/boot", "/boot/efi", "/efi", "/sysroot", "/ostree"].contains(&point)
        || ["/run/initramfs", "/run/rootfsbase", "/run/overlayfs", "/run/archiso", "/run/ventoy"]
            .iter()
            .any(|base| point == *base || point.starts_with(&format!("{base}/")))
}

/// The kernel names (`sda`) of the disks that carry the running system.
#[must_use]
pub fn live_disks(files: &Files, blocks: &[Block]) -> BTreeSet<String> {
    let mounts = mounts(files);
    let mut live = BTreeSet::new();
    for mount in mounts.iter().filter(|m| is_own(&m.point)) {
        if let Some(name) = device(blocks, mount) {
            trace(files, blocks, &mounts, &name, &mut live, 0);
        }
    }
    // A medium that was copied to memory at the start is no longer mounted.
    for disk in blocks {
        if disk.all().iter().any(|b| b.fs() == "iso9660") {
            live.insert(disk.kname().to_owned());
        }
    }
    live
}

fn mounts(files: &Files) -> Vec<Mount> {
    let text = files.read("/proc/self/mountinfo").unwrap_or_default();
    text.lines()
        .filter_map(|line| {
            let (before, after) = line.split_once(" - ")?;
            let mut before = before.split(' ');
            Some(Mount {
                number: before.nth(2)?.to_owned(),
                point: unescape(before.nth(1)?),
                source: unescape(after.split(' ').nth(1)?),
            })
        })
        .collect()
}

/// The kernel writes blanks in paths as `\040`.
fn unescape(path: &str) -> String {
    path.replace("\\040", " ").replace("\\011", "\t").replace("\\134", "\\")
}

/// The device a mount comes from. Btrfs hides its number, then the source names it.
fn device(blocks: &[Block], mount: &Mount) -> Option<String> {
    let all = blocks.iter().flat_map(Block::all);
    let by_number =
        all.clone().find(|b| b.number.as_deref().map(str::trim) == Some(mount.number.as_str()));
    let found = by_number
        .or_else(|| all.into_iter().find(|b| !b.path().is_empty() && b.path() == mount.source));
    found.map(|b| b.kname().to_owned())
}

/// Follows a device down to its disks, through loop devices to the disk that holds their file.
fn trace(
    files: &Files,
    blocks: &[Block],
    mounts: &[Mount],
    name: &str,
    live: &mut BTreeSet<String>,
    depth: u8,
) {
    for top in blocks {
        if depth > 8 || !top.all().iter().any(|b| b.kname() == name) {
            continue;
        }
        let top = top.kname();
        if !live.insert(top.to_owned()) {
            continue;
        }
        let Some(file) = files.line(&format!("/sys/block/{top}/loop/backing_file")) else {
            continue;
        };
        let holder = mounts
            .iter()
            .filter(|m| {
                m.point == "/" || file == m.point || file.starts_with(&format!("{}/", m.point))
            })
            .max_by_key(|m| m.point.len());
        if let Some(name) = holder.and_then(|m| device(blocks, m)) {
            trace(files, blocks, mounts, &name, live, depth + 1);
        }
    }
}
