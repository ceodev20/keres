//! Stdio transport for the MCP server (Stage 11).
//!
//! `keres --mcp-stdio` runs as a faithful stdio⇄HTTP proxy: it speaks
//! newline-delimited JSON-RPC on stdin/stdout (the MCP stdio transport) and
//! forwards every message to the loopback HTTP endpoint hosted inside the
//! running Keres desktop application. This keeps stdio clients (e.g. Claude
//! Desktop-style configs) working while **all** logic — sessions, permissions,
//! automation — stays in the application process. The proxy holds no state of
//! its own beyond the session id.
//!
//! Discovery:
//! - Endpoint: `KERES_MCP_ENDPOINT` env override, else
//!   `<app_data_dir>/mcp/endpoint.json` written by the running app.
//! - Token: OS keyring (`com.keres.browser` / `mcp::local`), same store the
//!   app writes; the token never appears on a command line or config file.
//!
//! This module runs *before* Tauri initializes, so no logging plugin can
//! pollute stdout.

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::time::Duration;

use crate::mcp::MCP_TOKEN_CREDENTIAL_ID;
use crate::network::credential_store::CredentialStore;

/// Application identifier used to resolve the app data directory outside of
/// Tauri. Must match `tauri.conf.json`.
const APP_IDENTIFIER: &str = "com.keres.browser";

/// Default per-request timeout. Waits can legitimately run long; agents get a
/// structured error after this instead of a hung pipe.
const FORWARD_TIMEOUT_SECS: u64 = 300;

/// True when the process was launched as the stdio proxy.
pub fn requested() -> bool {
    requested_from(std::env::args())
}

fn requested_from<I: IntoIterator<Item = String>>(args: I) -> bool {
    args.into_iter().any(|arg| arg == "--mcp-stdio")
}

/// Entry point for proxy mode. Returns the process exit code.
pub fn run() -> i32 {
    let endpoint = match resolve_endpoint_url() {
        Ok(endpoint) => endpoint,
        Err(reason) => {
            eprintln!("keres mcp: {reason}");
            return 3;
        }
    };
    let token = match read_token() {
        Ok(Some(token)) if !token.is_empty() => token,
        _ => {
            eprintln!(
                "keres mcp: no local access token found. Start Keres and enable \
                 AI access in Settings first."
            );
            return 2;
        }
    };

    let agent = ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(FORWARD_TIMEOUT_SECS))
        .build();
    let stdin = std::io::stdin();
    let mut reader = BufReader::new(stdin.lock());
    let mut session: Option<String> = None;
    let mut line = String::new();

    loop {
        line.clear();
        match reader.read_line(&mut line) {
            Ok(0) => break, // EOF: client closed its side.
            Ok(_) => {}
            Err(error) => {
                eprintln!("keres mcp: stdin read failed: {error}");
                return 4;
            }
        }
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let forwarded = forward(&agent, &endpoint, &token, session.as_deref(), trimmed);
        let ForwardOutcome {
            status: _,
            body,
            next_session,
        } = forwarded;
        if let Some(id) = next_session {
            session = Some(id);
        }
        let mut stdout = std::io::stdout().lock();
        if writeln!(stdout, "{body}")
            .and_then(|_| stdout.flush())
            .is_err()
        {
            // Client closed stdout; nothing more to do.
            break;
        }
    }

    // Deterministic disconnect policy: end the HTTP session so in-flight
    // waits are cancelled by the server (stage11.md §64).
    if let Some(session) = session.as_deref() {
        let _ = delete_session(&agent, &endpoint, &token, session);
    }
    0
}

struct ForwardOutcome {
    #[allow(dead_code)]
    status: u16,
    body: String,
    next_session: Option<String>,
}

fn forward(
    agent: &ureq::Agent,
    endpoint: &str,
    token: &str,
    session: Option<&str>,
    line: &str,
) -> ForwardOutcome {
    let mut request = agent
        .post(endpoint)
        .set("Authorization", &format!("Bearer {token}"))
        .set("Content-Type", "application/json");
    if let Some(session) = session {
        request = request.set("Mcp-Session-Id", session);
    }
    match request.send_string(line) {
        Ok(response) => collect_response(response),
        Err(ureq::Error::Status(_status, response)) => collect_response(response),
        Err(transport_error) => {
            // Connection refused etc.: answer with a JSON-RPC envelope that
            // preserves the request id so the client fails fast instead of
            // hanging while Keres is closed.
            let id = serde_json::from_str::<serde_json::Value>(line)
                .ok()
                .and_then(|value| value.get("id").cloned())
                .unwrap_or(serde_json::Value::Null);
            let body = serde_json::json!({
                "jsonrpc": "2.0",
                "id": id,
                "error": {
                    "code": -32000,
                    "message": format!("Keres MCP is unreachable at {endpoint}: {transport_error}")
                }
            });
            ForwardOutcome {
                status: 0,
                body: body.to_string(),
                next_session: None,
            }
        }
    }
}

