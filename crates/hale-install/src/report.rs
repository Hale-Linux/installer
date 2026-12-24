//! Progress for the screens: one JSON object per line.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use serde::Serialize;

use crate::cancel::Cancel;
use crate::out::Out;
use crate::text::Text;

pub const LOG: &str = "/run/hale/install.log";
/// More lines would only cost the screens work.
const PAUSE: Duration = Duration::from_millis(500);

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Step {
    Partition,
    Format,
    System,
    Configure,
    Memo,
    Apps,
    /// What Memo needs to think on this computer; only when that was chosen.
    Engine,
    Finish,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum State {
    Start,
    Progress,
    Done,
    Failed,
}

#[derive(Serialize)]
struct Line<'a> {
    step: Step,
    state: State,
    overall: f64,
    bytes: u64,
    total: u64,
    rate: u64,
    eta: u64,
    text: &'a Text,
    log: &'static str,
}

/// The pieces of the work in their order. The step `system` consists of three.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Piece {
    Partition,
    Format,
    Download,
    Deploy,
    Loader,
    Configure,
    Memo,
    Apps,
    Engine,
    Finish,
}

impl Step {
    /// Its first and its last piece.
    fn pieces(self) -> (Piece, Piece) {
        let one = |piece| (piece, piece);
        match self {
            Self::Partition => one(Piece::Partition),
            Self::Format => one(Piece::Format),
            Self::System => (Piece::Download, Piece::Loader),
            Self::Configure => one(Piece::Configure),
            Self::Memo => one(Piece::Memo),
            Self::Apps => one(Piece::Apps),
            Self::Engine => one(Piece::Engine),
            Self::Finish => one(Piece::Finish),
        }
    }
}

/// How many seconds each piece takes on an ordinary computer with an ordinary connection. The
/// numbers are from whole installations; how fast a download really is shows on the way.
#[derive(Clone, Copy, Debug)]
pub struct Shares {
    seconds: [f64; 10],
    /// The system comes from the medium, so its speed says nothing about the connection.
    here: bool,
}

impl Shares {
    #[must_use]
    pub fn new(system: u64, here: bool, apps: u64, count: usize) -> Self {
        /// Bytes per second.
        const CONNECTION: f64 = 12e6;
        const MEDIUM: f64 = 40e6;
        const DEPLOYING: f64 = 21e6;
        /// Mostly the newest one is there already, and otherwise it is small.
        const MEMO: f64 = 0.5;
        let system = (system as f64).max(500e6);
        let download = system / if here { MEDIUM } else { CONNECTION };
        let apps = if count == 0 { 0.5 } else { apps as f64 / CONNECTION + 4.0 * count as f64 };
        Self {
            seconds: [3.0, 5.0, download, system / DEPLOYING, 10.0, 5.0, MEMO, apps, 0.0, 15.0],
            here,
        }
    }

    /// The part of Memo that thinks on this computer is fetched as well.
    #[must_use]
    pub fn with_engine(mut self) -> Self {
        /// About 400 MB.
        const ENGINE: f64 = 35.0;
        self.seconds[Piece::Engine as usize] = ENGINE;
        self
    }

    fn of(&self, piece: Piece) -> f64 {
        self.seconds[piece as usize]
    }

    fn before(&self, piece: Piece) -> f64 {
        self.seconds[..piece as usize].iter().sum()
    }

    fn all(&self) -> f64 {
        self.seconds.iter().sum()
    }
}

/// Speed over the last while, from values that only grow.
#[derive(Default)]
struct Speed(VecDeque<(Instant, f64)>);

impl Speed {
    fn add(&mut self, now: Instant, value: f64, span: Duration) -> f64 {
        if self.0.back().is_some_and(|(_, last)| value < *last) {
            self.0.clear();
        }
        self.0.push_back((now, value));
        while self.0.len() > 2 && now.duration_since(self.0[1].0) >= span {
            self.0.pop_front();
        }
        let (first, begin) = self.0[0];
        let seconds = now.duration_since(first).as_secs_f64();
        if seconds < 1.0 { 0.0 } else { (value - begin) / seconds }
    }
}

pub struct Report {
    out: Out,
    /// Set when the screens are gone.
    cancel: Cancel,
    dry: bool,
    shares: Shares,
    pub step: Step,
    piece: Piece,
    /// The finished part of this piece, 0 to 1.
    part: f64,
    overall: f64,
    bytes: Speed,
    /// Of the running download: when it was first heard of and how far it was, and how much of its
    /// expected time passes in a second.
    begin: Option<(Instant, f64)>,
    lately: Speed,
    pace: Option<f64>,
    last: Option<Instant>,
}

impl Report {
    #[must_use]
    pub fn new(out: Out, cancel: Cancel) -> Self {
        Self {
            out,
            cancel,
            dry: false,
            shares: Shares::new(0, false, 0, 0),
            step: Step::Partition,
            piece: Piece::Partition,
            part: 0.0,
            overall: 0.0,
            bytes: Speed::default(),
            begin: None,
            lately: Speed::default(),
            pace: None,
            last: None,
        }
    }

