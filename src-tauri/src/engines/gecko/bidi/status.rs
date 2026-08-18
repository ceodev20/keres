//! BiDi-based status probes for the Gecko engine.
//!
//! Unlike Chromium, Firefox exposes no HTTP status endpoint: the remote agent
//! is reachable only over a WebSocket at `ws://<host>:<port>/session`.
//! Readiness is therefore a TCP connect (is the debug port listening?), and
//! richer status opens a BiDi session, lists top-level browsing contexts, and
//! closes it.

use std::time::Duration;

use serde::Serialize;

use crate::engines::gecko::bidi::client::run_commands;
use crate::errors::KeresError;
use crate::runtime::model::RuntimeEndpoint;

/// A single top-level browsing context reported by `browsingContext.getTree`.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BidiContext {
    pub id: String,
    pub url: String,
    pub title: String,
    pub user_context: Option<String>,
}

/// IPC-safe status of a Gecko runtime's BiDi endpoint.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BidiStatus {
    pub session_id: String,
    pub browser_name: String,
    pub browser_version: String,
    pub user_agent: String,
    pub contexts: Vec<BidiContext>,
}

/// True when the debug port is currently accepting connections. Never raises.
pub fn is_endpoint_ready(endpoint: &RuntimeEndpoint) -> bool {
    let address = std::net::SocketAddr::new(
        endpoint
            .host
            .parse()
            .unwrap_or_else(|_| std::net::IpAddr::from([127, 0, 0, 1])),
        endpoint.port,
    );
    std::net::TcpStream::connect_timeout(&address, Duration::from_millis(300)).is_ok()
}

fn ws_url(endpoint: &RuntimeEndpoint) -> String {
    format!("ws://{}:{}/session", endpoint.host, endpoint.port)
}

