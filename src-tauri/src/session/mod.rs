//! Stage 9 — Session System.
//!
//! Sessions sit between a running profile runtime and the pages/automation that
//! operate on it. The Session Manager is engine-agnostic; CDP (Chromium) and
//! BiDi (Gecko + Camoufox) live behind the protocol adapters in
//! `engines/protocol/`.
//!
//! ```text
//! Profile  →  Runtime  →  Session  →  Pages
//! ```

pub mod errors;
pub mod events;
pub mod manager;
pub mod model;

/// Tauri event channel used to forward session and page events to the frontend.
pub const SESSION_EVENT_CHANNEL: &str = "session://event";
