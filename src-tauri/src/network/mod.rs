//! Network subsystem (Stage 8).
//!
//! Gives every profile an independent, predictable network environment:
//! per-profile proxy configuration (persisted in `profile/model.rs`), OS
//! keyring credentials, engine launch resolution, probing, and live status.
//! The layer is engine-neutral: translation to Chromium arguments or Gecko
//! preferences happens in the engine providers.

pub mod credential_store;
pub mod errors;
pub mod events;
pub mod health;
pub mod manager;
pub mod model;
pub mod proxy;
pub mod socks_bridge;
pub mod state;
pub mod validation;

/// Tauri event channel used to re-emit network events to the frontend.
pub const NETWORK_EVENT_CHANNEL: &str = "network://event";