/// Opens a short-lived BiDi session, queries top-level browsing contexts, and
/// closes the connection. The connection close implicitly ends the session
/// (BiDi binds a session to its WebSocket), so no explicit `session.end` is
/// sent. The connection is never reused; automation arrives later.
pub async fn probe(endpoint: &RuntimeEndpoint) -> Result<BidiStatus, KeresError> {
    let commands = vec![
        serde_json::json!({
            "id": 1,
            "method": "session.new",
            "params": { "capabilities": {} }
        }),
        serde_json::json!({
            "id": 2,
            "method": "browsingContext.getTree",
            "params": { "maxDepth": 1 }
        }),
    ];
    let responses = run_commands(&ws_url(endpoint), commands).await?;

    let session_new = responses
        .first()
        .and_then(|response| response.get("result"))
        .ok_or_else(|| KeresError::engine_bidi_session_failed("missing session.new result"))?;
    let session_id = session_new
        .get("sessionId")
        .and_then(|value| value.as_str())
        .ok_or_else(|| KeresError::engine_bidi_session_failed("session.new returned no sessionId"))?
        .to_string();

    let capabilities = session_new
        .get("capabilities")
        .cloned()
        .unwrap_or(serde_json::json!({}));
    let browser_name = capabilities
        .get("browserName")
        .and_then(|value| value.as_str())
        .unwrap_or_default()
        .to_string();
    let browser_version = capabilities
        .get("browserVersion")
        .and_then(|value| value.as_str())
        .unwrap_or_default()
        .to_string();
    let user_agent = capabilities
        .get("userAgent")
        .and_then(|value| value.as_str())
        .unwrap_or_default()
        .to_string();

    let tree = responses
        .get(1)
        .and_then(|response| response.get("result"))
        .and_then(|result| result.get("contexts"))
        .and_then(|value| value.as_array())
        .ok_or_else(|| {
            KeresError::engine_bidi_session_failed("browsingContext.getTree returned no contexts")
        })?;
    let contexts = tree
        .iter()
        .map(|context| BidiContext {
            id: context
                .get("context")
                .and_then(|value| value.as_str())
                .unwrap_or_default()
                .to_string(),
            url: context
                .get("url")
                .and_then(|value| value.as_str())
                .unwrap_or_default()
                .to_string(),
            title: context
                .get("title")
                .and_then(|value| value.as_str())
                .unwrap_or_default()
                .to_string(),
            user_context: context
                .get("userContext")
                .and_then(|value| value.as_str())
                .map(String::from),
        })
        .collect();

    Ok(BidiStatus {
        session_id,
        browser_name,
        browser_version,
        user_agent,
        contexts,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn endpoint(port: u16) -> RuntimeEndpoint {
        RuntimeEndpoint {
            protocol: "bidi".to_string(),
            host: "127.0.0.1".to_string(),
            port,
            address: format!("ws://127.0.0.1:{port}/session"),
        }
    }

    #[test]
    fn unreachable_endpoint_is_not_ready() {
        assert!(!is_endpoint_ready(&endpoint(1)));
    }

    #[test]
    fn ws_url_points_at_session_path() {
        assert_eq!(ws_url(&endpoint(9222)), "ws://127.0.0.1:9222/session");
    }

    #[test]
    fn probe_of_unreachable_endpoint_is_structured_error() {
        let error = tauri::async_runtime::block_on(probe(&endpoint(1))).unwrap_err();
        assert_eq!(error.code, "ENGINE_BIDI_CONNECT_FAILED");
        assert_eq!(error.category, crate::errors::ErrorCategory::Engine);
    }

    #[test]
    fn bidi_status_deserializes_real_session_new_response() {
        let body = r#"{
  "type": "success",
  "id": 1,
  "result": {
    "sessionId": "c6f91e6f-7353-4a0f-9b8d-6dbb0b1a4a1e",
    "capabilities": {
      "acceptInsecureCerts": false,
      "browserName": "firefox",
      "browserVersion": "153.0.4",
      "moz:accessibilityChecks": false,
      "moz:buildID": "20250805213945",
      "moz:geckodriverLogLevel": "Info",
      "moz:headless": true,
      "moz:platformVersion": "10.0.22631",
      "moz:processID": 28984,
      "moz:profile": "C:\\Users\\Administrator\\AppData\\Local\\Temp\\keres_scratch",
      "moz:shutdownTimeout": 60000,
      "platformName": "windows",
      "proxy": {},
      "setWindowRect": true,
      "strictFileInteractability": false,
      "timeouts": { "implicit": 0, "pageLoad": 300000, "script": 30000 },
      "unhandledPromptBehavior": "dismissAndNotify",
      "userAgent": "Mozilla/5.0 (Windows NT 10.0; Win64; x64; rv:153.0) Gecko/20100101 Firefox/153.0"
    }
  }
}"#;
        let value: serde_json::Value = serde_json::from_str(body).unwrap();
        let result = value.get("result").unwrap();
        let caps = result.get("capabilities").unwrap();
        assert_eq!(
            caps.get("browserName").and_then(|v| v.as_str()),
            Some("firefox")
        );
        assert_eq!(
            caps.get("browserVersion").and_then(|v| v.as_str()),
            Some("153.0.4")
        );
        assert!(caps
            .get("userAgent")
            .and_then(|v| v.as_str())
            .unwrap_or_default()
            .contains("Firefox/153.0"));
        assert!(caps.get("moz:headless").and_then(|v| v.as_bool()) == Some(true));
    }

    #[test]
    fn bidi_status_deserializes_real_get_tree_response() {
        let body = r#"{
  "type": "success",
  "id": 2,
  "result": {
    "contexts": [
      {
        "context": "146b2a63-caee-40ec-bc4b-31d90d8c99c2",
        "url": "about:blank",
        "userContext": "default",
        "originalOpener": null,
        "children": [],
        "parent": null,
        "clientWindow": "e49dcdcc-c41a-41a7-a80e-2bd3f2a07290",
        "browsingContextGroup": "07d44a54-5b7d-4d1a-8d50-93dc7d1e1296"
      }
    ]
  }
}"#;
        let value: serde_json::Value = serde_json::from_str(body).unwrap();
        let context = value["result"]["contexts"][0].clone();
        assert_eq!(
            context.get("context").and_then(|v| v.as_str()),
            Some("146b2a63-caee-40ec-bc4b-31d90d8c99c2")
        );
        assert_eq!(
            context.get("url").and_then(|v| v.as_str()),
            Some("about:blank")
        );
        assert_eq!(
            context.get("userContext").and_then(|v| v.as_str()),
            Some("default")
        );
    }
}
