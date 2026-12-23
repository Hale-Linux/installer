//! A runner for `--dry-run`: programs that only look are run, all others are printed.

use crate::out::Out;
use crate::runner::{Answer, Cmd, Event, Flow, Input, RunError, Runner};

pub struct Dry<R> {
    pub real: R,
    pub out: Out,
}

impl<R: Runner> Runner for Dry<R> {
    fn run(
        &mut self,
        cmd: &Cmd,
        watch: &mut dyn FnMut(Event<'_>) -> Flow,
    ) -> Result<Answer, RunError> {
        if !cmd.changes {
            return self.real.run(cmd, watch);
        }
        match &cmd.input {
            None => self.out.line(&cmd.to_string()),
            Some(Input::Script(script)) => self.out.line(&format!("{cmd} <<'END'\n{script}END")),
            Some(Input::Secret(_)) => self.out.line(&format!("{cmd} < PASSWORD")),
        };
        Ok(Answer::default())
    }
}
