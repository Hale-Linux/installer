use super::*;
use crate::layout::MIN_SPACE;
use crate::messages as say;
use crate::testing::{Fake, Place, Reply, fixture};

const STICK: &str = "30 25 8:0 / /run/initramfs/live ro,relatime - iso9660 /dev/sda ro\n\
    31 25 7:0 / /run/rootfsbase ro,relatime - erofs /dev/loop0 ro\n\
    25 1 0:29 / / rw,relatime - overlay LiveOS_rootfs rw,lowerdir=/run/rootfsbase\n";

/// A computer with this answer of `lsblk`, started from the medium in `mounts`.
fn computer(lsblk: &str, mounts: &str) -> (Place, Fake) {
    let place = Place::new();
    place.put("/proc/self/mountinfo", mounts);
    place.put("/sys/block/loop0/loop/backing_file", "/run/initramfs/live/LiveOS/squashfs.img\n");
    let mut fake = Fake::default();
    let answer = fixture(lsblk);
    fake.on("lsblk --json --bytes --tree --output ", move |_| Reply::Text(answer.clone()));
    (place, fake)
}

fn table(fake: &mut Fake, disk: &str, name: &str) {
    let answer = fixture(name);
    fake.on(&format!("sfdisk --json {disk}"), move |_| Reply::Text(answer.clone()));
}

fn find<'a>(disks: &'a [Disk], path: &str) -> &'a Disk {
    disks.iter().find(|d| d.path == path).unwrap_or_else(|| panic!("no {path}"))
}

#[test]
fn an_empty_nvme_disk() {
    let (place, mut fake) = computer("lsblk-nvme.json", STICK);
    let disks = disks(&place.files(), &mut fake, Firmware::Uefi);
    let paths: Vec<&str> = disks.iter().map(|d| d.path.as_str()).collect();
    assert_eq!(paths, ["/dev/nvme0n1", "/dev/sda"], "zram and loop devices are no disks");
    let disk = &disks[0];
    assert!(disk.usable && !disk.removable);
    assert_eq!(disk.model, "SAMSUNG MZVLQ512HBLU-00B00");
    assert_eq!(disk.size, 512_110_190_592);
    assert!(disk.parts.is_empty() && disk.free.is_empty());
}

#[test]
fn the_disk_of_the_live_system_is_never_offered() {
    let (place, mut fake) = computer("lsblk-nvme.json", STICK);
    let disks = disks(&place.files(), &mut fake, Firmware::Uefi);
    let stick = find(&disks, "/dev/sda");
    assert!(!stick.usable && stick.removable);
    assert_eq!(stick.model, "SanDisk Ultra Fit");
    assert_eq!(stick.why_not, Some(say::disk_is_live()));
}

#[test]
fn a_medium_that_was_copied_to_memory_is_not_offered_either() {
    let (place, mut fake) =
        computer("lsblk-nvme.json", "25 1 0:29 / / rw - overlay LiveOS_rootfs rw\n");
    let disks = disks(&place.files(), &mut fake, Firmware::Uefi);
    assert_eq!(find(&disks, "/dev/sda").why_not, Some(say::disk_is_live()));
}

#[test]
fn a_live_system_inside_a_file_on_a_disk() {
    // As Ventoy or a boot entry with `iso-scan` does it: the disk that holds the file is in use.
    let mounts = "30 25 259:3 / /run/initramfs/isoscan rw - fuseblk /dev/nvme0n1p3 rw\n\
        31 25 7:0 / /run/initramfs/live ro - iso9660 /dev/loop0 ro\n\
        25 1 0:29 / / rw - overlay LiveOS_rootfs rw\n";
    let (place, mut fake) = computer("lsblk-windows.json", mounts);
    place.put("/sys/block/loop0/loop/backing_file", "/run/initramfs/isoscan/hale.iso\n");
    let disks = disks(&place.files(), &mut fake, Firmware::Uefi);
    assert_eq!(find(&disks, "/dev/nvme0n1").why_not, Some(say::disk_is_live()));
}

