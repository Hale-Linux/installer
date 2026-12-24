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
pub use hardware::{Gpu, firmware};
pub use network::{Network, has_route, online};

use crate::files::Files;
use crate::runner::{Cmd, Runner};
use crate::{lock, seen};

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
    /// Everything, for the screens, and a note of the disks they get to see. While an installation
    /// is running it has the disks for itself, and there are none here.
    pub fn look(files: &Files, runner: &mut dyn Runner) -> Self {
        let mut machine = Self { network: network::look(files, runner), ..Self::bare(files) };
        if let Some(_turn) = lock::to_look(files) {
            // Right after the start not every disk has said who it is. What it says later would make
            // it another one.
            let _ = runner.call(&Cmd::look("udevadm").args(["settle", "--timeout=8"]));
            machine.disks = disks(files, runner, machine.firmware);
            if let Err(why) = seen::show(files, &machine.disks) {
                eprintln!("the disks could not be noted, so none of them can be chosen: {why}");
            }
        }
        machine
    }

    /// The disks without asking the internet and without a note, for the checks.
    pub fn look_at_disks(files: &Files, runner: &mut dyn Runner) -> Self {
        let mut machine = Self::bare(files);
        machine.disks = disks(files, runner, machine.firmware);
        machine
    }

    fn bare(files: &Files) -> Self {
        Self {
            firmware: hardware::firmware(files),
            secure_boot: hardware::secure_boot(files),
            memory_mb: hardware::memory_mb(files),
            cpu: hardware::cpu(files),
            gpus: hardware::gpus(files),
            battery: hardware::battery(files),
            network: Network::default(),
            disks: Vec::new(),
        }
    }
}

#[cfg(test)]
#[path = "../probe_tests.rs"]
mod tests;
