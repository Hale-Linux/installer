//! What Memo needs to know at the first start. The choices and their texts belong to Memo and come
//! with the engine, see `hale_install::memo`.

use std::sync::LazyLock;

use hale_ui::{Words, t};
use serde::Deserialize;

use crate::machine::Machine;
use crate::words::size;

#[derive(Debug, Deserialize)]
pub struct Setup {
    pub version: u32,
    pub choices: Vec<Choice>,
    pub providers: Vec<Provider>,
    pub models: Vec<Model>,
    pub services: Vec<Service>,
    pub agents: Vec<Agent>,
}

/// One way to use Memo.
#[derive(Debug, Deserialize)]
pub struct Choice {
    pub mode: String,
    pub name: Words,
    pub text: Words,
    #[serde(default)]
    pub detail: Words,
}

/// A company whose key can be used.
#[derive(Debug, Deserialize)]
pub struct Provider {
    pub id: String,
    pub name: String,
    pub free: bool,
    pub text: Words,
    pub key_url: String,
    pub key_prefixes: Vec<String>,
}

/// A company whose subscription Memo can use.
#[derive(Debug, Deserialize)]
pub struct Service {
    pub id: String,
    pub name: String,
    pub text: Words,
    /// The person can sign in with a second device before the new system has ever started.
    pub during_install: bool,
    /// It only works through this assistant, which then comes along.
    #[serde(default)]
    pub agent: String,
}

/// An assistant somebody else makes. It comes from its maker after the first login.
#[derive(Debug, Deserialize)]
pub struct Agent {
    pub id: String,
    pub name: String,
    pub text: Words,
}

/// A model that can run here.
#[derive(Debug, Deserialize)]
pub struct Model {
    pub id: String,
    pub name: String,
    pub text: Words,
    pub download_bytes: u64,
    /// The memory of the computer it needs, as the system counts it.
    pub memory_mb: u64,
    /// Without this much memory on the graphics card it is slow.
    #[serde(default)]
    pub graphics_mb: u64,
}

/// The choices as they come with this version of Memo.
pub static SETUP: LazyLock<Setup> = LazyLock::new(|| {
    serde_json::from_str(hale_install::memo::TEXT).expect("data/memo.json is checked by a test")
});

impl Setup {
    #[must_use]
    pub fn choice(&self, mode: &str) -> Option<&Choice> {
        self.choices.iter().find(|c| c.mode == mode)
    }

    /// The best model this computer has memory for; the first one, which is the smallest, when no
    /// memory is enough.
    #[must_use]
    pub fn suitable(&self, machine: &Machine) -> usize {
        let fits = |m: &Model| m.fits(machine) && (m.graphics_mb == 0 || strong_graphics(machine));
        // Nobody knows how much memory a graphics card has, so not more than the first step up.
        self.models.iter().take(2).rposition(fits).unwrap_or(0)
    }
}

impl Model {
    #[must_use]
    pub fn fits(&self, machine: &Machine) -> bool {
        machine.memory_mb >= self.memory_mb
    }
}

/// Whether there is a graphics card of its own that can run a model. The names are all one can
/// see from here; those built into a processor share its memory and do not count.
#[must_use]
pub fn strong_graphics(machine: &Machine) -> bool {
    machine.gpus.iter().any(|gpu| {
        let name = gpu.name.to_lowercase();
        let nvidia = gpu.vendor.to_lowercase().contains("nvidia")
            && ["rtx", "titan", "quadro", "tesla", "gtx 16", "gtx 1080", "gtx 1070"]
                .iter()
                .any(|n| name.contains(n));
        let amd = ["radeon rx 6", "radeon rx 7", "radeon rx 8", "radeon rx 9", "radeon pro w"]
            .iter()
            .any(|n| name.contains(n))
            || ["navi 2", "navi 3", "navi 4"].iter().any(|n| name.contains(n));
        let intel =
            name.contains("arc a7") || name.contains("arc b") || name.contains("battlemage");
        nvidia || amd || intel
    })
}

