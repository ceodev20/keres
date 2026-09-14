//! Composio REST client (Stage 25).
//!
//! Speaks Composio REST API v3.1 over HTTPS with the project API key in the
//! `x-api-key` header. The key is resolved from the OS keyring per call by
//! the manager and passed in as `&str` — this client never persists, logs,
//! or returns key material. Transport is `ureq` (already a dependency; no
//! new crates for one integration).
//!
//! Response parsing is deliberately lenient: Composio paginates list
//! endpoints (`{items: [...]}`) and versions fields across releases. Keres
//! normalizes into its own model and surfaces normalized error codes, never
//! raw provider payloads.

use std::time::Duration;

use super::model::{
    AccountStatus, AuthConfig, ConnectedAccount, ExecuteRequest, ExecuteResult, LinkSession,
    ToolActionClass, ToolInfo, ToolkitInfo,
};
use crate::errors::KeresError;

/// Default Composio API base. Overridable in the manager for tests.
pub const DEFAULT_BASE_URL: &str = "https://backend.composio.dev/api/v3.1";
/// Defensive cap on toolkit-catalog pagination (1000 entries per page).
const MAX_TOOLKIT_PAGES: usize = 5;
/// Per-call ceiling: a connector must never block the agent loop or the
/// task dispatcher indefinitely (CONNECTOR_ARCHITECTURE §24).
pub const CALL_TIMEOUT: Duration = Duration::from_secs(30);
/// Catalog fetch ceiling: discovery may page.
pub const CATALOG_TIMEOUT: Duration = Duration::from_secs(45);

/// Transport boundary for all Composio calls. The trait keeps the manager
/// testable without network access and lets tests inject scripted responses.
pub trait ComposioClient: Send + Sync {
    fn list_toolkits(&self, api_key: &str) -> Result<Vec<ToolkitInfo>, KeresError>;
    fn list_tools(
        &self,
        api_key: &str,
        toolkit: Option<&str>,
        limit: usize,
    ) -> Result<Vec<ToolInfo>, KeresError>;
    fn get_tool(&self, api_key: &str, tool_slug: &str) -> Result<ToolInfo, KeresError>;
    /// Executes one tool. `user_id` resolves the caller's default account
    /// and is required when no account is pinned; when `request` pins a
    /// `connected_account_id` (e.g. a website-created account owned by
    /// another user id), the caller passes `None` so Composio resolves
    /// identity from the account instead of mismatching on the user.
    fn execute(
        &self,
        api_key: &str,
        user_id: Option<&str>,
        request: &ExecuteRequest,
    ) -> Result<ExecuteResult, KeresError>;
    fn list_accounts(
        &self,
        api_key: &str,
        user_id: Option<&str>,
    ) -> Result<Vec<ConnectedAccount>, KeresError>;
    fn list_auth_configs(
        &self,
        api_key: &str,
        toolkit: Option<&str>,
    ) -> Result<Vec<AuthConfig>, KeresError>;
    /// Creates a Composio-managed OAuth auth config for a toolkit
    /// (`use_composio_managed_auth`: no user OAuth credentials needed).
    /// Managed auth covers most OAuth toolkits; anything else fails
    /// honestly and the caller falls back to dashboard guidance.
    fn create_managed_auth_config(
        &self,
        api_key: &str,
        toolkit: &str,
    ) -> Result<AuthConfig, KeresError>;
    fn create_link(
        &self,
        api_key: &str,
        user_id: &str,
        auth_config_id: &str,
    ) -> Result<LinkSession, KeresError>;
    fn delete_account(&self, api_key: &str, account_id: &str) -> Result<(), KeresError>;
    fn set_account_status(
        &self,
        api_key: &str,
        account_id: &str,
        enabled: bool,
    ) -> Result<(), KeresError>;
    fn revoke_account(&self, api_key: &str, account_id: &str) -> Result<(), KeresError>;
}

/// Production transport over `ureq`.
pub struct HttpComposioClient {
    base_url: String,
}

impl HttpComposioClient {
    pub fn new(base_url: impl Into<String>) -> Self {
        Self {
            base_url: base_url.into().trim_end_matches('/').to_string(),
        }
    }

    fn agent(&self, timeout: Duration) -> ureq::Agent {
        ureq::AgentBuilder::new().timeout(timeout).build()
    }

