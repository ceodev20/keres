//! Agent platform integration (Stage 19).
//!
//! One more consumer of the Browser Platform, never a replacement for it:
//! agent definitions persist here; every browser action still flows through
//! the Session → Automation pipeline. Keres remains browser/profile/
//! automation software — agents are a capability (AGENTS.md §4).

pub mod approval_relay;
pub mod approvals;
pub mod compiler;
pub mod events;
pub mod grounding;
pub mod guardrails;
pub mod interpreter;
#[cfg(test)]
mod live;
pub mod manager;
pub mod memory;
pub mod model;
pub mod notify;
pub mod permissions;
pub mod planner;
pub mod policy;
pub mod pricing;
pub mod provider;
pub mod recording;
pub mod repair;
pub mod run_guardrails;
pub mod runner;
pub mod runtime;
pub mod service;
pub mod specialists;
pub mod state;
pub mod store;
#[cfg(test)]
pub mod test_support;
pub mod tools;
pub mod trace;
pub mod workspace;

pub use events::{AgentEvent, AGENT_EVENT_CHANNEL};
pub use service::AgentService;
