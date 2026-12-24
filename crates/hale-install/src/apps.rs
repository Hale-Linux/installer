//! The applications: the catalogue the screens offer, and their installation into the new system.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use serde::Deserialize;

use crate::configure::VAR;
use crate::engine::{Done, Engine};
use crate::messages as say;
use crate::probe::online;
use crate::runner::{Cmd, Event, Flow, RunError};
use crate::storage::WORK;
use crate::text::Text;

/// The address of Flathub with its key, as Flathub gives it out. The key ends on 14 June 2027.
const REMOTE: &str = include_str!("../../../data/flathub.flatpakrepo");
/// The same in the new system, which is newer than this medium and may have the next key.
const NEWER_REMOTE: &str = "etc/flatpak/remotes.d/flathub.flatpakrepo";
const DOOR: &str = "https://dl.flathub.org/repo/config";
/// For applications that are not in the catalogue.
const USUAL_DOWNLOAD: u64 = 300_000_000;
const USUAL_INSTALLED: u64 = 800_000_000;
/// An installation that says nothing for so long is stuck.
const SILENCE: Duration = Duration::from_secs(600);
/// How often to ask for a lost connection, with 5 seconds between: two minutes for all
/// applications together.
pub const PATIENCE: u32 = 24;

#[derive(Debug, Deserialize)]
pub struct Catalogue {
    pub version: u32,
    /// The day the sizes were taken from Flathub.
    pub checked: String,
    pub groups: Vec<Group>,
    /// What applications bring with them and share. It is loaded with the first of them.
    pub shared: BTreeMap<String, Size>,
    pub apps: Vec<App>,
}

#[derive(Debug, Deserialize)]
pub struct Group {
    pub id: String,
    pub name: Text,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
pub struct Size {
    pub download: u64,
    pub installed: u64,
}

#[derive(Debug, Deserialize)]
pub struct App {
    pub id: String,
    pub group: String,
    pub name: String,
    pub line: Text,
    pub download: u64,
    pub installed: u64,
    /// Names in `shared`; the first one is the platform the application is built on.
    pub needs: Vec<String>,
    pub selected: bool,
}

impl Catalogue {
    /// The same file that is installed for the screens.
    #[must_use]
    pub fn built_in() -> &'static Self {
        static CATALOGUE: OnceLock<Catalogue> = OnceLock::new();
        CATALOGUE.get_or_init(|| {
            serde_json::from_str(include_str!("../../../data/apps.json"))
                .expect("the tests read this file, too")
        })
    }

    fn app(&self, id: &str) -> Option<&App> {
        self.apps.iter().find(|app| app.id == id)
    }

    /// The name people know, or the id when there is none.
    #[must_use]
    pub fn name<'a>(&'a self, id: &'a str) -> &'a str {
        self.app(id).map_or(id, |app| &app.name)
    }

    /// What each application adds when they are installed in this order.
    #[must_use]
    pub fn sizes(&self, ids: &[String]) -> Vec<Size> {
        let mut there = BTreeSet::new();
        ids.iter()
            .map(|id| {
                let Some(app) = self.app(id) else {
                    return Size { download: USUAL_DOWNLOAD, installed: USUAL_INSTALLED };
                };
                let mut size = Size { download: app.download, installed: app.installed };
                for part in app.needs.iter().filter(|part| there.insert(*part)) {
                    let part = self.shared.get(part);
                    size.download += part.map_or(0, |part| part.download);
                    size.installed += part.map_or(0, |part| part.installed);
                }
                size
            })
            .collect()
    }

    #[must_use]
    pub fn installed_size(&self, ids: &[String]) -> u64 {
        self.sizes(ids).iter().map(|s| s.installed).sum()
    }

    #[must_use]
    pub fn download_size(&self, ids: &[String]) -> u64 {
        self.sizes(ids).iter().map(|s| s.download).sum()
    }
}

