//! Composio data model (Stage 25).
//!
//! Shapes mirror Composio REST API v3.1 (`https://backend.composio.dev/api/v3.1`)
//! closely enough to deserialize real responses, but Keres never exposes these
//! verbatim over IPC: the manager translates them into Keres-owned summaries.
//! Credential material (OAuth tokens, API keys) never appears here — Composio
//! stores and refreshes tokens server-side; Keres holds only identifiers
//! (account nanoids) plus its own project API key in the OS keyring.

use serde::{Deserialize, Serialize};

// --- connection lifecycle ---------------------------------------------------

/// Lifecycle of one connected account, normalized from Composio statuses.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AccountStatus {
    Active,
    Inactive,
    Expired,
    /// The user authorized (or started) on the hosted page and Composio is
    /// still settling the connection. Not usable yet, not broken — the UI
    /// shows "finishing" and re-checks automatically instead of crying
    /// "inactive".
    Connecting,
    Error,
}

impl AccountStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            AccountStatus::Active => "active",
            AccountStatus::Inactive => "inactive",
            AccountStatus::Expired => "expired",
            AccountStatus::Connecting => "connecting",
            AccountStatus::Error => "error",
        }
    }

    /// Composio returns `ACTIVE`, `INACTIVE`, `EXPIRED`, plus transitional
    /// `INITIALIZING`/`INITIATED` while the hosted OAuth flow settles.
    /// Unknown values fail closed to `Error` so a new upstream state can
    /// never be mistaken for a healthy connection.
    pub fn from_wire(raw: &str) -> Self {
        match raw.trim().to_ascii_uppercase().as_str() {
            "ACTIVE" => AccountStatus::Active,
            "INACTIVE" => AccountStatus::Inactive,
            "EXPIRED" => AccountStatus::Expired,
            "INITIALIZING" | "INITIATED" | "PENDING" => AccountStatus::Connecting,
            _ => AccountStatus::Error,
        }
    }
}

/// One user's authorized connection to a toolkit. Identifiers only — no
/// credential material ever leaves Composio.
///
/// Two independent axes decide usability: `status` (the OAuth lifecycle)
/// and `is_disabled` (an administrative switch — an ACTIVE account can
/// still be disabled). Both must be good before Keres executes or
/// delivers through the account.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConnectedAccount {
    pub id: String,
    pub toolkit: String,
    pub status: AccountStatus,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auth_config_id: Option<String>,
    #[serde(default)]
    pub is_disabled: bool,
}

impl ConnectedAccount {
    /// Delivery preflight and pickers treat only ACTIVE, enabled accounts
    /// as usable; anything else surfaces as AUTH_REQUIRED or an honest
    /// skip, never a silent attempt.
    #[allow(dead_code)]
    pub fn is_usable(&self) -> bool {
        self.status == AccountStatus::Active && !self.is_disabled
    }
}

/// A hosted Connect Link session: the user opens `redirect_url` in a browser,
/// authorizes at the provider, and Composio creates the connected account.
/// Keres polls account status afterwards (no local callback server).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LinkSession {
    pub id: String,
    pub redirect_url: String,
}

// --- auth configs (OAuth-first connect) ---------------------------------------
// Auth configs define HOW users authenticate with a toolkit (Composio-
// managed OAuth vs custom/API-key schemes). The Settings UI resolves a
// toolkit → default auth config so users click "Connect Slack" instead of
// pasting auth-config ids from the Composio dashboard.
/// One authentication configuration for a toolkit.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AuthConfig {
    pub id: String,
    pub toolkit: String,
    #[serde(default)]
    pub name: String,
    /// e.g. `OAUTH2`, `OAUTH1`, `API_KEY`, `BEARER_TOKEN`, `BASIC`.
    #[serde(default)]
    pub auth_scheme: String,
    #[serde(default)]
    pub is_composio_managed: bool,
    /// `ENABLED` / `DISABLED`.
    #[serde(default)]
    pub status: String,
}

impl AuthConfig {
    pub fn is_enabled(&self) -> bool {
        self.status.trim().eq_ignore_ascii_case("ENABLED")
    }

    pub fn is_oauth(&self) -> bool {
        matches!(
            self.auth_scheme.trim().to_ascii_uppercase().as_str(),
            "OAUTH2" | "OAUTH1"
        )
    }
}

// --- toolkit auth discovery (credential-scheme connect) -----------------------
//
// Managed OAuth covers only part of the catalog: services like Apify
// authenticate with API keys, bearer tokens, or Basic auth, for which no
// Composio-managed sign-in exists. These types describe a toolkit's
// authentication options exactly as Composio reports them
// (`GET /toolkits/{slug}` → `composio_managed_auth_schemes` +
// `auth_config_details`), so the UI can render a key form with the
// provider's own field names instead of hardcoding per-service knowledge.

