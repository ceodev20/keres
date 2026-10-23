//! Automation Gateway (Stage 12).
//!
//! Exposes the Stage 10 Automation API to Playwright-compatible developer
//! tooling over a loopback WebSocket. The architectural rule is fixed in
//! `stages/stage12.md`:
//!
//! «Playwright is a compatibility interface. Keres Automation API remains the
//! source of truth.»
//!
//! ```text
//! @keres/playwright → Automation Gateway (loopback WS) → Automation API → Session → Runtime → Engine
//! ```
//!
//! The gateway is the third consumer of the single browser-control surface —
//! beside the desktop UI (Tauri IPC) and AI clients (native MCP). It reuses
//! the same [`crate::mcp::backend::ToolBackend`] seam, the same access-preset
//! authorization (`mcp::preset`), and its own keyring-scoped bearer token.
//! Raw protocol endpoints (CDP/BiDi) remain a documented Developer-access
//! escape hatch, never the compatibility layer.

pub mod auth;
pub mod connect;
pub mod core;
pub mod protocol;
#[cfg(test)]
pub mod test_support;
pub mod ws;

/// The single wire-protocol version this implementation speaks.
pub const GATEWAY_PROTOCOL_VERSION: &str = "KERES_GATEWAY_V1";

/// Hard cap on inbound message sizes. Operations flow inward as small JSON
/// documents; screenshots/snapshots flow outward only.
pub const MAX_MESSAGE_BYTES: usize = 2 * 1024 * 1024;

/// How long a connection may sit unauthenticated before it is closed.
pub const AUTH_TIMEOUT_SECS: u64 = 30;

/// Upper bound on concurrent operations across all connections. Protects the
/// local machine from runaway automation without making normal use unreliable.
pub const MAX_CONCURRENT_OPERATIONS: usize = 4;

/// Keyring id under which the gateway bearer token is stored (service
/// `com.keres.browser`). Deliberately separate from the MCP token so rotating
/// one surface never silently breaks the other.
pub const GATEWAY_TOKEN_CREDENTIAL_ID: &str = "gateway::local";

/// Name reported in `connection.info`.
pub const GATEWAY_SERVER_NAME: &str = "keres-gateway";
