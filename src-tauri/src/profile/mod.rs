//! Stage 3 — Profile System.
//!
//! The profile layer owns persistent, isolated browser environments and their
//! metadata. It never controls browser processes directly — it delegates to the
//! runtime manager. The layer is engine-neutral: it only knows that a profile
//! prefers an engine, and that it may have zero or one active runtime.

pub mod errors;
pub mod events;
pub mod housekeeping;
pub mod manager;
pub mod model;
pub mod repository;
pub mod validation;

pub use events::{ProfileEvent, ProfileEventBus};
pub use manager::ProfileManager;
pub use model::{CreateProfileRequest, ProfileDescriptor, UpdateProfileRequest};
pub use repository::ProfileRepository;

/// Tauri event channel used to forward profile events to the frontend.
pub const PROFILE_EVENT_CHANNEL: &str = "profile://event";
