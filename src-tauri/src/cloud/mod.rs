//! Keres Cloud execution (Stage 31).
//!
//! Control-plane client, encrypted bundle install, and the headless runner
//! shared by managed machines and bring-your-own servers. See ADR-060/061.

pub mod client;
pub mod control;
pub mod control_server;
pub mod model;
pub mod portable_state;
pub mod profile_state;
pub mod runner;
pub mod sync;

pub use client::{CloudClient, CloudClientConfig};
pub use control::{CloudCapsDto, CloudJobDto, CloudMachineDto, CloudStatusDto, ControlClient};
pub use model::ClaimedJob;
