//! Engine core (Stage 6).
//!
//! The engine-management layer: registry, descriptors, capabilities,
//! compatibility, selection, config translation, diagnostics, events, browser
//! abstractions, and protocol mapping. This layer is what the rest of Keres
//! talks to; engine-specific behavior stays inside the Chromium/Gecko adapters.

pub mod browser;
pub mod capabilities;
pub mod compatibility;
pub mod config;
pub mod contract;
pub mod dependency;
pub mod descriptor;
pub mod diagnostics;
pub mod events;
pub mod manager;
pub mod mapping;
pub mod registry;
pub mod selection;
