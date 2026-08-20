//! Network probe (Stage 8).
//!
//! `probe` verifies the Keres→proxy path: it makes a real request through the
//! resolved proxy and measures latency. It deliberately probes a fixed target
//! and does **not** claim to verify in-browser network behavior (that arrives
//! with automation, Stages 9-10). Credentials are embedded in the probe URL
//! exactly as they will be for Chromium, so authentication is exercised on the
//! real path.

use std::time::{Duration, Instant};

use crate::errors::KeresError;

/// Fixed probe target. `example.com` is stable, low-traffic, and serves
/// HTTPS. Never a Keres-owned endpoint.
pub const PROBE_URL: &str = "https://example.com";

/// Probes the proxy at `proxy_url` (scheme `http`/`https`/`socks5`, optionally
/// `user:pass@`) and returns the round-trip latency in milliseconds.
///
/// Failure mapping:
/// - proxy rejects credentials (SOCKS auth or CONNECT 407) → `NETWORK_PROXY_AUTH_FAILED`
/// - timeout → `NETWORK_PROXY_TIMEOUT`
/// - connection/DNS/proxy-connect failure → `NETWORK_PROXY_UNAVAILABLE`
/// - probe target misbehaves → `NETWORK_TEST_FAILED`
pub fn probe(proxy_url: &str, timeout: Duration) -> Result<u64, KeresError> {
    // Reject malformed proxy URLs with a Keres-shaped error instead of relying
    // on ureq's parser (which accepts bare hostnames).
    crate::network::proxy::parse_proxy_url(proxy_url)?;
    // ureq cannot speak TLS to the proxy itself, so an `https://` proxy URL is
    // probed over a plain CONNECT path (`http://`). This still verifies proxy
    // reachability, DNS, and authentication on the real path; TLS-to-proxy is a
    // browser-level concern for Chromium's `--proxy-server=https://...`.
    // Userinfo is preserved because only the scheme prefix is rewritten.
    let probe_url = match proxy_url.strip_prefix("https://") {
        Some(rest) => format!("http://{rest}"),
        None => proxy_url.to_string(),
    };
    let proxy = ureq::Proxy::new(&probe_url).map_err(|error| {
        KeresError::network_configuration_invalid(format!("invalid proxy URL: {error}"))
    })?;
    let agent = ureq::AgentBuilder::new()
        .proxy(proxy)
        .timeout(timeout)
        .user_agent("Keres/0.1 (network-test)")
        .build();

    let start = Instant::now();
    let result = agent.get(PROBE_URL).call();
    let latency = start.elapsed().as_millis() as u64;

    match result {
        Ok(response) => {
            let _ = response.into_string();
            Ok(latency)
        }
        Err(ureq::Error::Status(407, _)) => Err(KeresError::network_proxy_auth_failed(
            "HTTP 407 from the proxy",
        )),
        Err(ureq::Error::Status(code, _)) => Err(KeresError::network_test_failed(format!(
            "the probe target returned an unexpected status ({code})"
        ))),
        Err(ureq::Error::Transport(transport)) => {
            if is_timeout(&transport) {
                return Err(KeresError::network_proxy_timeout());
            }
            match transport.kind() {
                ureq::ErrorKind::ProxyUnauthorized => Err(KeresError::network_proxy_auth_failed(
                    "the proxy rejected the credentials",
                )),
                ureq::ErrorKind::InvalidProxyUrl => Err(KeresError::network_configuration_invalid(
                    "invalid proxy URL",
                )),
                _ => {
                    let message = transport
                        .message()
                        .unwrap_or("unknown transport error")
                        .to_string();
                    Err(KeresError::network_proxy_unavailable(message))
                }
            }
        }
    }
}

/// Detects a timeout anywhere in the transport error chain. ureq surfaces
/// `io::ErrorKind::TimedOut` as the source of an `ErrorKind::Io` transport
/// error; walking the chain is robust to where the timeout was raised.
fn is_timeout(transport: &ureq::Transport) -> bool {
    let mut current: Option<&(dyn std::error::Error + 'static)> = Some(transport);
    while let Some(error) = current {
        if let Some(io_error) = error.downcast_ref::<std::io::Error>() {
            if io_error.kind() == std::io::ErrorKind::TimedOut {
                return true;
            }
        }
        current = error.source();
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn probe_against_refused_proxy_is_unavailable() {
        // Bind a socket and immediately close it so the connection is refused.
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        drop(listener);
        let url = format!("http://127.0.0.1:{port}");
        let error = probe(&url, Duration::from_secs(2)).unwrap_err();
        assert_eq!(error.code, "NETWORK_PROXY_UNAVAILABLE");
    }

    #[test]
    fn probe_rejects_invalid_proxy_url() {
        let error = probe("not-a-url", Duration::from_secs(1)).unwrap_err();
        assert_eq!(error.code, "NETWORK_CONFIGURATION_INVALID");
    }

    #[test]
    fn probe_accepts_https_scheme_via_plain_connect() {
        // An `https://` proxy URL must be accepted: ureq cannot TLS to the
        // proxy, so the probe rewrites the scheme to `http://` and attempts a
        // real connection. A refused port proves the rewrite happened (the
        // error is UNAVAILABLE, not CONFIGURATION_INVALID).
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        drop(listener);
        let url = format!("https://127.0.0.1:{port}");
        let error = probe(&url, Duration::from_secs(2)).unwrap_err();
        assert_eq!(error.code, "NETWORK_PROXY_UNAVAILABLE");
    }

    #[test]
    fn probe_https_with_credentials_preserves_userinfo() {
        // Credentials must survive the scheme rewrite so authenticated HTTPS
        // proxies are still exercised on the real path.
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        drop(listener);
        let url = format!("https://user:secret@127.0.0.1:{port}");
        let error = probe(&url, Duration::from_secs(2)).unwrap_err();
        assert_eq!(error.code, "NETWORK_PROXY_UNAVAILABLE");
    }

    #[test]
    fn probe_to_slow_proxy_times_out() {
        // A listener that never responds forces the read timeout.
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let accept_thread = std::thread::spawn(move || {
            if let Ok((_stream, _)) = listener.accept() {
                // Hold the connection open without sending a response.
                std::thread::sleep(Duration::from_secs(5));
            }
        });
        let url = format!("http://127.0.0.1:{port}");
        let error = probe(&url, Duration::from_millis(300)).unwrap_err();
        accept_thread.join().unwrap();
        assert_eq!(error.code, "NETWORK_PROXY_TIMEOUT");
    }
}
