//! Partitions, encryption, file systems and mounts.

use crate::engine::{Done, Engine, Stop};
use crate::layout::{Layout, New, Role, Table, node, number};
use crate::messages as say;
use crate::plan::Secret;
use crate::probe::{Block, Firmware, table_command};
use crate::runner::Cmd;

/// Everything the installation keeps while it runs.
pub const WORK: &str = "/run/hale/install";
/// Where the new system is mounted.
pub const TARGET: &str = "/run/hale/install/target";
/// The name of the opened encrypted partition, here and in the new system.
pub const MAPPING: &str = "hale-root";
/// Compresses what is worth it at almost no cost, and does not write when a file is only read.
pub const ROOT_OPTIONS: &str = "compress=zstd:1,noatime";
/// Memory to open the disk, in KiB. A computer with 4 GB can spare 512 MB at startup.
const UNLOCK_MEMORY: &str = "524288";

/// The devices of the new system, known after partitioning.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Devices {
    pub disk: String,
    /// The EFI partition the new system starts from.
    pub esp: String,
    pub esp_uuid: String,
    pub esp_is_new: bool,
    pub boot: String,
    pub boot_uuid: String,
    /// The partition, encrypted or not.
    pub root_part: String,
    /// The device with the file system.
    pub root: String,
    pub root_uuid: String,
    pub luks_uuid: Option<String>,
}

/// Lets go of what may be let go: swap, sticks somebody opened, a try that was cut off.
pub fn release(e: &mut Engine<'_>, disk: &Block) -> Done {
    for block in disk.all().into_iter().rev() {
        let mounts: Vec<&str> = block.mounts().collect();
        for mount in mounts.into_iter().rev() {
            let cmd = if mount == "[SWAP]" {
                Cmd::act("swapoff").arg(block.path())
            } else {
                Cmd::act("umount").args(["--recursive", mount])
            };
            e.run(&cmd, say::disk_busy())?;
        }
        if block.name.as_deref() == Some(MAPPING) {
            e.run(&close_mapping(), say::disk_busy())?;
        }
    }
    Ok(())
}

fn close_mapping() -> Cmd {
    Cmd::act("cryptsetup").args(["close", MAPPING])
}

/// Writes the partitions and waits until the system sees them. Gives back the layout with the
/// numbers they really got.
pub fn partition(
    e: &mut Engine<'_>,
    mut layout: Layout,
    old: &[String],
    firmware: Firmware,
) -> Done<Layout> {
    let failed = say::disk_write_failed;
    let mut sfdisk = Cmd::act("sfdisk").arg("--lock=yes");
    if layout.erase {
        // Traces of old file systems can lie exactly where the new ones begin.
        for part in old {
            e.run(&Cmd::act("wipefs").args(["--all", "--force", part]), failed())?;
        }
        let whole = Cmd::act("wipefs").args(["--all", "--force", &layout.disk]);
        e.run(&whole, failed())?;
        e.try_run(&settle());
        sfdisk = sfdisk.args(["--wipe", "always", "--wipe-partitions", "always"]);
    } else {
        // Only the new partitions are cleaned, the table and all others stay as they are.
        sfdisk = sfdisk.args(["--append", "--wipe", "never", "--wipe-partitions", "always"]);
    }
    let sfdisk = sfdisk.arg(&layout.disk).script(layout.script());
    e.run(&sfdisk, failed())?;
    if layout.erase && firmware == Firmware::Bios {
        // Some old computers only start disks that have an active partition in the old table.
        // Its one entry protects the new table; this marks it and changes nothing else.
        let activate = Cmd::act("sfdisk").args(["--lock=yes", "--activate", &layout.disk, "1"]);
        e.try_run(&activate);
    }
    e.try_run(&settle());
    if e.dry {
        return Ok(layout);
    }
    let answer = e.run(&table_command(&layout.disk), failed())?;
    let table = Table::parse(&answer.text);
    let table = e.io("reading the new partitions", table, failed())?;
    for new in &mut layout.new {
        match find(&table, &layout.disk, new) {
            Ok(number) => new.number = number,
            Err(why) => return Err(e.fail(failed(), &why)),
        }
    }
    for new in &layout.new {
        let node = node(&layout.disk, new.number);
        e.run(&settle().arg(format!("--exit-if-exists={node}")), failed())?;
        if !e.live.exists(&node) {
            return Err(e.fail(failed(), &format!("{node} did not appear")));
        }
    }
    Ok(layout)
}

fn settle() -> Cmd {
    Cmd::act("udevadm").args(["settle", "--timeout=30"])
}

