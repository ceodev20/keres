//! Command dispatch for the Playwright protocol server (Stage 12B).
//!
//! Every Playwright channel command arrives as `{ guid, method, params }`.
//! This module resolves the target channel, translates the command into a
//! Keres [`AutomationOperation`] (or a small protocol-level answer), and
//! returns the messages the client must receive.
//!
//! Two rules govern everything here:
//!
//! 1. **The Automation API stays the source of truth.** The protocol server
//!    never talks to an engine directly; it issues Automation Operations, so
//!    permissions, capability honesty, cancellation, and audit all apply
//!    unchanged (ADR-012 §1).
//! 2. **No silent emulation.** A command Keres cannot honour fails with a
//!    message that names what is missing. A refused command is recoverable;
//!    a wrong one is not (AGENTS §48).

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock};

use serde_json::{json, Value};

use crate::automation::model::{
    AutomationOperation, AutomationRequest, ElementTarget, Locator, NavigationWaitUntil,
    ScreenshotFormat, ScreenshotMode, ScreenshotOptions, WaitForSelectorState,
};
use crate::config::McpAccessPreset;
use crate::errors::KeresError;
use crate::gateway::core::operation_tier;
use crate::mcp::backend::ToolBackend;
use crate::mcp::preset::{self, ToolTier};
use crate::playwright_protocol::channels::{Channel, ChannelRegistry};
use crate::playwright_protocol::envelope::{
    next_call_id, ClientMessage, SerializedError, ServerMessage,
};
use crate::playwright_protocol::selector;
use crate::playwright_protocol::serialized::{SerializedArgument, SerializedValue};
use crate::session::model::PageModel;

/// The result of one command: the reply payload plus any protocol messages
/// (channel creations, adoptions, events) that must precede it.
struct Outcome {
    result: Value,
    messages: Vec<ServerMessage>,
}

impl Outcome {
    fn empty() -> Self {
        Self {
            result: json!({}),
            messages: Vec::new(),
        }
    }

    fn value(value: Value) -> Self {
        Self {
            result: json!({ "value": value }),
            messages: Vec::new(),
        }
    }
}

/// The Keres session a connection drives.
#[derive(Debug, Clone)]
struct SessionBinding {
    session_id: String,
}

/// Dispatches Playwright protocol commands for one connection.
pub struct Dispatcher {
    backend: Arc<dyn ToolBackend>,
    preset: RwLock<McpAccessPreset>,
    channels: Mutex<ChannelRegistry>,
    connection_id: String,
    profile_id: Option<String>,
    session: Mutex<Option<SessionBinding>>,
    counter: AtomicU64,
}

impl Dispatcher {
    /// Creates a dispatcher for one connection.
    ///
    /// `profile_id` comes from the connection URL (`?profile=<id>`). The
    /// Playwright protocol has no field for it, and the profile MUST be
    /// explicit: attaching to an arbitrary profile would make profile
    /// selection implicit, which Keres never allows.
    pub fn new(
        backend: Arc<dyn ToolBackend>,
        preset: McpAccessPreset,
        connection_id: String,
        profile_id: Option<String>,
    ) -> Self {
        Self {
            backend,
            preset: RwLock::new(preset),
            channels: Mutex::new(ChannelRegistry::new()),
            connection_id,
            profile_id,
            session: Mutex::new(None),
            counter: AtomicU64::new(1),
        }
    }

    fn next_guid(&self, prefix: &str) -> String {
        let n = self.counter.fetch_add(1, Ordering::SeqCst);
        format!("keres-{prefix}-{n}")
    }

    fn preset(&self) -> McpAccessPreset {
        *self.preset.read().expect("preset lock poisoned")
    }

    /// Handles one client message and returns the messages to send back.
    pub fn handle(&self, message: ClientMessage) -> Vec<ServerMessage> {
        let id = message.id.clone().unwrap_or_else(next_call_id);
        match self.dispatch(&message) {
            Ok(outcome) => {
                let mut messages = outcome.messages;
                messages.push(ServerMessage::Response {
                    id,
                    result: outcome.result,
                });
                messages
            }
            Err(error) => vec![ServerMessage::Error {
                id,
                error: protocol_error(&error),
                error_details: Some(json!({ "code": error.to_dto().code })),
            }],
        }
    }

