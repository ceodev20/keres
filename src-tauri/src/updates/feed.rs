//! Feed + artifact fetching (Stage 17).
//!
//! `FeedFetcher` is the hermetic seam: production uses a real ureq agent;
//! tests inject fakes or point the real fetcher at a loopback server. Every
//! fetch enforces a hard size cap — oversized responses are treated as
//! hostile, truncated reads are an error.

use std::io::Read;
use std::time::Duration;

use crate::errors::KeresError;

pub trait FeedFetcher: Send + Sync {
    /// Fetches up to `max_bytes` from `url` (already validated by
    /// [`crate::updates::model::validate_update_url`]).
    fn fetch(&self, url: &str, max_bytes: u64) -> Result<Vec<u8>, KeresError>;
}

/// Production fetcher: blocking ureq with a total timeout. Runs on
/// spawn_blocking threads only (never the UI thread).
#[derive(Default)]
pub struct UreqFetcher {
    pub timeout: Option<Duration>,
}

impl FeedFetcher for UreqFetcher {
    fn fetch(&self, url: &str, max_bytes: u64) -> Result<Vec<u8>, KeresError> {
        let mut builder = ureq::AgentBuilder::new().user_agent("Keres/update-check");
        if let Some(timeout) = self.timeout {
            builder = builder.timeout(timeout);
        }
        let agent = builder.build();

        let response = agent.get(url).call().map_err(|error| match error {
            ureq::Error::Status(code, _) => KeresError::update_check_failed(format!("HTTP {code}")),
            ureq::Error::Transport(transport) => {
                let message = transport
                    .message()
                    .unwrap_or("unknown transport error")
                    .to_string();
                KeresError::update_check_failed(message)
            }
        })?;

        // Honor Content-Length when present so absurd sizes fail fast.
        if let Some(length) = response
            .header("content-length")
            .and_then(|v| v.parse::<u64>().ok())
        {
            if length > max_bytes {
                return Err(KeresError::update_artifact_too_large(max_bytes));
            }
        }

        read_capped(response.into_reader(), max_bytes)
    }
}

fn read_capped(reader: impl Read, max_bytes: u64) -> Result<Vec<u8>, KeresError> {
    // Read one extra byte beyond the cap so overflow is detectable.
    let mut limited = reader.take(max_bytes.saturating_add(1));
    let mut buffer = Vec::new();
    limited
        .read_to_end(&mut buffer)
        .map_err(|error| KeresError::update_download_failed(error.to_string()))?;
    if buffer.len() as u64 > max_bytes {
        return Err(KeresError::update_artifact_too_large(max_bytes));
    }
    Ok(buffer)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn capped_reads_reject_oversized_payloads() {
        let payload = vec![0u8; 128];
        assert!(read_capped(std::io::Cursor::new(payload), 64).is_err());
    }

    #[test]
    fn capped_reads_accept_exact_fits() {
        let payload = vec![7u8; 64];
        let read = read_capped(std::io::Cursor::new(payload), 64).unwrap();
        assert_eq!(read.len(), 64);
    }
}
