//! WebDriver BiDi access for the Gecko engine.
//!
//! Firefox's remote agent exposes BiDi over a WebSocket at
//! `ws://127.0.0.1:<port>/session` only — there is no HTTP `/json/version`
//! equivalent. Stage 5 uses BiDi for readiness, status, and (via
//! `browsingContext.getTree`) a first context listing. The WebSocket client is
//! deliberately small: connect, exchange messages, close.

pub mod client;
pub mod status;