    /// Routes a command to its channel handler.
    fn dispatch(&self, message: &ClientMessage) -> Result<Outcome, KeresError> {
        let params = message.params_object();
        match message.guid.as_str() {
            // The Root channel. `guid` is the empty string on the wire.
            "" => self.handle_root(&message.method, params),
            guid => {
                let channel = {
                    let channels = self.channels.lock().expect("channels lock poisoned");
                    channels.get(guid).cloned()
                };
                match channel {
                    Some(channel) => self.handle_channel(channel, &message.method, params),
                    None => Err(KeresError::gateway_invalid_request(format!(
                        "unknown channel '{guid}'"
                    ))),
                }
            }
        }
    }

    // --- Root -----------------------------------------------------------------

    fn handle_root(&self, method: &str, params: Value) -> Result<Outcome, KeresError> {
        match method {
            "initialize" => {
                let _ = params;
                self.initialize()
            }
            other => Err(KeresError::gateway_invalid_request(format!(
                "unknown Root command '{other}'"
            ))),
        }
    }

    /// The handshake. Creates the channel tree the client expects and returns
    /// the `Playwright` channel reference.
    ///
    /// The creation ORDER matters: Playwright's client validates a parent's
    /// initializer against the channels it already knows, so children are
    /// created first and then re-parented with `__adopt__`.
    fn initialize(&self) -> Result<Outcome, KeresError> {
        if self
            .session
            .lock()
            .expect("session lock poisoned")
            .is_some()
        {
            return Err(KeresError::gateway_invalid_request(
                "the Playwright client has already been initialized",
            ));
        }
        let profile_id = self.profile_id.clone().ok_or_else(|| {
            KeresError::gateway_invalid_request(
                "no profile was selected. Connect with ws://127.0.0.1:<port>/playwright?profile=<profile-id>",
            )
        })?;

        let connected = crate::gateway::connect::connect_to_profile(
            self.backend.as_ref(),
            &self.connection_id,
            &profile_id,
            self.preset(),
        )?;
        *self.session.lock().expect("session lock poisoned") = Some(SessionBinding {
            session_id: connected.session_id.clone(),
        });

        let mut messages = Vec::new();
        let mut channels = self.channels.lock().expect("channels lock poisoned");

        // Browser types: children of the Root channel.
        let mut browser_type_guids = Vec::new();
        for name in ["chromium", "firefox", "webkit"] {
            let guid = self.next_guid("browser-type");
            channels.insert(
                &guid,
                Channel::BrowserType {
                    name: name.to_string(),
                },
            );
            messages.push(ServerMessage::Create {
                parent_guid: String::new(),
                channel_type: "BrowserType".to_string(),
                guid: guid.clone(),
                initializer: json!({ "executablePath": "", "name": name }),
            });
            browser_type_guids.push(guid);
        }

        // Android and Electron placeholders: the Playwright initializer
        // requires them, and Keres implements neither. They exist so the
        // client's object tree is valid; every command on them is refused.
        let mut placeholder_guids = Vec::new();
        for (channel_type, label) in [("Android", "android"), ("Electron", "electron")] {
            let guid = self.next_guid(label);
            channels.insert(&guid, Channel::Opaque);
            messages.push(ServerMessage::Create {
                parent_guid: String::new(),
                channel_type: channel_type.to_string(),
                guid: guid.clone(),
                initializer: json!({}),
            });
            placeholder_guids.push(guid);
        }

        // The browser. Its parent is the browser type that matches the
        // session's engine.
        let browser_guid = self.next_guid("browser");
        let browser_parent = browser_type_guids
            .iter()
            .find(|guid| {
                matches!(
                    channels.get(guid.as_str()),
                    Some(Channel::BrowserType { name }) if *name == connected.engine
                )
            })
            .cloned()
            .unwrap_or_else(|| browser_type_guids[0].clone());
        channels.insert(
            &browser_guid,
            Channel::Browser {
                session_id: connected.session_id.clone(),
                engine: connected.engine.clone(),
                version: connected.engine.clone(),
            },
        );
        messages.push(ServerMessage::Create {
            parent_guid: browser_parent,
            channel_type: "Browser".to_string(),
            guid: browser_guid.clone(),
            initializer: json!({
                "version": connected.engine,
                "name": connected.engine,
                "browserName": connected.engine,
            }),
        });

        // The browser context: one Keres session.
        let context_guid = self.next_guid("context");
        let debug = self.next_guid("debugger");
        let request_context = self.next_guid("request-context");
        let tracing = self.next_guid("tracing");
        for (guid, channel_type) in [
            (&debug, "Debugger"),
            (&request_context, "APIRequestContext"),
            (&tracing, "Tracing"),
        ] {
            channels.insert(guid, Channel::Opaque);
            messages.push(ServerMessage::Create {
                parent_guid: browser_guid.clone(),
                channel_type: channel_type.to_string(),
                guid: guid.clone(),
                initializer: json!({}),
            });
        }
        channels.insert(
            &context_guid,
            Channel::BrowserContext {
                session_id: connected.session_id.clone(),
            },
        );
        messages.push(ServerMessage::Create {
            parent_guid: browser_guid.clone(),
            channel_type: "BrowserContext".to_string(),
            guid: context_guid.clone(),
            initializer: json!({
                "debugger": { "guid": debug },
                "requestContext": { "guid": request_context },
                "tracing": { "guid": tracing },
                "options": {},
            }),
        });
        for guid in [&debug, &request_context, &tracing] {
            messages.push(ServerMessage::Adopt {
                parent_guid: context_guid.clone(),
                guid: guid.clone(),
            });
        }

        // The pages of the session. Each page gets a main frame, created
        // before the page and adopted afterwards. The client learns about
        // pages through the `page` EVENT, not through the initializer.
        let mut page_events = Vec::new();
        for page in &connected.pages {
            messages.extend(self.create_page_channels(
                &mut channels,
                &context_guid,
                page,
                &mut page_events,
            ));
        }
        messages.extend(page_events);

        // The Playwright object itself, referencing everything above.
        let playwright_guid = self.next_guid("playwright");
        channels.insert(&playwright_guid, Channel::Playwright);
        messages.push(ServerMessage::Create {
            parent_guid: String::new(),
            channel_type: "Playwright".to_string(),
            guid: playwright_guid.clone(),
            initializer: json!({
                "chromium": { "guid": browser_type_guids[0] },
                "firefox": { "guid": browser_type_guids[1] },
                "webkit": { "guid": browser_type_guids[2] },
                "android": { "guid": placeholder_guids[0] },
                "electron": { "guid": placeholder_guids[1] },
                "preLaunchedBrowser": { "guid": browser_guid },
            }),
        });

        Ok(Outcome {
            result: json!({ "playwright": { "guid": playwright_guid } }),
            messages,
        })
    }

