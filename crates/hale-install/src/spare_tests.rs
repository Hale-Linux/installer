//! The large medium: the newer system of the registry is wanted, the one on the medium is the spare.

use super::tests::*;
use super::*;
use crate::configure::DEPLOYMENTS;
use crate::testing::{Computer, Reply, is_bootc};

fn newer() -> Plan {
    plan(|p| {
        p["image"]["spare"] = serde_json::json!({
            "source": "docker://127.0.0.1:5000/hale-linux/hale:45", "insecure": true});
    })
}

fn sources(computer: &Computer) -> Vec<bool> {
    let commands = commands(computer);
    let bootc = commands.iter().filter(|c| is_the_installation(c));
    bootc.map(|c| c.contains("--source-imgref docker://127.0.0.1:5000/hale-linux/hale@")).collect()
}

fn is_the_installation(command: &str) -> bool {
    command.contains(" bootc install ")
}

#[test]
fn the_newer_system_is_installed_when_it_is_there() {
    let mut computer = Computer::new();
    assert_eq!(go(&mut computer, &newer()).0, End::Done);
    assert_eq!(sources(&computer), [false]);
}

#[test]
fn the_medium_steps_in_without_an_error() {
    for (program, answer) in [
        ("skopeo", "dial tcp: lookup ghcr.io: no such host"),
        ("skopeo", "manifest unknown"),
        ("ostree", "A signature was required, but no signature exists"),
    ] {
        let mut computer = Computer::new();
        computer.rule = Box::new(move |cmd| {
            let there = cmd.args.last().is_some_and(|a| a.contains("ghcr.io"));
            (cmd.program == program && there).then(|| Reply::Fail(answer.into()))
        });
        let (end, lines, log) = go(&mut computer, &newer());
        assert_eq!(end, End::Done, "{}", log.text());
        assert_eq!(sources(&computer), [true], "{answer}");
        assert!(lines.iter().all(|l| l["state"] != "failed"));
        // The installed system still looks for its updates on the internet.
        let commands = commands(&computer);
        assert!(commands.iter().any(|c| c.contains("--target-imgref ghcr.io/hale-linux/hale:45")));
    }
}

#[test]
fn a_lost_download_is_not_waited_for() {
    let mut computer = Computer::new();
    computer.rule = Box::new(|cmd| {
        let there = is_bootc(cmd) && cmd.args.iter().any(|a| a.starts_with("docker://ghcr.io"));
        there.then(|| Reply::Fail("error: Fetching: unexpected EOF".into()))
    });
    let (end, lines, log) = go(&mut computer, &newer());
    assert_eq!(end, End::Done, "{}", log.text());
    assert_eq!(sources(&computer), [false, true]);
    let commands = commands(&computer);
    let second = commands.iter().rfind(|c| is_the_installation(c)).unwrap();
    assert!(second.contains(" --replace alongside "));
    assert!(!commands.iter().any(|c| c.starts_with("sleep")));
    assert!(lines.iter().any(|l| l["text"]["tr"] == say::writing().tr.as_str()));
    let overall: Vec<f64> = lines.iter().map(|l| l["overall"].as_f64().unwrap()).collect();
    assert!(overall.windows(2).all(|two| two[0] <= two[1]), "{overall:?}");
}

#[test]
fn a_full_disk_is_full_for_the_medium_too() {
    let mut computer = Computer::new();
    computer.rule = Box::new(|cmd| {
        is_bootc(cmd).then(|| Reply::Fail("error: write: No space left on device".into()))
    });
    assert_eq!(go(&mut computer, &newer()).0, End::Failed);
    assert_eq!(sources(&computer), [false]);
}

/// bootc unpacks a system before it puts the boot loader onto the disk. The newer one gets that far
/// and no further; the one of the medium has no trouble.
fn stops_at_the_boot_loader(computer: &mut Computer) {
    let files = computer.place.files();
    computer.rule = Box::new(move |cmd| {
        let newer = is_bootc(cmd) && cmd.args.iter().any(|a| a.starts_with("docker://ghcr.io"));
        newer.then(|| {
            files.make_dir(&format!("{DEPLOYMENTS}/{}.0/etc", "cd".repeat(32)), 0o755).unwrap();
            Reply::Fail("error: Installing bootloader: bootupctl: unexpected argument".into())
        })
    });
}

