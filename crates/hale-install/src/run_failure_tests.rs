//! Everything that can go wrong during an installation, and what is left afterwards.

use serde_json::{Value, json};

use super::tests::{
    KEY, PASSPHRASE, PASSWORD, alongside, chosen, commands, encrypted, erase, firstboot, go,
    install, look, plan, position,
};
use super::*;
use crate::boot::ESP;
use crate::storage::MAPPING;
use crate::testing::{Computer, Reply, STRAY, Trap, bare, is_bootc};

/// Runs an installation again and again and lets each command go wrong once. Answers how often
/// the installation came to a good end all the same.
fn break_everywhere(make: fn() -> Computer, plan: &Plan, trap: fn(usize) -> Trap) -> usize {
    let mut computer = make();
    go(&mut computer, plan);
    let commands = commands(&computer);
    let threads = std::thread::available_parallelism().map_or(4, usize::from);
    std::thread::scope(|scope| {
        let workers: Vec<_> = (0..threads)
            .map(|first| {
                let commands = &commands;
                scope.spawn(move || {
                    let mine = (first..commands.len()).step_by(threads);
                    mine.filter(|at| break_at(*at, commands, make, plan, trap(*at))).count()
                })
            })
            .collect();
        workers.into_iter().map(|w| w.join().unwrap()).sum()
    })
}

/// Lets one command go wrong and looks at everything that is left.
fn break_at(
    at: usize,
    commands: &[String],
    make: fn() -> Computer,
    plan: &Plan,
    trap: Trap,
) -> bool {
    let mut computer = make();
    computer.trap = Some(trap);
    let (disks, esp) = (computer.disks.clone(), computer.files_on("nvme0n1p1"));
    let (end, lines, log) = go(&mut computer, plan);
    let last = lines.last().unwrap();
    let what = format!("at {at}: {}\n{last:#}\n{}", commands[at], log.text());
    for secret in [PASSWORD, PASSPHRASE, KEY] {
        assert!(!log.text().contains(secret), "a secret is in the log {what}");
        assert!(!lines.iter().any(|l| l.to_string().contains(secret)), "{what}");
    }
    for language in ["tr", "en"] {
        assert!(!last["text"][language].as_str().unwrap().is_empty(), "{what}");
    }
    assert_eq!(last["state"], if end == End::Done { "done" } else { "failed" }, "{what}");
    assert_eq!(computer.mounts, [], "still mounted {what}");
    let open = computer.place.files().exists(&format!("/dev/mapper/{MAPPING}"));
    assert!(!open, "still open {what}");
    let complete = position(commands, "sync --file-system") < at;
    if plan.disk.mode() == Some(Mode::Alongside) && end != End::Done && !complete {
        assert_eq!(computer.disks, disks, "partitions are left {what}");
        assert_eq!(
            computer.files_on("nvme0n1p1"),
            esp,
            "files are left on the EFI partition {what}"
        );
        assert!(last["text"]["en"].as_str().unwrap().contains("other system"), "{what}");
    }
    end == End::Done
}

#[test]
fn every_command_may_fail() {
    for plan in [erase(), encrypted()] {
        let survived = break_everywhere(Computer::new, &plan, Trap::Fail);
        // Only what is nice to have: waiting for udev, the entry in the firmware, the look of the
        // boot menu, labels, the applications, and telling the disk what is free.
        assert_eq!(survived, 10);
    }
}

#[test]
fn every_command_may_fail_next_to_windows() {
    let survived = break_everywhere(Computer::with_windows, &alongside(), Trap::Fail);
    assert_eq!(survived, 8);
}

#[test]
fn it_can_be_stopped_at_every_command() {
    for (make, plan) in [
        (Computer::new as fn() -> Computer, erase()),
        (Computer::new, encrypted()),
        (Computer::with_windows, alongside()),
    ] {
        let survived = break_everywhere(make, &plan, Trap::Cancel);
        // Once the system is complete, stopping means: finish without the applications.
        assert!(survived >= 6, "{survived}");
    }
}

#[test]
fn stopping_says_what_happened_to_the_disk() {
    let mut computer = Computer::new();
    computer.trap = Some(Trap::Cancel(13)); // bootc
    let (end, lines, _) = go(&mut computer, &erase());
    assert_eq!(end, End::Stopped);
    let text = &lines.last().unwrap()["text"];
    let expected = say::stopped().then(&say::disk_erased());
    assert_eq!(text["tr"], expected.tr.as_str());
    assert_eq!(text["en"], expected.en.as_str());
}