    fn get(
        &self,
        api_key: &str,
        path: &str,
        timeout: Duration,
    ) -> Result<ureq::Response, KeresError> {
        let url = format!("{}{}", self.base_url, path);
        self.agent(timeout)
            .get(&url)
            .set("x-api-key", api_key)
            .set("Accept", "application/json")
            .call()
            .map_err(|error| map_transport_error(error, "listing data from Composio"))
    }

    fn post(
        &self,
        api_key: &str,
        path: &str,
        body: serde_json::Value,
        timeout: Duration,
    ) -> Result<ureq::Response, KeresError> {
        let url = format!("{}{}", self.base_url, path);
        self.agent(timeout)
            .post(&url)
            .set("x-api-key", api_key)
            .set("Accept", "application/json")
            .send_json(body)
            .map_err(|error| map_transport_error(error, "sending data to Composio"))
    }

    fn delete(&self, api_key: &str, path: &str) -> Result<ureq::Response, KeresError> {
        let url = format!("{}{}", self.base_url, path);
        self.agent(CALL_TIMEOUT)
            .delete(&url)
            .set("x-api-key", api_key)
            .set("Accept", "application/json")
            .call()
            .map_err(|error| map_transport_error(error, "deleting Composio data"))
    }

    fn patch(
        &self,
        api_key: &str,
        path: &str,
        body: serde_json::Value,
    ) -> Result<ureq::Response, KeresError> {
        let url = format!("{}{}", self.base_url, path);
        self.agent(CALL_TIMEOUT)
            .request("PATCH", &url)
            .set("x-api-key", api_key)
            .set("Accept", "application/json")
            .send_json(body)
            .map_err(|error| map_transport_error(error, "updating Composio data"))
    }
}

impl ComposioClient for HttpComposioClient {
    fn list_toolkits(&self, api_key: &str) -> Result<Vec<ToolkitInfo>, KeresError> {
        // Dedicated endpoint (`GET /toolkits`, limit 1000/page) — distilling
        // from one `/tools` page silently drops toolkits past the page
        // edge (live-found: gmail missing from 16 distilled entries).
        // Cursor loop is defensively capped; one full page covers the
        // catalog in practice.
        let mut toolkits = Vec::new();
        let mut cursor: Option<String> = None;
        for _ in 0..MAX_TOOLKIT_PAGES {
            let mut path = "/toolkits?limit=1000".to_string();
            if let Some(cursor) = cursor.filter(|value| !value.is_empty()) {
                path.push_str(&format!("&cursor={}", url_encode(&cursor)));
            }
            let response = self.get(api_key, &path, CATALOG_TIMEOUT)?;
            let body = read_json(response)?;
            toolkits.extend(parse_toolkit_list(&body));
            cursor = body
                .get("next_cursor")
                .and_then(|value| value.as_str())
                .filter(|value| !value.is_empty())
                .map(str::to_string);
            if cursor.is_none() {
                break;
            }
        }
        Ok(toolkits)
    }

    fn list_tools(
        &self,
        api_key: &str,
        toolkit: Option<&str>,
        limit: usize,
    ) -> Result<Vec<ToolInfo>, KeresError> {
        let limit = limit.clamp(1, 500);
        let mut path = format!("/tools?limit={limit}");
        if let Some(toolkit) = toolkit.filter(|name| !name.trim().is_empty()) {
            path.push_str(&format!("&toolkit_slug={}", url_encode(toolkit)));
        }
        let response = self.get(api_key, &path, CATALOG_TIMEOUT)?;
        let body = read_json(response)?;
        Ok(parse_tool_list(&body))
    }

    fn get_tool(&self, api_key: &str, tool_slug: &str) -> Result<ToolInfo, KeresError> {
        validate_slug(tool_slug)?;
        let response = self.get(
            api_key,
            &format!("/tools/{}", url_encode(tool_slug)),
            CATALOG_TIMEOUT,
        )?;
        let body = read_json(response)?;
        parse_tool(&body)
            .ok_or_else(|| KeresError::connector_not_found(format!("tool {tool_slug}")))
    }

