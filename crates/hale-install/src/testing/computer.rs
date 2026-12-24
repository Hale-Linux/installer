//! A computer that exists only in memory: disks with partitions and files, mounts, one encrypted
//! partition, and a registry. It understands the commands of the installation, so a test can stop
//! it anywhere and look at what is left.

use std::collections::BTreeMap;

use serde_json::{Value, json};

use super::parts::{Disk, Part, Trap};
use super::{Answers, MANIFEST, Place, Reply, bare, play};
use crate::boot::ESP;
use crate::cancel::Cancel;
use crate::configure::{DEPLOYMENTS, READER};
use crate::files::Files;
use crate::layout::{TYPE_ESP, node, number};
use crate::runner::{Answer, Cmd, Event, Flow, Input, RunError, Runner};
use crate::storage::{MAPPING, TARGET};

pub struct Computer {
    pub place: Place,
    pub disks: Vec<Disk>,
    pub trap: Option<Trap>,
    /// All commands that change something.
    pub done: Vec<String>,
    pub secrets_seen: Vec<String>,
    pub cancel: Cancel,
    /// Mount points and their devices, in order.
    pub mounts: Vec<(String, String)>,
    /// Asked before the computer answers itself.
    pub rule: Answers,
    pub esp_room: u64,
    /// The system installation leaves a second mount of the new disk behind.
    pub leaves_a_mount: bool,
}

/// Where that is.
pub const STRAY: &str = "/run/bootc/storage";

impl Computer {
    /// A UEFI computer with an empty NVMe disk of 512 GB.
    pub fn new() -> Self {
        let place = Place::new();
        for program in
            "lsblk sfdisk wipefs udevadm mkfs.vfat mkfs.ext4 mkfs.btrfs btrfs mount umount \
            unshare fstrim sync blockdev df sleep curl skopeo ostree bootc bootupctl cryptsetup \
            efibootmgr flatpak"
                .split_whitespace()
        {
            place.put(&format!("/usr/bin/{program}"), "");
        }
        place.put("/usr/lib/ostree/prepare-root.conf", "[composefs]\nenabled = yes\n");
        place.put("/etc/selinux/config", "SELINUX=enforcing\nSELINUXTYPE=targeted\n");
        place.put("/etc/selinux/targeted/policy/policy.35", "");
        place.put("/sys/firmware/efi/fw_platform_size", "64\n");
        place.put("/sys/block/nvme0n1/diskseq", "9\n");
        place.put("/proc/meminfo", "MemTotal:       16314552 kB\n");
        let mut computer = Self {
            place,
            disks: vec![Disk {
                path: "/dev/nvme0n1".into(),
                serial: "S1".into(),
                bytes: 512_110_190_592,
                sector: 512,
                label: String::new(),
                table: String::new(),
                parts: Vec::new(),
            }],
            trap: None,
            done: Vec::new(),
            secrets_seen: Vec::new(),
            cancel: Cancel::default(),
            mounts: Vec::new(),
            rule: Box::new(|_| None),
            esp_room: 60 << 20,
            leaves_a_mount: false,
        };
        computer.write_mounts();
        computer
    }

    /// The same with Windows on the first half of the disk and its recovery at the end.
    pub fn with_windows() -> Self {
        let mut computer = Self::new();
        let part = |number, start, size, kind: &str, fs: &str| Part {
            number,
            start,
            size,
            kind: kind.into(),
            uuid: format!("AAAAAAAA-0000-4000-8000-00000000000{number}"),
            fs: fs.into(),
            fs_uuid: format!("ABCD-000{number}"),
        };
        let disk = &mut computer.disks[0];
        (disk.label, disk.table) = ("gpt".into(), "T1".into());
        disk.parts = vec![
            part(1, 2048, 204_800, TYPE_ESP, "vfat"),
            part(2, 206_848, 32_768, "E3C9E316-0B5C-4DB8-817D-F92DF00215AE", ""),
            part(3, 239_616, 524_288_000, "EBD0A0A2-B9E5-4433-87C0-68B6B72699C7", "ntfs"),
            part(4, 998_557_696, 1_656_832, "DE94BBA4-06D1-4D40-A16A-BFD50179D6AC", "ntfs"),
        ];
        for number in 1..=4 {
            computer.place.put(&node("/dev/nvme0n1", number), "");
        }
        computer.put("nvme0n1p1", "EFI/Microsoft/Boot/bootmgfw.efi", "windows");
        computer.put("nvme0n1p1", "EFI/BOOT/BOOTX64.EFI", "windows");
        computer.put("nvme0n1p3", "Windows/System32/ntoskrnl.exe", "windows");
        computer
    }