#[test]
fn windows_and_the_space_next_to_it() {
    let (place, mut fake) = computer("lsblk-windows.json", STICK);
    table(&mut fake, "/dev/nvme0n1", "sfdisk-windows-shrunk.json");
    let mounted = place.files();
    fake.on("mount --types vfat --options ro,nosuid,nodev,noexec /dev/nvme0n1p1 ", move |_| {
        let dir = "/run/hale/install/look/EFI/Microsoft/Boot";
        mounted.make_dir(dir, 0o755).unwrap();
        mounted.write(&format!("{dir}/bootmgfw.efi"), b"MZ", 0o644).unwrap();
        Reply::Text(String::new())
    });
    let seen = fake.seen.clone();
    let disks = disks(&place.files(), &mut fake, Firmware::Uefi);
    let disk = find(&disks, "/dev/nvme0n1");
    assert!(disk.usable);
    let parts: Vec<_> =
        disk.parts.iter().map(|p| (p.fs.as_str(), p.label.as_str(), p.os.as_str())).collect();
    assert_eq!(
        parts,
        [
            ("vfat", "EFI system partition", ""),
            ("", "", ""),
            ("ntfs", "Acer", "Windows"),
            ("ntfs", "", "")
        ]
    );
    assert_eq!(disk.free.len(), 1);
    assert!(disk.free[0].size > 240_000_000_000);
    // Windows is not opened, and what was opened is closed again.
    let seen = seen.borrow();
    assert!(!seen.iter().any(|c| c.contains("ntfs")), "{seen:?}");
    assert_eq!(
        seen.iter().filter(|c| c.starts_with("mount")).count(),
        seen.iter().filter(|c| c.starts_with("umount")).count()
    );
}

#[test]
fn an_old_computer_can_only_use_the_whole_disk() {
    let (place, mut fake) = computer("lsblk-windows.json", STICK);
    table(&mut fake, "/dev/nvme0n1", "sfdisk-windows-shrunk.json");
    let disks = disks(&place.files(), &mut fake, Firmware::Bios);
    assert!(find(&disks, "/dev/nvme0n1").usable);
    assert!(find(&disks, "/dev/nvme0n1").free.is_empty());
}

#[test]
fn a_full_disk_offers_no_space() {
    let (place, mut fake) = computer("lsblk-windows-full.json", STICK);
    table(&mut fake, "/dev/nvme0n1", "sfdisk-windows-full.json");
    let disks = disks(&place.files(), &mut fake, Firmware::Uefi);
    let disk = find(&disks, "/dev/nvme0n1");
    assert!(disk.usable && disk.free.is_empty());
    assert_eq!(disk.parts[2].fs, "BitLocker");
}

#[test]
fn an_mbr_disk_and_a_dvd() {
    let mounts = "30 25 11:0 / /run/initramfs/live ro - iso9660 /dev/sr0 ro\n\
        25 1 0:29 / / rw - overlay LiveOS_rootfs rw\n";
    let (place, mut fake) = computer("lsblk-mbr.json", mounts);
    table(&mut fake, "/dev/sda", "sfdisk-mbr.json");
    let disks = disks(&place.files(), &mut fake, Firmware::Uefi);
    assert_eq!(disks.len(), 1, "a DVD drive is no disk");
    assert!(disks[0].usable && disks[0].free.is_empty());
    assert_eq!(disks[0].model, "WDC WD5000LPVX-22V0TT0");
    assert_eq!(disks[0].table, "dos");
    let systems: Vec<&str> = disks[0].parts.iter().map(|p| p.os.as_str()).collect();
    assert_eq!(systems, ["", "Windows"]);
}

