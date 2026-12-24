//! The plan: what the person chose on the screens.

use std::fmt;
use std::io::Read;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use zeroize::Zeroize;

/// Nobody writes a longer plan by choosing things on a screen.
const MAX_PLAN: u64 = 1 << 20;

/// A password or a key. It is never printed and its memory is wiped after use.
#[derive(Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(transparent)]
pub struct Secret(String);

impl Secret {
    pub fn new(value: impl Into<String>) -> Self {
        Self(value.into())
    }

    #[must_use]
    pub fn reveal(&self) -> &str {
        &self.0
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(if self.0.is_empty() { "Secret(empty)" } else { "Secret(…)" })
    }
}

impl Drop for Secret {
    fn drop(&mut self) {
        self.0.zeroize();
    }
}

/// What signing in to a subscription left behind, a JSON object that only Memo understands. As secret
/// as a password.
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct SignIn(Value);

impl SignIn {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_null()
    }

    #[must_use]
    pub fn is_object(&self) -> bool {
        self.0.is_object()
    }

    /// Its longer words; the short ones are no secrets and stand in every text.
    fn secrets(&self) -> Vec<Secret> {
        fn collect(value: &Value, found: &mut Vec<Secret>) {
            match value {
                Value::String(text) if text.len() >= 12 => found.push(Secret::new(text)),
                Value::Array(values) => values.iter().for_each(|v| collect(v, found)),
                Value::Object(fields) => fields.values().for_each(|v| collect(v, found)),
                _ => {}
            }
        }
        let mut found = Vec::new();
        collect(&self.0, &mut found);
        found
    }
}

impl fmt::Debug for SignIn {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(if self.is_empty() { "SignIn(empty)" } else { "SignIn(…)" })
    }
}