    /// A file on a file system of this computer.
    pub fn put(&self, device: &str, path: &str, content: &str) {
        self.place.put(&format!("/fake/{device}/{path}"), content);
    }

    /// All files on a device with their content, for comparing.
    pub fn files_on(&self, device: &str) -> BTreeMap<String, String> {
        let mut found = BTreeMap::new();
        let mut todo = vec![String::new()];
        let files = self.place.files();
        while let Some(dir) = todo.pop() {
            for name in files.list(&format!("/fake/{device}/{dir}")) {
                let path = format!("{dir}{name}");
                let real = format!("/fake/{device}/{path}");
                let link = files.at(&real).is_symlink();
                if !link && files.at(&real).is_dir() {
                    todo.push(format!("{path}/"));
                } else {
                    found.insert(path, files.read(&real).unwrap_or_default());
                }
            }
        }
        found
    }

    fn disk(&mut self, path: &str) -> &mut Disk {
        let disk = self.disks.iter_mut().find(|d| d.path == path);
        disk.unwrap_or_else(|| panic!("no disk {path}"))
    }

    fn files(&self) -> Files {
        self.place.files()
    }

    fn write_mounts(&mut self) {
        let mut text = String::from("22 1 0:20 / / rw - overlay LiveOS_rootfs rw\n");
        for (i, (point, device)) in self.mounts.iter().enumerate() {
            text.push_str(&format!("{} 22 259:9 / {point} rw - any {device} rw\n", 30 + i));
        }
        self.place.put("/proc/self/mountinfo", &text);
    }

    pub fn mount(&mut self, device: &str, point: &str) {
        let files = self.files();
        files.make_dir(point, 0o755).unwrap();
        let name = device.rsplit('/').next().unwrap();
        files.make_dir(&format!("/fake/{name}"), 0o755).unwrap();
        let _ = std::fs::remove_dir(files.at(point));
        files.link(&files.at(&format!("/fake/{name}")), point).unwrap();
        self.mounts.push((point.into(), device.into()));
        self.write_mounts();
    }

    /// With everything below, as `umount --recursive` does.
    fn umount(&mut self, point: &str) -> bool {
        let below = format!("{point}/");
        let known = self.mounts.len();
        for (mounted, _) in self.mounts.clone().iter().rev() {
            if mounted == point || mounted.starts_with(&below) {
                let files = self.files();
                files.remove(mounted).unwrap();
                files.make_dir(mounted, 0o755).unwrap();
                let last = self.mounts.iter().rposition(|(p, _)| p == mounted).unwrap();
                self.mounts.remove(last);
            }
        }
        self.write_mounts();
        self.mounts.len() < known
    }

    fn table(&mut self, path: &str) -> Reply {
        let disk = self.disk(path);
        if disk.label.is_empty() {
            return Reply::Fail(format!(
                "sfdisk: {path}: does not contain a recognized partition table"
            ));
        }
        let parts: Vec<Value> = disk
            .parts
            .iter()
            .map(|p| {
                json!({"node": node(path, p.number), "start": p.start, "size": p.size,
                       "type": p.kind, "uuid": p.uuid})
            })
            .collect();
        let last = disk.bytes / disk.sector - 34;
        Reply::Text(
            json!({"partitiontable": {"label": disk.label, "id": "X", "device": path,
                "unit": "sectors", "firstlba": 1_048_576 / disk.sector, "lastlba": last,
                "sectorsize": disk.sector, "partitions": parts}})
            .to_string(),
        )
    }