#[test]
fn an_emmc_chip_and_its_neighbours() {
    let (place, mut fake) = computer("lsblk-emmc.json", STICK);
    for (disk, kind, name) in [("mmcblk0", "MMC", "DF4064"), ("mmcblk1", "SD", "SD32G")] {
        place.put(&format!("/sys/block/{disk}/device/type"), &format!("{kind}\n"));
        place.put(&format!("/sys/block/{disk}/device/name"), &format!("{name}\n"));
    }
    let mounted = place.files();
    fake.on(
        "mount --types ext4 --options ro,noload,nosuid,nodev,noexec /dev/mmcblk0p2 ",
        move |_| {
            let dir = "/run/hale/install/look/usr/lib";
            mounted.make_dir(dir, 0o755).unwrap();
            let release = b"NAME=\"Ubuntu\"\nPRETTY_NAME=\"Ubuntu 24.04.1 LTS\"\n";
            mounted.write(&format!("{dir}/os-release"), release, 0o644).unwrap();
            Reply::Text(String::new())
        },
    );
    let disks = disks(&place.files(), &mut fake, Firmware::Uefi);
    let paths: Vec<&str> = disks.iter().map(|d| d.path.as_str()).collect();
    // Without the boot areas of the chip and the empty card reader; removable ones last.
    assert_eq!(paths, ["/dev/mmcblk0", "/dev/mmcblk1", "/dev/sda"]);
    assert_eq!(disks[0].model, "eMMC DF4064");
    assert_eq!(disks[0].parts[1].os, "Ubuntu 24.04.1 LTS");
    // A card that a file manager opened may still be chosen.
    assert!(disks[1].usable && disks[1].removable);
    assert_eq!(disks[1].model, "SD SD32G");
}

#[test]
fn disks_that_cannot_be_used_say_why() {
    let (place, mut fake) = computer("lsblk-busy.json", STICK);
    let disks = disks(&place.files(), &mut fake, Firmware::Uefi);
    let why = |path: &str| find(&disks, path).why_not.clone();
    assert_eq!(why("/dev/sdb"), Some(say::disk_busy()), "part of a RAID");
    assert_eq!(why("/dev/sdc"), Some(say::disk_too_small(16_013_942_784, MIN_SPACE)));
    assert_eq!(why("/dev/sdd"), Some(say::disk_read_only()));
    assert_eq!(why("/dev/sde"), Some(say::disk_busy()), "holds an active volume group");
    assert_eq!(why("/dev/sdf"), None);
    assert_eq!(find(&disks, "/dev/sdf").sector, 4096);
    for disk in &disks {
        assert_eq!(disk.usable, disk.why_not.is_none());
    }
}

#[test]
fn an_old_computer_cannot_start_from_large_sectors() {
    let (place, mut fake) = computer("lsblk-busy.json", STICK);
    let disks = disks(&place.files(), &mut fake, Firmware::Bios);
    assert_eq!(find(&disks, "/dev/sdf").why_not, Some(say::disk_needs_uefi()));
}

#[test]
fn only_what_may_be_let_go_is_loose() {
    let mounted = |point: &str| Block {
        kind: Some("disk".into()),
        mountpoints: vec![Some(point.into())],
        ..Block::default()
    };
    for (point, found) in [
        ("[SWAP]", Use::Loose),
        ("/run/media/live/PHOTOS", Use::Loose),
        ("/mnt", Use::Loose),
        ("/run/hale/install/target/boot", Use::Loose),
        ("/", Use::Busy),
        ("/home", Use::Busy),
        ("/mnta", Use::Busy),
        ("/run/initramfs/live", Use::Busy),
    ] {
        assert_eq!(uses(&mounted(point)), found, "{point}");
    }
}

#[test]
fn a_link_to_the_live_system_is_not_followed() {
    let (place, mut fake) = computer("lsblk-emmc.json", STICK);
    place.put("/etc/os-release", "PRETTY_NAME=\"Live\"\n");
    let mounted = place.files();
    fake.on("mount --types ext4", move |_| {
        mounted.make_dir("/run/hale/install/look/etc", 0o755).unwrap();
        let live = mounted.at("/etc/os-release");
        let _ = mounted.link(&live, "/run/hale/install/look/etc/os-release");
        Reply::Text(String::new())
    });
    let disks = disks(&place.files(), &mut fake, Firmware::Uefi);
    assert_eq!(disks[0].parts[1].os, "");
}