/// Bounds for user-supplied provider credentials. Values travel over IPC
/// once, are POSTed to Composio, and are never persisted or logged — the
/// bounds only keep hostile input from smuggling unbounded payloads.
pub const MAX_CREDENTIAL_FIELDS: usize = 10;
pub const MAX_CREDENTIAL_FIELD_NAME_LEN: usize = 64;
pub const MAX_CREDENTIAL_VALUE_LEN: usize = 2048;
pub const MAX_AUTH_MODE_LEN: usize = 32;

/// One credential field Composio requires to connect an account with a
/// non-OAuth method (e.g. Apify's `api_key`). Names come from upstream;
/// Keres never invents them.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AuthField {
    pub name: String,
    pub label: String,
    pub secret: bool,
    pub required: bool,
}

impl AuthField {
    /// Human label for prompts and errors; falls back to the raw field
    /// name when upstream ships no display text.
    pub fn label_or_name(&self) -> &str {
        if self.label.trim().is_empty() {
            &self.name
        } else {
            &self.label
        }
    }
}

/// One way to authenticate with a toolkit: browser sign-in (OAuth) or a
/// pasted credential (API key / bearer / Basic).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AuthMethod {
    /// Normalized scheme: `OAUTH2`, `OAUTH1`, `DCR_OAUTH`, `API_KEY`,
    /// `BEARER_TOKEN`, `BASIC`, or `NO_AUTH`.
    pub mode: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hint_url: Option<String>,
    #[serde(default)]
    pub fields: Vec<AuthField>,
    /// Names of fields Composio requires at CONFIG creation (bring-your-
    /// own-app credentials like `client_id`). Empty means a custom config
    /// can be provisioned with empty credentials and the hosted link flow
    /// completes the rest — the one-click path for unmanaged OAuth
    /// (e.g. DCR toolkits like apify_mcp).
    #[serde(default)]
    pub creation_required: Vec<String>,
}

impl AuthMethod {
    /// True for browser-flow OAuth variants, including dynamic client
    /// registration (no pasted credential, no managed app — the hosted
    /// link still completes it).
    pub fn is_oauth_flow(&self) -> bool {
        matches!(
            self.mode.trim().to_ascii_uppercase().as_str(),
            "OAUTH2" | "OAUTH1" | "DCR_OAUTH"
        )
    }
}

/// How a toolkit authenticates, as reported by Composio itself.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolkitAuth {
    pub slug: String,
    pub name: String,
    pub managed_oauth: bool,
    #[serde(default)]
    pub methods: Vec<AuthMethod>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub guide_url: Option<String>,
}

impl ToolkitAuth {
    /// Methods the user completes by pasting a credential (never a browser
    /// sign-in). Unknown future schemes stay out: an unrecognized mode must
    /// surface as guidance, never as a form that posts to the wrong shape.
    pub fn credential_methods(&self) -> impl Iterator<Item = &AuthMethod> {
        self.methods
            .iter()
            .filter(|method| is_credential_scheme(&method.mode))
    }
}

/// Normalizes Composio's lowercase mode names (`api_key`, `basic_auth`)
/// to the uppercase scheme tokens the API expects (`API_KEY`, `BASIC`).
/// Unknown values pass through uppercased so new upstream schemes surface
/// visibly instead of collapsing onto a wrong one.
pub fn normalize_auth_mode(raw: &str) -> String {
    match raw.trim().to_ascii_lowercase().as_str() {
        "api_key" | "apikey" | "api-key" => "API_KEY".to_string(),
        "basic_auth" | "basic" => "BASIC".to_string(),
        "bearer_token" | "bearer" => "BEARER_TOKEN".to_string(),
        "oauth2" | "oauth_2" | "oauth-2" => "OAUTH2".to_string(),
        "oauth1" | "oauth_1" | "oauth-1" => "OAUTH1".to_string(),
        "no_auth" | "noauth" | "none" | "no-auth" => "NO_AUTH".to_string(),
        other => other.to_ascii_uppercase(),
    }
}

/// True for schemes completed by pasting a provider credential. OAuth modes
/// stay on the hosted link flow; `NO_AUTH` needs no connection at all.
pub fn is_credential_scheme(mode: &str) -> bool {
    matches!(
        mode.trim().to_ascii_uppercase().as_str(),
        "API_KEY" | "BEARER_TOKEN" | "BASIC"
    )
}

