//! Automation layer (Stage 10).
//!
//! The engine-neutral Automation API that turns a running Keres session into a
//! controllable browser. Consumers (desktop UX, CLI, MCP, agents, Playwright
//! compatibility) talk only to the [`manager::AutomationManager`]; CDP (Chromium)
//! and BiDi (Gecko/Camoufox) live below the protocol adapters.

pub mod capabilities;
pub mod errors;
pub mod events;
pub mod manager;
pub mod model;
pub mod refs;
pub mod waits;

pub use events::AUTOMATION_EVENT_CHANNEL;
