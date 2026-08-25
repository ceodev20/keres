//! Sidecar acquisition (ADR-023 D2): fetch the pinned-digest manifest from
//! the Keres release mirror, download artifacts, verify streaming sha256
//! FAIL-CLOSED, then activate atomically.
//!
//! Trust model: the manifest lives on the same controlled mirror as updater
//! assets. Artifact integrity is verified against digests published in that
//! manifest â€” the `release-digest` strength from the Stage 16 ledger; a
//! mismatched artifact is deleted and refuses to install.

use std::path::Path;

use serde::Deserialize;

use crate::engines::common::archive::{extract_zip, flatten_single_root};
use crate::engines::common::download::download_to;
use crate::engines::common::integrity::{
    host_of, sha256_file, write_engine_manifest, IntegrityRecord, VERIFIED_AGAINST_RELEASE,
};
use crate::errors::{ErrorCategory, KeresError};

/// Default manifest location: a release asset on the public releases mirror,
/// matching the updater feed convention (ADR-017).
pub const DEFAULT_SIDECAR_MANIFEST_URL: &str =
    "https://github.com/tunagy/keres-releases/releases/latest/download/keres-local-manifest.json";

/// Manifest schema this build understands. Bump when fields change.
pub const SUPPORTED_SCHEMA_VERSION: u32 = 1;

/// Download sanity caps BEFORE any bytes flow (hostile/compromised manifest
/// guard). Binary zips stay small; GGUF models stay under 4 GB.
const MAX_BINARY_BYTES: u64 = 256 * 1024 * 1024;
const MAX_MODEL_BYTES: u64 = 4 * 1024 * 1024 * 1024;

/// One downloadable artifact with its pinned digest.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteArtifact {
    pub url: String,
    pub sha256: String,
    pub size_bytes: u64,
    /// Version label for the binary (`b1234`); ignored for models.
    #[serde(default)]
    pub tag: Option<String>,
}

/// The remote sidecar manifest.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteManifest {
    pub schema_version: u32,
    pub sidecar: RemoteArtifact,
    pub models: std::collections::HashMap<String, RemoteArtifact>,
}

/// Injectable manifest fetcher (production: ureq GET â†’ body string).
pub type FetchFn = Box<dyn Fn(&str) -> Result<String, KeresError> + Send + Sync>;

fn error(code: &'static str, message: impl Into<String>) -> KeresError {
    KeresError::new(code, ErrorCategory::Engine, message)
}

fn default_fetch(url: &str) -> Result<String, KeresError> {
    let response = ureq::get(url)
        .timeout(std::time::Duration::from_secs(30))
        .call()
        .map_err(|e| error("SIDECAR_MANIFEST_UNAVAILABLE", format!("{url}: {e}")))?;
    response.into_string().map_err(|e| {
        error(
            "SIDECAR_MANIFEST_UNAVAILABLE",
            format!("unreadable manifest body: {e}"),
        )
    })
}

/// Fetches and validates the remote manifest (schema version pinned).
pub fn fetch_manifest(fetch: Option<&FetchFn>, url: &str) -> Result<RemoteManifest, KeresError> {
    let body = match fetch {
        Some(custom) => custom(url)?,
        None => default_fetch(url)?,
    };
    let manifest: RemoteManifest = serde_json::from_str(&body).map_err(|e| {
        error(
            "SIDECAR_MANIFEST_INVALID",
            format!("manifest failed to parse: {e}"),
        )
    })?;
    if manifest.schema_version != SUPPORTED_SCHEMA_VERSION {
        return Err(error(
            "SIDECAR_MANIFEST_INVALID",
            format!(
                "manifest schema {} unsupported (this build understands {SUPPORTED_SCHEMA_VERSION})",
                manifest.schema_version
            ),
        ));
    }
    if manifest.sidecar.tag.is_none() || manifest.sidecar.url.is_empty() {
        return Err(error(
            "SIDECAR_MANIFEST_INVALID",
            "manifest sidecar entry needs a url and a version tag",
        ));
    }
    Ok(manifest)
}

