//! Authenticated native-input WebSocket for the interactive cloud browser.
//!
//! noVNC remains the rendering path. nginx exposes `/control` through the
//! existing Fly HTTP service; the Worker authenticates the PWA session before
//! proxying. Focus commands read the live automation session so the PWA can
//! open the mobile keyboard only for real editable fields. Native input stays
//! on the VNC path; focus responses contain geometry only, never field values.

use futures_util::{SinkExt, StreamExt};
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use tokio::net::TcpListener;
use tokio_tungstenite::tungstenite::Message;

use crate::errors::KeresError;
use crate::session::manager::SessionManager;

use super::client::CloudClient;

#[derive(Debug, Deserialize)]
#[allow(dead_code)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
enum ControlCommand {
    Auth {
        session_id: String,
        token: String,
    },
    Regions {
        request_id: Option<String>,
    },
    Focus {
        request_id: Option<String>,
    },
    FocusPage {
        request_id: Option<String>,
    },
    Navigate {
        request_id: Option<String>,
        url: String,
    },
    NewTab {
        request_id: Option<String>,
    },
    Back {
        request_id: Option<String>,
    },
    Forward {
        request_id: Option<String>,
    },
    Reload {
        request_id: Option<String>,
    },
    SelectAll {
        request_id: Option<String>,
    },
    ClearSelection {
        request_id: Option<String>,
    },
    Selection {
        request_id: Option<String>,
    },
    Scroll {
        x: f64,
        y: f64,
        dx: f64,
        dy: f64,
    },
    Text {
        text: String,
    },
    Key {
        key: String,
    },
}

