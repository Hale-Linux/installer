use std::os::unix::fs::PermissionsExt;

use serde_json::{Value, json};

use super::*;
use crate::out::Memory;
use crate::testing::{Computer, engine};

pub(super) const PASSWORD: &str = "gizli parola 1";
pub(super) const PASSPHRASE: &str = "disk parolasi 2";
pub(super) const KEY: &str = "sk-gizli-3";

/// A complete plan; `change` makes it special.
pub(super) fn plan(change: impl FnOnce(&mut Value)) -> Plan {
    let mut plan = json!({
        "version": 1, "language": "tr", "locale": "tr_TR.UTF-8", "timezone": "Europe/Istanbul",
        "keyboard": {"layout": "tr", "variant": ""},
        "disk": {"mode": "erase", "path": "/dev/nvme0n1", "start": 0, "size": 0,
                 "encrypt": false, "passphrase": ""},
        "user": {"name": "deniz", "full_name": "Deniz Işık", "password": PASSWORD, "autologin": false},
        "hostname": "hale", "apps": ["org.mozilla.firefox"],
        "memo": {"mode": "key", "provider": "x", "api_key": KEY, "model": ""},
        "image": {"source": "docker://ghcr.io/hale-linux/hale:45",
                  "target": "ghcr.io/hale-linux/hale:45", "insecure": false}
    });
    change(&mut plan);
    Plan::read(plan.to_string().as_bytes()).unwrap()
}

pub(super) fn erase() -> Plan {
    plan(|_| {})
}

pub(super) fn encrypted() -> Plan {
    plan(|p| {
        p["disk"]["encrypt"] = true.into();
        p["disk"]["passphrase"] = PASSPHRASE.into();
    })
}

pub(super) fn alongside() -> Plan {
    plan(|p| {
        p["disk"] = json!({"mode": "alongside", "path": "/dev/nvme0n1",
            "start": 524_527_616_u64 * 512, "size": 0, "encrypt": true, "passphrase": PASSPHRASE});
    })
}

pub(super) fn go(computer: &mut Computer, plan: &Plan) -> (End, Vec<Value>, Memory) {
    let disks = look(computer);
    install(computer, &chosen(plan, &disks))
}

/// The screens show the disks before anybody can choose one.
pub(super) fn look(computer: &mut Computer) -> Vec<Disk> {
    Machine::look(&computer.place.files(), computer).disks
}

/// The plan of somebody who chose its disk among these.
pub(super) fn chosen(plan: &Plan, disks: &[Disk]) -> Plan {
    let mut plan = plan.clone();
    if let Some(disk) = disks.iter().find(|d| d.path == plan.disk.path) {
        plan.disk.mark = disk.mark.clone();
    }
    plan
}

pub(super) fn install(computer: &mut Computer, plan: &Plan) -> (End, Vec<Value>, Memory) {
    let place = crate::testing::Place::same(&computer.place);
    let cancel = computer.cancel.clone();
    let (mut e, lines, log) = engine(&place, computer, cancel);
    e.log.hide(plan.secrets());
    let end = run(&mut e, plan);
    let text = lines.text();
    let lines = text.lines().map(|l| serde_json::from_str(l).unwrap()).collect();
    (end, lines, log)
}

/// The commands as they were run, with a short name for this program.
pub(super) fn commands(computer: &Computer) -> Vec<String> {
    let own = std::env::current_exe().unwrap().to_string_lossy().into_owned();
    computer.done.iter().map(|c| c.replace(&own, "hale-install")).collect()
}

/// How the system is installed.
const BOOTC: &str = "unshare --mount --propagation slave bootc install";

pub(super) fn position(commands: &[String], begin: &str) -> usize {
    let found = commands.iter().position(|c| c.starts_with(begin));
    found.unwrap_or_else(|| panic!("{begin} is not in {commands:#?}"))
}

fn id(n: u32) -> String {
    format!("00000000-0000-4000-8000-{n:012}")
}

