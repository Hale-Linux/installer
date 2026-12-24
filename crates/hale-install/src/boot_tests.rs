use super::*;
use crate::testing::{Computer, Fake, Place, Reply, engine};

fn devices() -> Devices {
    Devices {
        disk: "/dev/nvme0n1".into(),
        esp: "/dev/nvme0n1p1".into(),
        esp_uuid: "ABCD-0001".into(),
        esp_is_new: false,
        boot: "/dev/nvme0n1p5".into(),
        boot_uuid: "B".into(),
        root_part: "/dev/nvme0n1p6".into(),
        root: "/dev/nvme0n1p6".into(),
        root_uuid: "R".into(),
        luks_uuid: None,
    }
}

fn maps() -> Place {
    let place = Place::new();
    for map in ["tr", "tr-f", "tr-alt", "us", "de", "rs-latin", "fr"] {
        place.put(&format!("/usr/lib/kbd/keymaps/xkb/{map}.map.gz"), "");
    }
    place
}

#[test]
fn keymaps_for_the_disk_password() {
    let live = maps();
    for (layout, variant, map) in [
        ("tr", "", "tr"),
        ("tr", "f", "tr-f"),
        // Without a map of its own the plain layout is closer than English.
        ("tr", "ku", "tr"),
        ("de", "nodeadkeys", "de"),
        ("us", "", "us"),
        ("xx", "", "us"),
        ("ru", "", "us"),
        ("gr", "extended", "us"),
        ("rs", "latin", "rs-latin"),
        ("", "", "us"),
    ] {
        let keyboard = Keyboard { layout: layout.into(), variant: variant.into() };
        assert_eq!(keymap(&keyboard, &live.files()), map, "{layout} {variant}");
    }
    // A live system without the maps trusts that the new system has them.
    let keyboard = Keyboard { layout: "tr".into(), variant: String::new() };
    assert_eq!(keymap(&keyboard, &Place::new().files()), "tr");
}

#[test]
fn only_old_entries_of_our_own_are_forgotten() {
    let list = "BootCurrent: 0001\nTimeout: 1 seconds\nBootOrder: 0001,0000,0003\n\
        Boot0000* Windows Boot Manager\tHD(1,GPT,4093cae8-64ac-4b01-871d-9c16e7009d25,0x800,0x32000)/File(\\EFI\\Microsoft\\Boot\\bootmgfw.efi)\n\
        Boot0001* Hale\tHD(2,GPT,AAAA0000-64ac-4b01-871d-9c16e7009d25,0x1000,0x200000)/File(\\EFI\\fedora\\shimx64.efi)\n\
        Boot0003* Hale\tHD(2,GPT,bbbb0000-64ac-4b01-871d-9c16e7009d25,0x1000,0x200000)/File(\\EFI\\fedora\\shimx64.efi)\n\
        Boot0004* Hale Test\tHD(2,GPT,cccc0000-64ac-4b01-871d-9c16e7009d25,0x1000,0x200000)/File(\\x)\n\
        Boot000A* Hale\tPciRoot(0x0)/Pci(0x1,0x1)\n\
        Boot00ZZ* Hale\tHD(2,GPT,dddd0000,0x1,0x2)\n";
    let present = BTreeSet::from(["aaaa0000-64ac-4b01-871d-9c16e7009d25".to_owned()]);
    assert_eq!(old_entries(list, &present), ["0003"]);
    assert_eq!(old_entries("", &present), [""; 0]);
}

#[test]
fn a_firmware_that_refuses_only_matters_next_to_another_system() {
    for (needed, ok) in [(false, true), (true, false)] {
        let place = Place::new();
        let mut fake = Fake::default();
        fake.on("efibootmgr --create", |_| {
            Reply::Fail("Could not prepare Boot variable: No space left on device".into())
        });
        let cancel = fake.cancel.clone();
        let (mut e, ..) = engine(&place, &mut fake, cancel);
        assert_eq!(add_to_list(&mut e, &devices(), needed).is_ok(), ok);
    }
}

#[test]
fn an_efi_partition_is_shared_only_with_room_and_a_free_place() {
    let esp = |computer: &mut Computer| {
        let answer = computer.disks[0].path.clone();
        assert_eq!(answer, "/dev/nvme0n1");
        let blocks = scan(&computer.place.files(), computer).unwrap();
        blocks[0].children[0].clone()
    };
    for (room, taken, shared) in
        [(60_u64 << 20, false, true), (39 << 20, false, false), (60 << 20, true, false)]
    {
        let mut computer = Computer::with_windows();
        computer.esp_room = room;
        if taken {
            computer.put("nvme0n1p1", "EFI/fedora/shimx64.efi", "other");
        }
        let block = esp(&mut computer);
        let place = Place::same(&computer.place);
        let cancel = computer.cancel.clone();
        let (mut e, ..) = engine(&place, &mut computer, cancel);
        assert_eq!(can_share(&mut e, &block), shared, "{room} {taken}");
        drop(e);
        computer.assert_closed();
    }
}

#[test]
fn a_directory_becomes_what_it_was() {
    let place = Place::new();
    let files = place.files();
    place.put("/kept/BOOTX64.EFI", "old");
    place.put("/place/bootx64.efi", "new");
    place.put("/place/fbx64.efi", "new");
    files.make_dir("/kept", 0o755).unwrap();
    put_back(&files, "/kept", "/place").unwrap();
    // On FAT both spellings are one file; here the old spelling comes back next to the new one.
    assert_eq!(files.read("/place/BOOTX64.EFI").unwrap(), "old");
    assert!(!files.exists("/place/fbx64.efi"));
    // Without the kept files nothing is deleted.
    assert!(put_back(&files, "/gone", "/place").is_err());
    assert!(files.exists("/place/BOOTX64.EFI"));
}

#[test]
fn a_system_that_cannot_start_is_noticed() {
    let place = Place::new();
    let mut fake = Fake::default();
    let cancel = fake.cancel.clone();
    let (mut e, _, log) = engine(&place, &mut fake, cancel);
    let mut devices = devices();
    assert!(verify(&mut e, &devices, Firmware::Bios).is_err());
    let entry = format!("{TARGET}/boot/loader/entries/ostree-1.conf");
    place.put(&entry, "title Hale\noptions root=UUID=R rw quiet\n");
    assert!(verify(&mut e, &devices, Firmware::Bios).is_err());
    assert!(log.text().contains("grub.cfg is missing"), "{}", log.text());
    place.put(&format!("{TARGET}/boot/grub2/grub.cfg"), "");
    assert!(verify(&mut e, &devices, Firmware::Bios).is_ok());
    // Encrypted, but the kernel would not know.
    devices.luks_uuid = Some("L".into());
    assert!(verify(&mut e, &devices, Firmware::Bios).is_err());
    place.put(&entry, "options rd.luks.name=L=hale-root root=UUID=R rw\n");
    assert!(verify(&mut e, &devices, Firmware::Bios).is_ok());
    // For UEFI the loader has to lie on the EFI partition.
    assert!(verify(&mut e, &devices, Firmware::Uefi).is_err());
}