/// Installs one application after the other. `keep` writes down which are still missing, after
/// each one, so that a power cut loses nothing. An application that fails is left for the first
/// start; so are all others when the person wants to stop or the connection does not come back:
/// the system itself is complete by now.
pub fn install(
    e: &mut Engine<'_>,
    deployment: &str,
    ids: &[String],
    language: &str,
    mut patience: u32,
    mut keep: impl FnMut(&mut Engine<'_>, &[String]) -> Done,
) -> Done<Vec<String>> {
    let mut missing = ids.to_vec();
    if ids.is_empty() || !prepare(e, deployment, language) {
        return Ok(missing);
    }
    let catalogue = Catalogue::built_in();
    let sizes = catalogue.sizes(ids);
    let total: u64 = sizes.iter().map(|s| s.download).sum();
    let mut before = 0;
    for (id, size) in ids.iter().zip(&sizes) {
        if e.cancel.is_set() {
            break;
        }
        let name = catalogue.name(id);
        let part = Part { before, size: size.download, total };
        match one(e, id, name, part, &mut patience) {
            Ok(()) => {
                missing.retain(|other| other != id);
                keep(e, &missing)?;
                e.report.say(&say::installed(name));
            }
            Err(RunError::Cancelled) => break,
            Err(why) => {
                e.log.line(&format!("{id} is left for the first start: {why}"));
                if patience == 0 && !online(e.runner, DOOR) {
                    e.log.line("no connection, so are the others");
                    break;
                }
                e.report.say(&say::app_failed(name));
            }
        }
        before += size.download;
    }
    Ok(missing)
}

/// All flatpak commands work on the new system, not on the live one.
fn flatpak() -> Cmd {
    Cmd::act("flatpak").env("FLATPAK_SYSTEM_DIR", format!("{VAR}/lib/flatpak")).long()
}

fn prepare(e: &mut Engine<'_>, deployment: &str, language: &str) -> bool {
    let (newer, file) =
        (format!("{deployment}/{NEWER_REMOTE}"), format!("{WORK}/flathub.flatpakrepo"));
    let add = |from| flatpak().args(["remote-add", "--system", "--if-not-exists", "flathub", from]);
    // The first one counts for ever: the installed system does not look at its own file again.
    if !e.files.is_file(&newer) || !e.try_run(&add(&newer)) {
        if let Err(why) = e.files.write(&file, REMOTE.as_bytes(), 0o644) {
            e.log.line(&format!("{file}: {why}"));
            return false;
        }
        if !e.try_run(&add(&file)) {
            return false;
        }
    }
    // Without this only the texts of the live system's language would be loaded.
    let languages = if language == "en" { "en".to_owned() } else { format!("{language};en") };
    e.try_run(&flatpak().args(["config", "--system", "--set", "extra-languages", &languages]));
    true
}

/// Where the current application is in the whole.
#[derive(Clone, Copy)]
struct Part {
    before: u64,
    size: u64,
    total: u64,
}

fn one(
    e: &mut Engine<'_>,
    id: &str,
    name: &str,
    part: Part,
    patience: &mut u32,
) -> Result<(), RunError> {
    let text = say::installing(name);
    let install = flatpak().args(["install", "--system", "--assumeyes", "flathub", id]);
    let mut tries = 0;
    loop {
        tries += 1;
        let mut work = Operations::default();
        let mut heard = Instant::now();
        let result = e.attempt(&install, &mut |report, event| {
            if let Event::Line(line) = event {
                heard = Instant::now();
                work.read(line);
            } else if heard.elapsed() > SILENCE {
                return Flow::Stop;
            }
            let bytes = part.before + (work.done() * part.size as f64) as u64;
            let done = bytes as f64 / part.total.max(1) as f64;
            report.progress(done, bytes, part.total, &text);
            Flow::On
        });
        match result {
            Ok(_) => return Ok(()),
            Err(why @ RunError::Failed(_)) if tries == 1 && !online(e.runner, DOOR) => {
                if !wait_for_connection(e, patience)? {
                    return Err(why);
                }
            }
            Err(why) => return Err(why),
        }
    }
}

/// Whether the connection has come back.
fn wait_for_connection(e: &mut Engine<'_>, patience: &mut u32) -> Result<bool, RunError> {
    while *patience > 0 {
        *patience -= 1;
        e.report.say(&say::offline());
        e.try_run(&Cmd::act("sleep").arg("5").long());
        if e.cancel.is_set() {
            return Err(RunError::Cancelled);
        }
        if online(e.runner, DOOR) {
            return Ok(true);
        }
    }
    Ok(false)
}

/// What flatpak prints without a terminal: first a table of what it will load, then lines such as
/// `Installing 5/7… ████ 17%  25.6 MB/s`.
#[derive(Debug, Default, PartialEq)]
struct Operations {
    sizes: Vec<f64>,
    current: usize,
    percent: f64,
}

impl Operations {
    fn read(&mut self, line: &str) {
        if let Some(size) = table_size(line) {
            self.sizes.push(size);
            return;
        }
        let working = ["Installing", "Updating"].iter().find_map(|w| line.strip_prefix(w));
        let Some(rest) = working else { return };
        let count = rest.trim_start().split('…').next().unwrap_or_default();
        let current =
            count.split_once('/').and_then(|(current, _)| current.trim().parse().ok()).unwrap_or(1);
        if current != self.current {
            self.current = current;
            self.percent = 0.0;
        }
        let percent =
            rest.split_whitespace().find_map(|word| word.strip_suffix('%')?.parse::<f64>().ok());
        // The numbers sometimes go back a little.
        self.percent = self.percent.max(percent.unwrap_or(0.0).min(100.0));
    }

    /// The finished part of this application, 0 to 1.
    fn done(&self) -> f64 {
        let whole: f64 = self.sizes.iter().sum();
        if self.current == 0 || whole <= 0.0 {
            return 0.0;
        }
        let before: f64 = self.sizes.iter().take(self.current - 1).sum();
        let now = self.sizes.get(self.current - 1).copied().unwrap_or(0.0);
        ((before + now * self.percent / 100.0) / whole).min(1.0)
    }
}

/// The columns are separated by tabs: number, mark, name, branch, what will be done, remote, and
/// the size, such as `< 435.0 MB`.
fn table_size(line: &str) -> Option<f64> {
    let (number, rest) = line.trim_start().split_once(".\t")?;
    number.trim().parse::<u32>().ok()?;
    let size = rest.rsplit('\t').next()?.trim_start_matches(['<', '≤', ' ']);
    let mut words = size.split_whitespace();
    let number: f64 = words.next()?.parse().ok()?;
    let unit = match words.next()? {
        "byte" | "bytes" => 1.0,
        "kB" => 1e3,
        "MB" => 1e6,
        "GB" => 1e9,
        _ => return None,
    };
    Some(number * unit)
}

#[cfg(test)]
#[path = "apps_tests.rs"]
mod tests;