    fn execute(
        &self,
        api_key: &str,
        user_id: Option<&str>,
        request: &ExecuteRequest,
    ) -> Result<ExecuteResult, KeresError> {
        request.validate()?;
        validate_slug(&request.tool_slug)?;
        let mut body = serde_json::json!({
            "arguments": request.arguments,
        });
        if let Some(user) = user_id.filter(|id| !id.trim().is_empty()) {
            body["user_id"] = serde_json::Value::String(user.to_string());
        }
        if let Some(account) = request
            .connected_account_id
            .as_deref()
            .filter(|id| !id.trim().is_empty())
        {
            body["connected_account_id"] = serde_json::Value::String(account.to_string());
        }
        let path = format!("/tools/execute/{}", url_encode(&request.tool_slug));
        let response = self.post(api_key, &path, body, CALL_TIMEOUT)?;
        let body = read_json(response)?;
        Ok(parse_execute_result(&body))
    }

    fn list_accounts(
        &self,
        api_key: &str,
        user_id: Option<&str>,
    ) -> Result<Vec<ConnectedAccount>, KeresError> {
        let response = self.get(api_key, &accounts_path(user_id), CALL_TIMEOUT)?;
        let body = read_json(response)?;
        Ok(parse_account_list(&body))
    }

    fn list_auth_configs(
        &self,
        api_key: &str,
        toolkit: Option<&str>,
    ) -> Result<Vec<AuthConfig>, KeresError> {
        let mut path = "/auth_configs?limit=50".to_string();
        if let Some(toolkit) = toolkit.filter(|name| !name.trim().is_empty()) {
            path.push_str(&format!("&toolkit_slug={}", url_encode(toolkit)));
        }
        let response = self.get(api_key, &path, CATALOG_TIMEOUT)?;
        let body = read_json(response)?;
        Ok(parse_auth_config_list(&body))
    }

    fn create_managed_auth_config(
        &self,
        api_key: &str,
        toolkit: &str,
    ) -> Result<AuthConfig, KeresError> {
        let toolkit = toolkit.trim().to_ascii_lowercase();
        if toolkit.is_empty() || toolkit.len() > 80 {
            return Err(KeresError::connector_invalid_request(
                "choose a service to connect",
            ));
        }
        let body = serde_json::json!({
            "toolkit": {"slug": toolkit},
            "auth_config": {
                "type": "use_composio_managed_auth",
                "credentials": {},
            },
        });
        let response = self.post(api_key, "/auth_configs", body, CALL_TIMEOUT)?;
        let body = read_json(response)?;
        parse_created_auth_config(&body, &toolkit).ok_or_else(|| {
            KeresError::connector_provider_error("Composio did not return a usable sign-in method")
        })
    }

    fn create_link(
        &self,
        api_key: &str,
        user_id: &str,
        auth_config_id: &str,
    ) -> Result<LinkSession, KeresError> {
        if user_id.trim().is_empty() || auth_config_id.trim().is_empty() {
            return Err(KeresError::connector_invalid_request(
                "a user reference and an auth configuration are required to connect",
            ));
        }
        let body = serde_json::json!({
            "user_id": user_id,
            "auth_config_id": auth_config_id,
        });
        let response = self.post(api_key, "/connected_accounts/link", body, CALL_TIMEOUT)?;
        let body = read_json(response)?;
        parse_link_session(&body).ok_or_else(|| {
            KeresError::connector_provider_error("Composio did not return a connection link")
        })
    }

    fn delete_account(&self, api_key: &str, account_id: &str) -> Result<(), KeresError> {
        validate_account_id(account_id)?;
        let response = self.delete(
            api_key,
            &format!("/connected_accounts/{}", url_encode(account_id)),
        )?;
        drain(response);
        Ok(())
    }

    fn set_account_status(
        &self,
        api_key: &str,
        account_id: &str,
        enabled: bool,
    ) -> Result<(), KeresError> {
        validate_account_id(account_id)?;
        let body = serde_json::json!({ "enabled": enabled });
        let response = self.patch(
            api_key,
            &format!("/connected_accounts/{}/status", url_encode(account_id)),
            body,
        )?;
        drain(response);
        Ok(())
    }

    fn revoke_account(&self, api_key: &str, account_id: &str) -> Result<(), KeresError> {
        validate_account_id(account_id)?;
        let response = self.post(
            api_key,
            &format!("/connected_accounts/{}/revoke", url_encode(account_id)),
            serde_json::json!({}),
            CALL_TIMEOUT,
        )?;
        drain(response);
        Ok(())
    }
}

