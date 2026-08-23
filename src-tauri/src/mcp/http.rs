//! Loopback HTTP transport for the MCP server (Stage 11).
//!
//! A minimal hand-rolled HTTP/1.1 implementation over a tokio `TcpListener`,
//! bound to `127.0.0.1` only — remote exposure is out of scope for this stage
//! and must never be enabled implicitly (stage11.md §10).
//!
//! Scope decisions, stated honestly:
//!
//! - One endpoint (`POST /mcp`) carrying single JSON-RPC messages; responses
//!   are plain JSON (the Streamable-HTTP "JSON response mode").
//! - `DELETE /mcp` ends a session. `GET /mcp` (SSE stream) is deferred and
//!   answered `405`; no Keres feature depends on it yet.
//! - Every request requires `Authorization: Bearer <token>` (see
//!   [`crate::mcp::auth`]).

use std::sync::Arc;

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::watch;
use tokio::time::{timeout, Duration};

use crate::errors::KeresError;
use crate::mcp::auth::{bearer_token, TokenService};
use crate::mcp::protocol::error_codes;
use crate::mcp::server::{MessageOutcome, ServerCore};
use crate::mcp::MAX_REQUEST_BODY_BYTES;

pub const MCP_HTTP_PATH: &str = "/mcp";
const HEADER_LIMIT_BYTES: usize = 16 * 1024;
const IDLE_READ_TIMEOUT_SECS: u64 = 120;

/// A running HTTP transport. Drop-in handle for the application state.
pub struct HttpTransport {
    pub port: u16,
    shutdown: watch::Sender<bool>,
}

impl HttpTransport {
    /// Signals the listener to stop and closes idle connections at their next
    /// read boundary.
    pub fn stop(&self) {
        let _ = self.shutdown.send(true);
    }
}

/// Binds the loopback listener and starts serving. Returns the bound port
/// (useful when `port` is 0, e.g. tests).
pub async fn serve(
    port: u16,
    core: Arc<ServerCore>,
    tokens: Arc<TokenService>,
) -> Result<HttpTransport, KeresError> {
    let listener = TcpListener::bind(("127.0.0.1", port))
        .await
        .map_err(|error| {
            KeresError::mcp_transport(format!("could not bind 127.0.0.1:{port}: {error}"))
        })?;
    let bound_port = listener
        .local_addr()
        .map_err(|error| {
            KeresError::mcp_transport(format!("bound socket has no address: {error}"))
        })?
        .port();

    let (shutdown_tx, mut shutdown_rx) = watch::channel(false);
    let accept_core = Arc::clone(&core);
    let accept_tokens = Arc::clone(&tokens);

    tokio::spawn(async move {
        loop {
            tokio::select! {
                changed = shutdown_rx.changed() => {
                    if changed.is_err() || *shutdown_rx.borrow() {
                        break;
                    }
                }
                accepted = listener.accept() => {
                    match accepted {
                        Ok((stream, peer)) => {
                            if !peer.ip().is_loopback() {
                                // Belt and braces: the bind is loopback-only.
                                drop(stream);
                                continue;
                            }
                            log::debug!("mcp.http.connection_accepted");
                            tokio::spawn(handle_connection(
                                stream,
                                Arc::clone(&accept_core),
                                Arc::clone(&accept_tokens),
                                shutdown_rx.clone(),
                            ));
                        }
                        Err(error) => {
                            log::warn!("mcp.http.accept_failed ({error})");
                            // Transient accept errors should not kill the server.
                            tokio::time::sleep(Duration::from_millis(50)).await;
                        }
                    }
                }
            }
        }
        log::info!("mcp.http.listener_stopped");
    });

    log::info!("mcp.http.listening (127.0.0.1:{bound_port})");
    Ok(HttpTransport {
        port: bound_port,
        shutdown: shutdown_tx,
    })
}

struct IncomingRequest {
    method: String,
    path: String,
    keep_alive: bool,
    session_id: Option<String>,
    authorization: Option<String>,
    body: Vec<u8>,
}

