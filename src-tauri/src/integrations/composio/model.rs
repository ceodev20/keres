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
///
/// Auth configs define HOW users authenticate with a toolkit (Composio-
/// managed OAuth vs custom/API-key schemes). The Settings UI resolves a
/// toolkit → default auth config so users click "Connect Slack" instead of
/// pasting auth-config ids from the Composio dashboard.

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
