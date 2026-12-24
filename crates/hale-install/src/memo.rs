//! Which subscriptions Memo can use and which assistants of others it can bring. `data/memo.json` is
//! a copy of `data/setup.json` in the repository `memo-package`, where all of it is decided.

use std::sync::LazyLock;

use serde::Deserialize;

/// The whole file, for the screens as well.
pub const TEXT: &str = include_str!("../../../data/memo.json");

#[derive(Debug, Deserialize)]
pub struct Setup {
    services: Vec<Service>,
    agents: Vec<Named>,
}

#[derive(Debug, Deserialize)]
struct Service {
    id: String,
    /// It offers a way to sign in with a second device, for example a phone.
    during_install: bool,
}

#[derive(Debug, Deserialize)]
struct Named {
    id: String,
}

pub static SETUP: LazyLock<Setup> =
    LazyLock::new(|| serde_json::from_str(TEXT).expect("data/memo.json is checked by a test"));

impl Setup {
    #[must_use]
    pub fn has_service(&self, id: &str) -> bool {
        self.services.iter().any(|s| s.id == id)
    }

    #[must_use]
    pub fn signs_in_here(&self, service: &str) -> bool {
        self.services.iter().any(|s| s.id == service && s.during_install)
    }

    #[must_use]
    pub fn has_agent(&self, id: &str) -> bool {
        self.agents.iter().any(|a| a.id == id)
    }
}