    fn blocks(&self) -> Reply {
        let mounted = |path: &str| {
            let points = self.mounts.iter().filter(|(_, device)| device == path);
            points.map(|(point, _)| point.as_str()).collect::<Vec<_>>()
        };
        let text = |s: &str| if s.is_empty() { Value::Null } else { json!(s) };
        let open = self.files().exists(&format!("/dev/mapper/{MAPPING}"));
        let disks: Vec<Value> = self
            .disks
            .iter()
            .map(|d| {
                let parts: Vec<Value> = d
                    .parts
                    .iter()
                    .map(|p| {
                        let path = node(&d.path, p.number);
                        let mut part = json!({"name": &path[5..], "kname": &path[5..], "path": path,
                            "type": "part", "size": p.size * d.sector, "fstype": text(&p.fs),
                            "uuid": text(&p.fs_uuid), "parttype": p.kind.to_lowercase(),
                            "partuuid": p.uuid.to_lowercase(), "partn": p.number, "pttype": d.label,
                            "log-sec": d.sector, "mountpoints": mounted(&path)});
                        if p.fs == "crypto_LUKS" && open {
                            let path = format!("/dev/mapper/{MAPPING}");
                            part["children"] = json!([{"name": MAPPING, "kname": "dm-0",
                                "path": path, "type": "crypt", "mountpoints": mounted(&path)}]);
                        }
                        part
                    })
                    .collect();
                json!({"name": &d.path[5..], "kname": &d.path[5..], "path": d.path, "type": "disk",
                    "size": d.bytes, "model": "Model X", "serial": text(&d.serial), "tran": "nvme", "rm": d.path.starts_with("/dev/sd"),
                    "hotplug": false, "ro": false, "pttype": text(&d.label), "ptuuid": text(&d.table), "log-sec": d.sector,
                    "mountpoints": [], "children": parts})
            })
            .collect();
        Reply::Text(json!({"blockdevices": disks}).to_string())
    }

    fn partition(&mut self, cmd: &Cmd) {
        let Some(Input::Script(script)) = &cmd.input else {
            panic!("sfdisk without a script");
        };
        let files = self.files();
        let path = cmd.args.last().unwrap().clone();
        let append = cmd.args.iter().any(|a| a == "--append");
        let disk = self.disk(&path);
        assert_eq!(append, !script.starts_with("label: gpt\n"));
        if !append {
            for part in disk.parts.drain(..) {
                files.remove(&node(&path, part.number)).unwrap();
            }
            (disk.label, disk.table) = ("gpt".into(), "T2".into());
        }
        for line in script.lines().filter(|l| !l.starts_with("label:")) {
            let field = |name: &str| {
                let value = line.split(", ").find_map(|f| f.strip_prefix(&format!("{name}=")));
                value.unwrap_or_else(|| panic!("{line}")).to_owned()
            };
            let number = disk.parts.iter().map(|p| p.number).max().unwrap_or(0) + 1;
            disk.parts.push(Part {
                number,
                start: field("start").parse().unwrap(),
                size: field("size").parse().unwrap(),
                kind: field("type"),
                uuid: field("uuid"),
                fs: String::new(),
                fs_uuid: String::new(),
            });
            files.make_dir("/dev", 0o755).unwrap();
            files.write(&node(&path, number), b"", 0o600).unwrap();
        }
    }

    /// Deletes partitions; the program itself refuses numbers that are not there.
    fn delete(&mut self, cmd: &Cmd) {
        let files = self.files();
        let at = cmd.args.iter().position(|a| a == "--delete").unwrap();
        let path = cmd.args[at + 1].clone();
        for number in &cmd.args[at + 2..] {
            let number: u32 = number.parse().unwrap();
            let disk = self.disk(&path);
            let found = disk.parts.iter().position(|p| p.number == number).unwrap();
            disk.parts.remove(found);
            files.remove(&node(&path, number)).unwrap();
        }
    }

    fn format(&mut self, device: &str, fs: &str, uuid: &str) {
        for disk in &mut self.disks {
            let path = disk.path.clone();
            if let Some(n) = number(&path, device)
                && let Some(part) = disk.parts.iter_mut().find(|p| p.number == n)
            {
                part.fs = fs.into();
                part.fs_uuid = uuid.into();
            }
        }
        let name = device.rsplit('/').next().unwrap();
        let _ = self.files().remove_tree(&format!("/fake/{name}"));
    }

