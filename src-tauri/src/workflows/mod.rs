//! Canonical workflow model (ADR-074).
//!
//! One authoritative authoring artifact for human captures, agent recordings,
//! templates, and future App steps. Execution stays on the existing native /
//! compiled / Rhai / AI paths; this module owns the definition, not a second
//! runtime.

pub mod apps;
pub mod authoring;
pub mod authoring_service;
pub mod authority;
pub mod convert;
pub mod deployment;
pub mod migrate;
pub mod model;
pub mod recipes;
pub mod recon;
pub mod step_schema;
pub mod store;

#[allow(unused_imports)]
pub use authoring::{WorkflowPlan, AUTHORING_KB_VERSION};
#[allow(unused_imports)]
pub use migrate::{migrate_legacy, WorkflowMigrationReport};
#[allow(unused_imports)]
pub use model::{
    validate_workflow_id, WorkflowDefinition, WorkflowRequirements, WorkflowSettings,
    WorkflowSource, WorkflowSourceKind, WorkflowVariable, WORKFLOW_SCHEMA_VERSION,
};
#[allow(unused_imports)]
pub use store::WorkflowStore;
