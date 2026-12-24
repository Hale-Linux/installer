use super::*;
use serde_json::Value;

fn lines(memory: &crate::out::Memory) -> Vec<Value> {
    let text = memory.text();
    text.lines().map(|l| serde_json::from_str(l).unwrap()).collect()
}

#[test]
fn every_line_has_all_fields() {
    let (out, memory) = Out::memory();
    let mut report = Report::new(out, Cancel::default());
    report.start(Step::Partition, &Text::new("Bir", "One"));
    report.done(&Text::new("İki", "Two"));
    report.failed(&Text::new("Üç", "Three"));
    let lines = lines(&memory);
    assert_eq!(lines.len(), 3);
    for line in &lines {
        for field in ["step", "state", "overall", "bytes", "total", "rate", "eta", "text", "log"] {
            assert!(line.get(field).is_some(), "{field} is missing in {line}");
        }
    }
    assert_eq!(lines[0]["step"], "partition");
    assert_eq!(lines[0]["state"], "start");
    assert_eq!(lines[1]["text"]["tr"], "İki");
    assert_eq!(lines[2]["state"], "failed");
    assert_eq!(lines[2]["log"], "/run/hale/install.log");
}

#[test]
fn overall_only_grows_and_ends_at_one() {
    let (out, memory) = Out::memory();
    let mut report = Report::new(out, Cancel::default());
    report.set_shares(Shares::new(2_500_000_000, false, 400_000_000, 2));
    let text = Text::new("a", "b");
    let mut now = Instant::now();
    for step in
        [Step::Partition, Step::Format, Step::System, Step::Configure, Step::Apps, Step::Finish]
    {
        report.start(step, &text);
        for part in [0.1, 0.5, 0.3, 0.9] {
            now += Duration::from_secs(5);
            report.progress_at(now, part, 0, 0, &text);
        }
        report.done(&text);
    }
    let all: Vec<f64> = lines(&memory).iter().map(|l| l["overall"].as_f64().unwrap()).collect();
    assert!(all.is_sorted(), "{all:?}");
    assert!((all.last().unwrap() - 1.0).abs() < 1e-9);
    // Most of the time goes into the system.
    let system = all[17] - all[12];
    assert!(system > 0.7, "{all:?}");
}

/// As it was measured: 1.5 GB in 65 seconds, 70 to put them in their place, 30 for the rest.
#[test]
fn the_time_left_fits_a_real_installation() {
    const SIZE: u64 = 1_500_000_000;
    let (out, memory) = Out::memory();
    let mut report = Report::new(out, Cancel::default());
    report.set_shares(Shares::new(SIZE, false, 0, 0));
    report.start(Step::System, &say());
    let begin = Instant::now();
    for second in 0..145_u64 {
        let now = begin + Duration::from_secs(second);
        let bytes = (second * SIZE / 65).min(SIZE);
        let mut done = bytes as f64 / SIZE as f64;
        for (piece, start) in [(Piece::Deploy, 65), (Piece::Loader, 135)] {
            if second >= start {
                report.piece = piece;
                done = report.expected(Duration::from_secs(second - start));
            }
        }
        report.progress_at(now, done, bytes, SIZE, &say());
    }
    let lines = &lines(&memory)[1..];
    let eta: Vec<u64> = lines.iter().map(|l| l["eta"].as_u64().unwrap()).collect();
    assert!(eta[..5].iter().all(|eta| *eta == 0), "{:?}", &eta[..5]);
    assert!(eta[6..].is_sorted_by(|a, b| *b <= a + 1), "{eta:?}");
    for (second, eta) in eta.iter().enumerate().skip(6) {
        let truth = 165 - second as u64;
        assert!(eta.abs_diff(truth) <= 27, "{eta} instead of {truth}");
    }
    // The ring moves evenly, too: in the middle of the time it is not nearly closed.
    let ring = lines[82]["overall"].as_f64().unwrap();
    assert!((0.5..0.85).contains(&ring), "{ring}");
}

