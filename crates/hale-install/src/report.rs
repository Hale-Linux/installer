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
    Apps,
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

/// How much of the whole each step is, by the amount of work in it.
#[derive(Clone, Copy, Debug)]
pub struct Shares([f64; 6]);

impl Shares {
    /// Work is counted in MB to download; the steps without a download get what they take on an
    /// ordinary connection.
    #[must_use]
    pub fn new(system: u64, apps: u64, count: usize) -> Self {
        let mb = |bytes: u64| bytes as f64 / 1e6;
        let apps = if count == 0 { 1.0 } else { mb(apps) + 40.0 * count as f64 };
        let work = [40.0, 80.0, mb(system).max(500.0) * 1.2, 40.0, apps, 90.0];
        let sum: f64 = work.iter().sum();
        Self(work.map(|w| w / sum))
    }

    fn before(&self, step: Step) -> f64 {
        self.0[..step as usize].iter().sum()
    }

    fn of(&self, step: Step) -> f64 {
        self.0[step as usize]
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
    overall: f64,
    bytes: Speed,
    pace: Speed,
    /// When the first progress was reported, and how far it was.
    begin: Option<(Instant, f64)>,
    last: Option<Instant>,
}

impl Report {
    #[must_use]
    pub fn new(out: Out, cancel: Cancel) -> Self {
        Self {
            out,
            cancel,
            dry: false,
            shares: Shares::new(0, 0, 0),
            step: Step::Partition,
            overall: 0.0,
            bytes: Speed::default(),
            pace: Speed::default(),
            begin: None,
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
        self.bytes = Speed::default();
        self.last = None;
        self.reach(0.0);
        self.write(State::Start, 0, 0, 0, 0, text);
    }

    /// `done` is the finished part of this step, 0 to 1.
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

    /// Seconds, 0 while nobody can know. A part with many small files holds the download up for a
    /// while, so the speed of the last minute counts only as much as that of the whole time.
    fn time_left(&mut self, now: Instant) -> u64 {
        let lately = self.pace.add(now, self.overall, Duration::from_secs(60));
        let (since, from) = *self.begin.get_or_insert((now, self.overall));
        let seconds = now.duration_since(since).as_secs_f64();
        if seconds < 5.0 {
            return 0;
        }
        let pace = f64::midpoint(lately, (self.overall - from) / seconds);
        if pace > 1e-7 { ((1.0 - self.overall) / pace).min(86_400.0) as u64 } else { 0 }
    }

    /// Something to say between two progress lines, whenever the last one was.
    pub fn say(&mut self, text: &Text) {
        self.write(State::Progress, 0, 0, 0, 0, text);
    }

    pub fn done(&mut self, text: &Text) {
        self.reach(1.0);
        self.write(State::Done, 0, 0, 0, 0, text);
    }

    pub fn failed(&mut self, text: &Text) {
        self.write(State::Failed, 0, 0, 0, 0, text);
    }

    fn reach(&mut self, done: f64) {
        let done = done.clamp(0.0, 1.0);
        let overall = self.shares.before(self.step) + self.shares.of(self.step) * done;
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
        report.set_shares(Shares::new(2_500_000_000, 400_000_000, 2));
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
        // Most of the time goes into the download.
        assert!(report.shares.of(Step::System) > 0.7);
    }

    #[test]
    fn rate_and_time_left() {
        let (out, memory) = Out::memory();
        let mut report = Report::new(out, Cancel::default());
        report.set_shares(Shares::new(2_000_000_000, 0, 0));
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
        // 2000 MB at 20 MB/s take 100 s, 29 are over; the steps after it add a little.
        let eta = last["eta"].as_u64().unwrap();
        assert!((70..95).contains(&eta), "{eta}");
    }

    #[test]
    fn a_pause_does_not_turn_minutes_into_hours() {
        let (out, memory) = Out::memory();
        let mut report = Report::new(out, Cancel::default());
        report.set_shares(Shares::new(2_000_000_000, 0, 0));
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
        assert!((250..350).contains(&before), "{before}");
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