pub(super) fn firstboot(computer: &Computer) -> Value {
    let sum = "ab".repeat(32);
    let path =
        format!("/fake/nvme0n1p4/ostree/deploy/default/deploy/{sum}.0/etc/hale/firstboot.json");
    let place = computer.place.files();
    let path = if place.exists(&path) { path } else { path.replace("nvme0n1p4", "hale-root") };
    let mode = place.at(&path).metadata().unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o600);
    serde_json::from_str(&place.read(&path).unwrap()).unwrap()
}

#[test]
fn whole_disk_from_start_to_end() {
    let mut computer = Computer::new();
    let (end, lines, _) = go(&mut computer, &erase());
    assert_eq!(end, End::Done);
    let target = "/run/hale/install/target";
    let deployment = format!("{target}/ostree/deploy/default/deploy/{}.0", "ab".repeat(32));
    let digest = crate::image::digest_of(crate::testing::MANIFEST);
    let label = format!(
        "unshare --mount --propagation private hale-install in-target {deployment} - -- setfiles -F \
         /etc/selinux/targeted/contexts/files/file_contexts /boot /etc/hale /etc/fstab /var/home"
    );
    let menu = format!(
        "unshare --mount --propagation private hale-install in-target {deployment} - -- \
         /usr/libexec/hale/hale-boot-menu prepare /boot/grub2 tr_TR.UTF-8"
    );
    let flatpak = |rest: &str| format!("flatpak {rest}");
    let expected = [
        "wipefs --all --force /dev/nvme0n1".into(),
        "udevadm settle --timeout=30".into(),
        "sfdisk --lock=yes --wipe always --wipe-partitions always /dev/nvme0n1".into(),
        "udevadm settle --timeout=30".into(),
        "udevadm settle --timeout=30 --exit-if-exists=/dev/nvme0n1p1".into(),
        "udevadm settle --timeout=30 --exit-if-exists=/dev/nvme0n1p2".into(),
        "udevadm settle --timeout=30 --exit-if-exists=/dev/nvme0n1p3".into(),
        "udevadm settle --timeout=30 --exit-if-exists=/dev/nvme0n1p4".into(),
        "mkfs.vfat -F 32 -n HALE-EFI -i 00000000 /dev/nvme0n1p2".into(),
        format!("mkfs.ext4 -q -F -L hale-boot -U {} /dev/nvme0n1p3", id(6)),
        format!("mkfs.btrfs --quiet --force --label hale --uuid {} /dev/nvme0n1p4", id(7)),
        format!("mount --types btrfs --options compress=zstd:1,noatime /dev/nvme0n1p4 {target}"),
        format!("mount --types ext4 /dev/nvme0n1p3 {target}/boot"),
        format!(
            "{BOOTC} to-filesystem --source-imgref docker://ghcr.io/hale-linux/hale@{digest} \
             --target-imgref ghcr.io/hale-linux/hale:45 --root-mount-spec UUID={} \
             --boot-mount-spec UUID={} --karg rootflags=compress=zstd:1,noatime --karg quiet \
             --karg splash --karg rd.locale.LANG=tr_TR.UTF-8 --generic-image --skip-finalize {target}",
            id(7),
            id(6)
        ),
        "mount --types vfat --options ro,umask=0077 /dev/nvme0n1p2 /run/hale/install/esp".into(),
        "umount /run/hale/install/esp".into(),
        format!("rmdir {target}/ostree/deploy/default/var/home"),
        format!("btrfs subvolume create {target}/ostree/deploy/default/var/home"),
        format!("chmod 0755 {target}/ostree/deploy/default/var/home"),
        r"efibootmgr --create --disk /dev/nvme0n1 --part 2 --label Hale --loader '\EFI\fedora\shimx64.efi'".into(),
        menu,
        label.clone(),
        format!("sync --file-system {target}"),
        flatpak("remote-add --system --if-not-exists flathub /run/hale/install/flathub.flatpakrepo"),
        flatpak("config --system --set extra-languages 'tr;en'"),
        flatpak("install --system --assumeyes flathub org.mozilla.firefox"),
        label,
        format!("fstrim --quiet-unsupported {target}"),
        format!("sync --file-system {target}"),
        format!("umount --recursive {target}"),
        "blockdev --flushbufs /dev/nvme0n1".into(),
    ];
    let commands = commands(&computer);
    for (command, expected) in commands.iter().zip(&expected) {
        assert_eq!(command, expected);
    }
    assert_eq!(commands.len(), expected.len());
    computer.assert_closed();

    let steps: Vec<&str> = lines
        .iter()
        .filter(|l| l["state"] == "start")
        .map(|l| l["step"].as_str().unwrap())
        .collect();
    assert_eq!(steps, ["partition", "format", "system", "configure", "apps", "finish"]);
    assert_eq!(lines.last().unwrap()["state"], "done");
    assert_eq!(lines.last().unwrap()["overall"], 1.0);
    let overall: Vec<f64> = lines.iter().map(|l| l["overall"].as_f64().unwrap()).collect();
    assert!(overall.is_sorted(), "{overall:?}");
}

