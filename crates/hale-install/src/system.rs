//! Puts the system on the disk with `bootc install to-filesystem`.

use std::collections::{BTreeMap, BTreeSet};
use std::time::{Duration, Instant};

use crate::boot;
use crate::engine::{Done, Engine, Stop};
use crate::files::Files;
use crate::image::{Found, Reference, Trouble};
use crate::messages as say;
use crate::plan::Plan;
use crate::probe::online;
use crate::runner::{Cmd, Event, Flow, PATH, RunError};
use crate::storage::{Devices, TARGET, WORK};
use crate::text::Text;

/// How often the download is taken up again after the connection was lost.
const ATTEMPTS: u32 = 6;
/// How often to ask for the connection before giving up, with 5 seconds between: 15 minutes.
const QUESTIONS: u32 = 180;
/// A download is dead when for so long nothing arrives and nothing is written.
const STALLED: Duration = Duration::from_secs(300);
/// How often to count what has arrived. It means to look at every process.
const COUNT: Duration = Duration::from_secs(1);
/// The part of this step that is the download; then comes putting the files in place and the
/// boot loader.
const DOWNLOAD: f64 = 0.84;
const DEPLOYED: f64 = 0.97;

/// Who installs the boot loader.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Loader {
    /// bootc, for UEFI and for old computers alike.
    Both,
    /// We do it afterwards, for UEFI alone.
    Later,
}

pub fn install(
    e: &mut Engine<'_>,
    plan: &Plan,
    found: &Found,
    devices: &Devices,
    loader: Loader,
) -> Done {
    prepare(e, plan)?;
    let mut attempt = 1;
    loop {
        let cmd = command(e, plan, found, devices, loader, attempt > 1);
        let why = match pull(e, &cmd, found.size, &devices.disk) {
            Ok(()) => return Ok(()),
            Err(RunError::Cancelled) => return Err(Stop::Cancelled),
            Err(why) => why,
        };
        let trouble = match &why {
            RunError::Stopped => Trouble::Connection,
            why => Trouble::of(&why.to_string()),
        };
        if trouble != Trouble::Connection || attempt == ATTEMPTS {
            return Err(e.fail(trouble.text(), &format!("bootc: {why}")));
        }
        e.log.line(&format!("attempt {attempt} lost the connection"));
        wait_for_connection(e, &found.door)?;
        attempt += 1;
    }
}

/// bootc insists on a `podman` even when it never has to keep a container image. A live system
/// without one gets this program under that name, see [`crate::podman`].
fn prepare(e: &mut Engine<'_>, plan: &Plan) -> Done {
    let failed = say::system_failed;
    let bin = format!("{WORK}/bin");
    let result = e.files.make_dir(&bin, 0o755);
    e.io(&bin, result, failed())?;
    if !has_podman(&e.live) {
        let own =
            std::env::current_exe().unwrap_or_else(|_| "/usr/libexec/hale/hale-install".into());
        let result = e.files.link(&own, &format!("{bin}/podman"));
        e.io("linking podman", result, failed())?;
    }
    if plan.image.insecure
        && let Some(address) = Reference::parse(&plan.image.source)
    {
        let registry = format!(
            "unqualified-search-registries = []\n\n[[registry]]\nlocation = \"{}\"\ninsecure = true\n",
            address.host
        );
        let result = e.files.write(&registries(), registry.as_bytes(), 0o644);
        e.io("registries.conf", result, failed())?;
    }
    Ok(())
}

fn has_podman(live: &Files) -> bool {
    PATH.split(':').any(|dir| live.is_file(&format!("{dir}/podman")))
}

fn registries() -> String {
    format!("{WORK}/registries.conf")
}

