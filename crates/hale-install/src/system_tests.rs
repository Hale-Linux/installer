use super::*;
use crate::testing::Place;

fn process(place: &Place, id: u32, name: &str, parent: u32, written: u64) {
    let files = place.files();
    files.make_dir(&format!("/proc/{id}"), 0o755).unwrap();
    let stat = format!("{id} ({name}) S {parent} {id} {id} 0 -1 4194560 1 0 0 0");
    files.write(&format!("/proc/{id}/stat"), stat.as_bytes(), 0o644).unwrap();
    let io = format!("rchar: 9\nwchar: {written}\nsyscr: 1\nsyscw: 1\nread_bytes: 0\n");
    files.write(&format!("/proc/{id}/io"), io.as_bytes(), 0o600).unwrap();
}

#[test]
fn counts_only_the_download_of_this_installation() {
    let place = Place::new();
    process(&place, 1, "systemd", 0, 5);
    process(&place, 100, "bootc", 50, 7_000);
    process(&place, 101, "skopeo", 100, 1_000);
    process(&place, 102, "odd) name (", 100, 9_000);
    process(&place, 103, "skopeo", 102, 200);
    process(&place, 200, "skopeo", 1, 50_000);
    let mut meter = Meter::new(place.files(), 10_000);
    assert_eq!(meter.read(100), 1_200);
    process(&place, 101, "skopeo", 100, 4_000);
    assert_eq!(meter.read(100), 4_200);
    // More than there is cannot arrive.
    process(&place, 101, "skopeo", 100, 90_000);
    assert_eq!(meter.read(100), 10_000);
}

#[test]
fn a_new_attempt_counts_from_what_is_already_there() {
    let place = Place::new();
    process(&place, 100, "bootc", 50, 0);
    process(&place, 101, "skopeo", 100, 6_000);
    let mut meter = Meter::new(place.files(), 10_000);
    assert_eq!(meter.read(100), 6_000);
    // Half a layer was lost: 5000 bytes are missing, not 4000.
    meter.begin(5_000);
    assert_eq!(meter.read(100), 5_000);
    process(&place, 105, "skopeo", 100, 2_000);
    assert_eq!(meter.read(100), 7_000);
}

#[test]
fn reads_how_much_is_missing() {
    // glib puts a space that does not break between number and unit.
    for (line, bytes) in [
        ("layers already present: 0; layers needed: 96 (2.4\u{a0}GB)", Some(2_400_000_000)),
        ("layers already present: 95; layers needed: 1 (512.5\u{a0}MB)", Some(512_500_000)),
        ("layers already present: 95; layers needed: 1 (32\u{a0}bytes)", Some(32)),
        ("layers already present: 95; layers needed: 1 (1.5\u{a0}kB)", Some(1_500)),
        ("Fetched layers: 2.4 GiB in 3 minutes (13 MiB/s)", None),
        ("layers already present: many", None),
    ] {
        assert_eq!(missing_bytes(line), bytes, "{line}");
    }
}

#[test]
fn a_medium_that_brings_the_system_downloads_nothing() {
    let found = |here: bool| Found {
        source: String::new(),
        size: 1,
        door: String::new(),
        here,
        insecure: here,
    };
    assert_eq!(arriving(&found(true)), say::writing());
    assert_eq!(arriving(&found(false)), say::downloading());
}

#[test]
fn a_download_is_dead_only_when_the_disk_rests_too() {
    let begin = Instant::now();
    let at = |seconds: u64| begin + Duration::from_secs(seconds);
    let mut pulse = Pulse::new(begin);
    assert!(!pulse.is_gone(at(0), 5, "1 2 3".into(), STALLED));
    // Everything has arrived, but the disk is still busy with it.
    assert!(!pulse.is_gone(at(200), 5, "1 2 4".into(), STALLED));
    assert!(!pulse.is_gone(at(499), 5, "1 2 4".into(), STALLED));
    assert!(pulse.is_gone(at(501), 5, "1 2 4".into(), STALLED));
    // Bytes alone are enough, too.
    assert!(!pulse.is_gone(at(502), 6, "1 2 4".into(), STALLED));
    // Unpacking may be quiet for longer, but not for ever.
    assert_eq!(limit(Piece::Download, STALLED), STALLED);
    let quiet = limit(Piece::Loader, STALLED);
    assert!(!pulse.is_gone(at(502) + quiet, 6, "1 2 4".into(), quiet));
    assert!(pulse.is_gone(at(503) + quiet, 6, "1 2 4".into(), quiet));
}
