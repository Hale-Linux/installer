//! The engine of the installer. The screens start it, give it a plan and show what it says; see
//! `CONTRACTS.md` in the repository `core`, chapter 5.

pub mod apps;
pub mod boot;
pub mod cancel;
pub mod check;
pub mod configure;
pub mod dry;
pub mod engine;
pub mod files;
pub mod image;
pub mod layout;
pub mod lock;
pub mod log;
pub mod memo;
pub mod memo_engine;
pub mod memo_update;
pub mod menu;
pub mod messages;
pub mod newest;
pub mod out;
pub mod plan;
pub mod podman;
pub mod probe;
pub mod report;
pub mod run;
pub mod runner;
pub mod seen;
pub mod storage;
pub mod system;
pub mod target;
#[cfg(test)]
mod testing;
pub mod text;
