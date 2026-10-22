//! HTTP-based CDP status probes.
//!
//! `/json/version` on a Chromium devtools endpoint answers quickly and tells us
//! the browser is up, which protocol it speaks, and what version it is. This is
//! used for launch readiness and health checks — never for automation.

use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::errors::KeresError;
use crate::runtime::model::RuntimeEndpoint;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HttpVersionInfo {
    #[serde(rename = "Browser")]
    pub browser: String,
    #[serde(rename = "Protocol-Version")]
    pub protocol_version: String,
    #[serde(rename = "User-Agent")]
    pub user_agent: String,
    #[serde(rename = "webSocketDebuggerUrl")]
    pub web_socket_debugger_url: String,
}

/// Fetches `/json/version` from an endpoint. A response means the browser
/// accepts automation connections; anything else is a structured error.
///
/// The timeout is generous on purpose: this probe is the FIRST contact
/// with a browser that may still be starting up, and a browser busy
/// loading a page can take a moment to answer. A one-second deadline used
/// to fail with "timed out reading response" on slow machines even though
/// the browser was perfectly alive.
pub fn probe_http(endpoint: &RuntimeEndpoint) -> Result<HttpVersionInfo, KeresError> {
    probe_http_within(endpoint, Duration::from_secs(5))
}

/// The readiness check used while a browser is starting: a short deadline
/// keeps the poll loop quick, and a "not ready yet" answer is free.
pub fn probe_http_within(
    endpoint: &RuntimeEndpoint,
    timeout: Duration,
) -> Result<HttpVersionInfo, KeresError> {
    let url = format!("{}/json/version", endpoint.address);
    let agent = ureq::AgentBuilder::new().timeout(timeout).build();
    let body = agent
        .get(&url)
        .call()
        .map_err(|error| KeresError::engine_cdp_connect_failed(format!("{error}")))?
        .into_string()
        .map_err(|error| KeresError::engine_cdp_connect_failed(format!("{error}")))?;
    serde_json::from_str(&body)
        .map_err(|error| KeresError::engine_cdp_connect_failed(format!("{error}")))
}

/// True when `/json/version` currently answers. Never raises.
pub fn is_endpoint_ready(endpoint: &RuntimeEndpoint) -> bool {
    probe_http_within(endpoint, Duration::from_secs(1)).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unreachable_endpoint_returns_structured_error() {
        let endpoint = RuntimeEndpoint {
            protocol: "cdp".to_string(),
            host: "127.0.0.1".to_string(),
            port: 1,
            address: "http://127.0.0.1:1".to_string(),
        };
        let error = probe_http(&endpoint).unwrap_err();
        assert_eq!(error.code, "ENGINE_CDP_CONNECT_FAILED");
        assert_eq!(error.category, crate::errors::ErrorCategory::Engine);
    }

    #[test]
    fn unreachable_endpoint_is_not_ready() {
        let endpoint = RuntimeEndpoint {
            protocol: "cdp".to_string(),
            host: "127.0.0.1".to_string(),
            port: 1,
            address: "http://127.0.0.1:1".to_string(),
        };
        assert!(!is_endpoint_ready(&endpoint));
    }

    #[test]
    fn parses_real_chromium_version_response() {
        let body = r#"{
   "Browser": "Chrome/151.0.7922.138",
   "Protocol-Version": "1.3",
   "User-Agent": "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) HeadlessChrome/151.0.0.0 Safari/537.36",
   "V8-Version": "15.1.206.17",
   "WebKit-Version": "537.36 (@41fa82442390a4d4456c78f2d69a832d5720cb27)",
   "webSocketDebuggerUrl": "ws://127.0.0.1:56383/devtools/browser/46f38aea-b415-4ae6-b783-60948197a050"
}"#;
        let info: HttpVersionInfo = serde_json::from_str(body).unwrap();
        assert_eq!(info.browser, "Chrome/151.0.7922.138");
        assert_eq!(info.protocol_version, "1.3");
        assert!(info.user_agent.starts_with("Mozilla/5.0"));
        assert!(info
            .web_socket_debugger_url
            .starts_with("ws://127.0.0.1:56383/"));
    }
}
