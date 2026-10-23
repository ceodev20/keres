//! The Playwright protocol server (Stage 12B).
//!
//! Keres speaks Playwright's own client/server protocol so that **stock**
//! Playwright clients — `playwright`, `playwright-core`, `playwright-python`,
//! `playwright-java`, `playwright-dotnet`, `@playwright/test` — can drive a
//! Keres browser with no Keres-specific SDK and no Keres-specific API shape.
//!
//! Why this exists: Playwright's client library is a thin RPC facade. Every
//! hard behaviour — the selector language, actionability, strict mode, the
//! `expect` evaluator — lives **server-side**. A client that only mirrors
//! Playwright's *method names* can never be 100% compatible, because the
//! behaviour is not in the client. Implementing the protocol server-side is
//! therefore the only route to genuine parity, and it is also the only route
//! that gives Keres users the whole Playwright ecosystem (test runner,
//! reporters, fixtures, trace viewer).
//!
//! ```text
//! stock playwright client
//!        │  Playwright wire protocol (JSON over WebSocket)
//!        ▼
//! Playwright Protocol Server  (this module)
//!        │  channel commands → AutomationOperation
//!        ▼
//! Automation API → Session → Runtime → Engine → CDP / BiDi
//! ```
//!
//! Governance is unchanged from the Keres gateway: the same access preset,
//! the same keyring-scoped bearer token, the same loopback-only bind, the
//! same session ownership rules, the same audit. Keres still owns the
//! profile, the runtime, and the browser lifecycle; Playwright is only a way
//! to drive it.
//!
//! The wire format is defined by Playwright's Apache-2.0
//! `packages/protocol/spec/*.yml`, pinned to the Playwright version Keres
//! validates against.

pub mod channels;
pub mod dispatch;
pub mod envelope;
pub mod selector;
pub mod serialized;
pub mod server;
#[cfg(test)]
mod tests;

/// The URL path the Playwright protocol server answers on.
///
/// A stock client connects with
/// `chromium.connect('ws://127.0.0.1:<port>/playwright?profile=<id>')`.
pub const PLAYWRIGHT_PROTOCOL_PATH: &str = "/playwright";

/// The Playwright version whose protocol Keres implements and validates
/// against. The protocol has no version negotiation on the wire, so the
/// compatibility test suite pins this explicitly.
pub const PLAYWRIGHT_PROTOCOL_VERSION: &str = "1.64.1";