#[test]
fn settings_for_the_first_start() {
    let mut computer = Computer::new();
    go(&mut computer, &erase());
    let settings = firstboot(&computer);
    let hash = settings["user"]["password_hash"].as_str().unwrap();
    assert!(hash.starts_with("$y$"), "{hash}");
    assert_eq!(
        settings,
        json!({
            "version": 1, "language": "tr", "locale": "tr_TR.UTF-8", "timezone": "Europe/Istanbul",
            "keyboard": {"layout": "tr", "variant": ""},
            "user": {"name": "deniz", "full_name": "Deniz Işık", "password_hash": hash, "autologin": false},
            "hostname": "hale", "apps": [],
            "memo": {"mode": "key", "provider": "x", "api_key": KEY, "model": "", "service": "", "agents": []}
        })
    );
}

#[test]
fn encryption_is_set_up_and_the_kernel_knows() {
    let mut computer = Computer::new();
    let (end, ..) = go(&mut computer, &encrypted());
    assert_eq!(end, End::Done);
    let commands = commands(&computer);
    let luks = id(7);
    let format = position(&commands, "cryptsetup luksFormat");
    assert_eq!(
        commands[format],
        format!(
            "cryptsetup luksFormat --batch-mode --type luks2 --pbkdf argon2id --pbkdf-memory 524288 \
             --uuid {luks} --label hale --key-file - /dev/nvme0n1p4"
        )
    );
    assert_eq!(
        commands[format + 1],
        "cryptsetup open --type luks2 --allow-discards --persistent --key-file - /dev/nvme0n1p4 hale-root"
    );
    assert!(commands[format + 2].starts_with("mkfs.btrfs"));
    assert!(commands[format + 2].ends_with(" /dev/mapper/hale-root"));
    let bootc = &commands[position(&commands, BOOTC)];
    for arg in [
        format!("--karg rd.luks.name={luks}=hale-root "),
        format!("--karg rd.luks.options={luks}=tries=0,x-systemd.device-timeout=0 "),
        "--karg rd.vconsole.keymap=tr ".into(),
        "--karg plymouth.use-legacy-input ".into(),
    ] {
        assert!(bootc.contains(&arg), "{arg} is not in {bootc}");
    }
    let umount = position(&commands, "umount --recursive");
    assert_eq!(commands[umount + 1], "cryptsetup close hale-root");
    assert_eq!(computer.secrets_seen, [PASSPHRASE, PASSPHRASE]);
    computer.assert_closed();
}