    /// In a dry run the steps are headings between the commands.
    #[must_use]
    pub fn dry(mut self) -> Self {
        self.dry = true;
        self
    }

    pub fn set_shares(&mut self, shares: Shares) {
        self.shares = shares;
    }

    pub fn start(&mut self, step: Step, text: &Text) {
        self.step = step;
        self.piece = step.pieces().0;
        self.bytes = Speed::default();
        (self.begin, self.lately) = (None, Speed::default());
        self.last = None;
        self.reach(0.0);
        self.write(State::Start, 0, 0, 0, 0, text);
    }

    /// The same for one piece of a step that has several.
    pub fn progress_in(&mut self, piece: Piece, done: f64, bytes: u64, total: u64, text: &Text) {
        self.piece = piece;
        self.progress(done, bytes, total, text);
    }

    /// Something that does not say how far it is comes closer to its end more and more slowly.
    pub fn wait(&mut self, piece: Piece, since: Duration, bytes: u64, total: u64, text: &Text) {
        self.piece = piece;
        self.progress(self.expected(since), bytes, total, text);
    }

    fn expected(&self, since: Duration) -> f64 {
        1.0 - (-since.as_secs_f64() / self.shares.of(self.piece)).exp()
    }

    /// `done` is the finished part of the piece that is worked on, 0 to 1.
    pub fn progress(&mut self, done: f64, bytes: u64, total: u64, text: &Text) {
        self.progress_at(Instant::now(), done, bytes, total, text);
    }

    fn progress_at(&mut self, now: Instant, done: f64, bytes: u64, total: u64, text: &Text) {
        if self.last.is_some_and(|last| now.duration_since(last) < PAUSE) {
            return;
        }
        self.last = Some(now);
        self.reach(done);
        let rate = self.bytes.add(now, bytes as f64, Duration::from_secs(8));
        let eta = self.time_left(now);
        self.write(State::Progress, bytes, total, rate as u64, eta, text);
    }

    /// Seconds, 0 while nobody can know. What comes over a network takes as long as it does now, the
    /// rest as long as it usually does. A part with many small files holds a download up for a
    /// while, so the speed of the last minute counts only as much as that of the whole time.
    fn time_left(&mut self, now: Instant) -> u64 {
        let expected = self.shares.of(self.piece);
        if matches!(self.piece, Piece::Download | Piece::Apps) {
            let done = expected * self.part;
            let lately = self.lately.add(now, done, Duration::from_secs(60));
            let (since, from) = *self.begin.get_or_insert((now, done));
            let seconds = now.duration_since(since).as_secs_f64();
            if seconds >= 5.0 {
                self.pace = Some(f64::midpoint(lately, (done - from) / seconds).max(1e-4));
            }
        }
        let Some(pace) = self.pace else { return 0 };
        let apps = self.shares.of(Piece::Apps);
        let after = self.shares.all() - self.shares.before(self.piece) - expected;
        let left = expected * (1.0 - self.part);
        let left = match self.piece {
            Piece::Apps => left / pace + after,
            Piece::Download if self.shares.here => left / pace + after,
            Piece::Download => left / pace + (after - apps) + apps / pace,
            Piece::Deploy | Piece::Loader if !self.shares.here => {
                left + (after - apps) + apps / pace
            }
            _ => left + after,
        };
        left.min(86_400.0) as u64
    }

    /// Something to say between two progress lines, whenever the last one was.
    pub fn say(&mut self, text: &Text) {
        self.write(State::Progress, 0, 0, 0, 0, text);
    }

    pub fn done(&mut self, text: &Text) {
        self.piece = self.step.pieces().1;
        self.reach(1.0);
        self.write(State::Done, 0, 0, 0, 0, text);
    }

    pub fn failed(&mut self, text: &Text) {
        self.write(State::Failed, 0, 0, 0, 0, text);
    }

    fn reach(&mut self, done: f64) {
        self.part = done.clamp(0.0, 1.0);
        let shares = &self.shares;
        let overall = shares.before(self.piece) + shares.of(self.piece) * self.part;
        let overall = overall / shares.all();
        // A display that goes back makes people doubt it.
        self.overall = self.overall.max(overall).min(1.0);
    }

    fn write(&mut self, state: State, bytes: u64, total: u64, rate: u64, eta: u64, text: &Text) {
        if self.dry {
            if state != State::Progress {
                self.out.line(&format!("# {:?} {state:?}: {}", self.step, text.en).to_lowercase());
            }
            return;
        }
        let line = Line {
            step: self.step,
            state,
            overall: (self.overall * 10_000.0).round() / 10_000.0,
            bytes,
            total,
            rate,
            eta,
            text,
            log: LOG,
        };
        let line = serde_json::to_string(&line).unwrap_or_default();
        if !self.out.line(&line) {
            self.cancel.set();
        }
    }
}

#[cfg(test)]
mod tests {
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
            for field in
                ["step", "state", "overall", "bytes", "total", "rate", "eta", "text", "log"]
            {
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
}
