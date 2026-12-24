//! What an earlier try or the installation of the system leaves mounted.

use super::tests::*;
use super::*;
use crate::boot::ESP;
use crate::testing::{Computer, STRAY, Trap};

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
