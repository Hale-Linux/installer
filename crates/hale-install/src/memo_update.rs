//! The newest Memo, fetched by the new system's own program. The system already carries a Memo, so
//! nothing here can spoil the installation: what does not work today is tried again every day.

use std::time::{Duration, Instant};

use serde::Deserialize;

use crate::engine::Engine;
use crate::messages as say;
use crate::probe::has_route;
use crate::report::Step;
use crate::runner::{Event, Flow, RunError};
use crate::target;

const PROGRAM: &str = "/usr/libexec/hale/hale-memo-update";
/// The new system as seen from inside. With `/` the program would take it for one that is running, and
/// try to start the Memo it fetched; one that does not start here would never be tried again.
const ROOT: &str = "/proc/self/root";
/// The program itself gives up a connection after a minute and says so; this is for all the rest.
const SILENCE: Duration = Duration::from_secs(90);
/// Nobody waits longer than this for something that comes by itself later.
const PATIENCE: Duration = Duration::from_secs(600);

/// One line of the program.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct News {
    state: String,
    version: String,
    bytes: u64,
    total: u64,
    reason: String,
}

impl News {
    /// The version goes onto the screen, so it has to look like one.
    fn version(&self) -> Option<&str> {
        let fits = |b: u8| b.is_ascii_alphanumeric() || b".-+".contains(&b);
        let version = self.version.as_str();
        let looks_right = (1..=32).contains(&version.len()) && version.bytes().all(fits);
        looks_right.then_some(version)
    }
}

pub fn run(e: &mut Engine<'_>, deployment: &str) {
    if !e.dry {
        if !e.files.is_file(&format!("{deployment}{PROGRAM}")) {
            return e.log.line("this system does not fetch a newer Memo");
        }
        if !has_route(&e.live) {
            return e.log.line("no network, so Memo stays as the system brings it");
        }
    }
    e.report.start(Step::Memo, &say::memo_fetching());
    let update = target::command(deployment, None).args([PROGRAM, "--root", ROOT]).long();
    let (begin, mut heard) = (Instant::now(), Instant::now());
    let mut last = News::default();
    let result = e.attempt(&update, &mut |report, event| {
        if let Event::Line(line) = event {
            heard = Instant::now();
            // Anything else it prints is for the log.
            if let Ok(news) = serde_json::from_str::<News>(line) {
                if news.state == "progress" && news.total > 0 {
                    let bytes = news.bytes.min(news.total);
                    let done = bytes as f64 / news.total as f64;
                    report.progress(done, bytes, news.total, &say::memo_fetching());
                }
                last = news;
            }
        } else if heard.elapsed() > SILENCE || begin.elapsed() > PATIENCE {
            return Flow::Stop;
        }
        Flow::On
    });
    let text = match (&result, last.version()) {
        (Ok(_), Some(version)) if last.state == "done" => say::memo_ready(version),
        _ => say::memo_kept(),
    };
    match result {
        Ok(_) if last.state == "done" => {}
        Ok(_) => e.log.line(&format!("Memo stays as it is: {}", last.reason)),
        // The system is complete, so somebody who stops now has it without the newest Memo.
        Err(RunError::Cancelled) => e.log.line("Memo stays as it is: stopped"),
        Err(why) => e.log.line(&format!("Memo stays as it is: {why}")),
    }
    e.report.done(&text);
}

#[cfg(test)]
#[path = "memo_update_tests.rs"]
mod tests;