enum ReadOutcome {
    Request(IncomingRequest),
    /// Client disconnected before sending anything (idle keep-alive close).
    Closed,
    /// Malformed input: respond with this status and close.
    Bad(u16, &'static str),
}

async fn read_request(stream: &mut TcpStream) -> ReadOutcome {
    let mut buffer: Vec<u8> = Vec::with_capacity(1024);
    let mut chunk = [0u8; 4096];

    let header_end = loop {
        if buffer.len() > HEADER_LIMIT_BYTES {
            return ReadOutcome::Bad(431, "request header too large");
        }
        let read = match timeout(
            Duration::from_secs(IDLE_READ_TIMEOUT_SECS),
            stream.read(&mut chunk),
        )
        .await
        {
            Err(_) => return ReadOutcome::Closed, // idle timeout
            Ok(Ok(0)) | Ok(Err(_)) => {
                if buffer.is_empty() {
                    return ReadOutcome::Closed;
                }
                return ReadOutcome::Bad(400, "truncated request");
            }
            Ok(Ok(count)) => count,
        };
        buffer.extend_from_slice(&chunk[..read]);
        if let Some(position) = find_subslice(&buffer, b"\r\n\r\n") {
            break position;
        }
    };

    let head = String::from_utf8_lossy(&buffer[..header_end]).to_string();
    let mut lines = head.split("\r\n");
    let request_line = lines.next().unwrap_or_default();
    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or_default().to_ascii_uppercase();
    let raw_path = parts.next().unwrap_or_default().to_string();
    let version = parts.next().unwrap_or_default().to_string();
    if method.is_empty() || raw_path.is_empty() || !version.starts_with("HTTP/") {
        return ReadOutcome::Bad(400, "malformed request line");
    }

    let mut content_length: Option<usize> = None;
    let mut chunked = false;
    let mut keep_alive = version != "HTTP/1.0";
    let mut session_id: Option<String> = None;
    let mut authorization: Option<String> = None;
    for line in lines {
        let Some((name, value)) = line.split_once(':') else {
            continue;
        };
        let name = name.trim().to_ascii_lowercase();
        let value = value.trim();
        match name.as_str() {
            "content-length" => {
                content_length = value.parse::<usize>().ok();
            }
            "transfer-encoding" => {
                if value.to_ascii_lowercase().contains("chunked") {
                    chunked = true;
                }
            }
            "connection" => {
                let lowered = value.to_ascii_lowercase();
                keep_alive = lowered.contains("keep-alive");
                if lowered.contains("close") {
                    keep_alive = false;
                }
            }
            "mcp-session-id" => session_id = Some(value.to_string()),
            "authorization" => authorization = Some(value.to_string()),
            _ => {}
        }
    }

    if chunked {
        return ReadOutcome::Bad(501, "chunked transfer encoding is not supported");
    }
    let content_length = content_length.unwrap_or(0);
    if content_length > MAX_REQUEST_BODY_BYTES {
        return ReadOutcome::Bad(413, "request body too large");
    }

    let header_bytes = header_end + 4;
    let total_needed = header_bytes + content_length;
    while buffer.len() < total_needed {
        let read = match stream.read(&mut chunk).await {
            Ok(0) | Err(_) => return ReadOutcome::Bad(400, "truncated body"),
            Ok(count) => count,
        };
        buffer.extend_from_slice(&chunk[..read]);
    }

    let path = raw_path.split('?').next().unwrap_or_default().to_string();
    ReadOutcome::Request(IncomingRequest {
        method,
        path,
        keep_alive,
        session_id,
        authorization,
        body: buffer[header_bytes..total_needed].to_vec(),
    })
}

fn find_subslice(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

fn status_text(status: u16) -> &'static str {
    match status {
        200 => "OK",
        202 => "Accepted",
        400 => "Bad Request",
        401 => "Unauthorized",
        404 => "Not Found",
        405 => "Method Not Allowed",
        413 => "Payload Too Large",
        431 => "Request Header Fields Too Large",
        500 => "Internal Server Error",
        501 => "Not Implemented",
        _ => "Unknown",
    }
}

fn build_response(
    status: u16,
    body: &[u8],
    extra_headers: &[(&str, &str)],
    close: bool,
) -> Vec<u8> {
    let mut response = format!(
        "HTTP/1.1 {} {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n",
        status,
        status_text(status),
        body.len()
    );
    for (name, value) in extra_headers {
        response.push_str(name);
        response.push_str(": ");
        response.push_str(value);
        response.push_str("\r\n");
    }
    response.push_str(if close {
        "Connection: close\r\n\r\n"
    } else {
        "Connection: keep-alive\r\n\r\n"
    });
    let mut bytes = response.into_bytes();
    bytes.extend_from_slice(body);
    bytes
}

fn json_rpc_error_body(code: i64, message: &str) -> Vec<u8> {
    serde_json::json!({
        "jsonrpc": "2.0",
        "id": null,
        "error": { "code": code, "message": message }
    })
    .to_string()
    .into_bytes()
}

async fn handle_connection(
    mut stream: TcpStream,
    core: Arc<ServerCore>,
    tokens: Arc<TokenService>,
    shutdown: watch::Receiver<bool>,
) {
    let _ = stream.set_nodelay(true);
    loop {
        if *shutdown.borrow() {
            break;
        }
        let incoming = match read_request(&mut stream).await {
            ReadOutcome::Closed => break,
            ReadOutcome::Bad(status, reason) => {
                let body = json_rpc_error_body(error_codes::INVALID_REQUEST, reason);
                let _ = stream
                    .write_all(&build_response(status, &body, &[], true))
                    .await;
                break;
            }
            ReadOutcome::Request(request) => request,
        };
        let close_after = !incoming.keep_alive || *shutdown.borrow();

        if incoming.path != MCP_HTTP_PATH {
            let body = json_rpc_error_body(error_codes::INVALID_REQUEST, "unknown path");
            let _ = stream
                .write_all(&build_response(404, &body, &[], true))
                .await;
            break;
        }

        // Authentication gates every method, including initialize.
        let authorized = incoming
            .authorization
            .as_deref()
            .and_then(bearer_token)
            .map(|presented| tokens.verify(presented).unwrap_or(false))
            .unwrap_or(false);
        if !authorized {
            // Stage 16: auth failures are observable (WARN + security
            // counter). The presented material is never logged.
            log::warn!("mcp.http.auth_rejected");
            crate::runtime::metrics::global().record_mcp_auth_failure();
            let body = json_rpc_error_body(
                error_codes::INVALID_REQUEST,
                "invalid or missing bearer token",
            );
            let _ = stream
                .write_all(&build_response(401, &body, &[], true))
                .await;
            break;
        }

        match incoming.method.as_str() {
            "POST" => {
                let session_key = incoming.session_id.clone();
                let core = Arc::clone(&core);
                let handled = tokio::task::spawn_blocking(move || {
                    core.handle_body(session_key.as_deref(), &incoming_body(incoming))
                })
                .await;
                let outcome = match handled {
                    Ok(outcome) => outcome,
                    Err(join_error) => {
                        log::error!("mcp.http.handler_panicked ({join_error})");
                        MessageOutcome::Respond {
                            body: serde_json::to_value(
                                crate::mcp::protocol::JsonRpcResponse::failure(
                                    &serde_json::Value::Null,
                                    crate::mcp::protocol::JsonRpcError::new(
                                        error_codes::INTERNAL_ERROR,
                                        "the MCP handler terminated unexpectedly",
                                    ),
                                ),
                            )
                            .unwrap_or_default(),
                            session_id: None,
                        }
                    }
                };
                let mut headers: Vec<(String, String)> = Vec::new();
                let (status, body) = match outcome {
                    MessageOutcome::Respond { body, session_id } => {
                        if let Some(id) = session_id {
                            headers.push(("Mcp-Session-Id".to_string(), id));
                        }
                        (200, serde_json::to_string(&body).unwrap_or_default())
                    }
                    MessageOutcome::Accepted => (202, String::new()),
                    MessageOutcome::Reject { status, error } => (
                        status,
                        serde_json::to_value(crate::mcp::protocol::JsonRpcResponse::failure(
                            &serde_json::Value::Null,
                            error,
                        ))
                        .map(|value| value.to_string())
                        .unwrap_or_default(),
                    ),
                };
                let header_refs: Vec<(&str, &str)> = headers
                    .iter()
                    .map(|(name, value)| (name.as_str(), value.as_str()))
                    .collect();
                let _ = stream
                    .write_all(&build_response(
                        status,
                        body.as_bytes(),
                        &header_refs,
                        close_after,
                    ))
                    .await;
            }
            "DELETE" => {
                if let Some(key) = incoming.session_id.as_deref() {
                    core.remove_connection(key);
                }
                let _ = stream
                    .write_all(&build_response(200, b"{}", &[], true))
                    .await;
            }
            "GET" | "OPTIONS" => {
                let body = json_rpc_error_body(
                    error_codes::INVALID_REQUEST,
                    "SSE streaming is deferred; use POST with Accept: application/json",
                );
                let allow: &[(&str, &str)] = &[("Allow", "POST, DELETE")];
                let _ = stream
                    .write_all(&build_response(405, &body, allow, true))
                    .await;
            }
            other => {
                let body = json_rpc_error_body(
                    error_codes::INVALID_REQUEST,
                    &format!("unsupported method {other}"),
                );
                let _ = stream
                    .write_all(&build_response(405, &body, &[], true))
                    .await;
            }
        }

        if close_after {
            break;
        }
    }
    let _ = stream.shutdown().await;
}

/// Extracts the body without reborrowing conflicts inside the closure above.
fn incoming_body(request: IncomingRequest) -> Vec<u8> {
    request.body
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::McpAccessPreset;
    use crate::mcp::test_support::FakeBackend;
    use crate::network::credential_store::InMemoryCredentialStore;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    async fn start_server(preset: McpAccessPreset) -> (HttpTransport, Arc<TokenService>, String) {
        let core = crate::mcp::test_support::core_with_backend(FakeBackend::default(), preset);
        let tokens = Arc::new(TokenService::new(Arc::new(InMemoryCredentialStore::new())));
        let expected = tokens.rotate().expect("token rotated");
        let transport = serve(0, core, Arc::clone(&tokens))
            .await
            .expect("server started");
        (transport, tokens, expected)
    }

    async fn exchange(port: u16, request: &str) -> String {
        let mut stream = TcpStream::connect(("127.0.0.1", port))
            .await
            .expect("connected");
        stream.write_all(request.as_bytes()).await.unwrap();
        let mut response = Vec::new();
        let _ = stream.read_to_end(&mut response).await.unwrap();
        String::from_utf8_lossy(&response).to_string()
    }

    fn post(path: &str, session: Option<&str>, token: Option<&str>, body: &str) -> String {
        let mut request = format!("POST {path} HTTP/1.1\r\nHost: 127.0.0.1\r\n");
        if let Some(token) = token {
            request.push_str(&format!("Authorization: Bearer {token}\r\n"));
        }
        if let Some(session) = session {
            request.push_str(&format!("Mcp-Session-Id: {session}\r\n"));
        }
        request.push_str(&format!(
            "Content-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        ));
        request
    }

    #[tokio::test]
    async fn requests_without_a_valid_token_are_rejected() {
        let (transport, _tokens, token) = start_server(McpAccessPreset::BrowseAndInteract).await;
        let missing = exchange(
            transport.port,
            &post(
                "/mcp",
                None,
                None,
                r#"{"jsonrpc":"2.0","id":1,"method":"ping"}"#,
            ),
        )
        .await;
        assert!(missing.starts_with("HTTP/1.1 401"), "{missing}");

        let wrong = exchange(
            transport.port,
            &post(
                "/mcp",
                None,
                Some("wrong-token"),
                r#"{"jsonrpc":"2.0","id":1,"method":"ping"}"#,
            ),
        )
        .await;
        assert!(wrong.starts_with("HTTP/1.1 401"), "{wrong}");

        let good = exchange(
            transport.port,
            &post(
                "/mcp",
                None,
                Some(&token),
                r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{}}}"#,
            ),
        )
        .await;
        assert!(good.starts_with("HTTP/1.1 200"), "{good}");
        transport.stop();
    }

    #[tokio::test]
    async fn initialize_returns_a_session_header_and_ping_reuses_it() {
        let (transport, _tokens, token) = start_server(McpAccessPreset::BrowseAndInteract).await;
        let init_body = serde_json::json!({
            "jsonrpc":"2.0","id":1,"method":"initialize",
            "params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"t","version":"0"}}
        });
        let raw = exchange(
            transport.port,
            &post("/mcp", None, Some(&token), &init_body.to_string()),
        )
        .await;
        assert!(raw.contains("\"protocolVersion\""), "{raw}");
        let session = raw
            .lines()
            .find_map(|line| line.strip_prefix("Mcp-Session-Id: "))
            .map(|value| value.trim().to_string())
            .expect("session header present");

        let notified = exchange(
            transport.port,
            &post(
                "/mcp",
                Some(&session),
                Some(&token),
                r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
            ),
        )
        .await;
        assert!(notified.starts_with("HTTP/1.1 202"), "{notified}");

        let ping = exchange(
            transport.port,
            &post(
                "/mcp",
                Some(&session),
                Some(&token),
                r#"{"jsonrpc":"2.0","id":9,"method":"ping"}"#,
            ),
        )
        .await;
        assert!(ping.contains("\"id\":9"), "{ping}");
        transport.stop();
    }

    #[tokio::test]
    async fn tools_calls_flow_through_the_full_stack() {
        let (transport, _tokens, token) = start_server(McpAccessPreset::ObserveOnly).await;
        let core_preset = McpAccessPreset::ObserveOnly;
        let _ = core_preset;
        let session = initialize_over_http(transport.port, &token).await;

        let listed = exchange(
            transport.port,
            &post(
                "/mcp",
                Some(&session),
                Some(&token),
                r#"{"jsonrpc":"2.0","id":3,"method":"tools/list"}"#,
            ),
        )
        .await;
        assert!(listed.contains("browser_snapshot"), "{listed}");
        assert!(!listed.contains("browser_navigate"), "{listed}");
        transport.stop();
    }

    async fn initialize_over_http(port: u16, token: &str) -> String {
        let init_body = serde_json::json!({
            "jsonrpc":"2.0","id":1,"method":"initialize",
            "params":{"protocolVersion":"2025-06-18","capabilities":{}}
        });
        let raw = exchange(
            port,
            &post("/mcp", None, Some(token), &init_body.to_string()),
        )
        .await;
        let session = raw
            .lines()
            .find_map(|line| line.strip_prefix("Mcp-Session-Id: "))
            .map(|value| value.trim().to_string())
            .expect("session header");
        let _ = exchange(
            port,
            &post(
                "/mcp",
                Some(&session),
                Some(token),
                r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
            ),
        )
        .await;
        session
    }

    #[tokio::test]
    async fn unknown_paths_and_methods_are_handled_honestly() {
        let (transport, _tokens, token) = start_server(McpAccessPreset::BrowseAndInteract).await;
        let wrong_path = exchange(transport.port, &post("/other", None, Some(&token), "{}")).await;
        assert!(wrong_path.starts_with("HTTP/1.1 404"));

        let get = exchange(
            transport.port,
            &format!("GET /mcp HTTP/1.1\r\nHost: x\r\nAuthorization: Bearer {token}\r\nConnection: close\r\n\r\n"),
        )
        .await;
        assert!(get.starts_with("HTTP/1.1 405"), "{get}");

        let session = initialize_over_http(transport.port, &token).await;
        let deleted = exchange(
            transport.port,
            &format!("DELETE /mcp HTTP/1.1\r\nHost: x\r\nMcp-Session-Id: {session}\r\nAuthorization: Bearer {token}\r\nConnection: close\r\n\r\n"),
        )
        .await;
        assert!(deleted.starts_with("HTTP/1.1 200"), "{deleted}");

        let after_delete = exchange(
            transport.port,
            &post(
                "/mcp",
                Some(&session),
                Some(&token),
                r#"{"jsonrpc":"2.0","id":5,"method":"ping"}"#,
            ),
        )
        .await;
        assert!(after_delete.starts_with("HTTP/1.1 404"), "{after_delete}");
        transport.stop();
    }
}