    /// Creates the channel pair for one Keres page (frame first, then the
    /// page that adopts it), and announces the page on the context.
    fn create_page_channels(
        &self,
        channels: &mut ChannelRegistry,
        context_guid: &str,
        page: &PageModel,
        events: &mut Vec<ServerMessage>,
    ) -> Vec<ServerMessage> {
        let mut messages = Vec::new();
        let frame_guid = self.next_guid("frame");
        channels.insert(
            &frame_guid,
            Channel::Frame {
                session_id: page.session_id.clone(),
                page_id: page.page_id.clone(),
            },
        );
        messages.push(ServerMessage::Create {
            parent_guid: context_guid.to_string(),
            channel_type: "Frame".to_string(),
            guid: frame_guid.clone(),
            initializer: json!({
                "url": page.url,
                "name": "",
                "parentFrame": Value::Null,
                "loadStates": [],
            }),
        });

        let page_guid = self.next_guid("page");
        channels.insert(
            &page_guid,
            Channel::Page {
                session_id: page.session_id.clone(),
                page_id: page.page_id.clone(),
            },
        );
        messages.push(ServerMessage::Create {
            parent_guid: context_guid.to_string(),
            channel_type: "Page".to_string(),
            guid: page_guid.clone(),
            initializer: json!({
                "mainFrame": { "guid": frame_guid },
                "viewportSize": Value::Null,
                "isClosed": false,
                "opener": Value::Null,
            }),
        });
        messages.push(ServerMessage::Adopt {
            parent_guid: page_guid.clone(),
            guid: frame_guid,
        });
        events.push(ServerMessage::Event {
            guid: context_guid.to_string(),
            method: "page".to_string(),
            params: json!({ "page": { "guid": page_guid } }),
        });
        messages
    }

    // --- channel routing --------------------------------------------------------

    fn handle_channel(
        &self,
        channel: Channel,
        method: &str,
        params: Value,
    ) -> Result<Outcome, KeresError> {
        match channel {
            Channel::Playwright => self.handle_playwright(method),
            Channel::BrowserType { name } => self.handle_browser_type(&name, method),
            Channel::Browser {
                session_id,
                engine,
                version,
            } => {
                self.ensure_session(&session_id)?;
                self.handle_browser(&session_id, &engine, &version, method, params)
            }
            Channel::BrowserContext { session_id } => {
                self.ensure_session(&session_id)?;
                self.handle_context(&session_id, method, params)
            }
            Channel::Page {
                session_id,
                page_id,
            } => {
                self.ensure_session(&session_id)?;
                self.handle_page(&session_id, &page_id, method, params)
            }
            Channel::Frame {
                session_id,
                page_id,
            } => {
                self.ensure_session(&session_id)?;
                self.handle_frame(&session_id, &page_id, method, params)
            }
            Channel::Opaque => Err(KeresError::gateway_invalid_request(format!(
                "'{method}' is not supported by Keres on this channel"
            ))),
        }
    }

