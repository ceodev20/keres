//! Keres Authentication & Licensing (Stage 26 — ADR-031).
//!
//! Local-first account + entitlement system. Core browsing, automation,
//! agents, tasks, and scheduling never require sign-in; premium features
//! (unlimited profiles, sync, CLI, cloud) evaluate against the cached
//! entitlement. The Stage 27 backend (Workers + Supabase) plugs into the
//! [`provider::AuthProvider`] trait — no rework.

pub mod entitlements;
pub mod manager;
pub mod model;
pub mod provider;
pub mod store;

pub use manager::{AuthManager, BackendInfo, EntitlementLaunchGate};
pub use model::{AuthStatusDto, DeviceDto, Entitlement, Feature, SignInLink};
// `Plan` is re-exported for Stage 27/28 consumers alongside the constants.
#[allow(unused_imports)]
pub use model::{
    Plan, FREE_DEVICE_CAP, FREE_PROFILE_CAP, GRACE_PERIOD_MS, GUEST_DEVICE_CAP, GUEST_PROFILE_CAP,
    STALE_AFTER_MS,
};
// Device trust surface (ADR-040): standing, descriptors, and the remote
// registry row. Re-exported for the manager, commands, and CLI.
#[allow(unused_imports)]
pub use provider::{DeviceInfo, DeviceStatus, RemoteDevice};
// Backend-selection surface (Stage 27, ADR-033): Settings-owned account
// server with a production default, switchable at runtime. Re-exported for
// the Stage 28 CLI even though the desktop UI goes through AuthManager.
#[allow(unused_imports)]
pub use provider::{BackendMode, SwitchableAuthProvider, BACKEND_URL_ENV, DEFAULT_BACKEND_URL};