#[test]
fn an_application_that_fails_is_left_for_the_first_start() {
    let mut computer = Computer::new();
    computer.rule = Box::new(|cmd| {
        let line = bare(cmd);
        if line.contains("install") && line.contains("org.gimp.GIMP") {
            return Some(Reply::Fail("error: While pulling: it broke".into()));
        }
        // Somebody asks whether the internet is there.
        (cmd.program == "curl").then(|| Reply::Text("200".into()))
    });
    let plan =
        plan(|p| p["apps"] = json!(["org.mozilla.firefox", "org.gimp.GIMP", "org.videolan.VLC"]));
    let (end, lines, _) = go(&mut computer, &plan);
    assert_eq!(end, End::Done);
    assert_eq!(firstboot(&computer)["apps"], json!(["org.gimp.GIMP"]));
    let last = lines.last().unwrap()["text"]["tr"].as_str().unwrap();
    assert!(last.contains("GIMP"), "{last}");
}

#[test]
fn nothing_is_written_when_the_image_cannot_be_found() {
    for (answer, text) in [
        ("reading manifest 45 in ghcr.io/hale-linux/hale: manifest unknown", say::image_missing()),
        ("dial tcp: lookup ghcr.io: no such host", say::no_connection()),
        ("unauthorized: authentication required", say::image_refused()),
        ("x509: certificate has expired or is not yet valid", say::clock_wrong()),
    ] {
        let mut computer = Computer::new();
        computer.rule =
            Box::new(move |cmd| (cmd.program == "skopeo").then(|| Reply::Fail(answer.into())));
        let (end, lines, _) = go(&mut computer, &erase());
        assert_eq!(end, End::Failed);
        assert_eq!(commands(&computer), [""; 0]);
        let expected = text.then(&say::nothing_written());
        assert_eq!(lines.last().unwrap()["text"]["en"], expected.en.as_str());
    }
}

/// bootc obeys the rule for signatures too, but only when the disk is already erased.
#[test]
fn a_system_without_the_right_signature_never_costs_the_disk() {
    let answers = [
        ("OpenImage: A signature was required, but no signature exists", say::image_unsigned()),
        ("OpenImage: dial tcp 140.82.121.34:443: i/o timeout", say::no_connection()),
    ];
    for (answer, text) in answers {
        let mut computer = Computer::new();
        computer.rule =
            Box::new(move |cmd| (cmd.program == "ostree").then(|| Reply::Fail(answer.into())));
        let (end, lines, _) = go(&mut computer, &erase());
        assert_eq!(end, End::Failed);
        assert_eq!(commands(&computer), [""; 0]);
        let expected = text.then(&say::nothing_written());
        assert_eq!(lines.last().unwrap()["text"]["tr"], expected.tr.as_str());
    }
    // This is no answer about the image, so it does not stand in the way.
    let mut computer = Computer::new();
    computer.rule = Box::new(|cmd| {
        (cmd.program == "ostree").then(|| Reply::Fail("error: unknown command".into()))
    });
    assert_eq!(go(&mut computer, &erase()).0, End::Done);
}

#[test]
fn the_question_for_the_signature_goes_to_the_same_door_as_the_download() {
    let mut plan = erase();
    plan.image.source = "docker://127.0.0.1:5000/hale-linux/hale:45".into();
    plan.image.insecure = true;
    let mut computer = Computer::new();
    computer.place.put("/etc/ostree/auth.json", "{}");
    let (tell, told) = std::sync::mpsc::channel();
    computer.rule = Box::new(move |cmd| {
        if cmd.program == "ostree" || is_bootc(cmd) {
            tell.send(cmd.to_string()).unwrap();
        }
        None
    });
    assert_eq!(go(&mut computer, &plan).0, End::Done);
    let settings = "CONTAINERS_REGISTRIES_CONF=/run/hale/install/registries.conf";
    let question = told.try_recv().unwrap();
    let image = "docker://127.0.0.1:5000/hale-linux/hale@sha256:";
    assert!(question.starts_with(&format!(
        "{settings} REGISTRY_AUTH_FILE=/etc/ostree/auth.json ostree container info ostree-unverified-image:{image}"
    )));
    let download = told.try_recv().unwrap();
    assert!(download.contains(settings) && download.contains(image), "{download}");
    let written = computer.place.files().read("/run/hale/install/registries.conf").unwrap();
    assert!(written.contains("location = \"127.0.0.1:5000\"\ninsecure = true"), "{written}");
}