/// A new partition is found by its own id and must be where it was meant to be.
fn find(table: &Table, disk: &str, new: &New) -> Result<u32, String> {
    let entry = table
        .partitions
        .iter()
        .find(|p| p.uuid.eq_ignore_ascii_case(&new.uuid))
        .ok_or_else(|| format!("{:?} partition {} is missing", new.role, new.uuid))?;
    let region = (entry.start * table.sectorsize, entry.size * table.sectorsize);
    if region != (new.region.start, new.region.size) {
        return Err(format!("{} is at {region:?}, not at {:?}", entry.node, new.region));
    }
    number(disk, &entry.node).ok_or_else(|| format!("strange name {}", entry.node))
}

/// Makes the file systems. `shared_esp` is the node and id of an EFI partition that is there
/// already.
pub fn format(
    e: &mut Engine<'_>,
    layout: &Layout,
    shared_esp: Option<(String, String)>,
    passphrase: Option<&Secret>,
) -> Done<Devices> {
    let failed = say::disk_write_failed;
    let missing = |e: &mut Engine<'_>| e.fail(failed(), "the layout is not complete");
    let (Some(boot), Some(root_part)) = (layout.node(Role::Boot), layout.node(Role::Root)) else {
        return Err(missing(e));
    };
    let (esp, esp_uuid, esp_is_new) = match (shared_esp, layout.node(Role::Esp)) {
        (Some((node, uuid)), None) => (node, uuid, false),
        (None, Some(node)) => {
            let serial = (e.id)().replace('-', "")[..8].to_uppercase();
            let mkfs = Cmd::act("mkfs.vfat").args(["-F", "32", "-n", "HALE-EFI", "-i", &serial]);
            e.run(&mkfs.arg(&node), failed())?;
            (node, format!("{}-{}", &serial[..4], &serial[4..]), true)
        }
        _ => return Err(missing(e)),
    };
    let boot_uuid = (e.id)();
    let mkfs = Cmd::act("mkfs.ext4").args(["-q", "-F", "-L", "hale-boot", "-U", &boot_uuid]);
    e.run(&mkfs.arg(&boot), failed())?;

    let (mut root, mut luks_uuid) = (root_part.clone(), None);
    if let Some(passphrase) = passphrase {
        e.go_on()?;
        e.report.say(&say::encrypting());
        let uuid = (e.id)();
        let format = Cmd::act("cryptsetup").args([
            "luksFormat",
            "--batch-mode",
            "--type",
            "luks2",
            "--pbkdf",
            "argon2id",
            "--pbkdf-memory",
            UNLOCK_MEMORY,
            "--uuid",
            &uuid,
            "--label",
            "hale",
            "--key-file",
            "-",
            &root_part,
        ]);
        e.run(&format.secret(passphrase), say::disk_encrypt_failed())?;
        // Remembered in the partition itself: the disk may be told which blocks are free.
        let open = Cmd::act("cryptsetup").args([
            "open",
            "--type",
            "luks2",
            "--allow-discards",
            "--persistent",
            "--key-file",
            "-",
            &root_part,
            MAPPING,
        ]);
        e.run(&open.secret(passphrase), say::disk_encrypt_failed())?;
        root = format!("/dev/mapper/{MAPPING}");
        luks_uuid = Some(uuid);
    }
    e.go_on()?;
    let root_uuid = (e.id)();
    let mkfs = Cmd::act("mkfs.btrfs").args(["--quiet", "--force", "--label", "hale", "--uuid"]);
    e.run(&mkfs.args([&root_uuid, &root]), failed())?;
    Ok(Devices {
        disk: layout.disk.clone(),
        esp,
        esp_uuid,
        esp_is_new,
        boot,
        boot_uuid,
        root_part,
        root,
        root_uuid,
        luks_uuid,
    })
}

pub fn mount(e: &mut Engine<'_>, devices: &Devices) -> Done {
    let failed = say::disk_write_failed;
    let result = e.files.make_dir(TARGET, 0o755);
    e.io(TARGET, result, failed())?;
    let root = Cmd::act("mount").args(["--types", "btrfs", "--options", ROOT_OPTIONS]);
    e.run(&root.args([&devices.root, TARGET]), failed())?;
    let point = format!("{TARGET}/boot");
    let result = e.files.make_dir(&point, 0o755);
    e.io(&point, result, failed())?;
    let boot = Cmd::act("mount").args(["--types", "ext4", &devices.boot, &point]);
    e.run(&boot, failed()).map(drop)
}

/// Everything that is mounted and its device, in the order it was done. Asked of the kernel, not of
/// our memory: `30 22 0:53 /sub /where rw,noatime shared:2 - btrfs /dev/mapper/hale-root rw`
fn mounts(e: &Engine<'_>) -> Vec<(String, String)> {
    let text = e.live.read("/proc/self/mountinfo").unwrap_or_default();
    let mount = |line: &str| {
        let device = line.split_once(" - ")?.1.split(' ').nth(1)?;
        Some((line.split(' ').nth(4)?.to_owned(), device.to_owned()))
    };
    text.lines().filter_map(mount).collect()
}