    fn boot_files(&self, esp: &str) {
        for file in [
            "BOOT/BOOTX64.EFI",
            "BOOT/fbx64.efi",
            "fedora/shimx64.efi",
            "fedora/grubx64.efi",
            "fedora/grub.cfg",
        ] {
            let name = esp.rsplit('/').next().unwrap();
            self.put(name, &format!("EFI/{file}"), "hale");
        }
    }

    /// What `bootc install` leaves behind.
    fn system(&mut self, cmd: &Cmd) -> Reply {
        let deployment = format!("{DEPLOYMENTS}/{}.0", "ab".repeat(32));
        for dir in ["etc", "var"] {
            self.files().make_dir(&format!("{deployment}/{dir}"), 0o755).unwrap();
        }
        self.place.put(&format!("{deployment}/etc/fstab"), "UUID=x /boot ext4 ro 0 2\n");
        self.place.put(&format!("{deployment}{READER}"), "");
        self.files().make_dir(&format!("{TARGET}/ostree/deploy/default/var/home"), 0o755).unwrap();
        let args: Vec<&str> = cmd.args.iter().map(String::as_str).collect();
        // The second time it empties the EFI partition, whosever it is, once it has a place there.
        if args.contains(&"alongside") && self.files().exists(&format!("{TARGET}/boot/efi")) {
            let _ = self.files().remove_tree("/fake/nvme0n1p1/EFI");
        }
        let after =
            |name: &'static str| args.windows(2).filter(move |w| w[0] == name).map(|w| w[1]);
        let root = after("--root-mount-spec").next().unwrap();
        let kargs: Vec<&str> = after("--karg").collect();
        let entry = format!("title Hale\noptions root={root} rw {} boot=x\n", kargs.join(" "));
        self.place.put(&format!("{TARGET}/boot/loader.1/entries/ostree-1.conf"), &entry);
        self.place.put(&format!("{TARGET}/boot/loader/entries/ostree-1.conf"), &entry);
        if args.contains(&"--generic-image") {
            self.place.put(&format!("{TARGET}/boot/grub2/grub.cfg"), "blscfg");
            let esp = node(&self.disks[0].path, 2);
            self.boot_files(&esp);
        }
        Reply::Lines(vec![
            "layers already present: 0; layers needed: 2 (2.4\u{a0}GB)".into(),
            "Fetched layers: 2.24 GiB in 60 seconds".into(),
            "Installing bootloader via bootupd".into(),
            "Installation complete!".into(),
        ])
    }

    fn act(&mut self, cmd: &Cmd) -> Option<Reply> {
        let args: Vec<&str> = cmd.args.iter().map(String::as_str).collect();
        let last = args.last().copied().unwrap_or_default();
        let after = |name: &str| args.iter().position(|a| *a == name).map(|i| args[i + 1]);
        match cmd.program.as_str() {
            "sfdisk" if args.contains(&"--delete") => self.delete(cmd),
            "sfdisk" if args.contains(&"--activate") => {}
            "sfdisk" => self.partition(cmd),
            "wipefs" => self.format(last, "", ""),
            "mkfs.vfat" => {
                let serial = after("-i").unwrap();
                let id = format!("{}-{}", &serial[..4], &serial[4..]);
                self.format(last, "vfat", &id);
            }
            "mkfs.ext4" => self.format(last, "ext4", after("-U").unwrap()),
            "mkfs.btrfs" => self.format(last, "btrfs", after("--uuid").unwrap()),
            "cryptsetup" => match args[0] {
                "luksFormat" => self.format(last, "crypto_LUKS", after("--uuid").unwrap()),
                "open" => self.place.put(&format!("/dev/mapper/{last}"), ""),
                _ => {
                    let path = format!("/dev/mapper/{last}");
                    if self.mounts.iter().any(|(_, device)| *device == path) {
                        return Some(Reply::Fail(format!("Device {last} is still in use.")));
                    }
                    if self.files().remove(&path).is_err() {
                        return Some(Reply::Fail(format!("Device {last} is not active.")));
                    }
                }
            },
            "mount" => self.mount(args[args.len() - 2], last),
            "umount" => {
                let place = args.iter().find(|a| !a.starts_with('-')).unwrap();
                if !self.umount(place) {
                    return Some(Reply::Fail(format!("umount: {place}: not mounted.")));
                }
            }
            "btrfs" => self.files().make_dir(last, 0o755).unwrap(),
            "rmdir" => std::fs::remove_dir(self.files().at(last)).unwrap(),
            "bootc" => panic!("bootc needs a namespace of its own"),
            "unshare" if is_bootc(cmd) => return Some(self.system(cmd)),
            // Only what the menu starts stays.
            "ostree" if args.starts_with(&["admin", "cleanup"]) => {
                let (files, stays) = (self.files(), format!("{}.0", "ab".repeat(32)));
                for name in files.list(DEPLOYMENTS).iter().filter(|name| **name != stays) {
                    files.remove_tree(&format!("{DEPLOYMENTS}/{name}")).unwrap();
                }
            }
            "unshare" if args.contains(&"bootupctl") => {
                let esp = args[args.iter().position(|a| *a == "--").unwrap() - 1];
                self.files().make_dir(&format!("{TARGET}/boot/efi"), 0o755).unwrap();
                self.place.put(&format!("{TARGET}/boot/grub2/grub.cfg"), "blscfg");
                self.boot_files(esp);
            }
            _ => {}
        }
        None
    }