/// True for values that must render as password inputs and never reach logs
/// or error text: an explicit upstream flag, or a name shaped like a secret.
pub fn field_looks_secret(name: &str, flagged: bool) -> bool {
    if flagged {
        return true;
    }
    let lower = name.to_ascii_lowercase();
    [
        "key", "token", "secret", "password", "passwd", "pwd", "auth",
    ]
    .iter()
    .any(|marker| lower.contains(marker))
}

// --- catalog ----------------------------------------------------------------

/// One toolkit (Slack, Gmail, Discord, …) available through Composio.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolkitInfo {
    pub slug: String,
    pub name: String,
}

/// One executable tool inside a toolkit.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolInfo {
    pub slug: String,
    pub toolkit: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
    /// JSON Schema of the tool's input arguments (untrusted upstream data:
    /// validated structurally before display, never executed).
    #[serde(default)]
    pub input_schema: serde_json::Value,
    /// Keres-side side-effect classification (CONNECTOR_ARCHITECTURE §36–37).
    #[serde(default)]
    pub action_class: ToolActionClass,
}

/// Side-effect class of a connector capability. READ actions observe;
/// WRITE actions change external state; DESTRUCTIVE actions delete or move
/// money. Unknown tools classify as the highest applicable class.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ToolActionClass {
    Read,
    #[default]
    Write,
    Destructive,
}

impl ToolActionClass {
    pub fn as_str(self) -> &'static str {
        match self {
            ToolActionClass::Read => "read",
            ToolActionClass::Write => "write",
            ToolActionClass::Destructive => "destructive",
        }
    }

    /// Heuristic over tool slugs/descriptions (`*_GET_*`, `*_LIST_*`,
    /// `*_SEARCH_*` read; `*_DELETE_*`, `*_REMOVE_*` destroy; everything
    /// else writes). Deliberately conservative: unknown shapes are WRITE,
    /// never READ, so the permission engine asks before external effects.
    pub fn classify_slug(slug: &str) -> Self {
        let upper = slug.to_ascii_uppercase();
        if upper.contains("DELETE")
            || upper.contains("REMOVE")
            || upper.contains("REVOKE")
            || upper.contains("ARCHIVE")
        {
            ToolActionClass::Destructive
        } else if upper.contains("GET")
            || upper.contains("LIST")
            || upper.contains("SEARCH")
            || upper.contains("READ")
            || upper.contains("FETCH")
            || upper.contains("CHECK")
        {
            ToolActionClass::Read
        } else {
            ToolActionClass::Write
        }
    }
}

// --- execution ---------------------------------------------------------------

/// Arguments for one tool invocation. The model supplies `tool_slug` and
/// `arguments`; `connected_account_id` is optional (Composio resolves the
/// default account for the user when omitted).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExecuteRequest {
    pub tool_slug: String,
    pub arguments: serde_json::Value,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub connected_account_id: Option<String>,
}

impl ExecuteRequest {
    /// Validation shared by the agent tool path and the delivery path.
    /// Bounds keep hostile definitions from smuggling unbounded payloads.
    pub fn validate(&self) -> Result<(), crate::errors::KeresError> {
        if self.tool_slug.trim().is_empty() {
            return Err(crate::errors::KeresError::connector_invalid_request(
                "a tool name is required",
            ));
        }
        if self.tool_slug.len() > MAX_TOOL_SLUG_LEN {
            return Err(crate::errors::KeresError::connector_invalid_request(
                "the tool name is too long",
            ));
        }
        if !self.arguments.is_object() {
            return Err(crate::errors::KeresError::connector_invalid_request(
                "tool arguments must be a JSON object",
            ));
        }
        if let Some(account) = &self.connected_account_id {
            if account.trim().is_empty() || account.len() > MAX_ACCOUNT_ID_LEN {
                return Err(crate::errors::KeresError::connector_invalid_request(
                    "the connected account reference is invalid",
                ));
            }
        }
        let raw = serde_json::to_string(&self.arguments).map_err(|_| {
            crate::errors::KeresError::connector_invalid_request("unserializable arguments")
        })?;
        if raw.len() > MAX_ARGUMENTS_BYTES {
            return Err(crate::errors::KeresError::connector_invalid_request(
                "tool arguments are too large",
            ));
        }
        Ok(())
    }
}

pub const MAX_TOOL_SLUG_LEN: usize = 160;
pub const MAX_ACCOUNT_ID_LEN: usize = 160;
pub const MAX_ARGUMENTS_BYTES: usize = 64 * 1024;
/// Model-facing result preview cap: results stream back as text, so large
/// provider payloads are summarized, never dumped wholesale into context.
pub const MAX_RESULT_PREVIEW_CHARS: usize = 20_000;

