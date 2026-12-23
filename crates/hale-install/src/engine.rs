//! What all steps of an installation share.

use std::fmt;

use crate::cancel::Cancel;
use crate::files::Files;
use crate::log::Log;
use crate::report::Report;
use crate::runner::{Answer, Cmd, Event, Flow, RunError, Runner};
use crate::text::Text;

/// Why an installation did not reach its end.
#[derive(Debug)]
pub enum Stop {
    Cancelled,
    /// What to tell the person. The reason for experts is in the log.
    Failed(Text),
}

pub type Done<T = ()> = Result<T, Stop>;

pub struct Engine<'a> {
    /// The live system. It is only looked at.
    pub live: Files,
    /// Where the installation writes; in a dry run it only says what.
    pub files: Files,
    pub runner: &'a mut dyn Runner,
    pub report: Report,
    pub log: Log,
    pub cancel: Cancel,
    /// Makes ids for partitions and file systems.
    pub id: Box<dyn FnMut() -> String + 'a>,
    /// Nothing is changed, the commands are printed.
    pub dry: bool,
}

impl Engine<'_> {
    /// Runs a program; when it fails the person is told `text`.
    pub fn run(&mut self, cmd: &Cmd, text: Text) -> Done<Answer> {
        self.watch(cmd, text, |_, _| Flow::On)
    }

    /// The same with an eye on what it prints.
    pub fn watch(
        &mut self,
        cmd: &Cmd,
        text: Text,
        mut watch: impl FnMut(&mut Report, Event<'_>) -> Flow,
    ) -> Done<Answer> {
        self.attempt(cmd, &mut watch).map_err(|e| match e {
            RunError::Cancelled => Stop::Cancelled,
            e => self.fail(text, &format!("{}: {e}", cmd.program)),
        })
    }

    /// Runs a program whose failure is not the end.
    pub fn attempt(
        &mut self,
        cmd: &Cmd,
        watch: &mut dyn FnMut(&mut Report, Event<'_>) -> Flow,
    ) -> Result<Answer, RunError> {
        let report = &mut self.report;
        self.runner.run(cmd, &mut |event| watch(report, event))
    }

    /// Runs a program that is only nice to have.
    pub fn try_run(&mut self, cmd: &Cmd) -> bool {
        self.attempt(cmd, &mut |_, _| Flow::On).is_ok()
    }

    /// Writes the reason to the log and gives back the words for the person.
    pub fn fail(&mut self, text: Text, reason: &str) -> Stop {
        self.log.line(&format!("FAILED: {reason}"));
        Stop::Failed(text)
    }

    /// Turns an error of a file operation into the words for the person.
    pub fn io<T, E: fmt::Display>(
        &mut self,
        what: &str,
        result: Result<T, E>,
        text: Text,
    ) -> Done<T> {
        result.map_err(|e| self.fail(text, &format!("{what}: {e}")))
    }

    /// Stops here when the person wants to.
    pub fn go_on(&self) -> Done {
        if self.cancel.is_set() { Err(Stop::Cancelled) } else { Ok(()) }
    }
}