#[test]
fn nothing_is_written_when_the_plan_does_not_fit_any_more() {
    let wrong = |change: fn(&mut Value)| {
        let mut computer = Computer::with_windows();
        let (end, lines, _) = go(&mut computer, &plan(change));
        assert_eq!(end, End::Failed);
        assert_eq!(commands(&computer), [""; 0]);
        lines.last().unwrap()["text"]["en"].as_str().unwrap().to_owned()
    };
    let nothing = say::nothing_written().en;
    for text in [
        wrong(|p| p["disk"]["path"] = "/dev/sdz".into()),
        wrong(|p| p["user"]["name"] = "root".into()),
        wrong(|p| {
            // Windows lies there.
            p["disk"]["mode"] = "alongside".into();
            p["disk"]["start"] = (239_616_u64 * 512).into();
        }),
        wrong(|p| p["version"] = 2.into()),
    ] {
        assert!(text.ends_with(&nothing), "{text}");
    }
}

const SEQ: &str = "/sys/block/nvme0n1/diskseq";

/// The installation does not start, and the person is asked to choose the disk again.
fn has_to_choose_again(computer: &mut Computer, plan: &Plan) {
    is_refused(computer, plan, &say::disk_changed());
}

/// The installation ends with this sentence before anything is written.
fn is_refused(computer: &mut Computer, plan: &Plan, why: &Text) {
    let before = computer.disks.clone();
    let (end, lines, _) = install(computer, plan);
    assert_eq!(end, End::Failed);
    assert_eq!(commands(computer), [""; 0]);
    assert_eq!(computer.disks, before);
    let expected = why.clone().then(&say::nothing_written());
    assert_eq!(lines.last().unwrap()["text"]["tr"], expected.tr.as_str());
}

#[test]
fn another_disk_under_the_same_name_is_not_touched() {
    // The person chooses a disk; then another one of the same kind gets its name, and the screens
    // may look again before the installation starts, or not.
    for looks in 0..3 {
        let mut computer = Computer::new();
        let mut disks = look(&mut computer);
        assert_eq!(disks[0].path, "/dev/nvme0n1");
        let first = chosen(&erase(), &disks);
        computer.place.put(SEQ, "10\n");
        for _ in 0..looks {
            disks = look(&mut computer);
            assert_eq!(disks[0].path, "/dev/disk/by-diskseq/10");
        }
        has_to_choose_again(&mut computer, &first);
        if looks > 0 {
            // Chosen again, it is the right one.
            let again = plan(|p| p["disk"]["path"] = "/dev/disk/by-diskseq/10".into());
            let (end, _, log) = install(&mut computer, &chosen(&again, &disks));
            assert_eq!(end, End::Done, "{}", log.text());
            assert_eq!(commands(&computer)[0], "wipefs --all --force /dev/nvme0n1");
            computer.assert_closed();
        }
    }
}

#[test]
fn a_disk_nobody_was_shown_is_not_touched() {
    // The mark is right, but no probe has shown this disk since the computer was started.
    let plan = chosen(&erase(), &look(&mut Computer::new()));
    has_to_choose_again(&mut Computer::new(), &plan);
    let mut computer = Computer::new();
    look(&mut computer);
    computer.place.put("/run/hale/disks.json", "{\"/dev/nv");
    has_to_choose_again(&mut computer, &plan);
}

/// Somebody wrote the plan by hand, or it is from another computer.
#[test]
fn a_plan_without_the_right_mark_is_refused() {
    let mut computer = Computer::new();
    let disks = look(&mut computer);
    has_to_choose_again(&mut computer, &erase());
    let mut other = chosen(&erase(), &disks);
    other.disk.mark = other.disk.mark.chars().rev().collect();
    has_to_choose_again(&mut computer, &other);
    let (end, _, log) = install(&mut computer, &chosen(&erase(), &disks));
    assert_eq!(end, End::Done, "{}", log.text());
}