    fn handle_playwright(&self, method: &str) -> Result<Outcome, KeresError> {
        match method {
            "newRequest" => Err(KeresError::gateway_invalid_request(
                "Keres does not expose a standalone HTTP request context; it is a browser runtime, not an HTTP client",
            )),
            other => Err(KeresError::gateway_invalid_request(format!(
                "unknown Playwright command '{other}'"
            ))),
        }
    }

    fn handle_browser_type(&self, name: &str, method: &str) -> Result<Outcome, KeresError> {
        match method {
            "launch" | "launchPersistentContext" => Err(KeresError::gateway_permission_denied(
                format!(
                    "Keres owns the browser lifecycle, so '{name}.{method}' is not available. \
                     Connect to the Keres Playwright endpoint instead; the profile you choose there is the browser you get."
                ),
            )),
            "connectOverCDP" => Err(KeresError::gateway_permission_denied(
                "connecting over raw CDP would bypass Keres' sessions, permissions, and audit. \
                 Use the Keres Playwright endpoint.",
            )),
            other => Err(KeresError::gateway_invalid_request(format!(
                "unknown browser type command '{other}'"
            ))),
        }
    }

    fn handle_browser(
        &self,
        session_id: &str,
        engine: &str,
        version: &str,
        method: &str,
        _params: Value,
    ) -> Result<Outcome, KeresError> {
        match method {
            "close" => Err(KeresError::gateway_permission_denied(
                "closing the browser is Keres' decision, not the client's. \
                 Close the session through Keres instead; the profile keeps running.",
            )),
            "newContext" => Err(KeresError::gateway_permission_denied(
                "a Keres profile IS the browser context: the persistent identity belongs to the \
                 profile, and Keres never merges two profiles into one context. \
                 Drive the profile you connected with.",
            )),
            "context" => {
                let guid = self.context_guid_for(session_id).ok_or_else(|| {
                    KeresError::gateway_invalid_request("this browser has no context")
                })?;
                Ok(Outcome {
                    result: json!({ "context": { "guid": guid } }),
                    messages: Vec::new(),
                })
            }
            "version" => Ok(Outcome {
                result: json!({ "version": version }),
                messages: Vec::new(),
            }),
            other => Err(KeresError::gateway_invalid_request(format!(
                "unknown browser command '{other}' (engine {engine})"
            ))),
        }
    }

    /// Verifies that a channel belongs to the session this connection drives.
    ///
    /// A client must never reach a session it did not open, even by guessing
    /// a guid.
    fn ensure_session(&self, session_id: &str) -> Result<(), KeresError> {
        match self.session.lock().expect("session lock poisoned").as_ref() {
            Some(binding) if binding.session_id == session_id => Ok(()),
            _ => Err(KeresError::gateway_permission_denied(
                "this channel belongs to a session this connection does not own",
            )),
        }
    }

    fn context_guid_for(&self, session_id: &str) -> Option<String> {
        let channels = self.channels.lock().expect("channels lock poisoned");
        let mut found = None;
        for (guid, channel) in channels.iter() {
            if let Channel::BrowserContext { session_id: owner } = channel {
                if owner == session_id {
                    found = Some(guid.clone());
                    break;
                }
            }
        }
        found
    }

    fn handle_context(
        &self,
        session_id: &str,
        method: &str,
        params: Value,
    ) -> Result<Outcome, KeresError> {
        match method {
            "newPage" => {
                let page = self.backend.create_page(session_id)?;
                let mut channels = self.channels.lock().expect("channels lock poisoned");
                let context_guid = self
                    .context_guid_for(session_id)
                    .ok_or_else(|| KeresError::internal("the session has no context"))?;
                let mut events = Vec::new();
                let messages =
                    self.create_page_channels(&mut channels, &context_guid, &page, &mut events);
                let page_guid = events
                    .iter()
                    .find_map(|message| match message {
                        ServerMessage::Event { params, .. } => params
                            .get("page")
                            .and_then(|page| page.get("guid"))
                            .and_then(Value::as_str)
                            .map(str::to_string),
                        _ => None,
                    })
                    .ok_or_else(|| KeresError::internal("the page channel was not created"))?;
                let mut messages = messages;
                messages.extend(events);
                Ok(Outcome {
                    result: json!({ "page": { "guid": page_guid } }),
                    messages,
                })
            }
            "cookies" => {
                let _ = params;
                let pages = self.backend.pages(session_id)?;
                let page = pages.first().ok_or_else(|| {
                    KeresError::gateway_invalid_request("the session has no page")
                })?;
                let cookies = self.execute(
                    session_id,
                    AutomationOperation::GetCookies {
                        page_id: page.page_id.clone(),
                    },
                )?;
                let cookies = playwright_cookies(&cookies);
                Ok(Outcome {
                    result: json!({ "cookies": cookies }),
                    messages: Vec::new(),
                })
            }
            "close" => Err(KeresError::gateway_permission_denied(
                "closing a context is Keres' decision: the session and profile keep running.",
            )),
            "updateSubscription" => Ok(Outcome::empty()),
            other => Err(KeresError::gateway_invalid_request(format!(
                "unknown browser context command '{other}'"
            ))),
        }
    }

