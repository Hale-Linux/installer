//! What Memo needs to think on this computer: some hundred megabytes, fetched by Memo's own setup. Only
//! for somebody who chose that and has a network, and whoever does not want to wait may skip it. Memo
//! fetches it by itself after the first start as well, so nothing here can spoil the installation.

use std::time::{Duration, Instant};

use serde::Deserialize;

use crate::engine::Engine;
use crate::files::Files;
use crate::messages as say;
use crate::plan::Plan;
use crate::probe::has_route;
use crate::report::Step;
use crate::runner::{Event, Flow, RunError};
use crate::target;

const PROGRAM: &str = "/usr/lib/memo/setup";
/// In the new system; everybody who uses the computer gets it from there.
const DATA: &str = "/var/lib/memo";
/// Somebody does not want to wait: `hale-install skip` puts this here.
const SKIP: &str = "/run/hale/install.skip";
const SILENCE: Duration = Duration::from_secs(90);
const PATIENCE: Duration = Duration::from_secs(1200);

/// One line of the program.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct News {
    event: String,
    done: u64,
    total: u64,
    code: String,
}

/// Whether the person chose a model on this computer and there is a network to fetch it from.
pub fn is_wanted(e: &Engine<'_>, plan: &Plan) -> bool {
    plan.memo.mode == "local" && (e.dry || has_route(&e.live))
}

/// Leaves the running step; without one it does nothing.
pub fn skip(live: &Files) -> Result<(), String> {
    live.write(SKIP, b"", 0o600).map_err(|why| format!("{SKIP}: {why}"))
}

pub fn run(e: &mut Engine<'_>, plan: &Plan, deployment: &str) {
    if !is_wanted(e, plan) {
        return;
    }
    if !e.dry && !e.files.is_file(&format!("{deployment}{PROGRAM}")) {
        return e.log.line("this system has no program to fetch the engine of Memo");
    }
    let _ = e.live.remove(SKIP);
    e.report.start(Step::Engine, &say::engine_fetching());
    let fetch = target::command(deployment, None).args([PROGRAM, "engine", "--data", DATA]).long();
    let (live, begin, mut heard) = (e.live.clone(), Instant::now(), Instant::now());
    let mut last = News::default();
    let result = e.attempt(&fetch, &mut |report, event| {
        if let Event::Line(line) = event {
            heard = Instant::now();
            if let Ok(news) = serde_json::from_str::<News>(line) {
                if news.event == "progress" && news.total > 0 {
                    let bytes = news.done.min(news.total);
                    let part = bytes as f64 / news.total as f64;
                    report.progress(part, bytes, news.total, &say::engine_fetching());
                }
                last = news;
            }
        } else if live.exists(SKIP) || heard.elapsed() > SILENCE || begin.elapsed() > PATIENCE {
            return Flow::Stop;
        }
        Flow::On
    });
    let _ = e.live.remove(SKIP);
    let is_there = result.is_ok() && last.event == "done";
    match result {
        Ok(_) if is_there => {}
        Ok(_) => e.log.line(&format!("the engine of Memo comes later: {}", last.code)),
        Err(RunError::Cancelled | RunError::Stopped) => {
            e.log.line("the engine of Memo comes later: skipped");
        }
        Err(why) => e.log.line(&format!("the engine of Memo comes later: {why}")),
    }
    e.report.done(&if is_there || e.dry { say::engine_done() } else { say::engine_later() });
}

#[cfg(test)]
#[path = "memo_engine_tests.rs"]
mod tests;
