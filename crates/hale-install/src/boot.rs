//! How the computer starts the new system.

use std::collections::BTreeSet;

use crate::engine::{Done, Engine};
use crate::files::Files;
use crate::layout::number;
use crate::messages as say;
use crate::plan::{Keyboard, Plan};
use crate::probe::{Block, Firmware, firmware, scan};
use crate::runner::Cmd;
use crate::storage::{Devices, MAPPING, ROOT_OPTIONS, TARGET, WORK};
use crate::target;

/// Where the boot loader lies on the EFI partition. Fedora signs it for Secure Boot, and it only
/// looks for its settings in the directory of this name.
pub const VENDOR: &str = "fedora";
/// The name in the list of systems the computer can start.
const LABEL: &str = "Hale";
/// Where the EFI partition is opened for a moment.
pub const ESP: &str = "/run/hale/install/esp";
/// Files of another system on the same EFI partition, kept until ours are written.
const KEPT: &str = "/run/hale/install/esp-kept";
/// The boot loader needs 10 MB there, twice as much while it is updated.
const ESP_ROOM: u64 = 40 << 20;

/// Layouts that cannot write English letters. Their owners type passwords with the `us` one.
const NOT_LATIN: &str = "af am ara bd bg bt by cyrillic eg et ge gr il in iq ir kg kh kz la lk ma \
    mk mm mn mv np pk rs ru sy th tj ua uz";

/// Arguments of the kernel beside those bootc adds itself (`root=`, `rw`, `boot=`).
#[must_use]
pub fn kernel_args(plan: &Plan, devices: &Devices, live: &Files) -> Vec<String> {
    let mut args = vec![format!("rootflags={ROOT_OPTIONS}"), "quiet".into(), "splash".into()];
    // The start screen speaks before the settings of the system can be read.
    args.push(format!("rd.locale.LANG={}", plan.locale));
    if firmware(live) == Firmware::Bios {
        // There the kernel begins with text and stays with it until the real driver comes, so the
        // start screen could not even ask for the password of the disk. 1024x768 with 16 bits.
        args.push("vga=0x317".into());
    }
    if let Some(luks) = &devices.luks_uuid {
        args.push(format!("rd.luks.name={luks}={MAPPING}"));
        // systemd waits for the root without a limit, but not for the partition around it, and it
        // asks for the password only three times. After either the start would hang for ever.
        args.push(format!("rd.luks.options={luks}=tries=0,x-systemd.device-timeout=0"));
        // The start screen would take a layout only from a file in the initramfs, which is the
        // same for everybody. Told to read from the console, it gets the letters of this keymap.
        args.push(format!("rd.vconsole.keymap={}", keymap(&plan.keyboard, live)));
        args.push("plymouth.use-legacy-input".into());
    }
    args
}

/// The keymap of the console for a layout of the desktop.
#[must_use]
pub fn keymap(keyboard: &Keyboard, live: &Files) -> String {
    const MAPS: &str = "/usr/lib/kbd/keymaps/xkb";
    let Keyboard { layout, variant } = keyboard;
    let not_latin = NOT_LATIN.split_whitespace().any(|l| l == layout);
    if layout.is_empty() || (not_latin && !variant.starts_with("latin")) {
        return "us".into();
    }
    let has = |name: &str| live.is_file(&format!("{MAPS}/{name}.map.gz"));
    let exact = format!("{layout}-{variant}");
    if !variant.is_empty() && has(&exact) {
        exact
    } else if has(layout) || !live.exists(MAPS) {
        layout.clone()
    } else {
        "us".into()
    }
}

/// Can Hale start from the EFI partition of another system? Not when it is nearly full, and not
/// when it already has a boot loader in the place where ours has to be.
pub fn can_share(e: &mut Engine<'_>, esp: &Block) -> bool {
    let options = "ro,nosuid,nodev,noexec";
    if e.live.make_dir(ESP, 0o700).is_err() || esp.fs() != "vfat" {
        return false;
    }
    let mount = Cmd::look("mount").args(["--types", "vfat", "--options", options, esp.path(), ESP]);
    if e.runner.call(&mount).is_err() {
        return false;
    }
    let df = Cmd::look("df").args(["--block-size=1", "--output=avail", ESP]);
    let room = e
        .runner
        .call(&df)
        .ok()
        .and_then(|answer| answer.text.lines().last()?.trim().parse::<u64>().ok());
    let taken = e.live.exists(&format!("{ESP}/EFI/{VENDOR}"));
    let _ = e.runner.call(&Cmd::look("umount").arg(ESP));
    e.log.line(&format!(
        "{}: {room:?} bytes free, boot loader of the same name: {taken}",
        esp.path()
    ));
    !taken && room.is_some_and(|room| room >= ESP_ROOM)
}