/// Verifies one downloaded file against its pinned digest. Mismatch deletes
/// the staged file â€” a bad artifact never survives to activation.
fn verify_pinned(staged: &Path, expected_sha256: &str) -> Result<(), KeresError> {
    let actual = sha256_file(staged)?;
    if !actual.eq_ignore_ascii_case(expected_sha256.trim()) {
        let _ = std::fs::remove_file(staged);
        return Err(error(
            "SIDECAR_VERIFY_FAILED",
            format!(
                "artifact digest mismatch: expected {expected}, got {actual}",
                expected = expected_sha256.trim()
            ),
        ));
    }
    Ok(())
}

fn size_guard(declared: u64, max: u64) -> Result<(), KeresError> {
    if declared == 0 || declared > max {
        return Err(error(
            "SIDECAR_MANIFEST_INVALID",
            format!("artifact size {declared} outside sane bounds"),
        ));
    }
    Ok(())
}

/// Installs (or replaces) the llama-server binary from the manifest's
/// sidecar entry: zip â†’ scratch staging â†’ flatten into versions/<tag>/.
pub fn install_sidecar(root: &Path, manifest: &RemoteManifest) -> Result<String, KeresError> {
    let artifact = &manifest.sidecar;
    size_guard(artifact.size_bytes, MAX_BINARY_BYTES)?;
    let tag = artifact
        .tag
        .as_deref()
        .filter(|tag| !tag.trim().is_empty())
        .ok_or_else(|| error("SIDECAR_MANIFEST_INVALID", "missing version tag"))?;

    let scratch_dir = root.join("scratch");
    let staged_zip = scratch_dir.join("llama-server.zip");
    download_to(&artifact.url, &staged_zip)?;
    verify_pinned(&staged_zip, &artifact.sha256)?;

    let staging = scratch_dir.join(format!("sidecar-{tag}"));
    let _ = std::fs::remove_dir_all(&staging);
    extract_zip(&staged_zip, &staging).map_err(|e| {
        error(
            "SIDECAR_INSTALL_FAILED",
            format!("unable to unpack binary archive: {e}"),
        )
    })?;

    let dest = root.join("versions").join(tag);
    let _ = std::fs::remove_dir_all(&dest);
    if let Err(e) = flatten_single_root(&staging, &dest) {
        let _ = std::fs::remove_dir_all(&staging);
        let _ = std::fs::remove_file(&staged_zip);
        return Err(error(
            "SIDECAR_INSTALL_FAILED",
            format!("unable to stage version {tag}: {e}"),
        ));
    }
    // The archive must carry the server at its root after flattening.
    if !dest.join("llama-server.exe").is_file() {
        let _ = std::fs::remove_dir_all(&dest);
        let _ = std::fs::remove_dir_all(&staging);
        let _ = std::fs::remove_file(&staged_zip);
        return Err(error(
            "SIDECAR_VERIFY_FAILED",
            "binary archive does not contain llama-server.exe",
        ));
    }
    let _ = std::fs::remove_dir_all(&staging);
    let _ = std::fs::remove_file(&staged_zip);

    write_engine_manifest(
        &dest.join("manifest.json"),
        tag,
        Some(IntegrityRecord {
            artifact_sha256: artifact.sha256.trim().to_ascii_lowercase(),
            source_host: host_of(&artifact.url),
            verified_against: VERIFIED_AGAINST_RELEASE,
        }),
    )?;
    Ok(tag.to_string())
}

