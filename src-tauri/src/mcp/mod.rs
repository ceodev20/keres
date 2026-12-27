//! Native MCP integration (Stage 11).
//!
//! Exposes the Stage 10 Automation API to MCP-compatible AI clients. The
//! architectural rule is fixed in `stages/stage11.md`:
//!
//! «MCP is an interface to Keres automation, not a second automation engine.»
//!
//! ```text
//! MCP Tool → Authorization (access preset) → Validation → Automation API → Session → Runtime → Engine
//! ```
//!
//! The transport-independent core lives in [`server`] ([`ServerCore`]); the two
//! transports are [`http`] (loopback HTTP hosted inside Keres Desktop) and
//! [`stdio_proxy`] (`keres --mcp-stdio`, a faithful stdio⇄HTTP proxy so stdio
//! clients work while all logic stays inside the running application).

pub mod auth;
pub mod authoring_tools;
pub mod backend;
pub mod http;
pub mod preset;
pub mod protocol;
pub mod registry;
pub mod server;
pub mod stdio_proxy;
#[cfg(test)]
pub mod test_support;
pub mod tools;

/// The single MCP protocol version this implementation speaks. Negotiation:
/// a client proposing a different version receives this one back (the spec's
/// "server picks its latest supported version" behavior).
pub const MCP_PROTOCOL_VERSION: &str = "2025-06-18";

/// Older protocol versions we still accept during negotiation.
pub const SUPPORTED_PROTOCOL_VERSIONS: &[&str] = &["2025-06-18"];

/// Hard cap on HTTP request bodies. Snapshots/screenshots flow outward, not
/// inward; inbound payloads are small JSON documents.
pub const MAX_REQUEST_BODY_BYTES: usize = 2 * 1024 * 1024;

/// Upper bound on concurrent tool executions across all connections. Protects
/// the local machine from runaway agents (protocols/MCP.md §51) without making
/// normal automation unreliable.
pub const MAX_CONCURRENT_TOOL_CALLS: usize = 4;

/// Keyring id under which the local bearer token is stored (service
/// `com.keres.browser`). The username half of the credential is a label only.
pub const MCP_TOKEN_CREDENTIAL_ID: &str = "mcp::local";

/// Name reported in `serverInfo` during initialization.
pub const SERVER_NAME: &str = "keres";
