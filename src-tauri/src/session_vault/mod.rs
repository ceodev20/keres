//! Portable encrypted login sessions (Stage 29 / ADR-035).
//!
//! A session vault carries a profile's **logical** login state — cookies plus
//! per-origin local/session storage in the Playwright `storageState` shape —
//! encrypted with a per-export password. The browser itself decrypts its
//! OS-bound stores at capture time (via the live automation API) and
//! re-encrypts them natively at inject time, so a vault moves logins across
//! operating systems where a raw `browser-data/` copy cannot (Chromium DPAPI
//! blobs do not decrypt on another OS).
//!
//! Boundaries:
//!
//! - This module owns the vault **file format, crypto, and compatibility
//!   report**. It never touches live browsers; capture/inject orchestration
//!   lives with the callers (CLI) on top of `AutomationManager`.
//! - Passwords arrive via stdin or `KERES_VAULT_PASSWORD` (never a CLI flag,
//!   never logs). There is intentionally no `--password` option anywhere.
//! - A vault is `SYNCABLE_IF_ENCRYPTED`: it may travel inside `.kprofile` v2
//!   or user-controlled storage, but Keres never uploads it anywhere and the
//!   backend never sees it (local-first, AGENTS.md §7).

pub mod crypto;
pub mod errors;
pub mod model;
pub mod vault;

// Re-exported surface used by the CLI and future sync code. Crypto
// primitives stay behind `crypto::` so callers go through `vault::`
// (create/open/inspect), never raw encrypt/decrypt.
pub use model::{CompatibilityReport, ReportTarget, VaultFile, VaultMeta};
pub use vault::{
    compatibility_report, compatibility_report_with_counts, create_vault, inspect_vault_text,
    open_vault,
};

use zeroize::Zeroizing;

/// Reads a vault password from the terminal without echoing it into logs.
/// The prompt goes to stderr; the secret is the return value only.
pub fn read_password_stdin(prompt: &str) -> Result<Zeroizing<String>, crate::errors::KeresError> {
    use std::io::Write as _;
    let mut stderr = std::io::stderr();
    let _ = write!(stderr, "{prompt}");
    let _ = stderr.flush();
    let mut line = String::new();
    std::io::stdin().read_line(&mut line).map_err(|error| {
        crate::errors::KeresError::session_vault_password_unavailable()
            .with_context(error.to_string())
    })?;
    // Trim only line endings: a password's leading/trailing spaces are real.
    while line.ends_with('\n') || line.ends_with('\r') {
        line.pop();
    }
    if line.is_empty() {
        return Err(crate::errors::KeresError::session_vault_password_unavailable());
    }
    Ok(Zeroizing::new(line))
}

/// Vault password source: `KERES_VAULT_PASSWORD` when set (headless VPS,
/// CI), otherwise an interactive stdin prompt. Empty env values fall through
/// to stdin so an accidentally exported empty variable cannot silently blank
/// the password.
pub fn password_from_env_or_stdin(
    prompt: &str,
) -> Result<Zeroizing<String>, crate::errors::KeresError> {
    if let Ok(from_env) = std::env::var("KERES_VAULT_PASSWORD") {
        if !from_env.is_empty() {
            return Ok(Zeroizing::new(from_env));
        }
    }
    read_password_stdin(prompt)
}