/// What the person agreed to lose is not what is there any more.
#[test]
fn a_disk_that_got_new_partitions_is_not_touched() {
    for plan in [erase(), alongside()] {
        let mut computer = Computer::with_windows();
        let plan = chosen(&plan, &look(&mut computer));
        computer.disks[0].table = "T9".into();
        has_to_choose_again(&mut computer, &plan);
    }
}

#[test]
fn neither_of_two_like_disks_is_touched() {
    let twins = |change: fn(&mut crate::testing::Disk)| {
        let mut computer = Computer::new();
        computer.disks[0].serial.clear();
        let mut other = computer.disks[0].clone();
        other.path = "/dev/nvme1n1".into();
        change(&mut other);
        computer.disks.push(other);
        computer.place.put("/sys/block/nvme1n1/diskseq", "10\n");
        computer
    };
    let mut computer = twins(|_| {});
    let disks = look(&mut computer);
    assert!(disks.iter().all(|d| !d.usable && d.why_not == Some(say::disk_twin())), "{disks:?}");
    is_refused(&mut computer, &chosen(&erase(), &disks), &say::disk_twin());
    // The second one came after the person had chosen.
    let second = computer.disks.pop().unwrap();
    let plan = chosen(&erase(), &look(&mut computer));
    computer.disks.push(second);
    is_refused(&mut computer, &plan, &say::disk_twin());
    // Without it everything is clear again.
    computer.disks.pop();
    assert_eq!(install(&mut computer, &plan).0, End::Done);

    // Something a person can see is enough: the number on the label, the size, or what is there.
    for change in [
        (|d| d.serial = "S2".into()) as fn(&mut crate::testing::Disk),
        |d| d.bytes += 512,
        |d| {
            *d = crate::testing::Disk {
                path: d.path.clone(),
                ..Computer::with_windows().disks.remove(0)
            }
        },
    ] {
        let mut computer = twins(change);
        let disks = look(&mut computer);
        assert!(disks.iter().all(|d| d.usable), "{disks:?}");
        assert_eq!(install(&mut computer, &chosen(&erase(), &disks)).0, End::Done);
    }
}

#[test]
fn a_disk_that_changes_after_all_checks_is_not_touched() {
    let mut computer = Computer::with_windows();
    let plan = chosen(&alongside(), &look(&mut computer));
    let files = computer.place.files();
    computer.rule = Box::new(move |cmd| {
        // The last question before the first write: how much room is on the EFI partition?
        if cmd.program == "df" {
            files.write(SEQ, b"10\n", 0o644).unwrap();
        }
        None
    });
    has_to_choose_again(&mut computer, &plan);
}

#[test]
fn an_incomplete_live_system_is_noticed_first() {
    for path in [
        "/usr/bin/bootc",
        "/etc/selinux/config",
        "/usr/lib/ostree/prepare-root.conf",
        "/etc/selinux/targeted/policy/policy.35",
    ] {
        let mut computer = Computer::new();
        computer.place.files().remove(path).unwrap();
        let (end, lines, log) = go(&mut computer, &erase());
        assert_eq!(end, End::Failed);
        assert_eq!(commands(&computer), [""; 0]);
        assert!(log.text().contains("does not have"), "{}", log.text());
        let expected = say::medium_incomplete().then(&say::nothing_written());
        assert_eq!(lines.last().unwrap()["text"]["en"], expected.en.as_str());
    }
}

#[test]
fn a_lost_connection_is_waited_for() {
    let mut computer = Computer::new();
    let (mut asked, mut tried) = (0, 0);
    computer.rule = Box::new(move |cmd| match cmd.program.as_str() {
        _ if is_bootc(cmd) => {
            tried += 1;
            (tried == 1).then(|| Reply::Fail("error: read tcp: connection reset by peer".into()))
        }
        "curl" => {
            asked += 1;
            Some(if asked < 3 {
                Reply::Fail("curl: (6)".into())
            } else {
                Reply::Text("401".into())
            })
        }
        _ => None,
    });
    let (end, lines, _) = go(&mut computer, &erase());
    assert_eq!(end, End::Done);
    let commands = commands(&computer);
    let bootc: Vec<_> = commands.iter().filter(|c| c.contains(" bootc install ")).collect();
    assert_eq!(bootc.len(), 2);
    assert!(!bootc[0].contains("--replace"));
    assert!(bootc[1].contains(" --replace alongside "));
    let offline = say::offline().tr;
    assert!(lines.iter().any(|l| l["text"]["tr"] == offline.as_str()));
}