    fn handle_page(
        &self,
        session_id: &str,
        page_id: &str,
        method: &str,
        params: Value,
    ) -> Result<Outcome, KeresError> {
        match method {
            "close" => {
                self.backend.close_page(session_id, page_id)?;
                // Tell the client the channel is gone, so it stops addressing
                // a page that no longer exists.
                let guid = {
                    let channels = self.channels.lock().expect("channels lock poisoned");
                    channels.page_guid(page_id)
                };
                let messages = guid
                    .map(|guid| {
                        vec![ServerMessage::Dispose {
                            guid,
                            reason: Some("closed".to_string()),
                        }]
                    })
                    .unwrap_or_default();
                Ok(Outcome {
                    result: json!({}),
                    messages,
                })
            }
            "goBack" => {
                self.execute(
                    session_id,
                    AutomationOperation::Back {
                        page_id: page_id.to_string(),
                    },
                )?;
                Ok(Outcome::empty())
            }
            "goForward" => {
                self.execute(
                    session_id,
                    AutomationOperation::Forward {
                        page_id: page_id.to_string(),
                    },
                )?;
                Ok(Outcome::empty())
            }
            "reload" => {
                self.execute(
                    session_id,
                    AutomationOperation::Reload {
                        page_id: page_id.to_string(),
                    },
                )?;
                Ok(Outcome::empty())
            }
            "bringToFront" => {
                self.backend.activate_page(session_id, page_id)?;
                Ok(Outcome::empty())
            }
            "screenshot" => {
                let format = match params.get("format").and_then(Value::as_str) {
                    Some("jpeg") => ScreenshotFormat::Jpeg,
                    _ => ScreenshotFormat::Png,
                };
                let full_page = params
                    .get("fullPage")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                let data = self.execute(
                    session_id,
                    AutomationOperation::Screenshot {
                        page_id: page_id.to_string(),
                        options: ScreenshotOptions {
                            mode: if full_page {
                                ScreenshotMode::FullPage
                            } else {
                                ScreenshotMode::Viewport
                            },
                            format,
                            quality: None,
                            full_page,
                        },
                    },
                )?;
                let binary = data
                    .get("base64")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string();
                Ok(Outcome {
                    result: json!({ "binary": binary }),
                    messages: Vec::new(),
                })
            }
            "updateSubscription" => Ok(Outcome::empty()),
            other => Err(KeresError::gateway_invalid_request(format!(
                "unknown page command '{other}'"
            ))),
        }
    }

    // --- frame commands ------------------------------------------------------------