fn is_mounted(e: &Engine<'_>, place: &str) -> bool {
    mounts(e).iter().any(|(point, _)| point == place)
}

fn is_open(e: &Engine<'_>) -> bool {
    e.live.exists(&format!("/dev/mapper/{MAPPING}"))
}

/// Places outside of [`TARGET`] where the new disk is mounted, the latest first. A program that was
/// ended in the middle of its work can leave them, and the disk stays in use until they are gone.
fn strays(e: &Engine<'_>) -> Vec<String> {
    let mounts = mounts(e);
    let own = [TARGET.to_owned(), format!("{TARGET}/boot")];
    let mut devices = vec![format!("/dev/mapper/{MAPPING}")];
    let ours = mounts.iter().filter(|(point, device)| own.contains(point) && is_device(device));
    devices.extend(ours.map(|(_, device)| device.clone()));
    let outside = |point: &str| {
        point.strip_prefix(TARGET).is_none_or(|rest| !rest.is_empty() && !rest.starts_with('/'))
    };
    let strays = mounts.into_iter().rev();
    strays
        .filter(|(point, device)| devices.contains(device) && outside(point))
        .map(|(point, _)| point)
        .collect()
}

/// Memory, `/proc` and the like have names without a place.
fn is_device(name: &str) -> bool {
    name.starts_with("/dev/")
}

fn umount(place: &str) -> Cmd {
    Cmd::act("umount").args(["--recursive", place])
}

/// Closes what an earlier installation left open when it was cut off, on whichever disk. In a live
/// system nothing else has these names.
pub fn close_leftovers(e: &mut Engine<'_>) -> Done {
    if e.dry {
        return Ok(());
    }
    for place in strays(e) {
        e.run(&umount(&place), say::disk_busy())?;
    }
    // It may have been mounted more than once.
    for _ in 0..3 {
        if is_mounted(e, TARGET) {
            e.run(&umount(TARGET), say::disk_busy())?;
        }
    }
    if is_open(e) {
        e.run(&close_mapping(), say::disk_busy())?;
    }
    Ok(())
}

/// Closes everything after a success. What was written must have reached the disk.
pub fn close(e: &mut Engine<'_>, devices: &Devices) -> Done {
    let failed = say::close_failed;
    // Tells the disk which blocks are free. Not every disk wants to know.
    e.try_run(&Cmd::act("fstrim").args(["--quiet-unsupported", TARGET]));
    e.run(&Cmd::act("sync").args(["--file-system", TARGET]), failed())?;
    for place in strays(e) {
        e.run(&umount(&place), failed())?;
    }
    e.run(&umount(TARGET), failed())?;
    if devices.luks_uuid.is_some() {
        e.run(&close_mapping(), failed())?;
    }
    e.run(&Cmd::act("blockdev").args(["--flushbufs", &devices.disk]), failed()).map(drop)
}

/// Closes everything after a failure, whatever state it is in. Answers whether that worked.
pub fn abandon(e: &mut Engine<'_>) -> bool {
    if e.dry {
        return true;
    }
    let mut places = strays(e);
    places.push(TARGET.into());
    for place in &places {
        for lazy in [false, false, true] {
            if !is_mounted(e, place) {
                break;
            }
            let lazily = Cmd::act("umount").args(["--recursive", "--lazy", place]);
            if !e.try_run(&if lazy { lazily } else { umount(place) }) {
                e.try_run(&Cmd::act("sleep").arg("1"));
            }
        }
    }
    if is_open(e) && !e.try_run(&close_mapping()) {
        e.try_run(&Cmd::act("cryptsetup").args(["close", "--deferred", MAPPING]));
    }
    !places.iter().any(|place| is_mounted(e, place)) && !is_open(e)
}

/// Takes our partitions away again after a failure next to another system. Only partitions with
/// the ids that were made for this installation are touched.
pub fn take_back(e: &mut Engine<'_>, layout: &Layout) -> bool {
    let Ok(answer) = e.runner.call(&table_command(&layout.disk)) else {
        return false;
    };
    let Ok(table) = Table::parse(&answer.text) else {
        return false;
    };
    let ours: Vec<u32> =
        layout.new.iter().filter_map(|new| find(&table, &layout.disk, new).ok()).collect();
    if ours.is_empty() {
        return true;
    }
    for number in &ours {
        let part = node(&layout.disk, *number);
        e.try_run(&Cmd::act("wipefs").args(["--all", "--force", &part]));
    }
    e.try_run(&settle());
    let delete = Cmd::act("sfdisk").args(["--lock=yes", "--delete", &layout.disk]);
    let gone = e.try_run(&delete.args(ours.iter().map(u32::to_string)));
    e.try_run(&settle());
    gone
}

/// Tells an installation that was stopped from one that failed.
#[must_use]
pub fn is_cancelled(stop: &Stop) -> bool {
    matches!(stop, Stop::Cancelled)
}