/// The speed of the medium says nothing about the one of the applications.
#[test]
fn a_system_from_the_medium_does_not_make_the_network_faster() {
    let left = |here: bool| {
        let mut report = Report::new(Out::memory().0, Cancel::default());
        report.set_shares(Shares::new(1_500_000_000, here, 700_000_000, 1));
        report.start(Step::System, &say());
        let begin = Instant::now();
        for second in 0..=10 {
            let done = second as f64 / 20.0;
            report.progress_at(begin + Duration::from_secs(second), done, 0, 0, &say());
        }
        report.time_left(begin + Duration::from_secs(10))
    };
    // 10 s for the other half, 71 and 30 for the rest, 62 for the applications at the usual
    // speed or 10 at the one that was seen.
    assert!((170..180).contains(&left(true)), "{}", left(true));
    assert!((115..125).contains(&left(false)), "{}", left(false));
}

#[test]
fn rate_and_time_left() {
    let (out, memory) = Out::memory();
    let mut report = Report::new(out, Cancel::default());
    report.set_shares(Shares::new(2_000_000_000, false, 0, 0));
    report.start(Step::System, &Text::new("a", "b"));
    let begin = Instant::now();
    for second in 0..30 {
        let bytes = second * 20_000_000;
        report.progress_at(
            begin + Duration::from_secs(second),
            bytes as f64 / 2e9,
            bytes,
            2_000_000_000,
            &Text::new("a", "b"),
        );
    }
    let last = lines(&memory).pop().unwrap();
    assert_eq!(last["rate"], 20_000_000);
    // 2000 MB at 20 MB/s take 100 s, 29 are over; then 95 s for their place and 30 for the rest.
    let eta = last["eta"].as_u64().unwrap();
    assert!((190..205).contains(&eta), "{eta}");
}

#[test]
fn a_pause_does_not_turn_minutes_into_hours() {
    let (out, memory) = Out::memory();
    let mut report = Report::new(out, Cancel::default());
    report.set_shares(Shares::new(2_000_000_000, false, 0, 0));
    report.start(Step::System, &Text::new("a", "b"));
    let begin = Instant::now();
    for second in 0..180 {
        // 5 MB a second, then nothing for a minute.
        let bytes = second.min(120) * 5_000_000;
        let now = begin + Duration::from_secs(second);
        report.progress_at(now, bytes as f64 / 2e9, bytes, 2_000_000_000, &say());
    }
    let eta: Vec<u64> = lines(&memory).iter().map(|l| l["eta"].as_u64().unwrap()).collect();
    assert!(eta[..5].iter().all(|eta| *eta == 0), "{:?}", &eta[..5]);
    let (before, after) = (eta[120], eta[179]);
    assert!((380..430).contains(&before), "{before}");
    assert!(after < 3 * before, "{before} {after}");
}

fn say() -> Text {
    Text::new("a", "b")
}

#[test]
fn lines_do_not_come_faster_than_people_read() {
    let (out, memory) = Out::memory();
    let mut report = Report::new(out, Cancel::default());
    report.start(Step::System, &Text::new("a", "b"));
    let begin = Instant::now();
    for ms in (0..2000).step_by(50) {
        report.progress_at(begin + Duration::from_millis(ms), 0.1, 0, 0, &Text::new("a", "b"));
    }
    assert!(lines(&memory).len() <= 5);
}

#[test]
fn stops_when_nobody_listens() {
    struct Gone;
    impl std::io::Write for Gone {
        fn write(&mut self, _: &[u8]) -> std::io::Result<usize> {
            Err(std::io::ErrorKind::BrokenPipe.into())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    let cancel = Cancel::default();
    let mut report = Report::new(Out::new(Gone), cancel.clone());
    report.start(Step::Partition, &Text::new("a", "b"));
    assert!(cancel.is_set());
}