    fn handle_frame(
        &self,
        session_id: &str,
        page_id: &str,
        method: &str,
        params: Value,
    ) -> Result<Outcome, KeresError> {
        match method {
            "goto" => {
                let url = params
                    .get("url")
                    .and_then(Value::as_str)
                    .ok_or_else(|| KeresError::gateway_invalid_request("goto requires a url"))?
                    .to_string();
                let wait_until = match params.get("waitUntil").and_then(Value::as_str) {
                    Some("commit") => NavigationWaitUntil::Commit,
                    Some("domcontentloaded") => NavigationWaitUntil::DomContentLoaded,
                    Some("networkidle") => NavigationWaitUntil::NetworkIdle,
                    _ => NavigationWaitUntil::Load,
                };
                self.execute(
                    session_id,
                    AutomationOperation::Navigate {
                        page_id: page_id.to_string(),
                        url,
                        wait_until: Some(wait_until),
                    },
                )?;
                Ok(Outcome::empty())
            }
            "title" => {
                let snapshot = self.execute(
                    session_id,
                    AutomationOperation::Snapshot {
                        page_id: page_id.to_string(),
                        limits: None,
                    },
                )?;
                let title = snapshot
                    .get("title")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string();
                Ok(Outcome::value(Value::String(title)))
            }
            "content" => {
                let html = self.execute(
                    session_id,
                    AutomationOperation::Evaluate {
                        page_id: page_id.to_string(),
                        script: "document.documentElement.outerHTML".to_string(),
                    },
                )?;
                let html = html.as_str().unwrap_or_default().to_string();
                Ok(Outcome::value(Value::String(html)))
            }
            "queryCount" => {
                // `queryCount` has no strict parameter: counting an
                // ambiguous selector is the whole point.
                let target = self.target(session_id, page_id, &params, false)?;
                let count = self.execute(
                    session_id,
                    AutomationOperation::CountMatches {
                        page_id: page_id.to_string(),
                        target,
                    },
                )?;
                let count = count.as_u64().unwrap_or(0);
                Ok(Outcome::value(json!(count)))
            }
            "waitForSelector" => {
                let selector = selector_of(&params)?;
                let locator = compile_locator(&selector)?;
                let state = match params.get("state").and_then(Value::as_str) {
                    Some("attached") => WaitForSelectorState::Attached,
                    Some("detached") => WaitForSelectorState::Detached,
                    Some("hidden") => WaitForSelectorState::Hidden,
                    _ => WaitForSelectorState::Visible,
                };
                self.execute(
                    session_id,
                    AutomationOperation::WaitForSelector {
                        page_id: page_id.to_string(),
                        locator,
                        state,
                        timeout_ms: None,
                    },
                )?;
                Ok(Outcome::empty())
            }
            "waitForTimeout" => {
                let ms = params
                    .get("waitTimeout")
                    .and_then(Value::as_u64)
                    .unwrap_or(0);
                self.execute(
                    session_id,
                    AutomationOperation::WaitForTimeout {
                        page_id: page_id.to_string(),
                        ms,
                    },
                )?;
                Ok(Outcome::empty())
            }
            "resolveSelector" => {
                let selector = selector_of(&params)?;
                compile_locator(&selector)?;
                Ok(Outcome {
                    result: json!({ "resolvedSelector": selector }),
                    messages: Vec::new(),
                })
            }
            "evalOnSelector" | "evalOnSelectorAll" => {
                let selector = selector_of(&params)?;
                let expression = params
                    .get("expression")
                    .and_then(Value::as_str)
                    .unwrap_or("undefined")
                    .to_string();
                let argument = params
                    .get("arg")
                    .and_then(|value| {
                        serde_json::from_value::<SerializedArgument>(value.clone()).ok()
                    })
                    .map(|argument| argument.to_json())
                    .unwrap_or(Value::Null);
                let script = evaluation_script(
                    &selector,
                    &expression,
                    &argument,
                    method == "evalOnSelectorAll",
                );
                let value = self.execute(
                    session_id,
                    AutomationOperation::Evaluate {
                        page_id: page_id.to_string(),
                        script,
                    },
                )?;
                Ok(Outcome {
                    result: json!({ "value": SerializedValue::from_json(&value) }),
                    messages: Vec::new(),
                })
            }
            other => self.handle_frame_element(session_id, page_id, other, params),
        }
    }

