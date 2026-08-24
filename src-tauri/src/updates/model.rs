//! Update data model (Stage 17).
//!
//! The wire format is the Tauri-updater static JSON feed so Keres stays
//! compatible with the ecosystem's tooling (ADR-017 D3): the feed lists one
//! entry per platform, each carrying an artifact URL and a minisign
//! signature over the artifact bytes.

use std::cmp::Ordering;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::errors::KeresError;

/// The built-in update feed (Stage 17): the latest release's `latest.json`
/// on the PUBLIC releases-mirror repository (`tunagy/keres-releases`). Source
/// stays private while installers and the signed feed are served publicly,
/// so update checks work with zero configuration. A custom feed URL in
/// Settings overrides this; turning automatic updates off disables all
/// update traffic.
pub const DEFAULT_FEED_URL: &str =
    "https://github.com/tunagy/keres-releases/releases/latest/download/latest.json";

/// Resolves the effective feed URL for settings: an explicitly configured URL
/// wins; an empty value means "use the built-in default" (not "disabled" —
/// disabling is the `enabled` toggle's job).
pub fn effective_feed_url(configured: &str) -> String {
    let trimmed = configured.trim();
    if trimmed.is_empty() {
        DEFAULT_FEED_URL.to_string()
    } else {
        trimmed.to_string()
    }
}

/// Static update feed (Tauri-updater format). Field names are camelCase on
/// the wire; unknown fields are ignored for forward compatibility.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateFeed {
    pub version: String,
    #[serde(default)]
    pub notes: Option<String>,
    #[serde(default)]
    pub platforms: std::collections::HashMap<String, FeedPlatformEntry>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct FeedPlatformEntry {
    /// Base64 minisign signature over the artifact bytes (as produced by
    /// `tauri signer sign`).
    pub signature: String,
    pub url: String,
}

/// User-facing result of a check (IPC DTO).
#[derive(Debug, Clone, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum UpdateCheckOutcome {
    UpToDate { current_version: String },
    Available { info: UpdateInfo },
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateInfo {
    pub current_version: String,
    pub available_version: String,
    pub notes: Option<String>,
    pub artifact_url: String,
    /// Minisign signature over the artifact bytes (from the feed). Verified
    /// before anything is staged or executed.
    pub artifact_signature: String,
    /// SHA-256 of the downloaded artifact, filled by the manager after
    /// verification and surfaced for transparency/ledger purposes.
    pub artifact_sha256: Option<String>,
}

impl UpdateInfo {
    pub(crate) fn from_feed(
        current: &str,
        version: &str,
        notes: Option<String>,
        entry: &FeedPlatformEntry,
    ) -> Self {
        Self {
            current_version: current.to_string(),
            available_version: version.to_string(),
            notes,
            artifact_url: entry.url.clone(),
            artifact_signature: entry.signature.clone(),
            artifact_sha256: None,
        }
    }
}

/// Numeric-aware semver-ish comparison ("0.2.10" > "0.2.9"; non-numeric
/// suffixes compare lexically after the shared numeric prefix). Sufficient
/// for Keres-controlled versions; deliberately not a full semver crate.
pub fn compare_versions(a: &str, b: &str) -> Ordering {
    let mut ia = a.split('.');
    let mut ib = b.split('.');
    loop {
        match (ia.next(), ib.next()) {
            (None, None) => return Ordering::Equal,
            // `a` still has components while `b` is exhausted → a is greater
            // ("0.1" < "0.1.0"), and vice versa.
            (Some(_), None) => return Ordering::Greater,
            (None, Some(_)) => return Ordering::Less,
            (Some(x), Some(y)) => {
                let (xn, xrest) = split_numeric(x);
                let (yn, yrest) = split_numeric(y);
                match xn.cmp(&yn) {
                    Ordering::Equal => {}
                    other => return other,
                }
                // Numeric parts equal: compare pre-release style suffixes
                // ("0" < "beta1" is NOT implied — empty sorts lower).
                match (xrest.is_empty(), yrest.is_empty()) {
                    (true, true) => {}
                    (true, false) => return Ordering::Greater,
                    (false, true) => return Ordering::Less,
                    (false, false) => match xrest.cmp(yrest) {
                        Ordering::Equal => {}
                        other => return other,
                    },
                }
            }
        }
    }
}