/// Account-listing path. v3.1 filters are plural arrays (`user_ids`,
/// `toolkit_slugs`, `statuses`); the singular `user_id` is rejected, and an
/// unfiltered list returns the whole project (what single-user desktop
/// wants — website-created accounts included).
fn accounts_path(user_id: Option<&str>) -> String {
    match user_id.filter(|id| !id.trim().is_empty()) {
        Some(user) => format!("/connected_accounts?user_ids={}", url_encode(user)),
        None => "/connected_accounts".to_string(),
    }
}

// --- parsing (lenient: multiple upstream shapes) ------------------------------

fn read_json(response: ureq::Response) -> Result<serde_json::Value, KeresError> {
    response.into_json::<serde_json::Value>().map_err(|error| {
        KeresError::connector_provider_error(format!("unreadable response from Composio ({error})"))
    })
}

fn drain(response: ureq::Response) {
    let _ = response.into_string();
}

/// Accepts `{items: [...]}`, `{data: [...]}`, or a bare array.
fn array_items(body: &serde_json::Value) -> Vec<&serde_json::Value> {
    if let Some(items) = body.get("items").and_then(|value| value.as_array()) {
        return items.iter().collect();
    }
    if let Some(items) = body.get("data").and_then(|value| value.as_array()) {
        return items.iter().collect();
    }
    if let Some(items) = body.as_array() {
        return items.iter().collect();
    }
    Vec::new()
}

fn string_field(item: &serde_json::Value, keys: &[&str]) -> Option<String> {
    for key in keys {
        if let Some(value) = item.get(*key).and_then(|value| value.as_str()) {
            if !value.trim().is_empty() {
                return Some(value.to_string());
            }
        }
    }
    None
}

fn parse_tool_list(body: &serde_json::Value) -> Vec<ToolInfo> {
    array_items(body)
        .iter()
        .filter_map(|item| parse_tool(item))
        .collect()
}

fn parse_toolkit_list(body: &serde_json::Value) -> Vec<ToolkitInfo> {
    array_items(body)
        .into_iter()
        .filter_map(|item| {
            let slug = string_field(item, &["slug"])?;
            Some(ToolkitInfo {
                slug,
                name: string_field(item, &["name"]).unwrap_or_default(),
            })
        })
        .collect()
}

fn parse_tool(item: &serde_json::Value) -> Option<ToolInfo> {
    // v3.1 shape: {slug, name (display), description, toolkit: {slug, name},
    // input_parameters}. Older shapes are tolerated where unambiguous.
    let slug = string_field(item, &["slug", "tool_slug"])?;
    let toolkit = item
        .get("toolkit")
        .and_then(|toolkit| {
            toolkit
                .as_str()
                .map(str::to_string)
                .or_else(|| string_field(toolkit, &["slug"]))
        })
        .or_else(|| string_field(item, &["toolkit_slug", "appName", "app_name"]))
        .unwrap_or_else(|| toolkit_from_slug(&slug));
    let description = string_field(item, &["description", "human_description"]).unwrap_or_default();
    let input_schema = item
        .get("input_parameters")
        .or_else(|| item.get("input_schema"))
        .or_else(|| item.get("parameters"))
        .cloned()
        .unwrap_or(serde_json::Value::Null);
    let action_class = ToolActionClass::classify_slug(&slug);
    Some(ToolInfo {
        slug,
        toolkit,
        name: string_field(item, &["name", "display_name"]).unwrap_or_default(),
        description,
        input_schema,
        action_class,
    })
}

fn toolkit_from_slug(slug: &str) -> String {
    // GMAIL_GET_PROFILE → gmail. Best-effort label only.
    slug.split('_')
        .next()
        .unwrap_or("unknown")
        .to_ascii_lowercase()
}

fn parse_account_list(body: &serde_json::Value) -> Vec<ConnectedAccount> {
    array_items(body)
        .into_iter()
        .filter_map(parse_account)
        .collect()
}

