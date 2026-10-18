//! Vault file model (Stage 29 / ADR-035).
//!
//! `VaultFile` is the encrypted at-rest form. It carries provenance
//! (which profile/environment produced it) and integrity metadata, but no
//! plaintext: cookie values never appear outside the AES-GCM ciphertext.

use serde::{Deserialize, Serialize};

/// Vault envelope marker. Consumers must check it before parsing further so
/// a random JSON file is never mistaken for login state.
pub const VAULT_FORMAT: &str = "keres-session-vault";
/// Vault envelope version. Bumped when the KDF, cipher, or plaintext schema
/// changes; `open` refuses newer versions instead of guessing.
pub const VAULT_VERSION: u32 = 1;
/// Capture-time bounds (also enforced on open): hostile or corrupt vaults
/// must fail before allocating.
pub const MAX_COOKIES: usize = 5000;
pub const MAX_STORAGE_ENTRIES: usize = 20_000;
pub const MAX_PLAINTEXT_BYTES: usize = 32 * 1024 * 1024;

/// Key-derivation parameters, stored so future versions can raise the cost
/// without breaking old vaults.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VaultKdf {
    pub alg: String,
    pub version: u32,
    pub m_cost_kib: u32,
    pub t_cost: u32,
    pub p_cost: u32,
    pub salt_b64: String,
}

impl VaultKdf {
    pub fn current(salt_b64: String) -> Self {
        Self {
            alg: "argon2id".to_string(),
            version: 19,
            m_cost_kib: crate::session_vault::crypto::ARGON2_M_COST_KIB,
            t_cost: crate::session_vault::crypto::ARGON2_T_COST,
            p_cost: crate::session_vault::crypto::ARGON2_P_COST,
            salt_b64,
        }
    }
}

/// Provenance supplied by the capture caller (never secrets).
#[derive(Debug, Clone)]
pub struct VaultMeta {
    pub profile_id: String,
    pub environment_id: String,
    pub target_os: String,
    pub engine: String,
    pub captured_at_ms: u64,
}

/// The encrypted vault document. `sha256_hex` covers the raw ciphertext
/// bytes: a fast corruption signal before the (slower) KDF + decrypt.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VaultFile {
    pub format: String,
    pub version: u32,
    pub profile_id: String,
    pub environment_id: String,
    pub target_os: String,
    pub engine: String,
    pub captured_at_ms: u64,
    pub keres_version: String,
    pub kdf: VaultKdf,
    pub nonce_b64: String,
    pub ciphertext_b64: String,
    pub sha256_hex: String,
}

/// Where a vault is about to be restored: the destination profile's pinned
/// OS and engine, plus the machine facts the report warns about.
#[derive(Debug, Clone)]
pub struct ReportTarget {
    pub target_os: String,
    pub engine: String,
    pub headless: bool,
    pub host_os: String,
}

/// Human-readable restore report. `can_restore` is true when the vault is
/// structurally usable; `warnings` explain what may still rechallenge
/// (IP change, engine switch, headless) without inventing certainty.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CompatibilityReport {
    pub can_restore: bool,
    pub cookies: usize,
    pub origins: usize,
    pub vault_target_os: String,
    pub profile_target_os: String,
    pub vault_engine: String,
    pub profile_engine: String,
    pub warnings: Vec<String>,
}