/// A file staged through Composio's upload API. `s3key` is the opaque
/// reference a `FileUploadable` tool input expects; bytes and presigned URLs
/// never leave this boundary.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UploadedFile {
    pub name: String,
    pub mimetype: String,
    pub s3key: String,
}

impl UploadedFile {
    pub fn as_attachment(&self) -> serde_json::Value {
        serde_json::json!({
            "name": self.name,
            "mimetype": self.mimetype,
            "s3key": self.s3key,
        })
    }
}

/// Normalized outcome of one tool invocation.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExecuteResult {
    pub successful: bool,
    pub data: serde_json::Value,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error_code: Option<String>,
}

// --- normalized error codes ---------------------------------------------------
// CONNECTOR_ARCHITECTURE §75: the agent sees Keres codes, never raw provider
// HTTP details.

/// Normalized connector error codes. Provider-specific detail stays in
/// diagnostic context; agent-facing surfaces use these. Variants without a
/// current constructor complete the documented taxonomy (CONNECTOR_*
/// codes are contractual); they become constructed as new surfaces use
/// them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub enum ConnectorCode {
    AuthRequired,
    PermissionDenied,
    RateLimited,
    Timeout,
    NetworkError,
    InvalidRequest,
    NotFound,
    ProviderError,
}

impl ConnectorCode {
    #[allow(dead_code)]
    pub fn as_str(self) -> &'static str {
        match self {
            ConnectorCode::AuthRequired => "CONNECTOR_AUTH_REQUIRED",
            ConnectorCode::PermissionDenied => "CONNECTOR_PERMISSION_DENIED",
            ConnectorCode::RateLimited => "CONNECTOR_RATE_LIMITED",
            ConnectorCode::Timeout => "CONNECTOR_TIMEOUT",
            ConnectorCode::NetworkError => "CONNECTOR_NETWORK_ERROR",
            ConnectorCode::InvalidRequest => "CONNECTOR_INVALID_REQUEST",
            ConnectorCode::NotFound => "CONNECTOR_NOT_FOUND",
            ConnectorCode::ProviderError => "CONNECTOR_PROVIDER_ERROR",
        }
    }

    /// Only transport-level and provider-side failures may retry. Auth,
    /// permission, validation, and missing-resource failures never retry:
    /// repeating them cannot succeed and risks lockouts or spam.
    /// Consumed by the Stage 25 delivery worker.
    #[allow(dead_code)]
    pub fn retryable(self) -> bool {
        matches!(
            self,
            ConnectorCode::RateLimited
                | ConnectorCode::Timeout
                | ConnectorCode::NetworkError
                | ConnectorCode::ProviderError
        )
    }

    /// Maps an HTTP status from Composio (or the underlying provider,
    /// surfaced through Composio) onto a normalized code.
    pub fn from_http_status(status: u16) -> Self {
        match status {
            401 | 403 => ConnectorCode::AuthRequired,
            429 => ConnectorCode::RateLimited,
            400 | 422 => ConnectorCode::InvalidRequest,
            404 => ConnectorCode::NotFound,
            500..=599 => ConnectorCode::ProviderError,
            _ => ConnectorCode::ProviderError,
        }
    }
}

// --- health -------------------------------------------------------------------

/// Connector health for the Settings surface (CONNECTOR_ARCHITECTURE §23).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConnectorHealth {
    Healthy,
    Degraded,
    AuthRequired,
    Disconnected,
}