/// What was on an EFI partition of another system in the moment before our boot loader came.
/// Without this nothing there is ever deleted.
#[derive(Clone, Debug)]
pub struct Before {
    devices: Devices,
    had_fallback: bool,
}

/// Installs the boot loader for UEFI alone, onto the given EFI partition. The loader that starts
/// when a computer has forgotten its list (`EFI/BOOT`) stays that of the other system.
///
/// `before` is filled right before the first write to a shared partition.
pub fn install_loader(
    e: &mut Engine<'_>,
    devices: &Devices,
    deployment: &str,
    before: &mut Option<Before>,
) -> Done {
    let failed = say::boot_failed;
    open_esp(e, devices, "umask=0077")?;
    let fallback = format!("{ESP}/EFI/BOOT");
    let had_fallback = !devices.esp_is_new && e.files.exists(&fallback);
    if !devices.esp_is_new {
        if e.files.exists(&format!("{ESP}/EFI/{VENDOR}")) {
            return Err(e.fail(failed(), "another system has a boot loader of this name"));
        }
        if had_fallback {
            let result = e.files.copy_tree(&fallback, KEPT);
            e.io("keeping EFI/BOOT", result, failed())?;
        }
        *before = Some(Before { devices: devices.clone(), had_fallback });
    }
    let bootupctl = target::command(deployment, Some(&devices.esp)).args([
        "bootupctl",
        "backend",
        "install",
        "--write-uuid",
        "--component",
        "EFI",
        "--filesystem",
        "/sysroot",
        "/",
    ]);
    e.run(&bootupctl, failed())?;
    if had_fallback {
        let result = put_back(&e.files, KEPT, &fallback);
        e.io("putting EFI/BOOT back", result, failed())?;
    }
    close_esp(e)
}

fn open_esp(e: &mut Engine<'_>, devices: &Devices, options: &str) -> Done {
    let result = e.files.make_dir(ESP, 0o700);
    e.io(ESP, result, say::boot_failed())?;
    let mount = Cmd::act("mount").args(["--types", "vfat", "--options", options]);
    e.run(&mount.args([&devices.esp, ESP]), say::boot_failed()).map(drop)
}

fn close_esp(e: &mut Engine<'_>) -> Done {
    e.run(&Cmd::act("umount").arg(ESP), say::boot_failed()).map(drop)
}

/// Makes a directory what it was: files that came are removed, changed ones written back. FAT
/// does not tell capital letters from small ones.
fn put_back(files: &Files, kept: &str, place: &str) -> std::io::Result<()> {
    let known: BTreeSet<String> = files.list(kept).iter().map(|n| n.to_lowercase()).collect();
    if known.is_empty() && !files.exists(kept) {
        return Err(std::io::Error::other("the kept files are gone"));
    }
    files.copy_tree(kept, place)?;
    for name in files.list(place) {
        if !known.contains(&name.to_lowercase()) {
            files.remove(&format!("{place}/{name}"))?;
        }
    }
    Ok(())
}

/// Removes our boot loader from a shared EFI partition after a failure.
pub fn take_back(e: &mut Engine<'_>, before: &Before) -> bool {
    if open_esp(e, &before.devices, "umask=0077").is_err() {
        return false;
    }
    let ours = format!("{ESP}/EFI/{VENDOR}");
    let gone = !e.files.exists(&ours) || e.files.remove_tree(&ours).is_ok();
    let fallback = format!("{ESP}/EFI/BOOT");
    let whole = if before.had_fallback {
        put_back(&e.files, KEPT, &fallback).is_ok()
    } else {
        !e.files.exists(&fallback) || e.files.remove_tree(&fallback).is_ok()
    };
    close_esp(e).is_ok() && gone && whole
}

/// Gives the menu of the boot loader its look, its language and names for the versions of the
/// system. The first good start does the same, so without it only the first menu looks plain.
pub fn prepare_menu(e: &mut Engine<'_>, deployment: &str, locale: &str) {
    const PROGRAM: &str = "/usr/libexec/hale/hale-boot-menu";
    // It needs `grub2-editenv` and `ostree`: those of the new system.
    let prepare = target::command(deployment, None);
    if !e.try_run(&prepare.args([PROGRAM, "prepare", "/boot/grub2", locale])) {
        e.log.line("the first start has to prepare the boot menu itself");
    }
}