    fn look(&mut self, cmd: &Cmd) -> Option<Reply> {
        let last = cmd.args.last().map_or("", String::as_str).to_owned();
        match cmd.program.as_str() {
            "lsblk" => Some(self.blocks()),
            "sfdisk" => Some(self.table(&last)),
            "skopeo" => Some(Reply::Text(MANIFEST.into())),
            // The rule for signatures has nothing against the image.
            "ostree" => Some(Reply::Text(String::new())),
            "df" => Some(Reply::Text(format!("    Avail\n{}\n", self.esp_room))),
            "mount" => {
                let device = &cmd.args[cmd.args.len() - 2];
                self.mount(device, &last);
                Some(Reply::Text(String::new()))
            }
            "umount" => {
                self.umount(&last);
                Some(Reply::Text(String::new()))
            }
            "efibootmgr" => Some(Reply::Text("BootCurrent: 0000\n".into())),
            "curl" => Some(Reply::Text(String::new())),
            _ => None,
        }
    }

    /// Nothing may be left mounted or open.
    pub fn assert_closed(&self) {
        assert_eq!(self.mounts, [], "still mounted");
        assert!(!self.files().exists(&format!("/dev/mapper/{MAPPING}")), "still open");
        assert!(!self.files().at(ESP).is_symlink());
    }
}

/// Is this the installation of the system?
pub fn is_bootc(cmd: &Cmd) -> bool {
    cmd.args.iter().any(|arg| arg == "bootc")
}

impl Runner for Computer {
    fn run(
        &mut self,
        cmd: &Cmd,
        watch: &mut dyn FnMut(Event<'_>) -> Flow,
    ) -> Result<Answer, RunError> {
        if cmd.long && self.cancel.is_set() {
            return Err(RunError::Cancelled);
        }
        if let Some(Input::Secret(secret)) = &cmd.input {
            self.secrets_seen.push(secret.reveal().to_owned());
        }
        let own = (self.rule)(cmd);
        if own.is_some() || !cmd.changes {
            let reply = own.or_else(|| self.look(cmd));
            if cmd.changes {
                self.done.push(bare(cmd));
            }
            return play(cmd, reply, watch);
        }
        let count = self.done.len();
        self.done.push(bare(cmd));
        if is_bootc(cmd) && self.leaves_a_mount {
            let root = self.mounts.iter().find(|(point, _)| point == TARGET).unwrap();
            self.mount(&root.1.clone(), STRAY);
        }
        match self.trap {
            Some(Trap::Fail(at)) if at == count => {
                return play(cmd, Some(Reply::Fail("it broke".into())), watch);
            }
            Some(Trap::Cancel(at)) if at == count => {
                self.cancel.set();
                if cmd.long {
                    return Err(RunError::Cancelled);
                }
            }
            _ => {}
        }
        let reply = self.act(cmd);
        play(cmd, reply, watch)
    }
}