    /// Frame commands that act on an element.
    ///
    /// Actions answer with an empty result; getters answer with `{ value }`.
    fn handle_frame_element(
        &self,
        session_id: &str,
        page_id: &str,
        method: &str,
        params: Value,
    ) -> Result<Outcome, KeresError> {
        let target = self.target(session_id, page_id, &params, true)?;
        let operation = match method {
            "click" => AutomationOperation::Click {
                page_id: page_id.to_string(),
                target,
                click_count: params
                    .get("clickCount")
                    .and_then(Value::as_u64)
                    .map(|count| count as u32),
            },
            "dblclick" => AutomationOperation::DoubleClick {
                page_id: page_id.to_string(),
                target,
            },
            "fill" => AutomationOperation::Fill {
                page_id: page_id.to_string(),
                target,
                value: params
                    .get("value")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string(),
            },
            "type" => AutomationOperation::TypeText {
                page_id: page_id.to_string(),
                target,
                text: params
                    .get("text")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string(),
            },
            "press" => AutomationOperation::Press {
                page_id: page_id.to_string(),
                target,
                key: params
                    .get("key")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string(),
            },
            "hover" => AutomationOperation::Hover {
                page_id: page_id.to_string(),
                target,
            },
            "focus" => AutomationOperation::Focus {
                page_id: page_id.to_string(),
                target,
            },
            "blur" => AutomationOperation::Blur {
                page_id: page_id.to_string(),
                target,
            },
            "check" => AutomationOperation::Check {
                page_id: page_id.to_string(),
                target,
            },
            "uncheck" => AutomationOperation::Uncheck {
                page_id: page_id.to_string(),
                target,
            },
            "selectOption" => {
                let values = select_option_values(&params);
                AutomationOperation::SelectOption {
                    page_id: page_id.to_string(),
                    target,
                    values,
                }
            }
            "setInputFiles" => {
                let files = params
                    .get("localPaths")
                    .and_then(Value::as_array)
                    .map(|items| {
                        items
                            .iter()
                            .filter_map(|item| item.as_str().map(str::to_string))
                            .collect()
                    })
                    .unwrap_or_default();
                AutomationOperation::SetInputFiles {
                    page_id: page_id.to_string(),
                    target,
                    files,
                }
            }
            "textContent" => AutomationOperation::GetText {
                page_id: page_id.to_string(),
                target,
            },
            "getAttribute" => AutomationOperation::GetAttribute {
                page_id: page_id.to_string(),
                target,
                name: params
                    .get("name")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string(),
            },
            "innerHTML" => AutomationOperation::GetHtml {
                page_id: page_id.to_string(),
                target,
            },
            "inputValue" => AutomationOperation::GetProperty {
                page_id: page_id.to_string(),
                target,
                name: "value".to_string(),
            },
            "isVisible" => AutomationOperation::IsVisible {
                page_id: page_id.to_string(),
                target,
            },
            "isEnabled" => AutomationOperation::IsEnabled {
                page_id: page_id.to_string(),
                target,
            },
            "isChecked" => AutomationOperation::IsChecked {
                page_id: page_id.to_string(),
                target,
            },
            "isEditable" => AutomationOperation::IsEditable {
                page_id: page_id.to_string(),
                target,
            },
            // Playwright's `isDisabled` is the negation of `isEnabled`, and
            // `isHidden` the negation of `isVisible`.
            "isDisabled" => AutomationOperation::IsEnabled {
                page_id: page_id.to_string(),
                target,
            },
            "isHidden" => AutomationOperation::IsVisible {
                page_id: page_id.to_string(),
                target,
            },
            other => {
                return Err(KeresError::gateway_invalid_request(format!(
                    "unknown frame command '{other}'"
                )))
            }
        };
        let value = self.execute(session_id, operation)?;
        match method {
            "textContent" | "getAttribute" => Ok(Outcome {
                result: json!({ "value": value }),
                messages: Vec::new(),
            }),
            "innerHTML" | "inputValue" => Ok(Outcome {
                result: json!({ "value": value.as_str().unwrap_or_default() }),
                messages: Vec::new(),
            }),
            "isVisible" | "isEnabled" | "isChecked" | "isEditable" => Ok(Outcome {
                result: json!({ "value": value.as_bool().unwrap_or(false) }),
                messages: Vec::new(),
            }),
            "isDisabled" => Ok(Outcome {
                result: json!({ "value": !value.as_bool().unwrap_or(false) }),
                messages: Vec::new(),
            }),
            "isHidden" => Ok(Outcome {
                result: json!({ "value": !value.as_bool().unwrap_or(false) }),
                messages: Vec::new(),
            }),
            _ => Ok(Outcome::empty()),
        }
    }

    // --- helpers --------------------------------------------------------------------

    /// Builds the operation target for a selector, enforcing strict mode.
    ///
    /// Strict mode is Playwright's default: an ambiguous selector is an
    /// error, not a silent "first match wins". Keres enforces it by
    /// counting the matches first.
    fn target(
        &self,
        session_id: &str,
        page_id: &str,
        params: &Value,
        strict_default: bool,
    ) -> Result<ElementTarget, KeresError> {
        let selector = selector_of(params)?;
        let locator = compile_locator(&selector)?;
        let strict = params
            .get("strict")
            .and_then(Value::as_bool)
            .unwrap_or(strict_default);
        if strict {
            let count = self.execute(
                session_id,
                AutomationOperation::CountMatches {
                    page_id: page_id.to_string(),
                    target: ElementTarget::Locator {
                        locator: locator.clone(),
                    },
                },
            )?;
            let count = count.as_u64().unwrap_or(0);
            if count > 1 {
                return Err(KeresError::invalid_locator(format!(
                    "strict mode violation: '{selector}' matched {count} elements. \
                     Use a more specific selector, or .first()/.nth() to pick one."
                )));
            }
        }
        Ok(ElementTarget::Locator { locator })
    }

