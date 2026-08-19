//! Camoufox engine provider — the patched Gecko variant (Stage 7A).
//!
//! Camoufox is an additive, explicitly-selected engine variant. It is a
//! Gecko-family runtime that applies masking at the C++ layer (never JS
//! shims) and receives the environment as a `CAMOU_CONFIG` JSON document at
//! launch. The provider reuses the shared Gecko internals (launch flags,
//! base profile preferences, BiDi readiness) and adds the variant's own
//! resolution, acquisition, and masking contract.
//!
//! Camoufox is never auto-selected: `ProfileEngine::Camoufox` maps to this
//! engine, and `Automatic` resolves only to Chromium/Gecko. An explicitly
//! requested Camoufox runtime that cannot be resolved is a hard
//! `ENGINE_VARIANT_UNAVAILABLE` error, never a silent stock downgrade.

pub mod acquisition;
pub mod capabilities;
pub mod launcher;
pub mod manager;
pub mod masking;
pub mod provider;