/// The large medium hands out the image itself, so a computer without any network is no accident.
#[test]
fn a_medium_with_the_system_needs_no_network() {
    let mut plan = erase();
    plan.image.source = "docker://127.0.0.1:5000/hale-linux/hale:45".into();
    plan.image.insecure = true;
    plan.apps.push("org.kde.krita".into());
    for (route, waits) in [(false, 0), (true, crate::apps::PATIENCE as usize)] {
        let mut computer = Computer::new();
        if route {
            let table = "Iface\tDestination\tGateway\nwlan0\t00000000\t0101A8C0\n";
            let files = computer.place.files();
            files.make_dir("/proc/net", 0o755).unwrap();
            files.write("/proc/net/route", table.as_bytes(), 0o644).unwrap();
        }
        computer.rule = Box::new(|cmd| {
            let to_flathub = cmd.program == "flatpak" && cmd.args[0] == "install";
            (to_flathub || cmd.program == "curl").then(|| Reply::Fail("error: no network".into()))
        });
        let (end, lines, _) = go(&mut computer, &plan);
        assert_eq!(end, End::Done);
        let sleeps = commands(&computer).iter().filter(|c| c.starts_with("sleep")).count();
        assert_eq!(sleeps, waits);
        let expected = say::finished().then(&say::apps_missing(&["Firefox", "Krita"]));
        assert_eq!(lines.last().unwrap()["text"]["tr"], expected.tr.as_str());
        assert_eq!(firstboot(&computer)["apps"], json!(["org.mozilla.firefox", "org.kde.krita"]));
    }
}

#[test]
fn a_full_disk_does_not_try_again() {
    let mut computer = Computer::new();
    computer.rule = Box::new(|cmd| {
        is_bootc(cmd).then(|| Reply::Fail("error: write: No space left on device".into()))
    });
    let (end, lines, _) = go(&mut computer, &erase());
    assert_eq!(end, End::Failed);
    let expected = say::disk_full().then(&say::disk_erased());
    assert_eq!(lines.last().unwrap()["text"]["en"], expected.en.as_str());
    assert_eq!(commands(&computer).iter().filter(|c| c.contains(" bootc ")).count(), 1);
    computer.assert_closed();
}

#[test]
fn leftovers_of_an_earlier_try_are_taken_away() {
    let mut computer = Computer::new();
    // As if the program had been killed while it installed to another disk.
    computer.place.put("/dev/mapper/hale-root", "");
    computer.mount("/dev/mapper/hale-root", TARGET);
    computer.mount("/dev/sdb3", &format!("{TARGET}/boot"));
    computer.mount("/dev/mapper/hale-root", STRAY);
    computer.mount("/dev/sdb2", ESP);
    let (end, _, log) = go(&mut computer, &encrypted());
    assert_eq!(end, End::Done, "{}", log.text());
    let first = [
        "umount /run/hale/install/esp",
        "umount --recursive /run/bootc/storage",
        "umount --recursive /run/hale/install/target",
        "cryptsetup close hale-root",
    ];
    assert_eq!(commands(&computer)[..4], first);
    computer.assert_closed();
}

/// Found with the real program: what it mounts elsewhere keeps the disk in use.
#[test]
fn a_second_mount_of_the_disk_is_closed_too() {
    for (make, plan) in [
        (Computer::new as fn() -> Computer, erase()),
        (Computer::new, encrypted()),
        (Computer::with_windows, alongside()),
    ] {
        let mut whole = make();
        go(&mut whole, &plan);
        let bootc = commands(&whole).iter().position(|c| c.contains(" bootc install ")).unwrap();
        for trap in [None, Some(Trap::Fail(bootc)), Some(Trap::Cancel(bootc))] {
            let mut computer = make();
            let before = computer.disks.clone();
            (computer.leaves_a_mount, computer.trap) = (true, trap);
            let (end, _, log) = go(&mut computer, &plan);
            assert_eq!(end == End::Done, trap.is_none(), "{}", log.text());
            assert!(commands(&computer).contains(&format!("umount --recursive {STRAY}")));
            computer.assert_closed();
            if trap.is_some() && plan.disk.mode() == Some(Mode::Alongside) {
                assert_eq!(computer.disks, before);
            }
        }
    }
}
