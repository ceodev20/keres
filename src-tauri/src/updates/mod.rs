//! Application update layer (Stage 17).
//!
//! Speaks the Tauri-updater static-feed wire format with minisign-signed
//! artifacts (ADR-017 D3). The feed URL is user configuration; empty means
//! updates are disabled and nothing is ever contacted. All network work
//! happens on spawn_blocking threads via the IPC commands.

pub mod errors;
pub mod feed;
pub mod install;
pub mod manager;
pub mod model;
pub mod verify;

#[cfg(test)]
mod loopback_test;

pub use manager::UpdateManager;
pub use model::UpdateCheckOutcome;
