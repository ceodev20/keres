//! Application-facing lifecycle for the native MCP server (Stage 11).
//!
//! Bridges the tauri-free [`crate::mcp`] core into application state: owns the
//! HTTP transport handle, applies user settings, publishes/clears the endpoint
//! discovery file consumed by the stdio proxy, and never exposes the token.

use crate::config::{AppConfig, McpSettings};
use crate::errors::KeresError;
use crate::mcp::auth::TokenService;
use crate::mcp::http::{serve, HttpTransport};
use crate::mcp::server::ServerCore;
use crate::storage::atomic_write;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

pub struct McpState {
    pub core: Arc<ServerCore>,
    pub tokens: Arc<TokenService>,
    data_dir: PathBuf,
    listener: Mutex<Option<HttpTransport>>,
}

impl McpState {
    pub fn new(core: Arc<ServerCore>, tokens: Arc<TokenService>, data_dir: PathBuf) -> Self {
        Self {
            core,
            tokens,
            data_dir,
            listener: Mutex::new(None),
        }
    }

    /// Whether the loopback server is currently accepting connections.
    #[allow(dead_code)]
    pub fn running(&self) -> bool {
        self.listener
            .lock()
            .expect("listener lock poisoned")
            .is_some()
    }

    pub fn port(&self) -> Option<u16> {
        self.listener
            .lock()
            .expect("listener lock poisoned")
            .as_ref()
            .map(|transport| transport.port)
    }

    /// Applies settings idempotently: preset first (cheap), then start/stop or
    /// port migration of the listener, then the endpoint discovery file.
    pub fn apply_settings(&self, settings: &McpSettings) -> Result<(), KeresError> {
        settings.validate()?;
        self.core.set_preset(settings.default_preset);

        let current_port = self.port();
        match (settings.enabled, current_port) {
            (false, _) => {
                self.stop();
            }
            (true, Some(port)) if port == settings.port => {
                // Already running on the requested port.
            }
            (true, Some(_)) => {
                // Port changed: migrate.
                self.stop();
                self.start(settings)?;
            }
            (true, None) => {
                self.start(settings)?;
            }
        }
        Ok(())
    }

    fn start(&self, settings: &McpSettings) -> Result<(), KeresError> {
        // Warm the token cache outside the request path so verification never
        // performs keyring I/O while holding the connection loop.
        self.tokens.token()?;
        let core = Arc::clone(&self.core);
        let tokens = Arc::clone(&self.tokens);
        let port = settings.port;
        let transport = tauri::async_runtime::block_on(serve(port, core, tokens))?;
        let bound = transport.port;
        *self.listener.lock().expect("listener lock poisoned") = Some(transport);
        self.write_endpoint_file(bound)?;
        log::info!(
            "mcp.server_started (127.0.0.1:{bound}, preset={})",
            settings.default_preset.as_str()
        );
        Ok(())
    }

    /// Stops the listener and clears the discovery file.
    pub fn stop(&self) {
        let transport = self.listener.lock().expect("listener lock poisoned").take();
        if let Some(transport) = transport {
            transport.stop();
            log::info!("mcp.server_stopped");
            // Only the owner of the listener removes the discovery file — a
            // short-lived CLI command must not delete the running server's.
            let _ = std::fs::remove_file(self.endpoint_file());
        }
    }

    fn endpoint_file(&self) -> PathBuf {
        self.data_dir.join("mcp").join("endpoint.json")
    }

    /// Publishes discovery data for the stdio proxy. Contains no secrets.
    fn write_endpoint_file(&self, port: u16) -> Result<(), KeresError> {
        let payload = serde_json::json!({
            "port": port,
            "pid": std::process::id(),
        });
        let file = self.endpoint_file();
        if let Some(parent) = file.parent() {
            std::fs::create_dir_all(parent).map_err(|error| {
                KeresError::storage("unable to create mcp directory")
                    .with_context(error.to_string())
            })?;
        }
        atomic_write(&file, payload.to_string().as_bytes())
    }

    /// The public URL agents connect to (loopback only).
    #[allow(dead_code)]
    pub fn url(&self) -> Option<String> {
        self.port()
            .map(|port| format!("http://127.0.0.1:{port}/mcp"))
    }

    /// Snapshot for IPC/status surfaces. Never includes the token.
    ///
    /// Reports the MACHINE's MCP surface, not this process's listener: a
    /// short-lived CLI command does not own the port (the desktop app
    /// does), so "is it running?" is answered by probing the port.
    pub fn status(&self, config: &AppConfig) -> McpStatusDto {
        let port = self.port().or_else(|| self.discovered_port());
        let running = port.is_some_and(crate::platform::port_is_live);
        McpStatusDto {
            enabled: config.mcp.enabled,
            running,
            port: if running { port } else { None },
            url: if running {
                port.map(|port| format!("http://127.0.0.1:{port}/mcp"))
            } else {
                None
            },
            default_preset: config.mcp.default_preset,
            workflow_authoring: config.mcp.workflow_authoring,
            connections: self.core.connection_count(),
        }
    }

    /// The port published by a running MCP server.
    fn discovered_port(&self) -> Option<u16> {
        let payload = std::fs::read_to_string(self.endpoint_file()).ok()?;
        let parsed: serde_json::Value = serde_json::from_str(&payload).ok()?;
        parsed
            .get("port")
            .and_then(|port| port.as_u64())
            .map(|port| port as u16)
    }
}

/// IPC-safe status snapshot.
#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct McpStatusDto {
    pub enabled: bool,
    pub running: bool,
    pub port: Option<u16>,
    pub url: Option<String>,
    pub default_preset: crate::config::McpAccessPreset,
    pub workflow_authoring: bool,
    pub connections: usize,
}