impl Drop for SignIn {
    fn drop(&mut self) {
        fn wipe(value: &mut Value) {
            match value {
                Value::String(text) => text.zeroize(),
                Value::Array(values) => values.iter_mut().for_each(wipe),
                Value::Object(fields) => fields.values_mut().for_each(wipe),
                _ => {}
            }
        }
        wipe(&mut self.0);
    }
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Plan {
    pub version: u32,
    pub language: String,
    pub locale: String,
    pub timezone: String,
    pub keyboard: Keyboard,
    pub disk: Disk,
    pub user: User,
    /// `auto`, `night` or `day`; empty is `night`.
    pub look: String,
    pub hostname: String,
    pub apps: Vec<String>,
    pub memo: Memo,
    pub image: Image,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Keyboard {
    pub layout: String,
    pub variant: String,
}

/// `start` and `size` are bytes and count only for `alongside`: the free space to use.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Disk {
    pub mode: String,
    pub path: String,
    /// The `mark` that `probe` gave this disk.
    pub mark: String,
    pub start: u64,
    pub size: u64,
    pub encrypt: bool,
    pub passphrase: Secret,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// The whole disk becomes Hale.
    Erase,
    /// Hale goes into free space next to another system.
    Alongside,
}

impl Disk {
    #[must_use]
    pub fn mode(&self) -> Option<Mode> {
        match self.mode.as_str() {
            "erase" => Some(Mode::Erase),
            "alongside" => Some(Mode::Alongside),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct User {
    pub name: String,
    pub full_name: String,
    pub password: Secret,
    pub autologin: bool,
    /// The name of one of the pictures of `/usr/share/hale/avatars`, or empty.
    pub picture: String,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Memo {
    pub mode: String,
    pub provider: String,
    pub api_key: Secret,
    pub model: String,
    /// Whose subscription is used.
    pub service: String,
    /// Empty when the person signs in after the first login.
    pub state: SignIn,
    /// Assistants of others that are wanted beside Memo.
    pub agents: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Image {
    pub source: String,
    pub target: String,
    pub insecure: bool,
    /// What is installed when `source` cannot be had: the image on the medium.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub spare: Option<Spare>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Spare {
    pub source: String,
    pub insecure: bool,
}

impl Image {
    /// The spare as an image of its own. What the installed system follows stays the same.
    #[must_use]
    pub fn spare(&self) -> Option<Self> {
        let Spare { source, insecure } = self.spare.clone()?;
        Some(Self { source, insecure, target: self.target.clone(), spare: None })
    }
}

impl Plan {
    /// Reads a plan. The error is for the log: it names the place, never the content.
    pub fn read(from: impl Read) -> Result<Self, String> {
        let mut text = Vec::new();
        let read = from.take(MAX_PLAN + 1).read_to_end(&mut text);
        let plan = match read {
            Err(e) => Err(format!("the plan cannot be read: {e}")),
            Ok(n) if n as u64 > MAX_PLAN => Err("the plan is too long".into()),
            Ok(_) => serde_json::from_slice(&text).map_err(|e| {
                // The message of serde_json may quote a value, and that may be a password.
                format!("the plan is not valid: line {}, column {}", e.line(), e.column())
            }),
        };
        text.zeroize();
        plan
    }

    /// Everything in this plan that must never appear in a log.
    #[must_use]
    pub fn secrets(&self) -> Vec<Secret> {
        [&self.user.password, &self.disk.passphrase, &self.memo.api_key]
            .into_iter()
            .filter(|s| !s.is_empty())
            .cloned()
            .chain(self.memo.state.secrets())
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FROM_THE_CONTRACT: &str = r#"{"version": 1, "language": "tr", "locale": "tr_TR.UTF-8", "timezone": "Europe/Istanbul",
 "keyboard": {"layout": "tr", "variant": ""},
 "disk": {"mode": "erase", "path": "/dev/vda", "mark": "5f0c", "start": 0, "size": 0, "encrypt": true, "passphrase": "elma-armut"},
 "user": {"name": "deniz", "full_name": "Deniz Kaya", "password": "gizli-kelime", "autologin": false, "picture": "kuzey-isigi"},
 "look": "auto",
 "hostname": "hale", "apps": ["org.mozilla.firefox"],
 "memo": {"mode": "key", "provider": "x", "api_key": "sk-123456", "model": ""},
 "image": {"source": "docker://ghcr.io/hale-linux/hale:45", "target": "ghcr.io/hale-linux/hale:45", "insecure": false}}"#;

    #[test]
    fn reads_the_plan_of_the_contract() {
        let plan = Plan::read(FROM_THE_CONTRACT.as_bytes()).unwrap();
        assert_eq!(plan.disk.mode(), Some(Mode::Erase));
        assert_eq!(plan.disk.mark, "5f0c");
        assert_eq!(plan.user.password.reveal(), "gizli-kelime");
        assert_eq!((&*plan.user.picture, &*plan.look), ("kuzey-isigi", "auto"));
        assert_eq!(plan.apps, ["org.mozilla.firefox"]);
        assert_eq!(plan.secrets().len(), 3);
    }

    #[test]
    fn secrets_never_show_in_debug_output() {
        let plan = Plan::read(FROM_THE_CONTRACT.as_bytes()).unwrap();
        let shown = format!("{plan:?}");
        for secret in ["gizli-kelime", "elma-armut", "sk-123456"] {
            assert!(!shown.contains(secret), "{shown}");
        }
    }

    #[test]
    fn a_sign_in_is_as_secret_as_a_password() {
        let text = r#"{"memo": {"mode": "subscription", "service": "codex",
            "state": {"files": [{"token": "geheim-geheim-1", "kind": "x"}]}}}"#;
        let plan = Plan::read(text.as_bytes()).unwrap();
        assert!(plan.memo.state.is_object());
        assert_eq!(plan.secrets(), [Secret::new("geheim-geheim-1")]);
        assert!(!format!("{plan:?}").contains("geheim"));
        let back = serde_json::to_string(&plan.memo.state).unwrap();
        assert_eq!(back, r#"{"files":[{"kind":"x","token":"geheim-geheim-1"}]}"#);
    }

    #[test]
    fn errors_do_not_quote_the_plan() {
        let broken = r#"{"version": 1, "user": {"autologin": "gizli-kelime"}}"#;
        let error = Plan::read(broken.as_bytes()).unwrap_err();
        assert!(!error.contains("gizli-kelime"), "{error}");
        assert!(error.contains("line 1"), "{error}");
    }

    #[test]
    fn missing_parts_are_empty_and_left_to_the_check() {
        let plan = Plan::read("{}".as_bytes()).unwrap();
        assert_eq!(plan.version, 0);
        assert_eq!(plan.disk.mode(), None);
    }

    #[test]
    fn refuses_an_endless_plan() {
        let long = " ".repeat(MAX_PLAN as usize + 5);
        assert_eq!(Plan::read(long.as_bytes()).unwrap_err(), "the plan is too long");
    }
}