fn parse_account(item: &serde_json::Value) -> Option<ConnectedAccount> {
    // v3.1 shape: {id, toolkit: {slug}, auth_config: {id}, status}. The
    // `toolkit` object form is authoritative; flat strings are tolerated.
    let id = string_field(item, &["id", "nanoid"])?;
    let toolkit = item
        .get("toolkit")
        .and_then(|toolkit| {
            toolkit
                .as_str()
                .map(str::to_string)
                .or_else(|| string_field(toolkit, &["slug"]))
        })
        .or_else(|| string_field(item, &["toolkit_slug", "appName", "app_name"]))
        .unwrap_or_else(|| "unknown".to_string());
    let status_raw = string_field(item, &["status", "state"]).unwrap_or_default();
    let auth_config_id = item
        .get("auth_config")
        .and_then(|config| string_field(config, &["id"]))
        .or_else(|| string_field(item, &["auth_config_id", "authConfigId"]));
    Some(ConnectedAccount {
        id,
        toolkit,
        status: AccountStatus::from_wire(&status_raw),
        auth_config_id,
        is_disabled: item
            .get("is_disabled")
            .and_then(|value| value.as_bool())
            .unwrap_or(false),
    })
}

fn parse_auth_config_list(body: &serde_json::Value) -> Vec<AuthConfig> {
    array_items(body)
        .into_iter()
        .filter_map(parse_auth_config)
        .collect()
}

fn parse_auth_config(item: &serde_json::Value) -> Option<AuthConfig> {
    let id = string_field(item, &["id", "uuid"])?;
    let toolkit = item
        .get("toolkit")
        .and_then(|toolkit| {
            toolkit
                .as_str()
                .map(str::to_string)
                .or_else(|| string_field(toolkit, &["slug"]))
        })
        .or_else(|| string_field(item, &["toolkit_slug"]))
        .unwrap_or_else(|| "unknown".to_string());
    Some(AuthConfig {
        id,
        toolkit,
        name: string_field(item, &["name"]).unwrap_or_default(),
        auth_scheme: string_field(item, &["auth_scheme", "authScheme"]).unwrap_or_default(),
        is_composio_managed: item
            .get("is_composio_managed")
            .and_then(|value| value.as_bool())
            .unwrap_or(false),
        status: string_field(item, &["status"]).unwrap_or_default(),
    })
}

/// Parses the 201 create-auth-config shape:
/// `{toolkit: {slug}, auth_config: {id, auth_scheme, is_composio_managed}}`.
/// The response carries no name/status; the config is freshly created by us,
/// so it is recorded ENABLED — and the immediately following link call
/// fails honestly if Composio disagrees.
fn parse_created_auth_config(body: &serde_json::Value, toolkit: &str) -> Option<AuthConfig> {
    let config = body.get("auth_config")?;
    let id = string_field(config, &["id"])?;
    Some(AuthConfig {
        id,
        toolkit: body
            .get("toolkit")
            .and_then(|toolkit| string_field(toolkit, &["slug"]))
            .unwrap_or_else(|| toolkit.to_string()),
        name: string_field(config, &["name"]).unwrap_or_default(),
        auth_scheme: string_field(config, &["auth_scheme", "authScheme"]).unwrap_or_default(),
        is_composio_managed: config
            .get("is_composio_managed")
            .and_then(|value| value.as_bool())
            .unwrap_or(true),
        status: "ENABLED".to_string(),
    })
}

fn parse_link_session(body: &serde_json::Value) -> Option<LinkSession> {
    // v3.1 responds 201 with {link_token, redirect_url, expires_at,
    // connected_account_id} — there is no separate session id. The
    // connected account id doubles as the poll key (it transitions
    // INITIALIZING → ACTIVE once the user authorizes).
    let id = string_field(
        body,
        &["connected_account_id", "id", "session_id", "link_token"],
    )?;
    let redirect_url = string_field(body, &["redirect_url", "redirectUrl", "url"])?;
    Some(LinkSession { id, redirect_url })
}

fn parse_execute_result(body: &serde_json::Value) -> ExecuteResult {
    if let Some(result) = body.get("result") {
        return ExecuteResult {
            successful: body
                .get("successful")
                .and_then(|value| value.as_bool())
                .unwrap_or(true),
            data: result.clone(),
            error: string_field(body, &["error", "error_message"]),
            error_code: string_field(body, &["error_code"]),
        };
    }
    // Error envelope without a result.
    if string_field(body, &["error", "error_message", "message"]).is_some() {
        return ExecuteResult {
            successful: false,
            data: serde_json::Value::Null,
            error: string_field(body, &["error", "error_message", "message"]),
            error_code: string_field(body, &["error_code", "code"]),
        };
    }
    ExecuteResult {
        successful: true,
        data: body.clone(),
        error: None,
        error_code: None,
    }
}