#[test]
fn next_to_windows_with_its_efi_partition() {
    let mut computer = Computer::with_windows();
    let before = computer.disks[0].clone();
    let windows = computer.files_on("nvme0n1p3");
    let (end, ..) = go(&mut computer, &alongside());
    assert_eq!(end, End::Done);
    computer.assert_closed();

    let after = &computer.disks[0];
    assert_eq!(after.parts[..4], before.parts[..], "something of Windows was changed");
    assert_eq!(after.parts.len(), 6);
    assert_eq!(computer.files_on("nvme0n1p3"), windows);
    // The loader that starts without a list is still that of Windows.
    let esp = computer.files_on("nvme0n1p1");
    assert_eq!(esp["EFI/Microsoft/Boot/bootmgfw.efi"], "windows");
    assert_eq!(esp["EFI/BOOT/BOOTX64.EFI"], "windows");
    assert!(!esp.contains_key("EFI/BOOT/fbx64.efi"));
    assert_eq!(esp["EFI/fedora/shimx64.efi"], "hale");

    let commands = commands(&computer);
    for command in &commands {
        let touches =
            ["wipefs", "mkfs", "cryptsetup luksFormat"].iter().any(|c| command.starts_with(c));
        let theirs = (1..=4).any(|n| command.ends_with(&format!("/dev/nvme0n1p{n}")));
        assert!(!(touches && theirs), "{command}");
        assert_ne!(command, "wipefs --all --force /dev/nvme0n1");
    }
    let bootc = &commands[position(&commands, BOOTC)];
    assert!(bootc.contains(" --bootloader none "), "{bootc}");
    let loader = &commands[position(&commands, "unshare --mount --propagation private ")];
    assert!(
        loader.ends_with(
            " /dev/nvme0n1p1 -- bootupctl backend install --write-uuid --component EFI \
             --filesystem /sysroot /"
        ),
        "{loader}"
    );
    assert!(commands[position(&commands, "efibootmgr --create")].contains(" --part 1 "));

    let root = computer.files_on("hale-root");
    let fstab = root.iter().find(|(path, _)| path.ends_with("etc/fstab")).unwrap().1;
    assert!(fstab.starts_with("UUID=x /boot ext4 ro 0 2\n"), "{fstab}");
    assert!(
        fstab.ends_with("UUID=ABCD-0001 /boot/efi vfat umask=0077,shortname=winnt,nofail 0 2\n")
    );
    let menu = &computer.files_on("nvme0n1p5")["grub2/custom.cfg"];
    assert!(menu.contains("menuentry 'Windows' {"), "{menu}");
    assert!(menu.contains("--set=root ABCD-0001\n"), "{menu}");
}

#[test]
fn an_encrypted_windows_is_not_in_the_menu_and_the_person_is_told() {
    let mut computer = Computer::with_windows();
    computer.disks[0].parts[2].fs = "BitLocker".into();
    let (end, lines, _) = go(&mut computer, &alongside());
    assert_eq!(end, End::Done);
    assert!(!computer.files_on("nvme0n1p5").contains_key("grub2/custom.cfg"));
    let last = lines.last().unwrap()["text"]["tr"].as_str().unwrap();
    assert!(last.ends_with(&say::windows_locked().tr), "{last}");
}

/// The menu stays on the disk. What is only plugged in for a while does not belong there.
#[test]
fn only_disks_that_stay_are_in_the_menu() {
    for (path, esp, stays) in [("/dev/nvme1n1", "nvme1n1p1", true), ("/dev/sdb", "sdb1", false)] {
        let mut computer = Computer::new();
        let mut other = Computer::with_windows().disks.remove(0);
        other.path = path.into();
        computer.disks.push(other);
        computer.put(esp, "EFI/Microsoft/Boot/bootmgfw.efi", "windows");
        let (end, ..) = go(&mut computer, &erase());
        assert_eq!(end, End::Done);
        let menu = computer.files_on("nvme0n1p3").remove("grub2/custom.cfg").unwrap_or_default();
        assert_eq!(menu.contains("menuentry 'Windows' {"), stays, "{path}: {menu}");
    }
}

#[test]
fn next_to_windows_with_a_full_efi_partition() {
    let mut computer = Computer::with_windows();
    computer.esp_room = 10 << 20;
    let before = computer.disks[0].clone();
    let esp = computer.files_on("nvme0n1p1");
    let (end, ..) = go(&mut computer, &alongside());
    assert_eq!(end, End::Done);
    let after = &computer.disks[0];
    assert_eq!(after.parts[..4], before.parts[..]);
    assert_eq!(after.parts.len(), 7);
    assert_eq!(after.parts[4].size * 512, 1 << 30);
    assert_eq!(computer.files_on("nvme0n1p1"), esp, "the other EFI partition was touched");
    let commands = commands(&computer);
    assert!(commands[position(&commands, "efibootmgr --create")].contains(" --part 5 "));
}

