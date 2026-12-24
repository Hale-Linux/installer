//! What the tests share: a place for files, recorded answers, and runners that start nothing.

mod computer;
mod parts;

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::{AtomicU32, Ordering};

use crate::cancel::Cancel;
use crate::engine::Engine;
use crate::files::Files;
use crate::log::Log;
use crate::out::{Memory, Out};
use crate::report::Report;
use crate::runner::{Answer, Cmd, Event, Flow, RunError, Runner};

pub use computer::{Computer, STRAY, is_bootc};
pub use parts::{Disk, Trap};

/// What the registry of the tests answers: three layers, two of them the same.
pub const MANIFEST: &str = r#"{"schemaVersion":2,"mediaType":"application/vnd.oci.image.manifest.v1+json",
"config":{"mediaType":"application/vnd.oci.image.config.v1+json","digest":"sha256:01","size":9000},
"layers":[{"digest":"sha256:02","size":1500000000},{"digest":"sha256:03","size":900000000},
{"digest":"sha256:02","size":1500000000}]}"#;

/// A directory that is the root of a pretended system and is gone after the test.
pub struct Place(PathBuf, bool);

impl Place {
    pub fn new() -> Self {
        static COUNT: AtomicU32 = AtomicU32::new(0);
        let count = COUNT.fetch_add(1, Ordering::Relaxed);
        let path =
            std::env::temp_dir().join(format!("hale-install-{}-{count}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).unwrap();
        Self(path, true)
    }

    /// The same directory for somebody else, who leaves it there.
    pub fn same(other: &Self) -> Self {
        Self(other.0.clone(), false)
    }

    pub fn files(&self) -> Files {
        Files::new(&self.0)
    }

    /// Writes a file and the directories above it.
    pub fn put(&self, path: &str, content: &str) {
        let files = self.files();
        let (dir, _) = path.rsplit_once('/').unwrap();
        files.make_dir(dir, 0o755).unwrap();
        files.write(path, content.as_bytes(), 0o644).unwrap();
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        if self.1 {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
}

/// A recorded answer from `tests/fixtures`.
pub fn fixture(name: &str) -> String {
    let path = format!("{}/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"));
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"))
}

/// Ids that count up, so that tests know them.
pub fn ids() -> impl FnMut() -> String {
    let mut count = 0;
    move || {
        count += 1;
        format!("00000000-0000-4000-8000-{count:012}")
    }
}

/// What a pretended program does.
pub enum Reply {
    Text(String),
    /// Prints these lines and ends well.
    Lines(Vec<String>),
    /// Prints this and ends with an error.
    Fail(String),
}

/// What a test wants a program to do, when it has an opinion.
pub type Answers = Box<dyn FnMut(&Cmd) -> Option<Reply>>;

/// Answers with the last rule whose beginning fits the command line. Programs that change
/// something succeed without a rule, programs that look for something find nothing.
#[derive(Default)]
pub struct Fake {
    rules: Vec<(String, Answers)>,
    pub seen: Rc<RefCell<Vec<String>>>,
    pub cancel: Cancel,
}

impl Fake {
    pub fn on(&mut self, begin: &str, mut reply: impl FnMut(&Cmd) -> Reply + 'static) {
        self.sometimes(begin, move |cmd| Some(reply(cmd)));
    }

    /// The rule may pass; then an older one is asked.
    pub fn sometimes(&mut self, begin: &str, reply: impl FnMut(&Cmd) -> Option<Reply> + 'static) {
        self.rules.insert(0, (begin.into(), Box::new(reply)));
    }

    fn reply(&mut self, cmd: &Cmd) -> Option<Reply> {
        let line = bare(cmd);
        self.seen.borrow_mut().push(line.clone());
        let mut rules = self.rules.iter_mut();
        rules.find_map(|(begin, rule)| line.starts_with(begin.as_str()).then(|| rule(cmd))?)
    }
}

/// The command line without its environment.
pub fn bare(cmd: &Cmd) -> String {
    Cmd { env: Vec::new(), ..cmd.clone() }.to_string()
}

impl Runner for Fake {
    fn run(
        &mut self,
        cmd: &Cmd,
        watch: &mut dyn FnMut(Event<'_>) -> Flow,
    ) -> Result<Answer, RunError> {
        if cmd.long && self.cancel.is_set() {
            return Err(RunError::Cancelled);
        }
        let reply = self.reply(cmd);
        // As with a real program: it is ended when the person stops the installation meanwhile.
        if cmd.long && self.cancel.is_set() {
            return Err(RunError::Cancelled);
        }
        play(cmd, reply, watch)
    }
}

/// Does what a real runner does with the output of a program.
fn play(
    cmd: &Cmd,
    reply: Option<Reply>,
    watch: &mut dyn FnMut(Event<'_>) -> Flow,
) -> Result<Answer, RunError> {
    let ok = |text: String| Ok(Answer { code: 0, text });
    let fail = |text: String| Err(RunError::Failed(Answer { code: 1, text }));
    match reply {
        Some(Reply::Text(text)) => ok(text),
        Some(Reply::Lines(lines)) => {
            for line in &lines {
                if watch(Event::Line(line)) == Flow::Stop {
                    return Err(RunError::Stopped);
                }
            }
            if watch(Event::Tick(1)) == Flow::Stop {
                return Err(RunError::Stopped);
            }
            ok(lines.join("\n"))
        }
        Some(Reply::Fail(text)) => {
            watch(Event::Line(&text));
            fail(text)
        }
        None if cmd.changes => ok(String::new()),
        None => fail("nobody told what to answer".into()),
    }
}

/// An engine over a pretended system. The memories hold the lines for the screens and the log.
pub fn engine<'a>(
    place: &Place,
    runner: &'a mut dyn Runner,
    cancel: Cancel,
) -> (Engine<'a>, Memory, Memory) {
    let (out, lines) = Out::memory();
    let log = Memory::default();
    let engine = Engine {
        live: place.files(),
        files: place.files(),
        runner,
        report: Report::new(out, cancel.clone()),
        log: Log::to_writer(log.clone()),
        cancel,
        id: Box::new(ids()),
        dry: false,
    };
    (engine, lines, log)
}
