//! Other systems on this computer in the menu of the boot loader.

use crate::boot::{ESP, VENDOR};
use crate::engine::Engine;
use crate::files::Files;
use crate::layout::TYPE_ESP;
use crate::probe::{Disk, Part};
use crate::runner::Cmd;

/// The boot loader reads this file last, after its own settings.
pub const FILE: &str = "boot/grub2/custom.cfg";

/// A system that can be started from the menu.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Other {
    pub title: String,
    /// The EFI partition, by the id of its file system.
    pub esp: String,
    pub loader: String,
}

/// Is there a Windows on an encrypted disk? It asks for its recovery key when another loader starts
/// it, so it stays out of the menu; the computer's own list has it.
#[must_use]
pub fn is_windows_locked(disks: &[&Disk]) -> bool {
    disks.iter().any(|d| d.parts.iter().any(|p| p.fs == "BitLocker"))
}

/// Looks at every EFI partition of the given disks.
pub fn find(e: &mut Engine<'_>, disks: &[&Disk]) -> Vec<Other> {
    let locked = is_windows_locked(disks);
    let mut names: Vec<String> = disks
        .iter()
        .flat_map(|d| &d.parts)
        .filter(|p| !p.os.is_empty() && !["Windows", "macOS"].contains(&p.os.as_str()))
        .map(|p| p.os.clone())
        .collect();
    names.dedup();
    let mut others = Vec::new();
    for part in disks.iter().flat_map(|d| &d.parts) {
        if part.fs == "vfat" && part.kind.eq_ignore_ascii_case(TYPE_ESP) && !part.uuid.is_empty() {
            others.extend(on_esp(e, part, locked, &names));
        }
    }
    others
}

fn on_esp(e: &mut Engine<'_>, part: &Part, locked: bool, names: &[String]) -> Vec<Other> {
    let options = "ro,nosuid,nodev,noexec";
    let mount = Cmd::look("mount").args(["--types", "vfat", "--options", options, &part.path, ESP]);
    if e.live.make_dir(ESP, 0o700).is_err() || e.runner.call(&mount).is_err() {
        return Vec::new();
    }
    let found = loaders(&e.live, &part.uuid, locked, names);
    let _ = e.runner.call(&Cmd::look("umount").arg(ESP));
    found
}

fn loaders(live: &Files, esp: &str, locked: bool, names: &[String]) -> Vec<Other> {
    let mut found = Vec::new();
    for dir in live.list(&format!("{ESP}/EFI")) {
        let other = |title: &str, file: &str| Other {
            title: title.to_owned(),
            esp: esp.to_owned(),
            loader: format!("/EFI/{dir}/{file}"),
        };
        if dir.eq_ignore_ascii_case("microsoft") {
            const FILE: &str = "Boot/bootmgfw.efi";
            if !locked && live.is_file(&format!("{ESP}/EFI/{dir}/{FILE}")) {
                found.push(other("Windows", FILE));
            }
            continue;
        }
        // `EFI/BOOT` is a copy of one of the others. The names of directories come from another
        // system, so only plain ones go into our menu.
        let plain = dir.bytes().all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b));
        if dir.eq_ignore_ascii_case("boot") || !plain {
            continue;
        }
        let file = ["shimx64.efi", "systemd-bootx64.efi", "grubx64.efi"]
            .into_iter()
            .find(|file| live.is_file(&format!("{ESP}/EFI/{dir}/{file}")));
        if let Some(file) = file {
            found.push(other(&title(&dir, names), file));
        }
    }
    found
}

/// The name of a system from its directory: `ubuntu` is `Ubuntu 24.04 LTS` when that was found.
fn title(dir: &str, names: &[String]) -> String {
    let same = |name: &&String| name.to_lowercase().starts_with(&dir.to_lowercase());
    if let Some(name) = names.iter().find(same) {
        return name.clone();
    }
    match (dir, names) {
        // A loader with the name of its maker, and only one Linux it can belong to.
        ("systemd" | VENDOR, [only]) => only.clone(),
        ("systemd", _) => "Linux".into(),
        _ => {
            let mut letters = dir.chars();
            let first = letters.next().map(|c| c.to_ascii_uppercase());
            first.into_iter().chain(letters).collect()
        }
    }
}

/// The text for the boot loader. With a choice to make, people get time to make it.
#[must_use]
pub fn text(others: &[Other]) -> String {
    let mut text = String::from(
        "# Other systems on this computer, found by the installer of Hale.\nset timeout=5\n",
    );
    for other in others {
        // Quotes and dollars would end the title or begin a variable.
        let title: String =
            other.title.chars().filter(|c| !c.is_control() && !"\"'$\\`".contains(*c)).collect();
        text.push_str(&format!(
            "menuentry '{title}' {{\n    search --no-floppy --fs-uuid --set=root {}\n    chainloader {}\n}}\n",
            other.esp, other.loader
        ));
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Place;

    fn esp(place: &Place, files: &[&str]) {
        let live = place.files();
        for file in files {
            let path = format!("{ESP}/EFI/{file}");
            let (dir, _) = path.rsplit_once('/').unwrap();
            live.make_dir(dir, 0o755).unwrap();
            live.write(&path, b"MZ", 0o644).unwrap();
        }
    }

    #[test]
    fn finds_windows_and_linux() {
        let place = Place::new();
        esp(
            &place,
            &[
                "Microsoft/Boot/bootmgfw.efi",
                "BOOT/BOOTX64.EFI",
                "ubuntu/shimx64.efi",
                "ubuntu/grubx64.efi",
                "HP/tool.efi",
                "bad'name/shimx64.efi",
            ],
        );
        let names = ["Ubuntu 24.04.1 LTS".to_owned()];
        let found = loaders(&place.files(), "1234-ABCD", false, &names);
        let titles: Vec<&str> = found.iter().map(|o| o.title.as_str()).collect();
        assert_eq!(titles, ["Windows", "Ubuntu 24.04.1 LTS"]);
        assert_eq!(found[1].loader, "/EFI/ubuntu/shimx64.efi");
        // An encrypted Windows would ask for its recovery key.
        let found = loaders(&place.files(), "1234-ABCD", true, &names);
        assert_eq!(found.len(), 1);
    }

    #[test]
    fn names_that_are_not_known() {
        assert_eq!(title("debian", &[]), "Debian");
        assert_eq!(title("systemd", &[]), "Linux");
        assert_eq!(title("systemd", &["Arch Linux".into()]), "Arch Linux");
        assert_eq!(title("fedora", &["Hale 0.1".into()]), "Hale 0.1");
    }

    #[test]
    fn the_menu_cannot_be_broken_by_a_name() {
        let text = text(&[Other {
            title: "A'; reboot $x".into(),
            esp: "1234-ABCD".into(),
            loader: "/EFI/a/shimx64.efi".into(),
        }]);
        assert!(text.contains("menuentry 'A; reboot x' {"), "{text}");
        assert!(text.contains("set timeout=5\n"));
        assert!(text.contains("chainloader /EFI/a/shimx64.efi\n"));
    }
}
