//! The one place that starts other programs. Tests put their own runner here.

use std::collections::VecDeque;
use std::fmt;
use std::io::{BufReader, Read, Write};
use std::os::unix::process::CommandExt;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::{Duration, Instant};

use rustix::process::{Pid, Signal, kill_process_group, test_kill_process_group};

use crate::cancel::Cancel;
use crate::log::Log;
use crate::plan::Secret;

pub const PATH: &str = "/usr/sbin:/usr/bin:/sbin:/bin";
/// How often a running program is looked at.
const TICK: Duration = Duration::from_millis(400);
/// How long a program may take to end after it was asked to.
const PATIENCE: Duration = Duration::from_secs(10);
/// How long it may take after it was ended for certain.
const LAST_MOMENT: Duration = Duration::from_secs(3);
/// The last lines are kept to explain a failure.
const TAIL: usize = 40;
const MAX_CAPTURE: u64 = 64 << 20;

/// What a program gets on its standard input.
#[derive(Clone, Debug)]
pub enum Input {
    /// May be shown and logged.
    Script(String),
    /// Never shown and never logged.
    Secret(Secret),
}

impl Input {
    fn bytes(&self) -> &[u8] {
        match self {
            Self::Script(script) => script.as_bytes(),
            Self::Secret(secret) => secret.reveal().as_bytes(),
        }
    }
}

/// A program with its arguments, as it would be typed.
#[derive(Clone, Debug)]
pub struct Cmd {
    pub program: String,
    pub args: Vec<String>,
    pub env: Vec<(String, String)>,
    pub input: Option<Input>,
    /// False for programs that only look; those also run in a dry run.
    pub changes: bool,
    /// Long work that ends when the installation is stopped. Everything else is left to finish.
    pub long: bool,
    /// After this it is ended, for a program nobody here can vouch for.
    pub limit: Option<Duration>,
}

impl Cmd {
    fn new(program: &str, changes: bool) -> Self {
        Self {
            program: program.into(),
            args: Vec::new(),
            env: Vec::new(),
            input: None,
            changes,
            long: false,
            limit: None,
        }
    }

    /// A program that changes something.
    #[must_use]
    pub fn act(program: &str) -> Self {
        Self::new(program, true)
    }

    /// A program that only looks. Its output is kept whole and not logged.
    #[must_use]
    pub fn look(program: &str) -> Self {
        Self::new(program, false)
    }

    #[must_use]
    pub fn arg(mut self, arg: impl Into<String>) -> Self {
        self.args.push(arg.into());
        self
    }

    #[must_use]
    pub fn args<S: Into<String>>(mut self, args: impl IntoIterator<Item = S>) -> Self {
        self.args.extend(args.into_iter().map(Into::into));
        self
    }

    #[must_use]
    pub fn env(mut self, name: &str, value: impl Into<String>) -> Self {
        self.env.push((name.into(), value.into()));
        self
    }

    #[must_use]
    pub fn script(mut self, script: String) -> Self {
        self.input = Some(Input::Script(script));
        self
    }

    #[must_use]
    pub fn secret(mut self, secret: &Secret) -> Self {
        self.input = Some(Input::Secret(secret.clone()));
        self
    }

    #[must_use]
    pub fn long(mut self) -> Self {
        self.long = true;
        self
    }

    #[must_use]
    pub fn within(mut self, limit: Duration) -> Self {
        self.limit = Some(limit);
        self
    }
}

impl fmt::Display for Cmd {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (name, value) in &self.env {
            write!(f, "{name}={} ", quoted(value))?;
        }
        f.write_str(&quoted(&self.program))?;
        for arg in &self.args {
            write!(f, " {}", quoted(arg))?;
        }
        Ok(())
    }
}

/// Quotes a word for a shell, only when it needs it.
fn quoted(word: &str) -> String {
    let plain = !word.is_empty()
        && word.bytes().all(|b| b.is_ascii_alphanumeric() || b"_@%+=:,./-".contains(&b));
    if plain { word.into() } else { format!("'{}'", word.replace('\'', r"'\''")) }
}

/// What a program answered. For a program that only looks, `text` is its whole output, otherwise
/// the last lines it printed.
#[derive(Clone, Debug, Default)]
pub struct Answer {
    pub code: i32,
    pub text: String,
}