fn collect_response(response: ureq::Response) -> ForwardOutcome {
    let status = response.status();
    let next_session = response.header("Mcp-Session-Id").map(str::to_string);
    let content_type_json = response.content_type().contains("json");
    let body = response.into_string().unwrap_or_default();
    if !content_type_json && status >= 400 {
        // Non-JSON failure surfaces (proxy-level); wrap minimally.
        let wrapped = serde_json::json!({
            "jsonrpc": "2.0",
            "id": null,
            "error": { "code": -32000, "message": body }
        });
        return ForwardOutcome {
            status,
            body: wrapped.to_string(),
            next_session,
        };
    }
    ForwardOutcome {
        status,
        body,
        next_session,
    }
}

fn delete_session(agent: &ureq::Agent, endpoint: &str, token: &str, session: &str) -> bool {
    agent
        .delete(endpoint)
        .set("Authorization", &format!("Bearer {token}"))
        .set("Mcp-Session-Id", session)
        .call()
        .is_ok()
}

fn read_token() -> Result<Option<String>, String> {
    let store = crate::network::credential_store::KeyringCredentialStore;
    match store.get(MCP_TOKEN_CREDENTIAL_ID) {
        Ok(Some((_, password))) => Ok(Some(password)),
        Ok(None) => Ok(None),
        Err(error) => Err(format!("keyring unavailable: {}", error.message)),
    }
}

/// Resolves the loopback endpoint URL from the environment override or the
/// endpoint file written by the desktop app.
pub fn resolve_endpoint_url() -> Result<String, String> {
    if let Ok(url) = std::env::var("KERES_MCP_ENDPOINT") {
        if !url.trim().is_empty() {
            return Ok(url.trim().trim_end_matches('/').to_string());
        }
    }
    let file = endpoint_file_path().ok_or_else(|| {
        "unable to locate the Keres data directory (set KERES_MCP_ENDPOINT)".to_string()
    })?;
    let contents = std::fs::read_to_string(&file).map_err(|_| {
        format!(
            "Keres has not published an MCP endpoint yet ({})",
            file.display()
        )
    })?;
    let parsed: HashMap<String, serde_json::Value> = serde_json::from_str(&contents)
        .map_err(|error| format!("endpoint file unreadable: {error}"))?;
    let port = parsed
        .get("port")
        .and_then(serde_json::Value::as_u64)
        .filter(|port| (1024..=65535).contains(port))
        .ok_or_else(|| "endpoint file has no usable port".to_string())?;
    Ok(format!("http://127.0.0.1:{port}/mcp"))
}

/// `<data_dir>/mcp/endpoint.json`, resolved without Tauri (mirrors the
/// platform layout of Tauri's `app_data_dir`).
pub fn endpoint_file_path() -> Option<PathBuf> {
    if let Ok(dir) = std::env::var("KERES_MCP_DATA_DIR") {
        if !dir.trim().is_empty() {
            return Some(PathBuf::from(dir).join("mcp").join("endpoint.json"));
        }
    }
    app_data_dir().map(|dir| dir.join("mcp").join("endpoint.json"))
}

fn app_data_dir() -> Option<PathBuf> {
    mirrored_app_data_dir()
}

/// The platform app-data directory without Tauri (mirrors Tauri's
/// `app_data_dir` layout). Shared with test tooling that needs the same
/// production locations outside a running app.
pub(crate) fn mirrored_app_data_dir() -> Option<PathBuf> {
    if cfg!(target_os = "windows") {
        std::env::var_os("APPDATA").map(|base| PathBuf::from(base).join(APP_IDENTIFIER))
    } else if cfg!(target_os = "macos") {
        std::env::var_os("HOME").map(|home| {
            PathBuf::from(home)
                .join("Library")
                .join("Application Support")
                .join(APP_IDENTIFIER)
        })
    } else {
        let base = std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))?;
        Some(base.join(APP_IDENTIFIER))
    }
}

