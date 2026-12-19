//! Utilities shared by engine providers.
//!
//! Nothing in this module knows about a specific browser; it exists so the
//! Chromium and Gecko providers do not duplicate generic helpers (zip
//! extraction, free-port reservation, version probing, test scaffolding).

pub mod archive;
pub mod browser_downloads;
pub mod download;
pub mod integrity;
pub mod ports;
pub mod process;
pub mod readiness;
pub mod resolution_cache;
pub mod updates;
pub mod version_probe;

#[cfg(test)]
pub(crate) mod live_automation;
#[cfg(test)]
pub(crate) mod test_support;
