//! Application-facing lifecycle for the Automation Gateway (Stage 12).
//!
//! Bridges the tauri-free [`crate::gateway`] core into application state:
//! owns the WebSocket transport handle, applies user settings, publishes and
//! clears the endpoint discovery file consumed by `@keres/playwright`, and
//! never exposes the token.

use crate::config::{AppConfig, GatewaySettings};
use crate::errors::KeresError;
use crate::gateway::auth::TokenService;
use crate::gateway::core::GatewayCore;
use crate::gateway::ws::{serve, GatewayTransport};
use crate::storage::atomic_write;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

pub struct GatewayState {
    pub core: Arc<GatewayCore>,
    pub tokens: Arc<TokenService>,
    data_dir: PathBuf,
    listener: Mutex<Option<GatewayTransport>>,
}

impl GatewayState {
    pub fn new(core: Arc<GatewayCore>, tokens: Arc<TokenService>, data_dir: PathBuf) -> Self {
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

    /// Applies settings idempotently: start/stop or port migration of the
    /// listener, then the endpoint discovery file. Authorization is shared
    /// with MCP: the preset lives on the [`GatewayCore`], applied by the MCP
    /// configuration path (`apply_preset`).
    pub fn apply_settings(
        &self,
        settings: &GatewaySettings,
        automation_events: Arc<crate::automation::events::AutomationEventBus>,
        session_events: Arc<crate::session::events::SessionEventBus>,
    ) -> Result<(), KeresError> {
        settings.validate()?;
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
                self.start(settings, automation_events, session_events)?;
            }
            (true, None) => {
                self.start(settings, automation_events, session_events)?;
            }
        }
        Ok(())
    }

    fn start(
        &self,
        settings: &GatewaySettings,
        automation_events: Arc<crate::automation::events::AutomationEventBus>,
        session_events: Arc<crate::session::events::SessionEventBus>,
    ) -> Result<(), KeresError> {
        // Warm the token cache outside the connection path so handshake
        // verification never performs keyring I/O.
        self.tokens.token()?;
        let core = Arc::clone(&self.core);
        let tokens = Arc::clone(&self.tokens);
        let port = settings.port;
        let transport = tauri::async_runtime::block_on(serve(
            port,
            core,
            tokens,
            automation_events,
            session_events,
        ))?;
        let bound = transport.port;
        *self.listener.lock().expect("listener lock poisoned") = Some(transport);
        self.write_endpoint_file(bound)?;
        log::info!("gateway.server_started (127.0.0.1:{bound})");
        Ok(())
    }

    /// Stops the listener and clears the discovery file. Sessions stay alive
    /// — only the transport goes away.
    ///
    /// Only the process that OWNS the listener removes the discovery file.
    /// A short-lived CLI command must not delete the running server's file
    /// (that broke every Playwright client's discovery).
    pub fn stop(&self) {
        let transport = self.listener.lock().expect("listener lock poisoned").take();
        if let Some(transport) = transport {
            transport.stop();
            log::info!("gateway.server_stopped_by_app");
            let _ = std::fs::remove_file(self.endpoint_file());
        }
    }

    fn endpoint_file(&self) -> PathBuf {
        self.data_dir.join("gateway").join("endpoint.json")
    }

    /// Publishes discovery data for `@keres/playwright`. Contains no secrets;
    /// the token travels via env var or explicit parameter only.
    fn write_endpoint_file(&self, port: u16) -> Result<(), KeresError> {
        let payload = serde_json::json!({
            "port": port,
            "pid": std::process::id(),
        });
        let file = self.endpoint_file();
        if let Some(parent) = file.parent() {
            std::fs::create_dir_all(parent).map_err(|error| {
                KeresError::storage("unable to create gateway directory")
                    .with_context(error.to_string())
            })?;
        }
        atomic_write(&file, payload.to_string().as_bytes())
    }

    /// The public URL clients connect to (loopback only).
    pub fn url(&self) -> Option<String> {
        self.port()
            .map(|port| format!("ws://127.0.0.1:{port}/gateway"))
    }

    /// The URL a **stock Playwright client** connects to.
    ///
    /// The profile must be explicit: the Playwright protocol has no field
    /// for it, so it travels in the query string. `<profile-id>` is a
    /// placeholder the user replaces with a real profile id.
    pub fn playwright_url(&self) -> Option<String> {
        self.port().map(|port| {
            format!(
                "ws://127.0.0.1:{port}{}?profile=<profile-id>",
                crate::playwright_protocol::PLAYWRIGHT_PROTOCOL_PATH
            )
        })
    }

    /// Snapshot for IPC/status surfaces. Never includes the token.
    ///
    /// Reports the MACHINE's gateway, not this process's listener: the
    /// endpoint file is written by whichever process is serving, and the
    /// port is probed so a stale file cannot claim a gateway that is gone.
    pub fn status(&self, config: &AppConfig) -> GatewayStatusDto {
        let (port, url) = match self.port() {
            Some(port) => (Some(port), Some(Self::url_for(port))),
            None => match self.discovered_port() {
                Some(port) => (Some(port), Some(Self::url_for(port))),
                None => (None, None),
            },
        };
        let running = port.is_some_and(crate::platform::port_is_live);
        GatewayStatusDto {
            enabled: config.gateway.enabled,
            running,
            port: if running { port } else { None },
            url: if running { url } else { None },
            playwright_url: if running { self.playwright_url() } else { None },
            playwright_protocol: crate::playwright_protocol::PLAYWRIGHT_PROTOCOL_VERSION
                .to_string(),
            connections: self.core.connection_count(),
        }
    }

    fn url_for(port: u16) -> String {
        format!("ws://127.0.0.1:{port}/gateway")
    }

    /// The port published by a running gateway (the desktop app or a
    /// headless `keres gateway serve`).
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
pub struct GatewayStatusDto {
    pub enabled: bool,
    pub running: bool,
    pub port: Option<u16>,
    pub url: Option<String>,
    /// The endpoint a stock Playwright client connects to.
    pub playwright_url: Option<String>,
    /// The Playwright version whose protocol Keres speaks.
    pub playwright_protocol: String,
    pub connections: usize,
}