    /// Executes one automation operation under the connection's preset.
    fn execute(
        &self,
        session_id: &str,
        operation: AutomationOperation,
    ) -> Result<Value, KeresError> {
        let tier = operation_tier(&operation);
        self.ensure_tier(tier)?;
        let result = self.backend.execute_automation(AutomationRequest {
            session_id: session_id.to_string(),
            action_id: None,
            operation,
        })?;
        Ok(result.data.unwrap_or(Value::Null))
    }

    fn ensure_tier(&self, tier: ToolTier) -> Result<(), KeresError> {
        if preset::allows_tier(self.preset(), tier) {
            Ok(())
        } else {
            Err(KeresError::gateway_permission_denied(format!(
                "the Playwright protocol needs {tier:?}-tier access, which the current automation \
                 access preset does not grant. Playwright's API includes script evaluation and file \
                 uploads, so choose the 'fully automate' preset to use it."
            )))
        }
    }
}

/// Reads the selector string from a command's parameters.
fn selector_of(params: &Value) -> Result<String, KeresError> {
    params
        .get("selector")
        .and_then(Value::as_str)
        .map(str::to_string)
        .ok_or_else(|| KeresError::gateway_invalid_request("the command requires a selector"))
}

/// Builds the page-side script for an `evalOnSelector` command.
///
/// Playwright sends the expression as a function body (`"el => el.textContent"`)
/// or as a plain expression (`"1 + 1"`), and passes the argument separately.
/// Both forms are supported; a function receives the element (or every
/// element) as its first parameter.
fn evaluation_script(selector: &str, expression: &str, argument: &Value, all: bool) -> String {
    let selector_json = serde_json::to_string(selector).unwrap_or_else(|_| "\"\"".to_string());
    let argument_json = serde_json::to_string(argument).unwrap_or_else(|_| "null".to_string());
    let subject = if all {
        "Array.from(document.querySelectorAll(SEL))"
    } else {
        "document.querySelector(SEL)"
    };
    if expression.contains("=>") || expression.trim_start().starts_with("function") {
        format!(
            "(() => {{ const SEL = {selector_json}; const subject = {subject}; \
             const fn = ({expression}); return fn({argument_json}, subject); }})()"
        )
    } else {
        format!(
            "(() => {{ const SEL = {selector_json}; const subject = {subject}; \
             return ({expression}); }})()"
        )
    }
}

/// Compiles a Playwright selector into a Keres locator.
fn compile_locator(selector: &str) -> Result<Locator, KeresError> {
    selector::compile(selector).map_err(|error| {
        KeresError::invalid_locator(format!(
            "the Playwright selector '{selector}' could not be used: {}",
            error.message
        ))
    })
}

/// Extracts the option values from a `selectOption` command.
fn select_option_values(params: &Value) -> Vec<String> {
    params
        .get("options")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(|item| {
                    item.get("value")
                        .or_else(|| item.get("label"))
                        .or_else(|| item.get("valueOrLabel"))
                        .and_then(Value::as_str)
                        .map(str::to_string)
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Converts Keres' cookie model into Playwright's `NetworkCookie` shape.
///
/// Playwright requires `expires` (a float, `-1` for a session cookie) and a
/// `sameSite` enum, while Keres models both as optional.
fn playwright_cookies(cookies: &Value) -> Vec<Value> {
    cookies
        .as_array()
        .map(|items| {
            items
                .iter()
                .map(|cookie| {
                    let expires = cookie
                        .get("expiresMs")
                        .and_then(Value::as_f64)
                        .unwrap_or(-1.0);
                    let same_site = cookie
                        .get("sameSite")
                        .and_then(Value::as_str)
                        .unwrap_or("Lax");
                    json!({
                        "name": cookie.get("name").cloned().unwrap_or(Value::Null),
                        "value": cookie.get("value").cloned().unwrap_or(Value::Null),
                        "domain": cookie.get("domain").cloned().unwrap_or(json!("")),
                        "path": cookie.get("path").cloned().unwrap_or(json!("/")),
                        "expires": expires,
                        "httpOnly": cookie.get("httpOnly").and_then(Value::as_bool).unwrap_or(false),
                        "secure": cookie.get("secure").and_then(Value::as_bool).unwrap_or(false),
                        "sameSite": same_site,
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Renders a Keres error as a Playwright protocol error.
fn protocol_error(error: &KeresError) -> SerializedError {
    let dto = error.to_dto();
    SerializedError::new(dto.message.clone(), "Error").with_code(dto.code.clone())
}