fn command(
    e: &Engine<'_>,
    plan: &Plan,
    found: &Found,
    devices: &Devices,
    loader: Loader,
    again: bool,
) -> Cmd {
    // bootc mounts the new disk a second time and leaves that behind. In a namespace of its own,
    // which it enters itself for other sources, such mounts end with it.
    let mut cmd = Cmd::act("unshare")
        .long()
        .env("PATH", format!("{WORK}/bin:{PATH}"))
        .args(["--mount", "--propagation", "slave"])
        .args(["bootc", "install", "to-filesystem"])
        .args(["--source-imgref", &found.source])
        .args(["--target-imgref", &plan.image.target])
        .args(["--root-mount-spec", &format!("UUID={}", devices.root_uuid)])
        .args(["--boot-mount-spec", &format!("UUID={}", devices.boot_uuid)]);
    for arg in boot::kernel_args(plan, devices, &e.live) {
        cmd = cmd.args(["--karg", &arg]);
    }
    cmd = match loader {
        Loader::Both => cmd.arg("--generic-image"),
        Loader::Later => cmd.args(["--bootloader", "none"]),
    };
    if again {
        // The layers that arrived before the connection was lost stay and are not loaded again.
        cmd = cmd.args(["--replace", "alongside"]);
    }
    if plan.image.insecure {
        cmd = cmd.env("CONTAINERS_REGISTRIES_CONF", registries());
    }
    // Our settings are still to be written, so the file system is closed later, by us.
    cmd.args(["--skip-finalize", TARGET])
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Stage {
    Download,
    Deploy,
    Loader,
}

fn pull(e: &mut Engine<'_>, cmd: &Cmd, total: u64, disk: &str) -> Result<(), RunError> {
    let live = e.live.clone();
    let counters = format!("/sys/class/block/{}/stat", disk.trim_start_matches("/dev/"));
    let mut meter = Meter::new(live.clone(), total);
    let mut stage = (Stage::Download, Instant::now());
    let mut pulse = Pulse::new(Instant::now());
    let mut counted: Option<Instant> = None;
    e.attempt(cmd, &mut |report, event| {
        match event {
            Event::Line(line) => {
                if let Some(missing) = missing_bytes(line) {
                    meter.begin(missing);
                    stage = (Stage::Download, Instant::now());
                } else if line.starts_with("Fetched layers") {
                    stage = (Stage::Deploy, Instant::now());
                } else if line.contains("Installing bootloader") {
                    stage = (Stage::Loader, Instant::now());
                }
            }
            Event::Tick(_) if counted.is_some_and(|when| when.elapsed() < COUNT) => {
                return Flow::On;
            }
            Event::Tick(bootc) => {
                counted = Some(Instant::now());
                let mut bytes = total;
                if stage.0 == Stage::Download {
                    bytes = meter.read(bootc);
                    let disk = live.read(&counters).unwrap_or_default();
                    if bytes >= total {
                        stage = (Stage::Deploy, Instant::now());
                    } else if pulse.is_gone(Instant::now(), bytes, disk) {
                        return Flow::Stop;
                    }
                }
                let (done, text) = position(stage.0, stage.1.elapsed(), bytes, total);
                report.progress(done, bytes, total, &text);
            }
        }
        Flow::On
    })
    .map(drop)
}

/// Notices a connection that is dead although nobody says so. A slow disk may need minutes for
/// what has arrived already, so its counters are signs of life as well.
struct Pulse {
    seen: (u64, String),
    since: Instant,
}

impl Pulse {
    fn new(now: Instant) -> Self {
        Self { seen: (0, String::new()), since: now }
    }

    fn is_gone(&mut self, now: Instant, bytes: u64, disk: String) -> bool {
        let seen = (bytes, disk);
        if seen != self.seen {
            *self = Self { seen, since: now };
        }
        now.duration_since(self.since) > STALLED
    }
}

/// `layers already present: 12; layers needed: 84 (2.1 GB)`: printed at the start of every
/// attempt, also of those bootc makes by itself.
fn missing_bytes(line: &str) -> Option<u64> {
    let (_, rest) = line.strip_prefix("layers already present: ")?.split_once('(')?;
    let mut words = rest.trim_end_matches(')').split_whitespace();
    let number: f64 = words.next()?.parse().ok()?;
    let unit = match words.next()? {
        "byte" | "bytes" => 1.0,
        "kB" => 1e3,
        "MB" => 1e6,
        "GB" => 1e9,
        "TB" => 1e12,
        _ => return None,
    };
    Some((number * unit) as u64)
}

/// How far this step is. Nobody says how long the last two parts take, so they approach their
/// end more and more slowly.
fn position(stage: Stage, since: Duration, bytes: u64, total: u64) -> (f64, Text) {
    let approach = |usual: f64| 1.0 - (-since.as_secs_f64() / usual).exp();
    match stage {
        Stage::Download => (DOWNLOAD * bytes as f64 / total.max(1) as f64, say::downloading()),
        Stage::Deploy => (DOWNLOAD + (DEPLOYED - DOWNLOAD) * approach(40.0), say::deploying()),
        Stage::Loader => (DEPLOYED + (1.0 - DEPLOYED) * approach(10.0), say::boot_loader()),
    }
}

/// Counts what `skopeo` hands to bootc. bootc itself reports nothing without a terminal, but the
/// kernel knows how much each process has written.
struct Meter {
    live: Files,
    total: u64,
    /// On the disk before the current attempt.
    present: u64,
    /// What each process has written, and what of it belongs to earlier attempts.
    written: BTreeMap<u32, u64>,
    earlier: BTreeMap<u32, u64>,
}

impl Meter {
    fn new(live: Files, total: u64) -> Self {
        Self { live, total, present: 0, written: BTreeMap::new(), earlier: BTreeMap::new() }
    }

    /// A new attempt starts, with so many bytes missing.
    fn begin(&mut self, missing: u64) {
        self.present = self.total.saturating_sub(missing);
        self.earlier = self.written.clone();
    }

    fn read(&mut self, bootc: u32) -> u64 {
        for process in below(&self.live, bootc) {
            let io = self.live.read(&format!("/proc/{process}/io")).unwrap_or_default();
            let written =
                io.lines().find_map(|line| line.strip_prefix("wchar: ")?.trim().parse().ok());
            if let Some(written) = written {
                self.written.insert(process, written);
            }
        }
        let now: u64 = self
            .written
            .iter()
            .map(|(id, bytes)| bytes.saturating_sub(self.earlier.get(id).copied().unwrap_or(0)))
            .sum();
        (self.present + now).min(self.total)
    }
}

/// All `skopeo` processes started by this process or by one of its children.
fn below(live: &Files, top: u32) -> Vec<u32> {
    let mut children: BTreeMap<u32, Vec<(u32, bool)>> = BTreeMap::new();
    for name in live.list("/proc") {
        let Ok(id) = name.parse::<u32>() else {
            continue;
        };
        let Ok(stat) = live.read(&format!("/proc/{id}/stat")) else {
            continue;
        };
        // `123 (name with ) in it) S 1 …`
        let Some((name, rest)) = stat.rsplit_once(") ") else {
            continue;
        };
        let parent = rest.split(' ').nth(1).and_then(|p| p.parse().ok());
        if let Some(parent) = parent {
            let is_skopeo = name.ends_with("(skopeo");
            children.entry(parent).or_default().push((id, is_skopeo));
        }
    }
    let (mut found, mut done, mut todo) = (Vec::new(), BTreeSet::new(), vec![top]);
    while let Some(parent) = todo.pop() {
        if !done.insert(parent) {
            continue;
        }
        for (id, is_skopeo) in children.get(&parent).into_iter().flatten() {
            if *is_skopeo {
                found.push(*id);
            }
            todo.push(*id);
        }
    }
    found
}

fn wait_for_connection(e: &mut Engine<'_>, door: &str) -> Done {
    for _ in 0..QUESTIONS {
        e.report.say(&say::offline());
        e.go_on()?;
        if online(e.runner, door) {
            return Ok(());
        }
        e.try_run(&Cmd::act("sleep").arg("5").long());
    }
    Err(e.fail(say::no_connection(), "the connection did not come back"))
}

#[cfg(test)]
#[path = "system_tests.rs"]
mod tests;
