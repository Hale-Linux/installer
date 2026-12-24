//! What kind of computer is this, and which disks does it have? Only looks, changes nothing.

mod blocks;
mod disks;
mod hardware;
mod live;
mod network;
mod systems;

use serde::Serialize;

pub use blocks::Block;
pub use disks::{Disk, Part, Use, disks, scan, table_command, uses};
pub use hardware::Gpu;
pub use network::{Network, has_route, online};

use crate::files::Files;
use crate::runner::Runner;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Firmware {
    Uefi,
    Bios,
}

/// The answer of `hale-install probe`.
#[derive(Clone, Debug, Serialize)]
pub struct Machine {
    pub firmware: Firmware,
    pub secure_boot: bool,
    pub memory_mb: u64,
    pub cpu: String,
    pub gpus: Vec<Gpu>,
    pub battery: bool,
    pub network: Network,
    pub disks: Vec<Disk>,
}

impl Machine {
    /// Everything, for the screens.
    pub fn look(files: &Files, runner: &mut dyn Runner) -> Self {
        let network = network::look(files, runner);
        Self { network, ..Self::look_at_disks(files, runner) }
    }

    /// The same without asking the internet, for the checks.
    pub fn look_at_disks(files: &Files, runner: &mut dyn Runner) -> Self {
        let firmware = hardware::firmware(files);
        Self {
            firmware,
            secure_boot: hardware::secure_boot(files),
            memory_mb: hardware::memory_mb(files),
            cpu: hardware::cpu(files),
            gpus: hardware::gpus(files),
            battery: hardware::battery(files),
            network: Network::default(),
            disks: disks(files, runner, firmware),
        }
    }
}

#[cfg(test)]
#[path = "../probe_tests.rs"]
mod tests;
