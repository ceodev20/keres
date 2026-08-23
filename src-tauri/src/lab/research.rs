//! Detection research harness (vision §47).
//!
//! An opt-in, env-gated harness that records structured observations of
//! public fingerprinting/detection research pages so Keres can track how its
//! engines behave under real-world research techniques over time.
//!
//! Privacy boundary: response bodies are never persisted. Only the URL label,
//! status code, elapsed time, byte length, and a SHA-256 digest of the body
//! are recorded (AGENTS §21/§22). Observations never gate releases.

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::io::Read;

use crate::lab::ENV_RESEARCH_URLS;

/// One external observation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResearchObservation {
    pub label: String,
    pub url: String,
    pub http_status: Option<u16>,
    pub elapsed_ms: u64,
    /// SHA-256 of the response body — the body itself is never stored.
    pub sha256_hex: Option<String>,
    pub byte_len: u64,
    pub at_ms: u64,
    pub error: Option<String>,
}

/// SHA-256 as lowercase hex.
pub fn sha256_hex(data: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(data);
    let digest = hasher.finalize();
    let mut hex = String::with_capacity(digest.len() * 2);
    for byte in digest {
        hex.push_str(&format!("{byte:02x}"));
    }
    hex
}

/// Parses the `KERES_TEST_RESEARCH_URLS` list (`url[,url...]`). Labels derive
/// from the host; duplicates collapse while preserving order.
pub fn urls_from_env() -> Vec<(String, String)> {
    let Ok(raw) = std::env::var(ENV_RESEARCH_URLS) else {
        return Vec::new();
    };
    let mut out: Vec<(String, String)> = Vec::new();
    for entry in raw.split(',') {
        let url = entry.trim();
        if url.is_empty() || out.iter().any(|(_, existing)| existing == url) {
            continue;
        }
        let host = url
            .split("://")
            .nth(1)
            .unwrap_or(url)
            .split('/')
            .next()
            .unwrap_or(url)
            .to_string();
        out.push((host, url.to_string()));
    }
    out
}

/// Fetches one research page and records the observation. Network failures
/// become observations with `error` set — the harness measures, it does not
/// assert.
pub fn observe(label: &str, url: &str) -> ResearchObservation {
    let started = std::time::Instant::now();
    let at_ms = crate::fingerprint::model::now_millis();
    let result = ureq::get(url)
        .timeout(std::time::Duration::from_secs(15))
        .call();
    match result {
        Ok(response) => {
            let status = response.status();
            // Cap reads so a hostile page cannot balloon memory; digests of
            // truncated bodies still identify content drift within the cap.
            const CAP: u64 = 2 * 1024 * 1024;
            let mut body = Vec::new();
            let _ = response.into_reader().take(CAP + 1).read_to_end(&mut body);
            let byte_len = (body.len().min(CAP as usize)) as u64;
            let digest = sha256_hex(&body);
            ResearchObservation {
                label: label.to_string(),
                url: url.to_string(),
                http_status: Some(status),
                elapsed_ms: started.elapsed().as_millis() as u64,
                sha256_hex: Some(digest),
                byte_len,
                at_ms,
                error: None,
            }
        }
        Err(error) => ResearchObservation {
            label: label.to_string(),
            url: url.to_string(),
            http_status: None,
            elapsed_ms: started.elapsed().as_millis() as u64,
            sha256_hex: None,
            byte_len: 0,
            at_ms,
            error: Some(error.to_string()),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engines::common::test_support::EnvGuard;

    #[test]
    fn sha256_matches_known_vectors() {
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn env_list_parses_hosts_as_labels_and_dedupes() {
        let _guard = EnvGuard::set(
            ENV_RESEARCH_URLS,
            "https://example.com/tools/fp, https://example.com/tools/fp , https://other.example/path",
        );
        let list = urls_from_env();
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].0, "example.com");
        assert_eq!(list[0].1, "https://example.com/tools/fp");
        assert_eq!(list[1].0, "other.example");
    }

    #[test]
    fn missing_env_yields_no_urls() {
        let _guard = EnvGuard::remove(ENV_RESEARCH_URLS);
        assert!(urls_from_env().is_empty());
    }

    #[test]
    fn observation_serializes_without_body_content() {
        let observation = ResearchObservation {
            label: "example".into(),
            url: "https://example.invalid/".into(),
            http_status: Some(200),
            elapsed_ms: 12,
            sha256_hex: Some("deadbeef".into()),
            byte_len: 42,
            at_ms: 1,
            error: None,
        };
        let json = serde_json::to_value(&observation).unwrap();
        for field in ["label", "httpStatus", "elapsedMs", "sha256Hex", "byteLen"] {
            assert!(json.get(field).is_some(), "missing {field}");
        }
        // No body/payload fields exist by construction.
        assert!(json.get("body").is_none());
    }
}
