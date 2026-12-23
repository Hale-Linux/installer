use super::*;
use crate::testing::{fixture, ids};

fn table(name: &str) -> Table {
    Table::parse(&fixture(name)).unwrap()
}

#[test]
fn whole_disk_has_four_partitions_without_gaps() {
    let size = 512_110_190_592;
    let layout = Layout::erase("/dev/nvme0n1", size, 512, &mut ids());
    let roles: Vec<_> = layout.new.iter().map(|p| p.role).collect();
    assert_eq!(roles, [Role::Bios, Role::Esp, Role::Boot, Role::Root]);
    assert_eq!(layout.new[0].region.start, MIB);
    assert_eq!(layout.new[0].region.size, MIB);
    assert_eq!(layout.new[1].region.size, GIB);
    assert_eq!(layout.new[2].region.size, 2 * GIB);
    for pair in layout.new.windows(2) {
        assert_eq!(pair[0].region.end(), pair[1].region.start);
    }
    for part in &layout.new {
        assert_eq!(part.region.start % MIB, 0);
        assert_eq!(part.region.size % MIB, 0);
    }
    // Room for the second table at the end, and not much more.
    let left = size - layout.new[3].region.end();
    assert!((MIB..3 * MIB).contains(&left), "{left}");
    assert_eq!(layout.node(Role::Root).unwrap(), "/dev/nvme0n1p4");
}

#[test]
fn script_for_a_whole_disk() {
    let layout = Layout::erase("/dev/vda", 64 * GIB, 512, &mut ids());
    assert_eq!(
        layout.script(),
        "label: gpt\n\
         start=2048, size=2048, type=21686148-6449-6E6F-744E-656564454649, uuid=00000000-0000-4000-8000-000000000001, name=\"BIOS boot\"\n\
         start=4096, size=2097152, type=C12A7328-F81F-11D2-BA4B-00A0C93EC93B, uuid=00000000-0000-4000-8000-000000000002, name=\"EFI system\"\n\
         start=2101248, size=4194304, type=BC13C2FF-59E6-4262-A352-B275FD6F7172, uuid=00000000-0000-4000-8000-000000000003, name=\"Hale boot\"\n\
         start=6295552, size=127920128, type=4F68BCE3-E8CD-4DB1-96E7-FBCAF984B709, uuid=00000000-0000-4000-8000-000000000004, name=\"Hale\"\n"
    );
}

#[test]
fn script_counts_in_the_sectors_of_the_disk() {
    let layout = Layout::erase("/dev/sda", 64 * GIB, 4096, &mut ids());
    let script = layout.script();
    let second = script.lines().nth(2).unwrap();
    assert!(second.starts_with("start=512, size=262144, "), "{second}");
}

#[test]
fn free_space_next_to_windows() {
    let table = table("sfdisk-windows-shrunk.json");
    let free: Vec<_> = table.free().into_iter().filter(|f| f.size >= MIN_SPACE).collect();
    assert_eq!(free.len(), 1);
    // Before the recovery partition that Windows keeps at the end.
    let recovery = table.partitions.iter().map(|p| p.start).max().unwrap() * 512;
    assert_eq!(free[0].end(), recovery);
    assert_eq!(free[0].start % MIB, 0);
}

#[test]
fn a_full_disk_has_no_free_space() {
    let free = table("sfdisk-windows-full.json").free();
    assert!(free.iter().all(|f| f.size < 10 * MIB), "{free:?}");
}

#[test]
fn an_old_table_offers_no_free_space() {
    let table = table("sfdisk-mbr.json");
    assert!(!table.is_gpt());
    assert_eq!(table.free(), []);
}

#[test]
fn free_space_of_an_empty_table_is_the_whole_disk() {
    let table = Table::parse(
        r#"{"partitiontable": {"label":"gpt","id":"X","device":"/dev/sda","unit":"sectors",
            "firstlba":2048,"lastlba":125829086,"sectorsize":512}}"#,
    )
    .unwrap();
    assert_eq!(table.free(), [Region { start: MIB, size: 61438 * MIB }]);
}