// --- validation + error mapping ------------------------------------------------

fn validate_slug(slug: &str) -> Result<(), KeresError> {
    if slug.trim().is_empty() || slug.len() > super::model::MAX_TOOL_SLUG_LEN {
        return Err(KeresError::connector_invalid_request(
            "the tool reference is invalid",
        ));
    }
    Ok(())
}

fn validate_account_id(account_id: &str) -> Result<(), KeresError> {
    if account_id.trim().is_empty() || account_id.len() > super::model::MAX_ACCOUNT_ID_LEN {
        return Err(KeresError::connector_invalid_request(
            "the connected account reference is invalid",
        ));
    }
    Ok(())
}

/// Minimal percent-encoding for path/query segments (no new dependencies).
fn url_encode(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for byte in raw.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

/// Normalizes transport failures. Status errors become Keres connector codes;
/// transport errors become timeout vs network by message sniffing (ureq does
/// not surface timeout as a distinct variant in v2).
fn map_transport_error(error: ureq::Error, operation: &str) -> KeresError {
    match error {
        ureq::Error::Status(status, response) => {
            // v3.1 error envelope is nested: {error: {message, code, slug}}.
            let detail = response
                .into_string()
                .ok()
                .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok())
                .and_then(|body| {
                    body.get("error")
                        .and_then(|error| error.get("message").or_else(|| error.get("slug")))
                        .or_else(|| body.get("message"))
                        .and_then(|value| value.as_str())
                        .map(str::to_string)
                })
                .filter(|text| !text.trim().is_empty() && !looks_like_secret(text))
                .map(|text| truncate_detail(&text))
                .unwrap_or_else(|| format!("HTTP {status}"));
            // The response body may carry key-adjacent text; never echo it.
            match super::model::ConnectorCode::from_http_status(status) {
                super::model::ConnectorCode::AuthRequired => {
                    KeresError::connector_auth_required(auth_detail(&detail, status))
                }
                super::model::ConnectorCode::RateLimited => {
                    KeresError::connector_rate_limited(None)
                }
                super::model::ConnectorCode::InvalidRequest => {
                    KeresError::connector_invalid_request(detail)
                }
                super::model::ConnectorCode::NotFound => KeresError::connector_not_found(detail),
                _ => KeresError::connector_provider_error(format!("{operation} failed ({detail})")),
            }
        }
        ureq::Error::Transport(transport) => {
            let text = transport.to_string().to_ascii_lowercase();
            if text.contains("timed out") || text.contains("timeout") {
                KeresError::connector_timeout(operation)
            } else {
                KeresError::connector_network_error(truncate_detail(&transport.to_string()))
            }
        }
    }
}

/// Human-actionable auth failure text. Composio's own reason (e.g.
/// "Invalid API key") is classified, never echoed: provider messages may
/// embed redacted key fragments, so only the recognized signal travels on,
/// plus the exact next step. Anything unrecognized stays generic rather
/// than leaking an unexpected payload.
pub(crate) fn auth_detail(detail: &str, status: u16) -> String {
    let lower = detail.to_ascii_lowercase();
    if lower.contains("invalid api key")
        || lower.contains("invalid_api_key")
        || lower.contains("apikey_invalid")
    {
        "Composio rejected the saved project key as invalid — use the Platform project key (dashboard: Platform → your project → Settings → API Keys), not the personal “For you” key. Re-copy the FULL value and save it again; partial pastes are the other usual cause.".to_string()
    } else if status == 403 {
        "access was refused for the configured key or account".to_string()
    } else {
        "the configured key was rejected; reconnect in Settings → Integrations".to_string()
    }
}

/// Refuses to propagate anything shaped like credential material.
fn looks_like_secret(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    [
        "api_key",
        "apikey",
        "x-api-key",
        "bearer ",
        "secret",
        "token=",
    ]
    .iter()
    .any(|marker| lower.contains(marker))
}

