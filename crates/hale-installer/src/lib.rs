//! The screens of the installer: what a person sees between starting the medium and starting Hale
//! for the first time. The work itself is done by `hale-install`, the engine beside it.
//!
//! * [`app`] holds the state and the way through the [`pages`], one question each.
//! * [`plan`] writes the answers down for the engine.
//! * [`world`] is everything outside: the engine, the network, a USB stick. [`real`] is the true
//!   one, the tests bring their own.

pub mod app;
pub mod auto;
pub mod machine;
pub mod pace;
pub mod pages;
pub mod people;
pub mod places;
pub mod plan;
pub mod real;
pub mod setup;
pub mod splash;
pub mod tongues;
pub mod words;
pub mod world;
