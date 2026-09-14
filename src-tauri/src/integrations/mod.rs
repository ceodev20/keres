//! External service integrations (Stage 25).
//!
//! Keres does not build a native connector ecosystem: one integration
//! boundary fronts mature external providers. Composio is the first (and
//! currently only) integration behind this boundary; the module layout
//! (`integrations::<provider>`) keeps a future second provider additive
//! rather than a redesign.
//!
//! ```text
//! Agent / Task delivery
//!     ↓  capability request (identifiers + payloads, never secrets)
//! integrations::composio::ComposioManager
//!     ↓  project API key from the OS keyring
//! Composio → External Service
//! ```

pub mod composio;