#[allow(clippy::result_large_err)]
#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write as IoWrite};
    use std::net::TcpListener;

    #[test]
    fn detects_the_proxy_flag() {
        assert!(requested_from(vec![
            "keres".to_string(),
            "--mcp-stdio".to_string()
        ]));
        assert!(requested_from(vec![
            "keres".to_string(),
            "--other".to_string(),
            "--mcp-stdio".to_string()
        ]));
        assert!(!requested_from(vec!["keres".to_string()]));
        assert!(!requested_from(vec!["--mcp-other".to_string()]));
    }

    #[test]
    fn endpoint_env_override_wins_and_normalizes_trailing_slashes() {
        let _guard = crate::engines::common::test_support::EnvGuard::set(
            "KERES_MCP_ENDPOINT",
            "http://127.0.0.1:9999/mcp/",
        );
        let url = resolve_endpoint_url().unwrap();
        assert_eq!(url, "http://127.0.0.1:9999/mcp");
    }

    #[test]
    fn endpoint_file_is_read_from_the_data_dir_override() {
        let temp = tempfile::tempdir().unwrap();
        let mcp_dir = temp.path().join("mcp");
        std::fs::create_dir_all(&mcp_dir).unwrap();
        std::fs::write(
            mcp_dir.join("endpoint.json"),
            r#"{"port": 9378, "pid": 123}"#,
        )
        .unwrap();

        let _data_guard = crate::engines::common::test_support::EnvGuard::set(
            "KERES_MCP_DATA_DIR",
            temp.path().to_str().unwrap(),
        );
        let _endpoint_guard =
            crate::engines::common::test_support::EnvGuard::remove("KERES_MCP_ENDPOINT");
        let path = endpoint_file_path().unwrap();
        let url = resolve_endpoint_url().unwrap();

        assert_eq!(path, mcp_dir.join("endpoint.json"));
        assert_eq!(url, "http://127.0.0.1:9378/mcp");
    }

    #[test]
    fn missing_endpoint_file_reports_clearly() {
        let temp = tempfile::tempdir().unwrap();
        let _data_guard = crate::engines::common::test_support::EnvGuard::set(
            "KERES_MCP_DATA_DIR",
            temp.path().to_str().unwrap(),
        );
        let _endpoint_guard =
            crate::engines::common::test_support::EnvGuard::remove("KERES_MCP_ENDPOINT");
        let error =
            resolve_endpoint_url().expect_err("a missing endpoint file must be a clear error");
        assert!(error.contains("has not published"), "{error}");
    }

    /// One-shot mock HTTP server: reads one POST, answers with a canned
    /// response carrying a session header.
    fn spawn_mock(response: &'static str) -> (u16, std::sync::Arc<std::sync::Mutex<Vec<u8>>>) {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        let captured = std::sync::Arc::new(std::sync::Mutex::new(Vec::<u8>::new()));
        let capture_clone = std::sync::Arc::clone(&captured);
        std::thread::spawn(move || {
            if let Ok((mut stream, _)) = listener.accept() {
                let mut buffer = Vec::new();
                let mut chunk = [0u8; 4096];
                loop {
                    match stream.read(&mut chunk) {
                        Ok(0) | Err(_) => break,
                        Ok(count) => {
                            buffer.extend_from_slice(&chunk[..count]);
                            if find_subslice(&buffer, b"\r\n\r\n").is_some()
                                && headers_complete(&buffer)
                            {
                                break;
                            }
                        }
                    }
                }
                *capture_clone.lock().unwrap() = buffer;
                let _ = stream.write_all(response.as_bytes());
                let _ = stream.flush();
            }
        });
        (port, captured)
    }

    fn headers_complete(buffer: &[u8]) -> bool {
        let head_end = match find_subslice(buffer, b"\r\n\r\n") {
            Some(position) => position + 4,
            None => return false,
        };
        let head = String::from_utf8_lossy(&buffer[..head_end]);
        for line in head.split("\r\n") {
            if let Some(value) = line.strip_prefix("Content-Length:") {
                if let Ok(length) = value.trim().parse::<usize>() {
                    return buffer.len() >= head_end + length;
                }
            }
        }
        true
    }

    #[test]
    fn forwards_messages_and_tracks_the_session_header() {
        let (port, captured) = spawn_mock(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nMcp-Session-Id: sess_1\r\nContent-Length: 28\r\nConnection: close\r\n\r\n{\"ok\":true,\"protocol\":\"mcp\"}",
        );
        let agent = ureq::AgentBuilder::new()
            .timeout(Duration::from_secs(10))
            .build();
        let outcome = forward(
            &agent,
            &format!("http://127.0.0.1:{port}/mcp"),
            "secret-token",
            None,
            r#"{"jsonrpc":"2.0","id":1,"method":"initialize"}"#,
        );
        assert_eq!(outcome.status, 200);
        assert_eq!(outcome.next_session.as_deref(), Some("sess_1"));
        assert_eq!(outcome.body, r#"{"ok":true,"protocol":"mcp"}"#);

        let captured_bytes = captured.lock().unwrap().clone();
        let sent = String::from_utf8_lossy(&captured_bytes);
        assert!(sent.contains("Bearer secret-token"));
        assert!(sent.contains("initialize"));
    }

    #[test]
    fn unreachable_servers_produce_a_structured_transport_error() {
        // Bind then drop: the port is almost certainly free now.
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        drop(listener);

        let agent = ureq::AgentBuilder::new()
            .timeout(Duration::from_secs(5))
            .build();
        let outcome = forward(
            &agent,
            &format!("http://127.0.0.1:{port}/mcp"),
            "token",
            None,
            r#"{"jsonrpc":"2.0","id":77,"method":"ping"}"#,
        );
        let parsed: serde_json::Value = serde_json::from_str(&outcome.body).unwrap();
        assert_eq!(parsed["id"], 77);
        assert_eq!(parsed["error"]["code"], -32000);
    }

    fn find_subslice(haystack: &[u8], needle: &[u8]) -> Option<usize> {
        haystack
            .windows(needle.len())
            .position(|window| window == needle)
    }
}