impl ConnectorHealth {
    pub fn as_str(self) -> &'static str {
        match self {
            ConnectorHealth::Healthy => "healthy",
            ConnectorHealth::Degraded => "degraded",
            ConnectorHealth::AuthRequired => "auth_required",
            ConnectorHealth::Disconnected => "disconnected",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn action_class_heuristics_are_conservative() {
        assert_eq!(
            ToolActionClass::classify_slug("GMAIL_GET_PROFILE"),
            ToolActionClass::Read
        );
        assert_eq!(
            ToolActionClass::classify_slug("SLACK_LIST_CHANNELS"),
            ToolActionClass::Read
        );
        assert_eq!(
            ToolActionClass::classify_slug("SLACK_SEND_MESSAGE"),
            ToolActionClass::Write
        );
        assert_eq!(
            ToolActionClass::classify_slug("GMAIL_DELETE_MESSAGE"),
            ToolActionClass::Destructive
        );
        // Unknown shapes are WRITE, never READ.
        assert_eq!(
            ToolActionClass::classify_slug("NOTION_SOMETHING_NEW"),
            ToolActionClass::Write
        );
    }

    #[test]
    fn unknown_account_status_fails_closed() {
        assert_eq!(AccountStatus::from_wire("ACTIVE"), AccountStatus::Active);
        assert_eq!(AccountStatus::from_wire("active"), AccountStatus::Active);
        assert_eq!(
            AccountStatus::from_wire("INITIALIZING"),
            AccountStatus::Connecting
        );
        assert_eq!(
            AccountStatus::from_wire("INITIATED"),
            AccountStatus::Connecting
        );
        assert_eq!(AccountStatus::from_wire("SUSPENDED"), AccountStatus::Error);
        assert_eq!(AccountStatus::from_wire(""), AccountStatus::Error);
    }

    #[test]
    fn only_transport_failures_retry() {
        assert!(ConnectorCode::RateLimited.retryable());
        assert!(ConnectorCode::Timeout.retryable());
        assert!(ConnectorCode::NetworkError.retryable());
        assert!(ConnectorCode::ProviderError.retryable());
        assert!(!ConnectorCode::AuthRequired.retryable());
        assert!(!ConnectorCode::PermissionDenied.retryable());
        assert!(!ConnectorCode::InvalidRequest.retryable());
        assert!(!ConnectorCode::NotFound.retryable());
    }

    #[test]
    fn http_statuses_normalize() {
        assert_eq!(
            ConnectorCode::from_http_status(401),
            ConnectorCode::AuthRequired
        );
        assert_eq!(
            ConnectorCode::from_http_status(403),
            ConnectorCode::AuthRequired
        );
        assert_eq!(
            ConnectorCode::from_http_status(429),
            ConnectorCode::RateLimited
        );
        assert_eq!(
            ConnectorCode::from_http_status(400),
            ConnectorCode::InvalidRequest
        );
        assert_eq!(
            ConnectorCode::from_http_status(404),
            ConnectorCode::NotFound
        );
        assert_eq!(
            ConnectorCode::from_http_status(500),
            ConnectorCode::ProviderError
        );
        assert_eq!(
            ConnectorCode::from_http_status(503),
            ConnectorCode::ProviderError
        );
    }

    #[test]
    fn auth_modes_normalize_to_scheme_tokens() {
        assert_eq!(normalize_auth_mode("api_key"), "API_KEY");
        assert_eq!(normalize_auth_mode("basic_auth"), "BASIC");
        assert_eq!(normalize_auth_mode("bearer_token"), "BEARER_TOKEN");
        assert_eq!(normalize_auth_mode("oauth2"), "OAUTH2");
        assert_eq!(normalize_auth_mode("OAUTH2"), "OAUTH2");
        assert_eq!(normalize_auth_mode("no_auth"), "NO_AUTH");
        assert!(is_credential_scheme("API_KEY"));
        assert!(is_credential_scheme("api_key"));
        assert!(is_credential_scheme("BASIC"));
        assert!(!is_credential_scheme("OAUTH2"));
        assert!(!is_credential_scheme("NO_AUTH"));
        assert!(!is_credential_scheme("SOMETHING_NEW"));
        // Unknown schemes pass through visibly, never collapse.
        assert_eq!(normalize_auth_mode("something_new"), "SOMETHING_NEW");
    }

    #[test]
    fn secret_fields_are_detected_by_flag_or_name() {
        assert!(field_looks_secret("api_key", false));
        assert!(field_looks_secret("authToken", false));
        assert!(field_looks_secret("subdomain", true));
        assert!(!field_looks_secret("subdomain", false));
        assert!(!field_looks_secret("region", false));
        let field = AuthField {
            name: "api_key".to_string(),
            label: "".to_string(),
            secret: true,
            required: true,
        };
        assert_eq!(field.label_or_name(), "api_key");
    }

    #[test]
    fn execute_request_validation_bounds() {
        let ok = ExecuteRequest {
            tool_slug: "SLACK_SEND_MESSAGE".to_string(),
            arguments: serde_json::json!({"channel": "x", "text": "hi"}),
            connected_account_id: None,
        };
        assert!(ok.validate().is_ok());
        let empty = ExecuteRequest {
            tool_slug: "  ".to_string(),
            arguments: serde_json::json!({}),
            connected_account_id: None,
        };
        assert!(empty.validate().is_err());
        let non_object = ExecuteRequest {
            tool_slug: "X".to_string(),
            arguments: serde_json::json!([1, 2]),
            connected_account_id: None,
        };
        assert!(non_object.validate().is_err());
    }
}
