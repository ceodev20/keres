//! Composio external-service integration (Stage 25).
//!
//! Keres owns tasks, results, and permissions; Composio owns the hundreds of
//! native SaaS integrations Keres will never rebuild (STAGES.md Stage 25):
//!
//! ```text
//! Keres Task → Task Result → Composio → External Service   (delivery)
//! Agent → Permission Engine → Composio tool                (mid-run tools)
//! ```
//!
//! Boundary rules:
//! - The project API key lives in the OS keyring; connected-account tokens
//!   never enter Keres at all (Composio manages OAuth server-side).
//! - Agents reference accounts by id; they never see key material.
//! - Every failure surfaces as a normalized `CONNECTOR_*` code, never raw
//!   provider HTTP detail.

pub mod client;
#[cfg(test)]
mod live;
pub mod manager;
pub mod model;

pub use client::{HttpComposioClient, DEFAULT_BASE_URL};
pub use manager::ComposioManager;
pub use model::{
    AccountStatus, AuthConfig, ConnectedAccount, ConnectorCode, ConnectorHealth, ExecuteRequest,
    ExecuteResult, ToolActionClass, ToolInfo, ToolkitAuth,
};