#[test]
fn nothing_is_left_of_a_system_that_failed_after_it_was_unpacked() {
    let mut computer = Computer::new();
    stops_at_the_boot_loader(&mut computer);
    let (end, _, log) = go(&mut computer, &newer());
    assert_eq!(end, End::Done, "{}", log.text());
    assert_eq!(sources(&computer), [false, true]);
    assert_eq!(firstboot(&computer)["hostname"], "hale");
    let clean = format!("ostree admin cleanup --sysroot={TARGET}");
    assert!(commands(&computer).contains(&clean));
    // Nobody runs it without a reason.
    let mut computer = Computer::new();
    go(&mut computer, &newer());
    assert!(!commands(&computer).contains(&clean));
}

/// Everything that was on these partitions of Windows is there as before.
fn windows_is_whole(computer: &Computer) {
    let before = Computer::with_windows();
    for part in ["nvme0n1p1", "nvme0n1p3"] {
        let now = computer.files_on(part);
        for (file, content) in before.files_on(part) {
            assert_eq!(now.get(&file), Some(&content), "{file}");
        }
    }
}

#[test]
fn next_to_windows_the_medium_steps_in_or_is_the_next_try() {
    let newer = Plan { image: newer().image, ..alongside() };
    let mut computer = Computer::with_windows();
    stops_at_the_boot_loader(&mut computer);
    let (end, _, log) = go(&mut computer, &newer);
    assert_eq!(end, End::Done, "{}", log.text());
    assert_eq!(sources(&computer), [false, true]);
    windows_is_whole(&computer);

    // Here the boot loader is our own step. By then bootc must not run again, see `Computer::system`.
    let mut computer = Computer::with_windows();
    let disks = computer.disks.clone();
    computer.rule = Box::new(|cmd| {
        let loader = cmd.args.iter().any(|a| a == "bootupctl");
        loader.then(|| Reply::Fail("error: unexpected argument '--write-uuid'".into()))
    });
    assert_eq!(go(&mut computer, &newer).0, End::Failed);
    assert_eq!((sources(&computer), &computer.disks), (vec![false], &disks));
    windows_is_whole(&computer);
    computer.rule = Box::new(|_| None);
    let medium = Plan { image: newer.image.spare().unwrap(), ..alongside() };
    let (end, _, log) = go(&mut computer, &medium);
    assert_eq!(end, End::Done, "{}", log.text());
    assert_eq!(sources(&computer), [false, true]);
    windows_is_whole(&computer);
}

/// Nobody can know that before the newer system is on the disk. The EFI partition is touched later.
#[test]
fn a_newer_system_that_uses_the_chosen_name_leaves_windows_alone() {
    let newer = Plan { image: newer().image, ..alongside() };
    let mut computer = Computer::with_windows();
    let (disks, files) = (computer.disks.clone(), computer.place.files());
    computer.rule = Box::new(move |cmd| {
        if is_bootc(cmd) {
            let etc = format!("{DEPLOYMENTS}/{}.0/etc", "ab".repeat(32));
            files.make_dir(&etc, 0o755).unwrap();
            files.write(&format!("{etc}/group"), b"deniz:x:960:\n", 0o644).unwrap();
        }
        None
    });
    let (end, lines, _) = go(&mut computer, &newer);
    assert_eq!(end, End::Failed);
    let expected = say::user_taken("deniz").then(&say::other_untouched());
    assert_eq!(lines.last().unwrap()["text"]["tr"], expected.tr.as_str());
    assert_eq!(computer.disks, disks);
    assert_eq!(computer.files_on("nvme0n1p1"), Computer::with_windows().files_on("nvme0n1p1"));
}

/// The second time bootc empties the EFI partition, whosever it is, once there is a place for it.
#[test]
fn bootc_does_not_follow_itself_when_it_could_reach_windows() {
    let newer = Plan { image: newer().image, ..alongside() };
    let mut computer = Computer::with_windows();
    let (disks, files) = (computer.disks.clone(), computer.place.files());
    computer.rule = Box::new(move |cmd| {
        let newer = is_bootc(cmd) && cmd.args.iter().any(|a| a.starts_with("docker://ghcr.io"));
        newer.then(|| {
            files.make_dir(&format!("{TARGET}/boot/efi"), 0o755).unwrap();
            Reply::Fail("error: Installing to filesystem: no kernel".into())
        })
    });
    let (end, ..) = go(&mut computer, &newer);
    windows_is_whole(&computer);
    assert_eq!((end, sources(&computer), &computer.disks), (End::Failed, vec![false], &disks));
}
