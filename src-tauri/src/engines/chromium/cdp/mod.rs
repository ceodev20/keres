//! Chromium DevTools Protocol access.
//!
//! Stage 4 uses CDP for status and later automation. The HTTP endpoint probe
//! (`/json/version`) is used for readiness and health; the WebSocket client is
//! used for real CDP messages.

pub mod client;
pub mod status;