fn split_numeric(chunk: &str) -> (u64, &str) {
    let digits: usize = chunk.chars().take_while(|c| c.is_ascii_digit()).count();
    let n = chunk[..digits].parse::<u64>().unwrap_or(0);
    (n, &chunk[digits..])
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    hex(&hasher.finalize())
}

pub(crate) fn hex(digest: &[u8]) -> String {
    let mut out = String::with_capacity(digest.len() * 2);
    for byte in digest {
        out.push_str(&format!("{byte:02x}"));
    }
    out
}

/// Platform key used in the feed (`windows-x86_64`, `darwin-aarch64`, ...),
/// matching Tauri's `<os>-<arch>` updater naming.
pub fn platform_key() -> &'static str {
    #[cfg(all(target_os = "windows", target_arch = "x86_64"))]
    return "windows-x86_64";
    #[cfg(all(target_os = "windows", target_arch = "aarch64"))]
    return "windows-aarch64";
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    return "darwin-aarch64";
    #[cfg(all(target_os = "macos", target_arch = "x86_64"))]
    return "darwin-x86_64";
    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    return "linux-x86_64";
    #[cfg(not(any(
        all(target_os = "windows", target_arch = "x86_64"),
        all(target_os = "windows", target_arch = "aarch64"),
        all(target_os = "macos", target_arch = "aarch64"),
        all(target_os = "macos", target_arch = "x86_64"),
        all(target_os = "linux", target_arch = "x86_64")
    )))]
    return "unknown";
}

/// Validates a feed/artifact URL. HTTPS is always allowed; plain HTTP only
/// for explicit loopback hosts (tests/dev). Anything else is rejected before
/// any request is made — Keres never downloads updates from arbitrary
/// cleartext origins.
pub fn validate_update_url(raw: &str) -> Result<(), KeresError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(KeresError::update_feed_invalid("URL is empty"));
    }
    let (scheme, rest) = trimmed
        .split_once("://")
        .ok_or_else(|| KeresError::update_feed_invalid("URL has no scheme"))?;
    match scheme.to_ascii_lowercase().as_str() {
        "https" => Ok(()),
        "http" => {
            let host = rest
                .split(['/', ':'])
                .next()
                .unwrap_or("")
                .to_ascii_lowercase();
            if matches!(host.as_str(), "127.0.0.1" | "localhost" | "[::1]" | "::1") {
                Ok(())
            } else {
                Err(KeresError::update_feed_invalid(
                    "plain HTTP is only permitted for loopback hosts",
                ))
            }
        }
        other => Err(KeresError::update_feed_invalid(format!(
            "unsupported URL scheme '{other}'"
        ))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_compare_numerically() {
        assert_eq!(compare_versions("0.1.0", "0.1.0"), Ordering::Equal);
        assert_eq!(compare_versions("0.2.9", "0.2.10"), Ordering::Less);
        assert_eq!(compare_versions("1.0.0", "0.99.99"), Ordering::Greater);
        assert_eq!(compare_versions("0.1", "0.1.0"), Ordering::Less);
    }

    #[test]
    fn platform_key_matches_the_build_target() {
        // Whatever this test triple is, the key must be non-trivial.
        assert!(platform_key() != "unknown");
    }

    #[test]
    fn https_urls_are_accepted_and_cleartext_remote_rejected() {
        assert!(validate_update_url("https://example.com/latest.json").is_ok());
        assert!(validate_update_url("http://127.0.0.1:9000/latest.json").is_ok());
        assert!(validate_update_url("http://localhost:9000/f.json").is_ok());
        assert!(validate_update_url("http://example.com/latest.json").is_err());
        assert!(validate_update_url("ftp://example.com/f").is_err());
        assert!(validate_update_url("not-a-url").is_err());
        assert!(validate_update_url("").is_err());
    }

    #[test]
    fn effective_feed_url_prefers_custom_and_falls_back_to_default() {
        assert_eq!(effective_feed_url(""), DEFAULT_FEED_URL);
        assert_eq!(effective_feed_url("   "), DEFAULT_FEED_URL);
        assert_eq!(
            effective_feed_url("https://example.com/feed.json"),
            "https://example.com/feed.json"
        );
        assert!(DEFAULT_FEED_URL.starts_with("https://"));
    }

    #[test]
    fn sha256_hex_is_stable() {
        // Well-known vector: sha256("") = e3b0c4...
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
    }
}