/// Read-only view of the active browser page. It is deliberately limited to
/// booleans and geometry so focus polling never exposes page content.
#[derive(Clone)]
pub struct FocusProbe {
    sessions: Arc<SessionManager>,
    session_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct FocusViewport {
    width: f64,
    height: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct FocusRegion {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct FocusSnapshot {
    focused: bool,
    editable: bool,
    regions: Vec<FocusRegion>,
    viewport: FocusViewport,
    offset_x: f64,
    offset_y: f64,
    scroll_x: f64,
    scroll_y: f64,
    scroll_width: f64,
    scroll_height: f64,
    active_region: Option<FocusRegion>,
    #[serde(default)]
    url: String,
}

const FOCUS_SCRIPT: &str = r#"
(() => {
  const skipped = new Set([
    "hidden", "button", "checkbox", "radio", "submit", "reset", "file",
    "image", "color", "range", "date", "datetime-local", "month", "week", "time"
  ]);
  const editable = (el) => {
    if (!el) return false;
    if (el.isContentEditable) return true;
    const tag = el.tagName;
    if (tag === "TEXTAREA") return true;
    if (tag === "INPUT") return !skipped.has((el.type || "text").toLowerCase());
    return false;
  };
  const vw = window.innerWidth;
  const vh = window.innerHeight;
  const offsetX = (window.screenX || 0) + Math.max(0, (window.outerWidth - vw) / 2);
  const offsetY = (window.screenY || 0) + Math.max(0, window.outerHeight - vh);
  const regions = [];
  for (const el of document.querySelectorAll(
    'input,textarea,[contenteditable=""],[contenteditable="true"]'
  )) {
    if (!editable(el)) continue;
    const rect = el.getBoundingClientRect();
    if (rect.width < 2 || rect.height < 2) continue;
    if (rect.bottom < 0 || rect.right < 0 || rect.top > vh || rect.left > vw) continue;
    const style = getComputedStyle(el);
    if (style.visibility === "hidden" || style.display === "none" || style.opacity === "0") continue;
    regions.push({ x: rect.left, y: rect.top, width: rect.width, height: rect.height });
    if (regions.length >= 120) break;
  }
  const activeEl = document.activeElement;
  const activeRegion = editable(activeEl) ? activeEl.getBoundingClientRect() : null;
  return {
    focused: document.hasFocus() || document.visibilityState === "visible",
    editable: editable(document.activeElement),
    regions,
    viewport: { width: vw, height: vh },
    offsetX,
    offsetY,
    scrollX: window.scrollX || 0,
    scrollY: window.scrollY || 0,
    scrollWidth: document.documentElement.scrollWidth || 0,
    scrollHeight: document.documentElement.scrollHeight || 0,
    activeRegion,
    url: location.href,
  };
})()
"#;

const PAGE_FOCUS_SCRIPT: &str = r#"
(() => {
  const active = document.activeElement;
  if (active && active !== document.body && typeof active.blur === "function") active.blur();
  if (typeof window.focus === "function") window.focus();
  const body = document.body || document.documentElement;
  const hadTabIndex = body.hasAttribute("tabindex");
  if (!hadTabIndex) body.setAttribute("tabindex", "-1");
  body.focus({ preventScroll: true });
  if (!hadTabIndex) body.removeAttribute("tabindex");
  return {
    active: document.hasFocus() || document.visibilityState === "visible",
    length: (window.getSelection()?.toString() || "").length,
  };
})()
"#;

const PAGE_SELECT_ALL_SCRIPT: &str = r#"
(() => {
  const active = document.activeElement;
  if (active && active !== document.body && typeof active.blur === "function") active.blur();
  if (typeof window.focus === "function") window.focus();
  const body = document.body || document.documentElement;
  const hadTabIndex = body.hasAttribute("tabindex");
  if (!hadTabIndex) body.setAttribute("tabindex", "-1");
  body.focus({ preventScroll: true });
  if (!hadTabIndex) body.removeAttribute("tabindex");
  const selection = window.getSelection();
  if (!selection) return { active: false, length: 0, collapsed: true };
  selection.removeAllRanges();
  const range = document.createRange();
  range.selectNodeContents(body);
  selection.addRange(range);
  return {
    active: document.hasFocus() || document.visibilityState === "visible",
    length: selection.toString().length,
    collapsed: selection.isCollapsed,
  };
})()
"#;

const PAGE_CLEAR_SELECTION_SCRIPT: &str = r#"
(() => {
  const selection = window.getSelection();
  if (selection) selection.removeAllRanges();
  return {
    active: document.hasFocus() || document.visibilityState === "visible",
    length: 0,
    collapsed: true,
  };
})()
"#;

const PAGE_SELECTION_SCRIPT: &str = r#"
(() => {
  const selection = window.getSelection();
  return {
    active: document.hasFocus() || document.visibilityState === "visible",
    length: selection?.toString().length || 0,
    collapsed: selection?.isCollapsed ?? true,
  };
})()
"#;

impl FocusProbe {
    pub fn new(sessions: Arc<SessionManager>, session_id: String) -> Self {
        Self {
            sessions,
            session_id,
        }
    }

    fn snapshot(&self) -> Result<FocusSnapshot, KeresError> {
        let pages = self.sessions.list_pages(&self.session_id)?;
        let mut fallback: Option<FocusSnapshot> = None;
        let mut last_error: Option<KeresError> = None;
        for page in pages {
            let evaluated = self.sessions.with_backend(&self.session_id, |backend| {
                backend.evaluate(&page.native_id, FOCUS_SCRIPT)
            });
            let value = match evaluated {
                Ok(value) => value,
                Err(error) => {
                    last_error = Some(error);
                    continue;
                }
            };
            let snapshot = match serde_json::from_value::<FocusSnapshot>(value) {
                Ok(snapshot) => snapshot,
                Err(error) => {
                    last_error = Some(input_error(
                        "CLOUD_CONTROL_FOCUS_SHAPE",
                        &format!("focus response was not understood: {error}"),
                    ));
                    continue;
                }
            };
            if snapshot.focused || snapshot.editable {
                return Ok(snapshot);
            }
            if fallback.is_none() && !snapshot.regions.is_empty() {
                fallback = Some(snapshot);
            }
        }
        if let Some(snapshot) = fallback {
            return Ok(snapshot);
        }
        if let Some(error) = last_error {
            return Err(error);
        }
        Ok(FocusSnapshot::default())
    }

    fn evaluate_page_script(&self, script: &str) -> Result<serde_json::Value, KeresError> {
        let pages = self.sessions.list_pages(&self.session_id)?;
        let mut fallback: Option<serde_json::Value> = None;
        let mut last_error: Option<KeresError> = None;
        for page in pages {
            let evaluated = self.sessions.with_backend(&self.session_id, |backend| {
                backend.evaluate(&page.native_id, script)
            });
            match evaluated {
                Ok(value) => {
                    let active = value
                        .get("active")
                        .and_then(serde_json::Value::as_bool)
                        .unwrap_or(false);
                    if active {
                        return Ok(value);
                    }
                    if fallback.is_none() {
                        fallback = Some(value);
                    }
                }
                Err(error) => last_error = Some(error),
            }
        }
        fallback.ok_or_else(|| {
            last_error.unwrap_or_else(|| {
                input_error("CLOUD_CONTROL_PAGE_UNAVAILABLE", "no active browser page")
            })
        })
    }
}

pub fn start_control_server(
    focus: Option<Arc<FocusProbe>>,
    client: Arc<CloudClient>,
    expected_session_id: String,
) {
    let _ = std::thread::Builder::new()
        .name("cloud-native-input".to_string())
        .spawn(move || {
            let runtime = match tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
            {
                Ok(runtime) => runtime,
                Err(error) => {
                    log::warn!("cloud_control_runtime_unavailable: {error}");
                    return;
                }
            };
            runtime.block_on(async move {
                let listener = match TcpListener::bind("127.0.0.1:6090").await {
                    Ok(listener) => listener,
                    Err(error) => {
                        log::warn!("cloud_control_bind_failed: {error}");
                        return;
                    }
                };
                log::info!("cloud_control_listening port=6090");
                loop {
                    let (stream, _) = match listener.accept().await {
                        Ok(connection) => connection,
                        Err(error) => {
                            log::warn!("cloud_control_accept_failed: {error}");
                            continue;
                        }
                    };
                    let focus = focus.clone();
                    let client = Arc::clone(&client);
                    let expected_session_id = expected_session_id.clone();
                    tokio::spawn(async move {
                        if let Err(error) =
                            handle_connection(stream, focus, client, expected_session_id).await
                        {
                            log::warn!("cloud_control_connection_failed: {error}");
                        }
                    });
                }
            });
        });
}

async fn handle_connection(
    stream: tokio::net::TcpStream,
    focus: Option<Arc<FocusProbe>>,
    client: Arc<CloudClient>,
    expected_session_id: String,
) -> Result<(), KeresError> {
    let websocket = tokio_tungstenite::accept_async(stream)
        .await
        .map_err(|error| input_error("CLOUD_CONTROL_HANDSHAKE", &error.to_string()))?;
    let (mut sink, mut incoming) = websocket.split();
    let first = tokio::time::timeout(std::time::Duration::from_secs(8), incoming.next())
        .await
        .map_err(|_| {
            input_error(
                "CLOUD_CONTROL_AUTH_TIMEOUT",
                "input authentication timed out",
            )
        })?
        .ok_or_else(|| input_error("CLOUD_CONTROL_AUTH", "input authentication missing"))?
        .map_err(|error| input_error("CLOUD_CONTROL_AUTH", &error.to_string()))?;
    let auth = match first {
        Message::Text(text) => serde_json::from_str::<ControlCommand>(&text)
            .map_err(|error| input_error("CLOUD_CONTROL_AUTH", &error.to_string()))?,
        _ => {
            return Err(input_error(
                "CLOUD_CONTROL_AUTH",
                "expected input authentication",
            ))
        }
    };
    let ControlCommand::Auth { session_id, token } = auth else {
        return Err(input_error(
            "CLOUD_CONTROL_AUTH",
            "expected input authentication",
        ));
    };
    if token.trim().is_empty()
        || (!expected_session_id.is_empty() && session_id != expected_session_id)
    {
        let _ = sink
            .send(Message::Text(
                serde_json::json!({ "ok": false, "type": "auth" }).to_string(),
            ))
            .await;
        return Ok(());
    }
    let authorize_client = Arc::clone(&client);
    let authorize_session = session_id.clone();
    let authorize_token = token.clone();
    let authorized = tokio::task::spawn_blocking(move || {
        authorize_client.authorize_control(&authorize_session, &authorize_token)
    })
    .await
    .map_err(|error| input_error("CLOUD_CONTROL_AUTH_TASK", &error.to_string()))?;
    if authorized.is_err() {
        let _ = sink
            .send(Message::Text(
                serde_json::json!({ "ok": false, "type": "auth" }).to_string(),
            ))
            .await;
        return Ok(());
    }
    let _ = sink
        .send(Message::Text(
            serde_json::json!({ "ok": true, "type": "auth" }).to_string(),
        ))
        .await;

    let mut scroll_y = 0.0_f64;
    let mut scroll_x = 0.0_f64;
    while let Some(message) = incoming.next().await {
        let message =
            message.map_err(|error| input_error("CLOUD_CONTROL_READ", &error.to_string()))?;
        let Message::Text(text) = message else {
            continue;
        };
        let command = match serde_json::from_str::<ControlCommand>(&text) {
            Ok(command) => command,
            Err(error) => {
                let _ = sink
                    .send(Message::Text(
                        serde_json::json!({ "ok": false, "error": error.to_string() }).to_string(),
                    ))
                    .await;
                continue;
            }
        };
        if let ControlCommand::Regions { request_id } | ControlCommand::Focus { request_id } =
            &command
        {
            let kind = if matches!(&command, ControlCommand::Regions { .. }) {
                "regions"
            } else {
                "focus"
            };
            let response = match focus_snapshot(focus.clone()).await {
                Ok(snapshot) => serde_json::json!({
                  "ok": true,
                  "type": kind,
                  "requestId": request_id,
                  "focused": snapshot.focused,
                  "editable": snapshot.editable,
                  "regions": snapshot.regions,
                  "viewport": snapshot.viewport,
                  "offsetX": snapshot.offset_x,
                  "offsetY": snapshot.offset_y,
                  "scrollX": snapshot.scroll_x,
                  "scrollY": snapshot.scroll_y,
                  "scrollWidth": snapshot.scroll_width,
                  "scrollHeight": snapshot.scroll_height,
                  "activeRegion": snapshot.active_region,
                  "url": snapshot.url,
                }),
                Err(error) => serde_json::json!({
                  "ok": false,
                  "type": kind,
                  "requestId": request_id,
                  "error": error.message,
                }),
            };
            let _ = sink.send(Message::Text(response.to_string())).await;
            continue;
        }
        if let ControlCommand::FocusPage { request_id }
        | ControlCommand::SelectAll { request_id }
        | ControlCommand::ClearSelection { request_id }
        | ControlCommand::Selection { request_id } = &command
        {
            let (kind, script) = match &command {
                ControlCommand::FocusPage { .. } => ("focusPage", PAGE_FOCUS_SCRIPT),
                ControlCommand::SelectAll { .. } => ("selectAll", PAGE_SELECT_ALL_SCRIPT),
                ControlCommand::ClearSelection { .. } => {
                    ("clearSelection", PAGE_CLEAR_SELECTION_SCRIPT)
                }
                ControlCommand::Selection { .. } => ("selection", PAGE_SELECTION_SCRIPT),
                _ => unreachable!(),
            };
            let request_id = request_id.clone();
            let response = page_command_response(
                page_command(focus.clone(), script.to_string()).await,
                kind,
                request_id,
            );
            let _ = sink.send(Message::Text(response)).await;
            continue;
        }
        if let ControlCommand::Navigate { request_id, url } = &command {
            let url = url.trim();
            let valid =
                url.len() <= 2048 && (url.starts_with("https://") || url.starts_with("http://"));
            let response = if !valid {
                serde_json::json!({
                    "ok": false,
                    "type": "navigate",
                    "requestId": request_id,
                    "error": "Only http(s) URLs can be opened."
                })
                .to_string()
            } else {
                let encoded =
                    serde_json::to_string(url).unwrap_or_else(|_| "\"about:blank\"".into());
                let script = format!(
                    "(() => {{ window.location.assign({encoded}); return {{ active: true, url: {encoded} }}; }})()"
                );
                let result = page_command(focus.clone(), script).await;
                let mut response = serde_json::json!({
                    "ok": result.is_ok(),
                    "type": "navigate",
                    "requestId": request_id,
                });
                if let Err(error) = result {
                    response["error"] = serde_json::Value::String(error.message);
                }
                response.to_string()
            };
            let _ = sink.send(Message::Text(response)).await;
            continue;
        }
        if let ControlCommand::NewTab { request_id }
        | ControlCommand::Back { request_id }
        | ControlCommand::Forward { request_id }
        | ControlCommand::Reload { request_id } = &command
        {
            let (kind, xdotool_key) = match &command {
                ControlCommand::NewTab { .. } => ("newTab", "ctrl+t"),
                ControlCommand::Back { .. } => ("back", "alt+Left"),
                ControlCommand::Forward { .. } => ("forward", "alt+Right"),
                ControlCommand::Reload { .. } => ("reload", "ctrl+r"),
                _ => unreachable!(),
            };
            let window = browser_window();
            focus_browser(window.as_deref());
            let response = match run_xdotool(&["key", "--clearmodifiers", xdotool_key]) {
                Ok(()) => serde_json::json!({ "ok": true, "type": kind, "requestId": request_id }),
                Err(error) => serde_json::json!({
                    "ok": false,
                    "type": kind,
                    "requestId": request_id,
                    "error": error.message,
                }),
            };
            let _ = sink.send(Message::Text(response.to_string())).await;
            continue;
        }
        let result = match command {
            ControlCommand::Auth { .. } => Ok(()),
            ControlCommand::Regions { .. }
            | ControlCommand::Focus { .. }
            | ControlCommand::FocusPage { .. }
            | ControlCommand::Navigate { .. }
            | ControlCommand::NewTab { .. }
            | ControlCommand::Back { .. }
            | ControlCommand::Forward { .. }
            | ControlCommand::Reload { .. }
            | ControlCommand::SelectAll { .. }
            | ControlCommand::ClearSelection { .. }
            | ControlCommand::Selection { .. } => Ok(()),
            ControlCommand::Text { text } => {
                run_xdotool(&["type", "--clearmodifiers", "--delay", "0", text.as_str()])
            }
            ControlCommand::Key { key } => {
                let xdotool_key = match key.as_str() {
                    "Backspace" => "BackSpace",
                    "Enter" => "Return",
                    "Tab" => "Tab",
                    "Escape" => "Escape",
                    "ArrowLeft" => "Left",
                    "ArrowUp" => "Up",
                    "ArrowDown" => "Down",
                    "ArrowRight" => "Right",
                    value => value,
                };
                let window = browser_window();
                focus_browser(window.as_deref());
                run_xdotool(&["key", "--clearmodifiers", xdotool_key])
            }
            ControlCommand::Scroll { x, y, dx, dy } => {
                scroll_x += dx;
                scroll_y += dy;
                let horizontal = (scroll_x / 100.0).trunc() as i32;
                let vertical = (scroll_y / 100.0).trunc() as i32;
                scroll_x -= f64::from(horizontal) * 100.0;
                scroll_y -= f64::from(vertical) * 100.0;
                let mut result = Ok(());
                if vertical != 0 {
                    result = result.and_then(|_| run_wheel(x, y, 5, vertical));
                }
                if horizontal != 0 {
                    result = result.and_then(|_| run_wheel(x, y, 7, horizontal));
                }
                result
            }
        };
        let response = match result {
            Ok(()) => serde_json::json!({ "ok": true }).to_string(),
            Err(error) => serde_json::json!({ "ok": false, "error": error.message }).to_string(),
        };
        let _ = sink.send(Message::Text(response)).await;
    }
    Ok(())
}

async fn focus_snapshot(focus: Option<Arc<FocusProbe>>) -> Result<FocusSnapshot, KeresError> {
    let Some(probe) = focus else {
        return Err(input_error(
            "CLOUD_CONTROL_FOCUS_UNAVAILABLE",
            "focus telemetry is not ready",
        ));
    };
    tokio::task::spawn_blocking(move || probe.snapshot())
        .await
        .map_err(|error| input_error("CLOUD_CONTROL_FOCUS_TASK", &error.to_string()))?
}

async fn page_command(
    focus: Option<Arc<FocusProbe>>,
    script: String,
) -> Result<serde_json::Value, KeresError> {
    let Some(probe) = focus else {
        return Err(input_error(
            "CLOUD_CONTROL_FOCUS_UNAVAILABLE",
            "focus telemetry is not ready",
        ));
    };
    tokio::task::spawn_blocking(move || probe.evaluate_page_script(&script))
        .await
        .map_err(|error| input_error("CLOUD_CONTROL_PAGE_TASK", &error.to_string()))?
}

fn page_command_response(
    result: Result<serde_json::Value, KeresError>,
    kind: &str,
    request_id: Option<String>,
) -> String {
    let mut response = serde_json::json!({ "ok": true, "type": kind, "requestId": request_id });
    match result {
        Ok(value) => {
            response["active"] = serde_json::Value::Bool(
                value
                    .get("active")
                    .and_then(serde_json::Value::as_bool)
                    .unwrap_or(false),
            );
            response["length"] = value
                .get("length")
                .and_then(serde_json::Value::as_u64)
                .unwrap_or(0)
                .into();
            response["collapsed"] = serde_json::Value::Bool(
                value
                    .get("collapsed")
                    .and_then(serde_json::Value::as_bool)
                    .unwrap_or(true),
            );
        }
        Err(error) => {
            response["ok"] = serde_json::Value::Bool(false);
            response["error"] = error.message.into();
        }
    }
    response.to_string()
}

fn browser_window() -> Option<String> {
    for (kind, pattern) in [
        ("--class", "[Cc]hromium|[Ff]irefox|[Cc]amoufox|[Nn]avigator"),
        ("--name", "Chromium|Firefox|Camoufox|Mozilla|Google Chrome"),
    ] {
        let output = std::process::Command::new("xdotool")
            .args(["search", "--onlyvisible", kind, pattern])
            .env(
                "DISPLAY",
                std::env::var("DISPLAY").unwrap_or_else(|_| ":99".to_string()),
            )
            .output()
            .ok()?;
        if !output.status.success() {
            continue;
        }
        if let Some(id) = String::from_utf8_lossy(&output.stdout)
            .lines()
            .map(str::trim)
            .find(|line| !line.is_empty())
        {
            return Some(id.to_string());
        }
    }
    None
}

fn focus_browser(window: Option<&str>) {
    let Some(id) = window else { return };
    let _ = run_xdotool(&["windowfocus", "--sync", id]);
    let _ = run_xdotool(&["windowraise", id]);
}

fn run_wheel(x: f64, y: f64, button: u8, clicks: i32) -> Result<(), KeresError> {
    let count = clicks.unsigned_abs();
    if count == 0 {
        return Ok(());
    }
    let x = x.max(0.0).round().to_string();
    let y = y.max(0.0).round().to_string();
    let count = count.to_string();
    let button = button.to_string();
    run_xdotool(&[
        "mousemove",
        "--sync",
        &x,
        &y,
        "click",
        "--repeat",
        &count,
        &button,
    ])
}

fn run_xdotool(args: &[&str]) -> Result<(), KeresError> {
    let status = std::process::Command::new("xdotool")
        .args(args)
        .env(
            "DISPLAY",
            std::env::var("DISPLAY").unwrap_or_else(|_| ":99".to_string()),
        )
        .status()
        .map_err(|error| input_error("CLOUD_CONTROL_TOOL", &error.to_string()))?;
    if !status.success() {
        return Err(input_error("CLOUD_CONTROL_TOOL", "xdotool command failed"));
    }
    Ok(())
}

fn input_error(code: &'static str, message: &str) -> KeresError {
    KeresError::new(
        code,
        crate::errors::ErrorCategory::Cloud,
        message.to_string(),
    )
}