#[test]
fn an_efi_partition_with_the_same_loader_is_not_shared() {
    let mut computer = Computer::with_windows();
    computer.put("nvme0n1p1", "EFI/fedora/shimx64.efi", "someone else");
    let esp = computer.files_on("nvme0n1p1");
    let (end, ..) = go(&mut computer, &alongside());
    assert_eq!(end, End::Done);
    assert_eq!(computer.files_on("nvme0n1p1"), esp);
}

#[test]
fn an_old_computer_without_uefi() {
    let mut computer = Computer::new();
    computer.place.files().remove_tree("/sys/firmware/efi").unwrap();
    let (end, ..) = go(&mut computer, &erase());
    assert_eq!(end, End::Done);
    let commands = commands(&computer);
    assert!(!commands.iter().any(|c| c.starts_with("efibootmgr")));
    let bootc = &commands[position(&commands, BOOTC)];
    assert!(bootc.contains(" --generic-image "));
    // Without it there is no picture before the driver, and no question for the disk password.
    assert!(bootc.contains(" --karg vga=0x317 "));
    assert!(commands.contains(&"sfdisk --lock=yes --activate /dev/nvme0n1 1".to_owned()));
}

#[test]
fn a_disk_with_large_sectors_gets_the_loader_from_us() {
    let mut computer = Computer::new();
    computer.disks[0].sector = 4096;
    let (end, ..) = go(&mut computer, &erase());
    assert_eq!(end, End::Done);
    let commands = commands(&computer);
    assert!(commands[position(&commands, BOOTC)].contains(" --bootloader none "));
    assert!(
        commands[position(&commands, "unshare --mount --propagation private ")]
            .contains(" /dev/nvme0n1p2 -- bootupctl ")
    );
}

#[test]
fn a_dry_run_prints_the_commands_and_changes_nothing() {
    for (mut computer, plan) in
        [(Computer::new(), encrypted()), (Computer::with_windows(), alongside())]
    {
        let plan = chosen(&plan, &look(&mut computer));
        let place = crate::testing::Place::same(&computer.place);
        let before = computer.disks.clone();
        let (out, lines) = crate::out::Out::memory();
        let cancel = crate::cancel::Cancel::default();
        let mut runner = crate::dry::Dry { real: computer, out: out.clone() };
        let mut e = Engine {
            live: place.files(),
            files: place.files().dry(out.clone()),
            runner: &mut runner,
            report: crate::report::Report::new(out, cancel.clone()).dry(),
            log: crate::log::Log::none(),
            cancel,
            id: Box::new(crate::testing::ids()),
            dry: true,
        };
        assert_eq!(run(&mut e, &plan), End::Done);
        drop(e);
        let text = lines.text();
        for part in [
            "label: gpt\nstart=2048",
            "sfdisk --lock=yes --wipe always --wipe-partitions always /dev/nvme0n1 <<'END'\n",
            "sfdisk --lock=yes --append --wipe never --wipe-partitions always /dev/nvme0n1 <<'END'\n",
        ] {
            assert_eq!(
                text.contains(part),
                part.contains("append") != (before[0].parts.is_empty()),
                "{text}"
            );
        }
        assert!(text.contains(" hale-root < PASSWORD\n"), "{text}");
        assert!(text.contains(&format!("{BOOTC} to-filesystem ")));
        assert!(text.contains("flatpak install "));
        assert!(text.contains("firstboot.json (0600, "));
        for secret in [PASSWORD, PASSPHRASE, KEY] {
            assert!(!text.contains(secret));
        }
        assert_eq!(runner.real.done, [""; 0]);
        assert_eq!(runner.real.disks, before);
        runner.real.assert_closed();
    }
}

#[test]
fn picture_and_look_wait_for_the_first_start() {
    let mut computer = Computer::new();
    let plan = plan(|p| {
        p["user"]["picture"] = "kuzey-isigi".into();
        p["look"] = "auto".into();
    });
    assert_eq!(go(&mut computer, &plan).0, End::Done);
    let settings = firstboot(&computer);
    assert_eq!(settings["user"]["picture"], "kuzey-isigi");
    assert_eq!(settings["look"], "auto");
}
