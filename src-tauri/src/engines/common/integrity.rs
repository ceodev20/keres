//! Artifact integrity ledger shared by every managed engine install (Stage 16).
//!
//! Each engine's `manifest.json` records how its runtime artifact was handled
//! at download time:
//!
//! ```json
//! {
//!   "version": "152.0.4-beta.28",
//!   "installed_at_ms": 1755900000000,
//!   "integrity": {
//!     "artifactSha256": "…",
//!     "sourceHost": "objects.githubusercontent.com",
//!     "verifiedAgainst": "release-digest"
//!   }
//! }
//! ```
//!
//! Two verification strengths exist, stated honestly:
//!
//! - `release-digest` — the digest was published by the upstream release feed
//!   and the download was cryptographically verified against it (Camoufox).
//!   A release that publishes no digest fails the install outright.
//! - `self-recorded` — no digest is published upstream (Chrome for Testing,
//!   Firefox MSI), so Keres records the digest it observed at download time.
//!   This is tamper *evidence* for later audits, not verification.
//!
//! The ledger is additive metadata: manifests written before Stage 16 remain
//! readable (the field is simply absent), and nothing in launch paths reads
//! it — installs are the only writers.

use std::fs;
use std::io::Read;
use std::path::Path;

use serde::Serialize;
use sha2::{Digest, Sha256};

use crate::errors::KeresError;

/// The download matched a digest published by the upstream release feed.
pub const VERIFIED_AGAINST_RELEASE: &str = "release-digest";

/// No upstream digest exists; Keres recorded what it downloaded.
pub const VERIFIED_SELF_RECORDED: &str = "self-recorded";

/// One integrity record as embedded inside an engine manifest.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IntegrityRecord {
    pub artifact_sha256: String,
    pub source_host: String,
    pub verified_against: &'static str,
}

/// Computes the lowercase-hex SHA-256 of a file, streaming in fixed chunks so
/// a multi-hundred-megabyte archive never needs to be fully resident.
pub fn sha256_file(path: &Path) -> Result<String, KeresError> {
    let mut file = fs::File::open(path).map_err(|error| {
        KeresError::engine_runtime_verify_failed(format!(
            "unable to open {} for hashing: {error}",
            path.display()
        ))
    })?;
    let mut hasher = Sha256::new();
    let mut buffer = [0u8; 64 * 1024];
    loop {
        let read = file.read(&mut buffer).map_err(|error| {
            KeresError::engine_runtime_verify_failed(format!(
                "unable to read {} while hashing: {error}",
                path.display()
            ))
        })?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    Ok(format!("{:x}", hasher.finalize()))
}

/// Extracts the host (with port when present) from a `scheme://host/…` URL
/// string, stripping any userinfo. An unparseable URL yields `"unknown"`
/// rather than failing an install whose meaningful steps already succeeded.
pub fn host_of(url: &str) -> String {
    let Some((_, remainder)) = url.split_once("://") else {
        return "unknown".to_string();
    };
    let authority_end = remainder.find(['/', '?', '#']).unwrap_or(remainder.len());
    let authority = &remainder[..authority_end];
    let host_port = authority.rsplit('@').next().unwrap_or(authority);
    if host_port.is_empty() {
        "unknown".to_string()
    } else {
        host_port.to_string()
    }
}

/// Writes an engine manifest containing the version, install time, and — when
/// known — the artifact integrity record.
pub fn write_engine_manifest(
    manifest_path: &Path,
    version: &str,
    integrity: Option<IntegrityRecord>,
) -> Result<(), KeresError> {
    let mut manifest_json = serde_json::json!({
        "version": version,
        "installed_at_ms": crate::runtime::model::now_millis(),
    });
    if let Some(record) = integrity {
        let value = serde_json::to_value(&record).map_err(|error| {
            KeresError::engine_runtime_verify_failed(format!(
                "unable to serialize integrity record: {error}"
            ))
        })?;
        manifest_json["integrity"] = value;
    }
    fs::write(
        manifest_path,
        serde_json::to_string_pretty(&manifest_json).map_err(|error| {
            KeresError::engine_runtime_verify_failed(format!(
                "unable to serialize manifest: {error}"
            ))
        })?,
    )
    .map_err(|error| {
        KeresError::engine_runtime_verify_failed(format!(
            "unable to write {}: {error}",
            manifest_path.display()
        ))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha256_file_matches_direct_digest() {
        let temp = tempfile::tempdir().unwrap();
        let file = temp.path().join("artifact.bin");
        fs::write(&file, b"keres integrity payload").unwrap();
        let expected = format!("{:x}", Sha256::digest(b"keres integrity payload"));
        assert_eq!(sha256_file(&file).unwrap(), expected);
    }

    #[test]
    fn sha256_file_hashes_large_files_in_chunks() {
        let temp = tempfile::tempdir().unwrap();
        let file = temp.path().join("big.bin");
        let chunk = [0xABu8; 64 * 1024];
        let mut direct = Sha256::new();
        let mut written = 0usize;
        let mut out = Vec::new();
        while written < 3 * chunk.len() + 17 {
            direct.update(chunk);
            out.extend_from_slice(&chunk);
            written += chunk.len();
        }
        let tail = [0xCDu8; 17];
        direct.update(tail);
        out.extend_from_slice(&tail);
        fs::write(&file, &out).unwrap();
        assert_eq!(
            sha256_file(&file).unwrap(),
            format!("{:x}", direct.finalize())
        );
    }

    #[test]
    fn sha256_file_missing_file_is_structured_error() {
        let temp = tempfile::tempdir().unwrap();
        let error = sha256_file(&temp.path().join("missing.bin")).unwrap_err();
        assert_eq!(error.code, "ENGINE_RUNTIME_VERIFY_FAILED");
    }

    #[test]
    fn host_of_parses_common_urls() {
        assert_eq!(
            host_of("https://objects.githubusercontent.com/path/file.zip"),
            "objects.githubusercontent.com"
        );
        assert_eq!(
            host_of("https://ftp.mozilla.org/pub/firefox/releases/153.0/x.msi"),
            "ftp.mozilla.org"
        );
        assert_eq!(host_of("https://example.com:8443/a"), "example.com:8443");
        assert_eq!(host_of("https://user:pass@example.com/a"), "example.com");
        assert_eq!(host_of("https://example.com"), "example.com");
        assert_eq!(host_of("not-a-url"), "unknown");
        assert_eq!(host_of(""), "unknown");
    }

    #[test]
    fn manifest_round_trips_with_integrity_record() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("manifest.json");
        write_engine_manifest(
            &path,
            "1.2.3",
            Some(IntegrityRecord {
                artifact_sha256: "abc".to_string(),
                source_host: "example.com".to_string(),
                verified_against: VERIFIED_AGAINST_RELEASE,
            }),
        )
        .unwrap();
        let json: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(json["version"], "1.2.3");
        assert_eq!(json["integrity"]["artifactSha256"], "abc");
        assert_eq!(json["integrity"]["sourceHost"], "example.com");
        assert_eq!(json["integrity"]["verifiedAgainst"], "release-digest");
        assert!(json["installed_at_ms"].is_u64());
    }

    #[test]
    fn manifest_omits_integrity_when_unrecorded() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("manifest.json");
        write_engine_manifest(&path, "1.2.3", None).unwrap();
        let json: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(json["version"], "1.2.3");
        assert!(json.get("integrity").is_none());
    }
}
