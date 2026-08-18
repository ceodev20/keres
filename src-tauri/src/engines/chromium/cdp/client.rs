//! Minimal WebSocket CDP client.
//!
//! Stage 4 uses CDP for status only. This client connects to the browser
//! endpoint, sends one message, and reads the matching response — no persistent
//! session. Full automation arrives in a later stage; everything here is kept
//! deliberately small.

use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use serde::Deserialize;
use tokio_tungstenite::connect_async;
use tokio_tungstenite::tungstenite::Message;

use crate::errors::KeresError;

/// Result of the CDP `Browser.getVersion` command.
#[derive(Debug, Clone, Deserialize, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BrowserVersion {
    pub protocol_version: String,
    pub product: String,
    pub revision: String,
    pub user_agent: String,
    pub js_version: String,
}

#[derive(Debug, Deserialize)]
struct CdpResponse {
    id: u64,
    #[serde(default)]
    result: Option<BrowserVersion>,
    #[serde(default)]
    error: Option<serde_json::Value>,
}

/// Fetches the browser version over the DevTools WebSocket. The connection is
/// short-lived: it is opened, one command is answered, and it closes.
///
/// The caller supplies the browser-level WebSocket URL, which Chromium only
/// exposes with its browser id (the bare `/devtools/browser` path is not
/// accepted by recent versions). Discover it via [`crate::engines::chromium::cdp::status::probe_http`].
pub async fn get_version(ws_url: &str) -> Result<BrowserVersion, KeresError> {
    let (socket, _) = connect_async(ws_url)
        .await
        .map_err(|error| KeresError::engine_cdp_connect_failed(format!("{error}")))?;
    let (mut sink, mut stream) = socket.split();
    sink.send(Message::Text(
        r#"{"id":1,"method":"Browser.getVersion"}"#.into(),
    ))
    .await
    .map_err(|error| KeresError::engine_cdp_connect_failed(format!("{error}")))?;

    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    while std::time::Instant::now() < deadline {
        let remaining = deadline.saturating_duration_since(std::time::Instant::now());
        match tokio::time::timeout(remaining, stream.next()).await {
            Ok(Some(Ok(Message::Text(text)))) => {
                let response: CdpResponse = serde_json::from_str(&text).map_err(|error| {
                    KeresError::engine_cdp_connect_failed(format!("invalid CDP response: {error}"))
                })?;
                if response.id != 1 {
                    continue;
                }
                if response.error.is_some() {
                    return Err(KeresError::engine_cdp_connect_failed(
                        "CDP returned an error response",
                    ));
                }
                if let Some(result) = response.result {
                    return Ok(result);
                }
            }
            Ok(Some(Ok(_))) => continue,
            Ok(Some(Err(error))) => {
                return Err(KeresError::engine_cdp_connect_failed(format!("{error}")));
            }
            Ok(None) => {
                return Err(KeresError::engine_cdp_connect_failed(
                    "connection closed by the browser",
                ));
            }
            Err(_) => return Err(KeresError::engine_cdp_response_timeout()),
        }
    }
    Err(KeresError::engine_cdp_response_timeout())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn browser_version_deserializes_cdp_fields() {
        let json = r#"{"protocolVersion":"1.3","product":"Chrome/140.0.6874.45","revision":"@hash","userAgent":"Mozilla/5.0","jsVersion":"14.0.0"}"#;
        let version: BrowserVersion = serde_json::from_str(json).unwrap();
        assert_eq!(version.protocol_version, "1.3");
        assert_eq!(version.product, "Chrome/140.0.6874.45");
        assert_eq!(version.user_agent, "Mozilla/5.0");
    }
}
