//! Stage 2 — Core Runtime.
//!
//! The runtime layer controls browser engine processes without knowing how any
//! engine works. It only understands: "start this runtime", "what is its
//! endpoint", "is it healthy", "stop it". Engine-specific behavior belongs to
//! engine providers (Stages 4-6).

pub mod errors;
pub mod events;
pub mod health;
pub mod id;
pub mod manager;
pub mod metrics;
pub mod model;
pub mod orphan;
pub mod pidfile;
pub mod process;
pub mod provider;
pub mod registry;
pub mod resources;
pub mod session;
pub mod state;

#[cfg(debug_assertions)]
pub mod dummy_provider;

pub use events::{EventBus, RuntimeEvent};
pub use model::{Engine, RuntimeCapabilities, RuntimeDescriptor, RuntimeEndpoint, RuntimeHealth};

/// Tauri event channel used to forward runtime events to the frontend.
pub const RUNTIME_EVENT_CHANNEL: &str = "runtime://event";