/// Installs one model GGUF by id. Fails honestly for unknown ids.
pub fn install_model(
    root: &Path,
    manifest: &RemoteManifest,
    model_id: &str,
) -> Result<(), KeresError> {
    let spec = crate::sidecar::model_spec(model_id).ok_or_else(|| {
        error(
            "IPC_INVALID_ARGUMENT",
            format!("unknown model '{model_id}'"),
        )
    })?;
    let artifact = manifest.models.get(model_id).ok_or_else(|| {
        error(
            "SIDECAR_MANIFEST_INVALID",
            format!("manifest does not carry model '{model_id}'"),
        )
    })?;
    size_guard(artifact.size_bytes, MAX_MODEL_BYTES)?;

    let scratch_dir = root.join("scratch");
    let staged = scratch_dir.join(spec.file_name);
    download_to(&artifact.url, &staged)?;
    verify_pinned(&staged, &artifact.sha256)?;

    let models_dir = root.join("models");
    std::fs::create_dir_all(&models_dir)
        .map_err(|e| error("SIDECAR_INSTALL_FAILED", format!("models dir: {e}")))?;
    let dest = models_dir.join(spec.file_name);
    std::fs::rename(&staged, &dest).map_err(|e| {
        let _ = std::fs::remove_file(&staged);
        error(
            "SIDECAR_INSTALL_FAILED",
            format!("unable to activate model {model_id}: {e}"),
        )
    })?;
    write_engine_manifest(
        &models_dir.join(format!("{}.json", spec.id)),
        spec.id,
        Some(IntegrityRecord {
            artifact_sha256: artifact.sha256.trim().to_ascii_lowercase(),
            source_host: host_of(&artifact.url),
            verified_against: VERIFIED_AGAINST_RELEASE,
        }),
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use sha2::{Digest, Sha256};
    use std::io::{Read, Write};
    use std::net::TcpListener;

    fn temp_root() -> (tempfile::TempDir, std::path::PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("keres-local");
        std::fs::create_dir_all(&root).unwrap();
        (dir, root)
    }

    /// One-shot loopback HTTP server serving fixed bytes (updates
    /// loopback_test precedent).
    struct ByteServer {
        port: u16,
        handle: Option<std::thread::JoinHandle<()>>,
    }

    impl ByteServer {
        fn start(body: Vec<u8>) -> Self {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let port = listener.local_addr().unwrap().port();
            let handle = std::thread::spawn(move || {
                if let Ok((mut stream, _)) = listener.accept() {
                    let mut buffer = [0u8; 4096];
                    let _ = stream.read(&mut buffer);
                    let head = format!(
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        body.len()
                    );
                    let _ = stream.write_all(head.as_bytes());
                    let _ = stream.write_all(&body);
                    let _ = stream.flush();
                }
            });
            Self {
                port,
                handle: Some(handle),
            }
        }

        fn url(&self) -> String {
            format!("http://127.0.0.1:{}/artifact", self.port)
        }
    }

    impl Drop for ByteServer {
        fn drop(&mut self) {
            // Accept may still be parked; the thread ends with the listener.
            if let Some(handle) = self.handle.take() {
                let _ = handle.join();
            }
        }
    }

    fn zip_with_exe() -> Vec<u8> {
        let mut buffer = std::io::Cursor::new(Vec::new());
        {
            let mut writer = zip::ZipWriter::new(&mut buffer);
            writer
                .start_file("llama-server.exe", zip::write::SimpleFileOptions::default())
                .unwrap();
            std::io::Write::write_all(&mut writer, b"fake llama-server").unwrap();
            writer.finish().unwrap();
        }
        buffer.into_inner()
    }

    #[test]
    fn manifest_fetch_validates_schema_and_shape() {
        let good = r#"{"schemaVersion":1,"sidecar":{"url":"https://x/s.zip","sha256":"ab","sizeBytes":5,"tag":"b1"},"models":{}}"#;
        let fetch: FetchFn = Box::new(move |_url| Ok(good.to_string()));
        let parsed = fetch_manifest(Some(&fetch), "u").unwrap();
        assert_eq!(parsed.sidecar.tag.as_deref(), Some("b1"));

        let wrong_schema = r#"{"schemaVersion":99,"sidecar":{"url":"https://x","sha256":"a","sizeBytes":1,"tag":"t"},"models":{}}"#;
        let fetch_bad: FetchFn = Box::new(move |_url| Ok(wrong_schema.to_string()));
        assert_eq!(
            fetch_manifest(Some(&fetch_bad), "u").unwrap_err().code,
            "SIDECAR_MANIFEST_INVALID"
        );

        let fetch_down: FetchFn = Box::new(|_url: &str| Err(KeresError::internal("down")));
        assert_eq!(
            fetch_manifest(Some(&fetch_down), "u").unwrap_err().code,
            // The injected fetch's error propagates verbatim — callers own
            // transport-error semantics (the production default fetch wraps
            // failures as SIDECAR_MANIFEST_UNAVAILABLE).
            "INTERNAL_ERROR"
        );
    }

    #[test]
    fn sidecar_installs_from_pinned_digest_and_writes_ledger() {
        let (_guard, root) = temp_root();
        let zip_bytes = zip_with_exe();
        let digest = format!("{:x}", Sha256::digest(&zip_bytes));
        let server = ByteServer::start(zip_bytes.clone());
        let manifest = RemoteManifest {
            schema_version: 1,
            sidecar: RemoteArtifact {
                url: server.url(),
                sha256: digest.clone(),
                size_bytes: zip_bytes.len() as u64,
                tag: Some("b1234".to_string()),
            },
            models: std::collections::HashMap::new(),
        };
        let tag = install_sidecar(&root, &manifest).unwrap();
        assert_eq!(tag, "b1234");
        let exe = root.join("versions").join("b1234").join("llama-server.exe");
        assert_eq!(std::fs::read(&exe).unwrap(), b"fake llama-server");
        let ledger: serde_json::Value = serde_json::from_str(
            &std::fs::read_to_string(root.join("versions").join("b1234").join("manifest.json"))
                .unwrap(),
        )
        .unwrap();
        assert_eq!(ledger["integrity"]["verifiedAgainst"], "release-digest");
        assert_eq!(ledger["integrity"]["artifactSha256"], digest.to_lowercase());
        drop(server);
    }

    #[test]
    fn digest_mismatch_deletes_the_staged_artifact() {
        let (_guard, root) = temp_root();
        let zip_bytes = zip_with_exe();
        let server = ByteServer::start(zip_bytes.clone());
        let manifest = RemoteManifest {
            schema_version: 1,
            sidecar: RemoteArtifact {
                url: server.url(),
                sha256: "0".repeat(64),
                size_bytes: zip_bytes.len() as u64,
                tag: Some("b1234".to_string()),
            },
            models: std::collections::HashMap::new(),
        };
        assert_eq!(
            install_sidecar(&root, &manifest).unwrap_err().code,
            "SIDECAR_VERIFY_FAILED"
        );
        assert!(!root.join("versions").join("b1234").exists());
        assert!(!root.join("scratch").join("llama-server.zip").exists());
        drop(server);
    }

    #[test]
    fn unknown_model_id_is_a_structured_refusal() {
        let (_guard, root) = temp_root();
        let manifest = RemoteManifest {
            schema_version: 1,
            sidecar: RemoteArtifact {
                url: "http://127.0.0.1:1/s.zip".to_string(),
                sha256: "0".repeat(64),
                size_bytes: 10,
                tag: Some("b1".to_string()),
            },
            models: std::collections::HashMap::new(),
        };
        assert_eq!(
            install_model(&root, &manifest, "gpt-5-turbo")
                .unwrap_err()
                .code,
            "IPC_INVALID_ARGUMENT"
        );
    }

    #[test]
    fn size_guards_reject_hostile_manifests() {
        assert!(size_guard(0, MAX_BINARY_BYTES).is_err());
        assert!(size_guard(MAX_MODEL_BYTES + 1, MAX_MODEL_BYTES).is_err());
        assert!(size_guard(10, MAX_BINARY_BYTES).is_ok());
    }
}