fn truncate_detail(text: &str) -> String {
    const LIMIT: usize = 240;
    let mut out: String = text.chars().take(LIMIT).collect();
    if text.chars().count() > LIMIT {
        out.push('…');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tool_parsing_accepts_multiple_shapes() {
        let body = serde_json::json!({
            "items": [
                {"slug": "SLACK_SEND_MESSAGE", "toolkit_slug": "slack", "description": "Send"},
                {"tool_slug": "GMAIL_GET_PROFILE", "appName": "gmail"},
            ]
        });
        let tools = parse_tool_list(&body);
        assert_eq!(tools.len(), 2);
        assert_eq!(tools[0].toolkit, "slack");
        assert_eq!(tools[0].action_class, ToolActionClass::Write);
        assert_eq!(tools[1].toolkit, "gmail");
        assert_eq!(tools[1].action_class, ToolActionClass::Read);
    }

    #[test]
    fn bare_array_shape_parses() {
        let body = serde_json::json!([{"slug": "X_LIST_Y"}]);
        assert_eq!(parse_tool_list(&body).len(), 1);
    }

    #[test]
    fn toolkit_parsing_reads_slug_and_name() {
        let body = serde_json::json!({
            "items": [
                {"slug": "gmail", "name": "Gmail"},
                {"slug": "slack", "name": "Slack"},
            ],
            "next_cursor": None::<String>,
        });
        let toolkits = parse_toolkit_list(&body);
        assert_eq!(toolkits.len(), 2);
        assert_eq!(toolkits[0].name, "Gmail");
    }

    #[test]
    fn account_parsing_normalizes_status() {
        let body = serde_json::json!({
            "items": [
                {"id": "ca_1", "toolkit_slug": "slack", "status": "ACTIVE"},
                {"id": "ca_2", "toolkit": "gmail", "status": "EXPIRED"},
            ]
        });
        let accounts = parse_account_list(&body);
        assert_eq!(accounts.len(), 2);
        assert!(accounts[0].is_usable());
        assert!(!accounts[1].is_usable());
    }

    #[test]
    fn account_parsing_reads_v31_nested_shapes() {
        // Exact v3.1 shape: toolkit/auth_config are objects, status may be
        // transitional while the user is on the hosted OAuth page.
        let body = serde_json::json!({
            "items": [
                {
                    "id": "ca_1",
                    "toolkit": {"slug": "slack"},
                    "auth_config": {"id": "ac_1", "auth_scheme": "OAUTH2"},
                    "status": "ACTIVE",
                },
                {
                    "id": "ca_2",
                    "toolkit": {"slug": "gmail"},
                    "auth_config": {"id": "ac_2", "auth_scheme": "OAUTH2"},
                    "status": "INITIALIZING",
                },
            ]
        });
        let accounts = parse_account_list(&body);
        assert_eq!(accounts.len(), 2);
        assert_eq!(accounts[0].toolkit, "slack");
        assert_eq!(accounts[0].auth_config_id.as_deref(), Some("ac_1"));
        assert!(accounts[0].is_usable());
        // Transitional: not usable yet, not an error either.
        assert_eq!(accounts[1].status, AccountStatus::Connecting);
        assert!(!accounts[1].is_usable());
    }

    #[test]
    fn tool_parsing_reads_v31_nested_shapes() {
        let body = serde_json::json!({
            "items": [
                {
                    "slug": "SLACK_SEND_MESSAGE",
                    "name": "Send a message",
                    "description": "Sends a message",
                    "toolkit": {"slug": "slack", "name": "Slack"},
                    "input_parameters": {"type": "object"},
                },
            ]
        });
        let tools = parse_tool_list(&body);
        assert_eq!(tools.len(), 1);
        assert_eq!(tools[0].toolkit, "slack");
        assert_eq!(tools[0].name, "Send a message");
        assert_eq!(tools[0].input_schema["type"], "object");
    }

    #[test]
    fn link_parsing_accepts_the_v31_201_shape() {
        // v3.1 has no session id: the connected account id is the poll key.
        let body = serde_json::json!({
            "link_token": "lt_1",
            "redirect_url": "https://connect.example/abc",
            "expires_at": "2026-01-01T00:00:00Z",
            "connected_account_id": "ca_9",
        });
        let session = parse_link_session(&body).expect("link parses");
        assert_eq!(session.id, "ca_9");
        assert_eq!(session.redirect_url, "https://connect.example/abc");
    }

    #[test]
    fn created_auth_config_parsing_reads_the_201_shape() {
        let body = serde_json::json!({
            "toolkit": {"slug": "slack"},
            "auth_config": {
                "id": "ac_new",
                "auth_scheme": "OAUTH2",
                "is_composio_managed": true,
            },
        });
        let config = parse_created_auth_config(&body, "slack").expect("create parses");
        assert_eq!(config.id, "ac_new");
        assert_eq!(config.toolkit, "slack");
        assert!(config.is_oauth() && config.is_enabled());
        assert!(parse_created_auth_config(&serde_json::json!({}), "slack").is_none());
    }

    #[test]
    fn auth_config_parsing_reads_v31_shapes() {
        let body = serde_json::json!({
            "items": [
                {
                    "id": "ac_1",
                    "toolkit": {"slug": "slack"},
                    "name": "Slack OAuth",
                    "auth_scheme": "OAUTH2",
                    "is_composio_managed": true,
                    "status": "ENABLED",
                },
                {
                    "id": "ac_2",
                    "toolkit": {"slug": "slack"},
                    "name": "Slack API key",
                    "auth_scheme": "API_KEY",
                    "is_composio_managed": false,
                    "status": "DISABLED",
                },
            ]
        });
        let configs = parse_auth_config_list(&body);
        assert_eq!(configs.len(), 2);
        assert!(configs[0].is_enabled() && configs[0].is_oauth());
        assert!(!configs[1].is_enabled() && !configs[1].is_oauth());
    }

    #[test]
    fn execute_result_parses_success_and_error_envelopes() {
        let ok = parse_execute_result(&serde_json::json!({"result": {"id": "1"}}));
        assert!(ok.successful);
        let err = parse_execute_result(&serde_json::json!({"error": "boom"}));
        assert!(!err.successful);
        assert_eq!(err.error.as_deref(), Some("boom"));
    }

    #[test]
    fn secret_shaped_details_are_suppressed() {
        assert!(looks_like_secret("invalid x-api-key header value"));
        assert!(!looks_like_secret("HTTP 400"));
    }

    #[test]
    fn auth_failures_name_the_cause_without_echoing_key_fragments() {
        // Exact live shape (key fragment already redacted upstream).
        let message = auth_detail("Invalid API key: ck_**t2Om", 401);
        assert!(message.contains("invalid"));
        assert!(message.contains("Platform project key"));
        assert!(message.contains("FULL value"));
        assert!(!message.contains("ck_"));
        assert!(!message.contains("t2Om"));
        // Unrecognized auth failures stay generic, never echoing payloads.
        let generic = auth_detail("HTTP 401", 401);
        assert!(generic.contains("rejected"));
        assert!(!generic.contains("HTTP"));
        let forbidden = auth_detail("anything", 403);
        assert!(forbidden.contains("refused"));
    }

    #[test]
    fn account_listing_is_unfiltered_by_default() {
        assert_eq!(accounts_path(None), "/connected_accounts");
        assert_eq!(accounts_path(Some("  ")), "/connected_accounts");
        assert_eq!(
            accounts_path(Some("keres-local-user")),
            "/connected_accounts?user_ids=keres-local-user"
        );
    }

    #[test]
    fn account_parsing_reads_the_disabled_flag() {
        let body = serde_json::json!({
            "items": [
                {"id": "ca_1", "toolkit": {"slug": "gmail"}, "status": "ACTIVE"},
                {"id": "ca_2", "toolkit": {"slug": "gmail"}, "status": "ACTIVE", "is_disabled": true},
            ]
        });
        let accounts = parse_account_list(&body);
        assert!(accounts[0].is_usable());
        // ACTIVE but disabled: not usable, distinctly so.
        assert!(!accounts[1].is_usable());
        assert!(accounts[1].is_disabled);
    }

    #[test]
    fn url_encoding_leaves_slugs_intact() {
        assert_eq!(url_encode("SLACK_SEND_MESSAGE"), "SLACK_SEND_MESSAGE");
        assert_eq!(url_encode("a b"), "a%20b");
    }
}