/// Without this the probe would wait for the other end of the pipe for ever.
#[test]
fn a_pipe_instead_of_a_file_is_not_read() {
    let (tell, told) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let (place, mut fake) = computer("lsblk-emmc.json", STICK);
        let mounted = place.files();
        fake.on("mount --types ext4", move |_| {
            mounted.make_dir("/run/hale/install/look/etc", 0o755).unwrap();
            let (pipe, all) = (rustix::fs::FileType::Fifo, rustix::fs::Mode::RWXU);
            let place = mounted.at("/run/hale/install/look/etc/os-release");
            rustix::fs::mknodat(rustix::fs::CWD, place, pipe, all, 0).unwrap();
            Reply::Text(String::new())
        });
        let disks = disks(&place.files(), &mut fake, Firmware::Uefi);
        tell.send(disks[0].parts[1].os.clone()).unwrap();
    });
    assert_eq!(told.recv_timeout(std::time::Duration::from_secs(20)), Ok(String::new()));
}

/// One disk without partitions, as `lsblk` describes it.
fn bare(fs: Option<&str>, label: Option<&str>) -> (Place, Fake) {
    let answer = serde_json::json!({"blockdevices": [{
        "name": "sdb", "kname": "sdb", "path": "/dev/sdb", "type": "disk", "size": 4_000_787_030_016_u64,
        "model": "WDC\u{202e} WD40EFRX\n", "serial": "WD-1", "fstype": fs, "label": label, "tran": "sata",
        "rm": false, "hotplug": false, "ro": false, "log-sec": 512, "mountpoints": [null]}]});
    let mut fake = Fake::default();
    fake.on("lsblk", move |_| Reply::Text(answer.to_string()));
    let place = Place::new();
    place.put("/proc/self/mountinfo", STICK);
    place.put("/sys/block/sdb/diskseq", "3\n");
    (place, fake)
}

#[test]
fn data_without_partitions_is_no_empty_disk() {
    let (place, mut fake) = bare(None, None);
    assert!(disks(&place.files(), &mut fake, Firmware::Uefi)[0].parts.is_empty());
    for (fs, label) in [
        ("ext4", "Aile fotoğrafları"),
        ("linux_raid_member", "nas:0"),
        ("LVM2_member", ""),
        ("crypto_LUKS", ""),
        ("ntfs", "Yedek"),
    ] {
        let (place, mut fake) = bare(Some(fs), Some(label).filter(|l| !l.is_empty()));
        let disks = disks(&place.files(), &mut fake, Firmware::Uefi);
        let json = serde_json::to_value(&disks[0]).unwrap();
        assert_eq!(
            json["parts"],
            serde_json::json!([{"path": "/dev/sdb", "size": 4_000_787_030_016_u64, "fs": fs,
                                "label": label, "os": ""}])
        );
        assert_eq!(json["usable"], true);
    }
}

#[test]
fn words_from_a_disk_cannot_disturb_a_screen() {
    let label = format!("Bo\u{202e}elah\u{1b}[31m\n{}", "A".repeat(400));
    let (place, mut fake) = bare(Some("ext4"), Some(&label));
    let mounted = place.files();
    fake.on("mount --types ext4", move |_| {
        mounted.make_dir("/run/hale/install/look/etc", 0o755).unwrap();
        let text = "PRETTY_NAME=\"Debian \u{202e}GNU/Linux 13 (trixie)\"\n";
        mounted.write("/run/hale/install/look/etc/os-release", text.as_bytes(), 0o644).unwrap();
        Reply::Text(String::new())
    });
    let disks = disks(&place.files(), &mut fake, Firmware::Uefi);
    assert_eq!(disks[0].model, "WDC WD40EFRX");
    let part = &disks[0].parts[0];
    assert_eq!(part.label.chars().count(), 64);
    assert!(part.label.starts_with("Boelah[31m AAA"), "{}", part.label);
    assert_eq!(part.os, "Debian GNU/Linux 13");
}

#[test]
fn nobody_looks_at_the_disks_during_an_installation() {
    let (place, mut fake) = bare(None, None);
    let (files, seen) = (place.files(), fake.seen.clone());
    let installation = lock::to_install(&files).unwrap();
    assert!(Machine::look(&files, &mut fake).disks.is_empty());
    assert_eq!(*seen.borrow(), [""; 0]);
    assert!(!files.exists("/run/hale/disks.json"));
    drop(installation);
    let machine = Machine::look(&files, &mut fake);
    assert!(!machine.disks[0].shown, "it was not shown before this look");
    assert!(Machine::look_at_disks(&files, &mut fake).disks[0].shown);
}