/// Looks whether everything is there that the computer needs to start.
pub fn verify(e: &mut Engine<'_>, devices: &Devices, firmware: Firmware) -> Done {
    if e.dry {
        return Ok(());
    }
    let entries = format!("{TARGET}/boot/loader/entries");
    let mut wanted = vec![format!("root=UUID={}", devices.root_uuid)];
    if let Some(luks) = &devices.luks_uuid {
        wanted.push(format!("rd.luks.name={luks}={MAPPING}"));
    }
    let complete = e.files.list(&entries).iter().any(|name| {
        let entry = e.files.read(&format!("{entries}/{name}")).unwrap_or_default();
        let words: BTreeSet<&str> = entry.split_whitespace().collect();
        wanted.iter().all(|want| words.contains(want.as_str()))
    });
    if !complete {
        return Err(e.fail(say::boot_failed(), &format!("no complete entry in {entries}")));
    }
    let mut files = vec![format!("{TARGET}/boot/grub2/grub.cfg")];
    if firmware == Firmware::Uefi {
        open_esp(e, devices, "ro,umask=0077")?;
        for name in ["shimx64.efi", "grubx64.efi", "grub.cfg"] {
            files.push(format!("{ESP}/EFI/{VENDOR}/{name}"));
        }
    }
    let missing = files.into_iter().find(|file| !e.files.is_file(file));
    if firmware == Firmware::Uefi {
        close_esp(e)?;
    }
    match missing {
        Some(file) => Err(e.fail(say::boot_failed(), &format!("{file} is missing"))),
        None => Ok(()),
    }
}

/// Puts Hale first in the list of systems the computer can start.
///
/// With a disk of its own Hale also starts without the list, so a firmware that refuses is no
/// reason to fail; next to another system it would never be started.
pub fn add_to_list(e: &mut Engine<'_>, devices: &Devices, needed: bool) -> Done {
    forget_old_entries(e);
    let Some(part) = number(&devices.disk, &devices.esp) else {
        return Err(e.fail(say::boot_list_failed(), "the EFI partition has no number"));
    };
    let loader = format!("\\EFI\\{VENDOR}\\shimx64.efi");
    let create = Cmd::act("efibootmgr").args([
        "--create",
        "--disk",
        &devices.disk,
        "--part",
        &part.to_string(),
        "--label",
        LABEL,
        "--loader",
        &loader,
    ]);
    if needed {
        return e.run(&create, say::boot_list_failed()).map(drop);
    }
    if !e.try_run(&create) {
        e.log.line("the firmware keeps no entry, the disk starts by itself");
    }
    Ok(())
}

/// Entries of earlier installations whose partition no longer exists. All others stay.
fn forget_old_entries(e: &mut Engine<'_>) {
    let Ok(list) = e.runner.call(&Cmd::look("efibootmgr").arg("--verbose")) else {
        return;
    };
    let Ok(blocks) = scan(&e.live, e.runner) else { return };
    let present: BTreeSet<String> = blocks
        .iter()
        .flat_map(Block::all)
        .filter_map(|b| b.partuuid.as_ref().map(|id| id.to_lowercase()))
        .collect();
    for entry in old_entries(&list.text, &present) {
        let delete = ["--bootnum", &entry, "--delete-bootnum"];
        e.try_run(&Cmd::act("efibootmgr").args(delete));
    }
}

/// `Boot0003* Hale`, a tab, and `HD(2,GPT,6b3a…,0x1000,0x200000)/File(\EFI\fedora\shimx64.efi)`
fn old_entries(list: &str, present: &BTreeSet<String>) -> Vec<String> {
    let mut old = Vec::new();
    for line in list.lines() {
        let Some((entry, path)) = line.split_once('\t') else {
            continue;
        };
        let Some((id, label)) = entry.split_once(' ') else {
            continue;
        };
        let Some(id) = id.strip_prefix("Boot").map(|id| id.trim_end_matches('*')) else {
            continue;
        };
        let partition = path.split("GPT,").nth(1).and_then(|p| p.split(',').next());
        if let Some(partition) = partition
            && label.trim() == LABEL
            && id.len() == 4
            && id.bytes().all(|b| b.is_ascii_hexdigit())
            && !present.contains(&partition.to_lowercase())
        {
            old.push(id.to_owned());
        }
    }
    old
}

/// Closes what was opened for a moment, when an installation was cut off right then.
pub fn close_points(e: &mut Engine<'_>) {
    let mounts = e.live.read("/proc/self/mountinfo").unwrap_or_default();
    for point in [ESP.to_owned(), format!("{WORK}/look")] {
        if mounts.lines().any(|l| l.split(' ').nth(4) == Some(&point)) {
            e.try_run(&Cmd::act("umount").arg(&point));
        }
    }
}

/// Forgets the files an earlier installation kept.
pub fn forget_kept(files: &Files) -> std::io::Result<()> {
    if files.exists(KEPT) {
        files.remove_tree(KEPT)?;
    }
    Ok(())
}

#[cfg(test)]
#[path = "boot_tests.rs"]
mod tests;