#[test]
fn overlapping_and_unsorted_partitions_do_not_confuse() {
    let table = Table::parse(
        r#"{"partitiontable": {"label":"gpt","firstlba":2048,"lastlba":1000000,"sectorsize":512,
            "partitions":[{"node":"/dev/sda2","start":500000,"size":100000},
                          {"node":"/dev/sda1","start":2048,"size":300000},
                          {"node":"/dev/sda3","start":4096,"size":2048}]}}"#,
    )
    .unwrap();
    let free = table.free();
    assert_eq!(free.len(), 2);
    assert!(free[0].start >= 302_048 * 512);
    assert!(free[0].end() <= 500_000 * 512);
    assert!(free[1].start >= 600_000 * 512);
}

#[test]
fn alongside_uses_only_the_given_space() {
    let table = table("sfdisk-windows-shrunk.json");
    let space = table.free().into_iter().max_by_key(|f| f.size).unwrap();
    for own_esp in [false, true] {
        let layout = Layout::alongside("/dev/nvme0n1", &table, space, own_esp, &mut ids());
        assert_eq!(layout.new.len(), if own_esp { 3 } else { 2 });
        assert_eq!(layout.new[0].region.start, space.start);
        assert_eq!(layout.new.last().unwrap().region.end(), space.end());
        assert!(!layout.script().contains("label:"));
        for part in &layout.new {
            for old in &table.partitions {
                let (start, end) = (old.start * 512, (old.start + old.size) * 512);
                assert!(part.region.end() <= start || part.region.start >= end);
                assert_ne!(old.node, node("/dev/nvme0n1", part.number));
            }
        }
    }
}

#[test]
fn numbers_follow_the_highest_one() {
    let table = table("sfdisk-windows-shrunk.json");
    let highest =
        table.partitions.iter().filter_map(|p| number("/dev/nvme0n1", &p.node)).max().unwrap();
    assert_eq!(table.next_number("/dev/nvme0n1"), highest + 1);
}

#[test]
fn names_of_partitions() {
    for (disk, name) in [
        ("/dev/sda", "/dev/sda12"),
        ("/dev/vda", "/dev/vda12"),
        ("/dev/nvme0n1", "/dev/nvme0n1p12"),
        ("/dev/mmcblk0", "/dev/mmcblk0p12"),
    ] {
        assert_eq!(node(disk, 12), name);
        assert_eq!(number(disk, name), Some(12));
    }
    assert_eq!(number("/dev/sda", "/dev/sdab1"), None);
    assert_eq!(number("/dev/sda", "/dev/sda"), None);
    assert_eq!(number("/dev/nvme0n1", "/dev/nvme0n12"), None);
    assert_eq!(number("/dev/sda", "/dev/sdb1"), None);
}

#[test]
fn the_wanted_space_must_be_free() {
    let free =
        [Region { start: 10 * GIB, size: 50 * GIB }, Region { start: 100 * GIB, size: 40 * GIB }];
    assert_eq!(region(&free, 10 * GIB, 50 * GIB), Some(free[0]));
    assert_eq!(region(&free, 100 * GIB, 0), Some(free[1]));
    let part = region(&free, 20 * GIB, 30 * GIB).unwrap();
    assert_eq!((part.start, part.size), (20 * GIB, 30 * GIB));
    assert_eq!(region(&free, 10 * GIB, 51 * GIB), None);
    assert_eq!(region(&free, 0, 0), None);
    assert_eq!(region(&free, 60 * GIB, GIB), None);
    assert_eq!(region(&free, 10 * GIB, u64::MAX), None);
    // Odd numbers are cut to whole MiB inside the wanted space.
    let odd = region(&free, 10 * GIB + 1, 3 * MIB).unwrap();
    assert_eq!((odd.start, odd.size), (10 * GIB + MIB, 2 * MIB));
}

#[test]
fn strange_answers_are_refused() {
    assert!(Table::parse("").is_err());
    assert!(Table::parse("{}").is_err());
    assert!(
        Table::parse(r#"{"partitiontable": {"label":"gpt","sectorsize":7}}"#)
            .unwrap_err()
            .contains("sector size")
    );
}