#[test]
fn the_computer_itself() {
    let (place, mut fake) = computer("lsblk-nvme.json", STICK);
    place.put("/proc/meminfo", "MemTotal:        8028160 kB\nMemFree: 1 kB\n");
    place.put(
        "/proc/cpuinfo",
        "processor\t: 0\nmodel name\t: 11th Gen Intel(R) Core(TM) i5-1135G7 @ 2.40GHz\n",
    );
    place.put("/sys/firmware/efi/fw_platform_size", "64\n");
    let variable = "/sys/firmware/efi/efivars/SecureBoot-8be4df61-93ca-11d2-aa0d-00e098032b8c";
    place.put(variable, "\u{6}\0\0\0\u{1}");
    place.put("/usr/share/hwdata/pci.ids", "10de  NVIDIA Corporation\n\t25a2  GA107M [GeForce RTX 3050 Mobile]\n\
        8086  Intel Corporation\n\t9a49  TigerLake-LP GT2 [Iris Xe Graphics]\n\t\t1043 1e8e  Zenbook\nC 03  Display\n");
    for (slot, class, vendor, device) in [
        ("0000:00:02.0", "0x030000", "0x8086", "0x9a49"),
        ("0000:01:00.0", "0x030200", "0x10de", "0x25a2"),
        ("0000:02:00.0", "0x010802", "0x144d", "0xa80a"),
    ] {
        for (name, value) in [("class", class), ("vendor", vendor), ("device", device)] {
            place.put(&format!("/sys/bus/pci/devices/{slot}/{name}"), value);
        }
    }
    place.put("/sys/class/power_supply/BAT0/type", "Battery\n");
    place.put("/sys/class/net/wlp1s0/phy80211/name", "phy0");
    place.put("/sys/class/net/wlp1s0/device/x", "");
    place.put("/sys/class/net/enp2s0/type", "1\n");
    place.put("/sys/class/net/enp2s0/carrier", "1\n");
    place.put("/sys/class/net/enp2s0/device/x", "");
    place.put(
        "/proc/net/route",
        "Iface\tDestination\tGateway\tFlags\nenp2s0\t00000000\t0101A8C0\t0003\n",
    );
    fake.on("curl", |_| Reply::Text(String::new()));
    let machine = Machine::look(&place.files(), &mut fake);
    let json = serde_json::to_value(&machine).unwrap();
    assert_eq!(json["firmware"], "uefi");
    assert_eq!(json["secure_boot"], true);
    assert_eq!(json["memory_mb"], 7840);
    assert_eq!(json["cpu"], "11th Gen Intel Core i5-1135G7");
    assert_eq!(
        json["gpus"],
        serde_json::json!([{"vendor": "Intel", "name": "Iris Xe Graphics"},
                           {"vendor": "NVIDIA", "name": "GeForce RTX 3050 Mobile"}])
    );
    assert_eq!(json["battery"], true);
    assert_eq!(json["network"], serde_json::json!({"online": true, "wired": true, "wifi": true}));
    let disk = json["disks"][0].as_object().unwrap();
    let fields: Vec<&String> = disk.keys().collect();
    assert_eq!(
        fields,
        [
            "free",
            "mark",
            "model",
            "parts",
            "path",
            "removable",
            "serial",
            "size",
            "usable",
            "why_not"
        ]
    );
}

#[test]
fn without_a_route_nobody_is_asked() {
    let (place, mut fake) = computer("lsblk-nvme.json", STICK);
    let seen = fake.seen.clone();
    let machine = Machine::look(&place.files(), &mut fake);
    assert_eq!(machine.network, Network::default());
    assert!(!seen.borrow().iter().any(|c| c.starts_with("curl")));
    assert_eq!(machine.firmware, Firmware::Bios);
}

#[test]
fn an_answer_that_makes_no_sense_offers_nothing() {
    let place = Place::new();
    for answer in ["", "{}", "[]", "lsblk: failed"] {
        let mut fake = Fake::default();
        fake.on("lsblk", move |_| Reply::Text(answer.into()));
        assert!(disks(&place.files(), &mut fake, Firmware::Uefi).is_empty());
    }
}
