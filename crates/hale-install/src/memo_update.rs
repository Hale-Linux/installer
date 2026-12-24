//! The newest Memo, fetched by the new system's own program. The system already carries a Memo, so
//! nothing here can spoil the installation: what does not work today is tried again every day.

use std::time::{Duration, Instant};

use serde::Deserialize;

use crate::engine::Engine;
use crate::messages as say;
use crate::probe::has_route;
use crate::report::{Report, Step};
use crate::runner::{Event, Flow, RunError};
use crate::target;

const PROGRAM: &str = "/usr/libexec/hale/hale-memo-update";
/// By this key the program knows a Memo that was published. The images without an address do not have it either:
/// there a new Memo comes with a new image.
const KEY: &str = "/usr/share/pki/hale/memo.pub";
/// The new system as seen from inside. With `/` the program would take it for one that is running, and
/// try to start the Memo it fetched; one that does not start here would never be tried again.
const ROOT: &str = "/proc/self/root";
/// The program itself gives up a connection after a minute and says so; this is for all the rest.
const SILENCE: Duration = Duration::from_secs(90);
/// Nobody waits longer than this for something that comes by itself later.
const PATIENCE: Duration = Duration::from_secs(600);
/// Most of the time there is nothing newer, and the answer comes at once: then nobody needs to hear of it.
const MOMENT: Duration = Duration::from_secs(1);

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
        if [PROGRAM, KEY].iter().any(|file| !e.files.is_file(&format!("{deployment}{file}"))) {
            return e.log.line("this system does not fetch a newer Memo");
        }
        if !has_route(&e.live) {
            return e.log.line("no network, so Memo stays as the system brings it");
        }
    }
    let mut shown = false;
    let mut show = |report: &mut Report| {
        if !shown {
            report.start(Step::Memo, &say::memo_fetching());
        }
        shown = true;
    };
    if e.dry {
        show(&mut e.report);
    }
    let update = target::command(deployment, None).args([PROGRAM, "--root", ROOT]).long();
    let (begin, mut heard) = (Instant::now(), Instant::now());
    let mut last = News::default();
    let result = e.attempt(&update, &mut |report, event| {
        if let Event::Line(line) = event {
            heard = Instant::now();
            // Anything else it prints is for the log.
            if let Ok(news) = serde_json::from_str::<News>(line) {
                if matches!(news.state.as_str(), "start" | "progress") {
                    show(report);
                }
                if news.state == "progress" && news.total > 0 {
                    let bytes = news.bytes.min(news.total);
                    let done = bytes as f64 / news.total as f64;
                    report.progress(done, bytes, news.total, &say::memo_fetching());
                }
                last = news;
            }
        } else if heard.elapsed() > SILENCE || begin.elapsed() > PATIENCE {
            return Flow::Stop;
        } else if begin.elapsed() > MOMENT {
            show(report);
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
    if shown {
        e.report.done(&text);
    }
}

#[cfg(test)]
#[path = "memo_update_tests.rs"]
mod tests;