#[derive(Debug)]
pub enum RunError {
    /// The program could not be started.
    Missing(String),
    /// It ended with an error; the last lines say why.
    Failed(Answer),
    /// The installation is being stopped.
    Cancelled,
    /// The one who watched it told it to stop.
    Stopped,
}

impl fmt::Display for RunError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Missing(why) => write!(f, "cannot start: {why}"),
            Self::Failed(answer) => write!(f, "ended with {}: {}", answer.code, answer.text.trim()),
            Self::Cancelled => f.write_str("cancelled"),
            Self::Stopped => f.write_str("stopped"),
        }
    }
}

/// What happens while a program runs.
pub enum Event<'a> {
    Line(&'a str),
    /// Comes several times a second, with the id of the program.
    Tick(u32),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Flow {
    On,
    Stop,
}

pub trait Runner {
    /// Runs a program to its end. `watch` sees its lines and may stop it.
    fn run(
        &mut self,
        cmd: &Cmd,
        watch: &mut dyn FnMut(Event<'_>) -> Flow,
    ) -> Result<Answer, RunError>;

    /// The same, without anybody watching.
    fn call(&mut self, cmd: &Cmd) -> Result<Answer, RunError> {
        self.run(cmd, &mut |_| Flow::On)
    }
}

/// Really runs programs.
pub struct System {
    pub log: Log,
    pub cancel: Cancel,
}

enum Piece {
    Line(String),
    Whole(Vec<u8>),
}

impl Runner for System {
    fn run(
        &mut self,
        cmd: &Cmd,
        watch: &mut dyn FnMut(Event<'_>) -> Flow,
    ) -> Result<Answer, RunError> {
        if cmd.long && self.cancel.is_set() {
            return Err(RunError::Cancelled);
        }
        self.log.line(&format!("$ {cmd}"));
        if let Some(Input::Script(script)) = &cmd.input {
            for line in script.lines() {
                self.log.line(&format!("  < {line}"));
            }
        }
        let begin = Instant::now();
        let mut child = start(cmd).map_err(|e| {
            self.log.line(&format!("  cannot start: {e}"));
            RunError::Missing(format!("{}: {e}", cmd.program))
        })?;
        let (to, from) = channel();
        if let Some(stdout) = child.stdout.take() {
            let to = to.clone();
            if cmd.changes {
                std::thread::spawn(move || send_lines(stdout, &to));
            } else {
                std::thread::spawn(move || send_whole(stdout, &to));
            }
        }
        if let Some(stderr) = child.stderr.take() {
            std::thread::spawn(move || send_lines(stderr, &to));
        }
        let answer = self.follow(cmd, &mut child, &from, watch)?;
        let seconds = begin.elapsed().as_secs_f32();
        if answer.code == 0 {
            if seconds > 1.0 {
                self.log.line(&format!("  took {seconds:.1} s"));
            }
            Ok(answer)
        } else {
            self.log.line(&format!("  ended with {} after {seconds:.1} s", answer.code));
            Err(RunError::Failed(answer))
        }
    }
}

fn start(cmd: &Cmd) -> std::io::Result<Child> {
    let mut command = Command::new(&cmd.program);
    command
        .args(&cmd.args)
        .env_clear()
        .env("PATH", PATH)
        .env("HOME", "/root")
        .env("LC_ALL", "C.UTF-8")
        .stdin(if cmd.input.is_some() { Stdio::piped() } else { Stdio::null() })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .current_dir("/")
        // A group of its own, so that everything it started can be ended with it.
        .process_group(0);
    for proxy in ["http_proxy", "https_proxy", "no_proxy", "HTTP_PROXY", "HTTPS_PROXY", "NO_PROXY"]
    {
        if let Some(value) = std::env::var_os(proxy) {
            command.env(proxy, value);
        }
    }
    command.envs(cmd.env.iter().map(|(name, value)| (name, value)));
    let mut child = command.spawn()?;
    if let (Some(input), Some(mut stdin)) = (&cmd.input, child.stdin.take()) {
        // A program that ends without reading says so itself.
        let _ = stdin.write_all(input.bytes());
    }
    Ok(child)
}

impl System {
    fn follow(
        &self,
        cmd: &Cmd,
        child: &mut Child,
        from: &Receiver<Piece>,
        watch: &mut dyn FnMut(Event<'_>) -> Flow,
    ) -> Result<Answer, RunError> {
        let mut whole = String::new();
        let mut tail: VecDeque<String> = VecDeque::new();
        let mut ended: Option<(i32, Instant)> = None;
        let mut last_tick = Instant::now();
        let last_moment = cmd.limit.map(|limit| Instant::now() + limit);
        loop {
            let piece = from.recv_timeout(TICK);
            match piece {
                Ok(Piece::Whole(bytes)) => whole = String::from_utf8_lossy(&bytes).into_owned(),
                Ok(Piece::Line(line)) => {
                    self.log.line(&format!("  {line}"));
                    if watch(Event::Line(&line)) == Flow::Stop {
                        end(child);
                        return Err(RunError::Stopped);
                    }
                    if tail.len() == TAIL {
                        tail.pop_front();
                    }
                    tail.push_back(line);
                }
                // Both pipes are closed: the program has ended or is about to.
                Err(RecvTimeoutError::Disconnected) => {
                    let status = child.wait();
                    let code = status.ok().and_then(|s| s.code()).unwrap_or(-1);
                    return Ok(answer(cmd, code, whole, tail));
                }
                Err(RecvTimeoutError::Timeout) => {}
            }
            if last_tick.elapsed() >= TICK {
                last_tick = Instant::now();
                if watch(Event::Tick(child.id())) == Flow::Stop {
                    end(child);
                    return Err(RunError::Stopped);
                }
            }
            if last_moment.is_some_and(|last| Instant::now() > last) {
                self.log.line("  does not come to an end");
                end(child);
                return Err(RunError::Stopped);
            }
            if cmd.long && self.cancel.is_set() {
                self.log.line("  being stopped");
                end(child);
                return Err(RunError::Cancelled);
            }
            // Something the program left behind may hold the pipes open for ever.
            if ended.is_none()
                && let Ok(Some(status)) = child.try_wait()
            {
                ended = Some((status.code().unwrap_or(-1), Instant::now()));
            }
            if let Some((code, when)) = ended
                && when.elapsed() > Duration::from_secs(2)
            {
                return Ok(answer(cmd, code, whole, tail));
            }
        }
    }
}

fn answer(cmd: &Cmd, code: i32, whole: String, tail: VecDeque<String>) -> Answer {
    let last = Vec::from(tail).join("\n");
    let text = if cmd.changes || code != 0 { last } else { whole };
    Answer { code, text }
}

/// Ends a program and all it started: first politely, then for certain.
fn end(child: &mut Child) {
    let group = i32::try_from(child.id()).ok().and_then(Pid::from_raw);
    let Some(group) = group else { return };
    let _ = kill_process_group(group, Signal::TERM);
    let asked = Instant::now();
    while asked.elapsed() < PATIENCE {
        if matches!(child.try_wait(), Ok(Some(_)) | Err(_)) {
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    let _ = kill_process_group(group, Signal::KILL);
    let _ = child.wait();
    // What it started needs a moment to end, too, and until then holds the disk with open files.
    let killed = Instant::now();
    while test_kill_process_group(group).is_ok() && killed.elapsed() < LAST_MOMENT {
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn send_whole(from: impl Read, to: &Sender<Piece>) {
    let mut bytes = Vec::new();
    let _ = from.take(MAX_CAPTURE).read_to_end(&mut bytes);
    let _ = to.send(Piece::Whole(bytes));
}

/// Sends every line. A progress display that goes back with `\r` counts as lines, too.
fn send_lines(from: impl Read, to: &Sender<Piece>) {
    let mut from = BufReader::new(from);
    let (mut line, mut buffer) = (Vec::new(), [0; 4096]);
    loop {
        let read = match from.read(&mut buffer) {
            Ok(0) | Err(_) => break,
            Ok(n) => n,
        };
        for &byte in &buffer[..read] {
            if byte == b'\n' || byte == b'\r' {
                if !line.is_empty() && !send_line(&line, to) {
                    return;
                }
                line.clear();
            } else if line.len() < 16 << 10 {
                line.push(byte);
            }
        }
    }
    if !line.is_empty() {
        send_line(&line, to);
    }
}

fn send_line(line: &[u8], to: &Sender<Piece>) -> bool {
    let line = String::from_utf8_lossy(line).trim_end().to_owned();
    line.is_empty() || to.send(Piece::Line(line)).is_ok()
}

#[cfg(test)]
#[path = "runner_tests.rs"]
mod tests;