/// An honest sentence about running a model on this computer.
#[must_use]
pub fn verdict(machine: &Machine) -> Words {
    let least = SETUP.models.iter().map(|m| m.memory_mb).min().unwrap_or(0);
    let memory = size(rounded(machine.memory_mb));
    if machine.memory_mb < least {
        return t(
            format!(
                "Bu bilgisayarda {} bellek var; en küçük modele bile yetmez. Başka bir yol seç.",
                memory.tr
            ),
            format!(
                "This computer has {} of memory, too little even for the smallest model. Choose another way.",
                memory.en
            ),
        );
    }
    if strong_graphics(machine) {
        return t(
            format!("{} bellek ve ayrı bir ekran kartı var: yanıtlar akıcı gelir.", memory.tr),
            format!(
                "This computer has {} of memory and its own graphics card, so answers come quickly.",
                memory.en
            ),
        );
    }
    t(
        format!(
            "{} bellek var ama güçlü bir ekran kartı yok: çalışır, yanıtlar için dakikalarca beklersin.",
            memory.tr
        ),
        format!(
            "This computer has {} of memory but no strong graphics card. It works, but answers take minutes.",
            memory.en
        ),
    )
}

/// Memory as it is sold: the kernel keeps a part for itself.
fn rounded(memory_mb: u64) -> u64 {
    const STEPS: [u64; 12] = [2, 4, 6, 8, 12, 16, 24, 32, 48, 64, 96, 128];
    let gb = memory_mb as f64 * 1.048_576 / 1000.0 / 1.073_741_824;
    let sold = STEPS.iter().copied().find(|s| gb <= *s as f64 * 1.01 && gb > *s as f64 * 0.86);
    sold.unwrap_or(gb.round() as u64) * 1_000_000_000
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::machine::Gpu;

    fn machine(memory_mb: u64, vendor: &str, name: &str) -> Machine {
        Machine {
            memory_mb,
            gpus: vec![Gpu { vendor: vendor.into(), name: name.into() }],
            ..Machine::default()
        }
    }

    #[test]
    fn the_copy_is_complete() {
        assert_eq!(SETUP.version, 1);
        let modes: Vec<&str> = SETUP.choices.iter().map(|c| c.mode.as_str()).collect();
        assert_eq!(modes, ["free", "key", "subscription", "local", "agents", "later"]);
        for choice in &SETUP.choices {
            assert!(!choice.text.tr.is_empty() && !choice.text.en.is_empty(), "{}", choice.mode);
        }
        assert!(!SETUP.providers.is_empty() && !SETUP.models.is_empty());
        assert!(!SETUP.services.is_empty() && !SETUP.agents.is_empty());
        for needed in SETUP.services.iter().map(|s| &s.agent).filter(|a| !a.is_empty()) {
            assert!(SETUP.agents.iter().any(|a| a.id == *needed), "{needed}");
        }
        assert!(
            SETUP.models.windows(2).all(|m| m[0].memory_mb <= m[1].memory_mb),
            "smallest first"
        );
    }

    #[test]
    fn weak_computers_hear_it() {
        let old = machine(3800, "Intel", "HD Graphics 4000");
        assert!(verdict(&old).tr.starts_with("Bu bilgisayarda 4\u{a0}GB bellek var; en küçük"));
        let office = machine(7700, "Intel", "UHD Graphics 620");
        assert!(verdict(&office).tr.contains("güçlü bir ekran kartı yok"));
        assert_eq!(SETUP.suitable(&office), 0);
        let games = machine(31900, "NVIDIA", "GeForce RTX 4070");
        assert!(verdict(&games).en.contains("answers come quickly"));
        assert_eq!(SETUP.suitable(&games), 1);
    }

    #[test]
    fn memory_is_named_as_it_is_sold() {
        for (mb, gb) in
            [(3_800, 4), (7_680, 8), (15_700, 16), (31_900, 32), (64_100, 64), (1_900, 2)]
        {
            assert_eq!(rounded(mb), gb * 1_000_000_000, "{mb}");
        }
    }
}
