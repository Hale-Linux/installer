//! The log of an installation: every command and what it answered, without secrets.

use std::fs::File;
use std::io::Write;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Instant;

use crate::plan::Secret;

/// Longer lines are cut: a log is for reading.
const MAX_LINE: usize = 2000;

#[derive(Clone)]
pub struct Log(Arc<Mutex<Inner>>);

struct Inner {
    to: Option<Box<dyn Write + Send>>,
    secrets: Vec<Secret>,
    start: Instant,
}

impl Log {
    #[must_use]
    pub fn none() -> Self {
        Self::with(None)
    }

    #[must_use]
    pub fn to_file(file: File) -> Self {
        Self::with(Some(Box::new(file)))
    }

    #[must_use]
    pub fn to_writer(to: impl Write + Send + 'static) -> Self {
        Self::with(Some(Box::new(to)))
    }

    fn with(to: Option<Box<dyn Write + Send>>) -> Self {
        Self(Arc::new(Mutex::new(Inner { to, secrets: Vec::new(), start: Instant::now() })))
    }

    /// From now on these never reach the log. The longest first, one may contain another.
    pub fn hide(&self, mut secrets: Vec<Secret>) {
        secrets.retain(|s| !s.is_empty());
        secrets.sort_by_key(|s| std::cmp::Reverse(s.reveal().len()));
        self.inner().secrets = secrets;
    }

    /// Replaces every secret in a text.
    #[must_use]
    pub fn clean(&self, text: &str) -> String {
        clean(text, &self.inner().secrets)
    }

    pub fn line(&self, line: &str) {
        let mut inner = self.inner();
        let line = clean(line, &inner.secrets);
        let seconds = inner.start.elapsed().as_secs_f32();
        if let Some(to) = inner.to.as_mut() {
            let line: String = line.chars().take(MAX_LINE).collect();
            // Without a log the installation still goes on.
            let _ = writeln!(to, "[{seconds:8.2}] {}", line.trim_end());
        }
    }

    fn inner(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

fn clean(text: &str, secrets: &[Secret]) -> String {
    let mut text = text.to_owned();
    for secret in secrets {
        if text.contains(secret.reveal()) {
            text = text.replace(secret.reveal(), "•••");
        }
        // The same secret as it looks inside JSON.
        let quoted = serde_json::to_string(secret.reveal()).unwrap_or_default();
        let inside = quoted.trim_matches('"');
        if !inside.is_empty() && text.contains(inside) {
            text = text.replace(inside, "•••");
        }
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::out::Memory;

    #[test]
    fn hides_secrets_also_inside_json() {
        let memory = Memory::default();
        let log = Log::to_writer(memory.clone());
        log.hide(vec![Secret::new("ab\"cd"), Secret::new("ab\"cd efg"), Secret::new("")]);
        log.line("plain ab\"cd efg and ab\"cd");
        log.line(r#"{"password": "ab\"cd"}"#);
        let text = memory.text();
        assert!(!text.contains("cd"), "{text}");
        assert!(!text.contains("efg"), "{text}");
        assert_eq!(text.matches("•••").count(), 3, "{text}");
    }

    #[test]
    fn cuts_endless_lines() {
        let memory = Memory::default();
        Log::to_writer(memory.clone()).line(&"ş".repeat(10_000));
        assert_eq!(memory.text().matches('ş').count(), MAX_LINE);
    }
}
