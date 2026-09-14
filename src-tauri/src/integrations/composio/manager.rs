//! Composio connection manager (Stage 25).
//!
//! Owns the Keres↔Composio boundary:
//!
//! ```text
//! Agent / Task delivery
//!     ↓  (identifiers + payloads only, never key material)
//! ComposioManager
//!     ↓  (API key resolved from the OS keyring per call)
//! Composio REST API v3.1
//!     ↓  (OAuth tokens stored + refreshed server-side)
//! External service
//! ```
//!
//! Secret rules (AGENTS.md §20, §22):
//! - The project API key lives ONLY in the OS keyring under
//!   `composio::api_key` (same store as proxy/provider credentials).
//! - Connected-account OAuth tokens never pass through Keres at all —
//!   Composio's hosted Connect Links create them server-side.
//! - Nothing returned to agents, tasks, IPC, logs, or audit contains key
//!   material. Identifiers (account nanoids) are the only references.

use std::sync::Arc;

use super::client::ComposioClient;
use super::model::{
    AuthConfig, ConnectedAccount, ConnectorHealth, ExecuteRequest, ExecuteResult, LinkSession,
    ToolInfo, ToolkitInfo, MAX_RESULT_PREVIEW_CHARS,
};
use crate::errors::KeresError;
use crate::network::credential_store::CredentialStore;

/// Keyring credential id for the Composio project API key. Stable across
/// versions so users do not lose their connection on upgrade.
pub const API_KEY_CREDENTIAL_ID: &str = "composio::api_key";
/// Local-first single-user identity sent as `user_id`. Multi-user scoping
/// is a future-stage concern; today every desktop owns exactly one.
pub const LOCAL_USER_ID: &str = "keres-local-user";
/// Minimum plausible API-key length (rejects pasted whitespace/placeholders
/// without ever echoing the value).
const MIN_API_KEY_LEN: usize = 8;

pub struct ComposioManager {
    credentials: Arc<dyn CredentialStore>,
    client: Arc<dyn ComposioClient>,
    user_id: String,
}

impl ComposioManager {
    pub fn new(credentials: Arc<dyn CredentialStore>, client: Arc<dyn ComposioClient>) -> Self {
        Self::with_user(credentials, client, LOCAL_USER_ID.to_string())
    }

    pub fn with_user(
        credentials: Arc<dyn CredentialStore>,
        client: Arc<dyn ComposioClient>,
        user_id: String,
    ) -> Self {
        Self {
            credentials,
            client,
            user_id,
        }
    }

    // --- API-key lifecycle (keyring only) -----------------------------------

    /// Cleans paste artifacts so a messy-but-right paste still works:
    /// surrounding whitespace/quotes and a `Bearer ` prefix (all stripped —
    /// only the key itself is stored). Pure, unit-tested.
    pub(crate) fn normalize_api_key(raw: &str) -> String {
        let mut key = raw.trim().to_string();
        let bytes = key.as_bytes();
        if key.len() >= 2
            && ((bytes[0] == b'"' && bytes[key.len() - 1] == b'"')
                || (bytes[0] == b'\'' && bytes[key.len() - 1] == b'\''))
        {
            key = key[1..key.len() - 1].trim().to_string();
        }
        if key.len() > 7 && key[..7].eq_ignore_ascii_case("bearer ") {
            key = key[7..].trim().to_string();
        }
        key
    }

    /// Stores the project API key. The value travels over IPC once and lands
    /// directly in the keyring; it is never logged, returned, or cached.
    pub fn set_api_key(&self, api_key: &str) -> Result<(), KeresError> {
        let key = Self::normalize_api_key(api_key);
        // The personal "For you" key (ck_…) is the #1 wrong paste: it looks
        // valid but the REST API rejects it. Name the fix, never the value.
        if key.starts_with("ck_") {
            return Err(KeresError::connector_invalid_request(
                "that looks like the personal 'For you' key, which does not work here — use the Platform project key instead (Composio dashboard → Platform → your project → Settings → API Keys)",
            ));
        }
        if key.len() < MIN_API_KEY_LEN {
            return Err(KeresError::connector_invalid_request(
                "that API key looks incomplete; paste the full key from the Composio dashboard",
            ));
        }
        self.credentials
            .set(API_KEY_CREDENTIAL_ID, "composio", &key)
            .map_err(|error| {
                KeresError::connector_provider_error(format!(
                    "could not store the API key ({})",
                    short_error(&error.to_string())
                ))
            })
    }

    pub fn clear_api_key(&self) -> Result<(), KeresError> {
        self.credentials
            .delete(API_KEY_CREDENTIAL_ID)
            .map_err(|error| {
                KeresError::connector_provider_error(format!(
                    "could not remove the API key ({})",
                    short_error(&error.to_string())
                ))
            })
    }

    pub fn has_api_key(&self) -> bool {
        matches!(self.credentials.get(API_KEY_CREDENTIAL_ID), Ok(Some(_)))
    }

    fn api_key(&self) -> Result<String, KeresError> {
        match self.credentials.get(API_KEY_CREDENTIAL_ID) {
            Ok(Some((_, key))) if key.trim().len() >= MIN_API_KEY_LEN => Ok(key),
            Ok(_) => Err(KeresError::connector_not_configured()),
            Err(_) => Err(KeresError::connector_not_configured()),
        }
    }

    // --- status / health -----------------------------------------------------

    /// Connection status for Settings. `health` performs one lightweight
    /// probe (`list_accounts`); failures degrade instead of erroring so the
    /// UI can always render.
    pub fn status(&self) -> ComposioStatus {
        // Length only, never the value: a short saved key is the classic
        // truncated-paste failure, and the UI can say so honestly.
        let key_len = match self.credentials.get(API_KEY_CREDENTIAL_ID) {
            Ok(Some((_, key))) => Some(key.trim().len()),
            Ok(None) | Err(_) => None,
        };
        if !self.has_api_key() {
            return ComposioStatus {
                configured: false,
                health: ConnectorHealth::Disconnected,
                account_count: 0,
                key_len: None,
            };
        }
        match self.probe() {
            Ok(count) => ComposioStatus {
                configured: true,
                health: ConnectorHealth::Healthy,
                account_count: count,
                key_len,
            },
            Err(error) if error.code == "CONNECTOR_AUTH_REQUIRED" => ComposioStatus {
                configured: true,
                health: ConnectorHealth::AuthRequired,
                account_count: 0,
                key_len,
            },
            Err(_) => ComposioStatus {
                configured: true,
                health: ConnectorHealth::Degraded,
                account_count: 0,
                key_len,
            },
        }
    }

    fn probe(&self) -> Result<usize, KeresError> {
        let key = self.api_key()?;
        Ok(self.client.list_accounts(&key, None)?.len())
    }

    /// Explicit "Test connection" action: returns Ok on any reachable
    /// response, including auth failures phrased as auth errors (the key
    /// reached Composio; the account needs attention).
    pub fn test_connection(&self) -> Result<usize, KeresError> {
        self.probe()
    }

    // --- catalog ---------------------------------------------------------------

    pub fn list_toolkits(&self) -> Result<Vec<ToolkitInfo>, KeresError> {
        let key = self.api_key()?;
        self.client.list_toolkits(&key)
    }

    pub fn list_tools(
        &self,
        toolkit: Option<&str>,
        limit: usize,
    ) -> Result<Vec<ToolInfo>, KeresError> {
        let key = self.api_key()?;
        let tools = self.client.list_tools(&key, toolkit, limit)?;
        Ok(tools
            .into_iter()
            .filter(|tool| !tool.slug.trim().is_empty())
            .collect())
    }

    /// Fetches one tool's schema. Reserved for the tool-detail surface and
    /// delivery preflight (validate before invoking); not on the hot path.
    #[allow(dead_code)]
    pub fn get_tool(&self, tool_slug: &str) -> Result<ToolInfo, KeresError> {
        let key = self.api_key()?;
        self.client.get_tool(&key, tool_slug)
    }

    // --- execution ---------------------------------------------------------------

    /// Executes one tool on behalf of the local user. Validates the request,
    /// resolves the key, and normalizes the outcome. Single-shot: callers
    /// (agent loop, delivery worker) own retry decisions via
    /// [`ConnectorCode::retryable`](super::model::ConnectorCode::retryable).
    ///
    /// Identity rule: when the request pins a `connected_account_id` (e.g.
    /// a website-created account owned by another user id), no `user_id` is
    /// sent — Composio resolves identity from the account instead of
    /// mismatching on the caller. The local user id travels only for
    /// default-account resolution.
    pub fn execute(&self, request: &ExecuteRequest) -> Result<ExecuteResult, KeresError> {
        request.validate()?;
        let key = self.api_key()?;
        let pinned = request
            .connected_account_id
            .as_deref()
            .is_some_and(|id| !id.trim().is_empty());
        let user = (!pinned).then(|| self.user_id.as_str());
        self.client.execute(&key, user, request)
    }

    /// Model-facing rendering of an execution result: a bounded JSON preview.
    /// Large provider payloads are summarized, never dumped into context.
    pub fn preview_result(result: &ExecuteResult) -> String {
        let raw = serde_json::to_string_pretty(&result.data).unwrap_or_else(|_| "{}".to_string());
        truncate_chars(&raw, MAX_RESULT_PREVIEW_CHARS)
    }

    // --- connected accounts ---------------------------------------------------------

    /// All connected accounts in the project — deliberately UNFILTERED by
    /// user. Website-created accounts carry the dashboard user's id, not the
    /// local one; filtering by `user_ids` hides the user's own connections
    /// (the "I connected it but Settings shows nothing" bug). Single-user
    /// desktop: the whole project list is the user's list.
    pub fn list_accounts(&self) -> Result<Vec<ConnectedAccount>, KeresError> {
        let key = self.api_key()?;
        self.client.list_accounts(&key, None)
    }

    /// Auth configs for a toolkit (how users can authenticate with it).
    /// Powers the OAuth-first service picker: no dashboard ids for users.
    pub fn list_auth_configs(&self, toolkit: Option<&str>) -> Result<Vec<AuthConfig>, KeresError> {
        let key = self.api_key()?;
        self.client.list_auth_configs(&key, toolkit)
    }

    /// Default auth config for one-click service connect. Prefers an
    /// ENABLED, Composio-managed OAuth config (zero user setup); falls back
    /// to any ENABLED config; `None` when the toolkit has nothing usable —
    /// the UI then explains instead of opening a dead link.
    pub fn default_auth_config_for(&self, toolkit: &str) -> Result<Option<AuthConfig>, KeresError> {
        let wanted = toolkit.trim().to_ascii_lowercase();
        if wanted.is_empty() || wanted.len() > 80 {
            return Err(KeresError::connector_invalid_request(
                "choose a service to connect",
            ));
        }
        let configs = self
            .list_auth_configs(Some(&wanted))?
            .into_iter()
            .filter(|config| config.is_enabled() && config.toolkit.to_ascii_lowercase() == wanted)
            .collect::<Vec<_>>();
        Ok(configs
            .iter()
            .find(|config| config.is_composio_managed && config.is_oauth())
            .or_else(|| configs.iter().find(|config| config.is_oauth()))
            .or_else(|| configs.first())
            .cloned())
    }

    /// Compacts a name for comparison: lowercase alphanumeric only, so
    /// "Google Drive", "google-drive", and "googledrive" all meet.
    fn compact_name(raw: &str) -> String {
        raw.to_ascii_lowercase()
            .chars()
            .filter(|c| c.is_ascii_alphanumeric())
            .collect()
    }

    /// Resolves what the user typed (or picked) to a canonical toolkit slug
    /// using the live catalog — display names, slugs, and spaced variants
    /// ("Google Drive", "google-drive", "googledrive") all land on the real
    /// slug. Deliberately lenient: unknown input falls through as the
    /// lowercased name so managed-OAuth provisioning still gets its chance
    /// (its failure carries the guidance); only empty/absurd input is
    /// refused here. Compaction is comparison-only, never output.
    pub fn resolve_toolkit(&self, input: &str) -> Result<String, KeresError> {
        let trimmed = input.trim();
        if trimmed.is_empty() || trimmed.len() > 80 {
            return Err(KeresError::connector_invalid_request(
                "choose a service from the list, then press Connect",
            ));
        }
        let lowered = trimmed.to_ascii_lowercase();
        let want = Self::compact_name(trimmed);
        match self.list_toolkits() {
            Ok(toolkits) => Ok(toolkits
                .iter()
                .find(|toolkit| {
                    Self::compact_name(&toolkit.slug) == want
                        || Self::compact_name(&toolkit.name) == want
                })
                .map(|toolkit| toolkit.slug.clone())
                .unwrap_or(lowered)),
            Err(error) => {
                log::info!("toolkit resolve fell back to typed name: {error}");
                Ok(lowered)
            }
        }
    }

    /// Resolves a usable auth config, creating a Composio-managed OAuth one
    /// when the project has none. This is the whole "no dashboard visit"
    /// architecture: the click that asks to connect a service also consents
    /// to provisioning its managed sign-in (benign, reversible, visible in
    /// the Composio dashboard). Managed auth covers most OAuth toolkits;
    /// when creation fails (e.g. API-key-scheme services, scoped keys
    /// without config permissions), the caller falls back to guidance.
    pub fn ensure_auth_config_for(&self, toolkit: &str) -> Result<AuthConfig, KeresError> {
        if let Some(config) = self.default_auth_config_for(toolkit)? {
            return Ok(config);
        }
        let key = self.api_key()?;
        let wanted = toolkit.trim().to_ascii_lowercase();
        self.client.create_managed_auth_config(&key, &wanted)
    }

    /// One-click OAuth connect for a service: ensures the sign-in method
    /// (creating managed OAuth when missing) and starts the hosted Connect
    /// Link flow. Returns the URL the user must open; the frontend opens it
    /// in a browser and polls `list_accounts` until the new ACTIVE account
    /// appears (no local callback server on desktop).
    ///
    /// Duplicate-click guard: when a setup for the same toolkit is already
    /// settling (`connecting`), no second pending account is created — the
    /// caller is told to finish the open one (or remove its stale row and
    /// retry) instead of stacking another row per click.
    pub fn connect_service(&self, toolkit: &str) -> Result<(AuthConfig, LinkSession), KeresError> {
        // Resolve display names ("Google Drive") to slugs ("googledrive")
        // before anything else — the picker sends slugs, typed input sends
        // whatever the user wrote.
        let wanted = self.resolve_toolkit(toolkit)?;
        // Best-effort guard: a failed listing must never block connecting,
        // it only skips the duplicate check (logged, honest).
        match self.list_accounts() {
            Ok(accounts)
                if accounts.iter().any(|account| {
                    account.status == super::model::AccountStatus::Connecting
                        && account.toolkit.to_ascii_lowercase() == wanted
                }) =>
            {
                return Err(KeresError::connector_invalid_request(format!(
                    "{wanted} setup is already in progress — finish it in your browser, then press Check now. If the row below looks stale, remove it first and try again"
                )));
            }
            Ok(_) => {}
            Err(error) => {
                log::info!("connect dedup check skipped: {error}");
            }
        }
        let config = match self.ensure_auth_config_for(&wanted) {
            Ok(config) => config,
            Err(error) => {
                return Err(map_provision_failure(&wanted, error));
            }
        };
        let session = self.create_link(&config.id)?;
        Ok((config, session))
    }

    /// Starts a hosted Connect Link flow. Returns the URL the user must open;
    /// the frontend opens it in a browser and polls `list_accounts` until the
    /// new ACTIVE account appears (no local callback server on desktop).
    pub fn create_link(&self, auth_config_id: &str) -> Result<LinkSession, KeresError> {
        let key = self.api_key()?;
        let auth_config_id = auth_config_id.trim();
        if auth_config_id.is_empty() || auth_config_id.len() > 160 {
            return Err(KeresError::connector_invalid_request(
                "the integration reference is invalid",
            ));
        }
        // Never let identifiers reach the wire unvalidated.
        if auth_config_id.contains(char::is_whitespace) {
            return Err(KeresError::connector_invalid_request(
                "the integration reference is invalid",
            ));
        }
        self.client.create_link(&key, &self.user_id, auth_config_id)
    }

    /// Disconnects an account: revokes the grant at the provider first, then
    /// deletes the account. Revocation failure still deletes locally so a
    /// half-dead grant cannot linger as "connected".
    pub fn disconnect(&self, account_id: &str) -> Result<(), KeresError> {
        let key = self.api_key()?;
        let account_id = account_id.trim();
        if account_id.is_empty() {
            return Err(KeresError::connector_invalid_request(
                "the connected account reference is invalid",
            ));
        }
        let revoke = self.client.revoke_account(&key, account_id);
        let delete = self.client.delete_account(&key, account_id);
        // Deletion is authoritative; surface revocation trouble honestly.
        delete?;
        if let Err(error) = revoke {
            log::info!("composio revoke after delete reported: {error}");
        }
        Ok(())
    }

    pub fn set_account_enabled(&self, account_id: &str, enabled: bool) -> Result<(), KeresError> {
        let key = self.api_key()?;
        self.client.set_account_status(&key, account_id, enabled)
    }

    /// Usable (ACTIVE) accounts for a toolkit, for pickers and delivery
    /// preflight (Stage 25 delivery skips honestly when no account can act).
    #[allow(dead_code)]
    pub fn active_accounts_for(&self, toolkit: &str) -> Result<Vec<ConnectedAccount>, KeresError> {
        let wanted = toolkit.trim().to_ascii_lowercase();
        Ok(self
            .list_accounts()?
            .into_iter()
            .filter(|account| account.is_usable() && account.toolkit.to_ascii_lowercase() == wanted)
            .collect())
    }
}

/// Translates an auth-config provisioning failure into user guidance.
/// The code stays `CONNECTOR_INVALID_REQUEST`: connecting cannot proceed
/// without a different setup action, and the text names it. (Delivery
/// retry classes are unaffected — this error only surfaces in the
/// interactive connect flow, never in the delivery worker.)
fn map_provision_failure(toolkit: &str, error: KeresError) -> KeresError {
    match error.code {
        "CONNECTOR_PERMISSION_DENIED" | "CONNECTOR_AUTH_REQUIRED" => {
            KeresError::connector_permission_denied(format!(
                "Composio refused to set up sign-in for {toolkit}: the saved key may be scoped without config permissions — use a full-access project key, or add the sign-in in the Composio dashboard"
            ))
        }
        "CONNECTOR_NOT_FOUND" => {
            KeresError::connector_not_found(format!("service {toolkit}"))
        }
        _ => KeresError::connector_invalid_request(format!(
            "{toolkit} needs its own sign-in setup (managed OAuth is not available for it) — add it once in the Composio dashboard under Auth Configs, then press Connect again"
        )),
    }
}

/// IPC-safe connection status. Counts, health, and key length only —
/// never key material.
#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ComposioStatus {
    pub configured: bool,
    pub health: ConnectorHealth,
    pub account_count: usize,
    pub key_len: Option<usize>,
}

/// Stage 25 delivery seam: the task system hands finished-attempt results to
/// this boundary without knowing Composio exists. Idempotency keys travel
/// through for future provider-side dedup; retries stay owned by the
/// delivery worker via [`ConnectorCode::retryable`](super::model::ConnectorCode::retryable).
impl crate::tasks::delivery::DeliveryExecutor for ComposioManager {
    fn deliver(
        &self,
        _idempotency_key: &str,
        request: &ExecuteRequest,
    ) -> Result<ExecuteResult, KeresError> {
        self.execute(request)
    }
}

fn truncate_chars(raw: &str, limit: usize) -> String {
    let mut out: String = raw.chars().take(limit).collect();
    if raw.chars().count() > limit {
        out.push_str("\n…(truncated)");
    }
    out
}

/// Keyring errors may name the OS backend; keep only a short hint so IPC
/// errors stay readable without leaking anything sensitive.
fn short_error(text: &str) -> String {
    truncate_chars(text, 120).replace('\n', " ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::network::credential_store::InMemoryCredentialStore;

    struct StubClient;
    impl ComposioClient for StubClient {
        fn list_toolkits(&self, _: &str) -> Result<Vec<ToolkitInfo>, KeresError> {
            Ok(vec![
                ToolkitInfo {
                    slug: "slack".to_string(),
                    name: "Slack".to_string(),
                },
                ToolkitInfo {
                    slug: "googledrive".to_string(),
                    name: "Google Drive".to_string(),
                },
            ])
        }
        fn list_tools(
            &self,
            _: &str,
            _: Option<&str>,
            _: usize,
        ) -> Result<Vec<ToolInfo>, KeresError> {
            Ok(vec![])
        }
        fn get_tool(&self, _: &str, slug: &str) -> Result<ToolInfo, KeresError> {
            Err(KeresError::connector_not_found(format!("tool {slug}")))
        }
        fn execute(
            &self,
            _: &str,
            _: Option<&str>,
            _: &ExecuteRequest,
        ) -> Result<ExecuteResult, KeresError> {
            Ok(ExecuteResult {
                successful: true,
                data: serde_json::json!({}),
                error: None,
                error_code: None,
            })
        }
        fn list_accounts(
            &self,
            _: &str,
            _: Option<&str>,
        ) -> Result<Vec<ConnectedAccount>, KeresError> {
            Ok(vec![])
        }
        fn list_auth_configs(
            &self,
            _: &str,
            _: Option<&str>,
        ) -> Result<Vec<AuthConfig>, KeresError> {
            Ok(vec![
                AuthConfig {
                    id: "ac_oauth".to_string(),
                    toolkit: "slack".to_string(),
                    name: "Slack OAuth".to_string(),
                    auth_scheme: "OAUTH2".to_string(),
                    is_composio_managed: true,
                    status: "ENABLED".to_string(),
                },
                AuthConfig {
                    id: "ac_key".to_string(),
                    toolkit: "slack".to_string(),
                    name: "Slack key".to_string(),
                    auth_scheme: "API_KEY".to_string(),
                    is_composio_managed: false,
                    status: "ENABLED".to_string(),
                },
            ])
        }
        fn create_managed_auth_config(
            &self,
            _: &str,
            toolkit: &str,
        ) -> Result<AuthConfig, KeresError> {
            Ok(AuthConfig {
                id: format!("ac_new_{toolkit}"),
                toolkit: toolkit.to_string(),
                name: "Managed OAuth".to_string(),
                auth_scheme: "OAUTH2".to_string(),
                is_composio_managed: true,
                status: "ENABLED".to_string(),
            })
        }
        fn create_link(&self, _: &str, _: &str, _: &str) -> Result<LinkSession, KeresError> {
            Ok(LinkSession {
                id: "sess_1".to_string(),
                redirect_url: "https://example.com/connect".to_string(),
            })
        }
        fn delete_account(&self, _: &str, _: &str) -> Result<(), KeresError> {
            Ok(())
        }
        fn set_account_status(&self, _: &str, _: &str, _: bool) -> Result<(), KeresError> {
            Ok(())
        }
        fn revoke_account(&self, _: &str, _: &str) -> Result<(), KeresError> {
            Ok(())
        }
    }

    fn manager() -> ComposioManager {
        ComposioManager::new(
            Arc::new(InMemoryCredentialStore::new()),
            Arc::new(StubClient),
        )
    }

    #[test]
    fn pasted_keys_are_forgiven_before_storing() {
        assert_eq!(
            ComposioManager::normalize_api_key("  sk-test-key-123  "),
            "sk-test-key-123"
        );
        assert_eq!(
            ComposioManager::normalize_api_key("\"sk-test-key-123\""),
            "sk-test-key-123"
        );
        assert_eq!(
            ComposioManager::normalize_api_key("'sk-test-key-123'"),
            "sk-test-key-123"
        );
        assert_eq!(
            ComposioManager::normalize_api_key("Bearer sk-test-key-123"),
            "sk-test-key-123"
        );
        // A messy-but-right paste stores cleanly and reads back clean.
        let manager = manager();
        manager
            .set_api_key("  \"Bearer sk-test-key-123\"  ")
            .unwrap();
        assert!(manager.has_api_key());
    }

    #[test]
    fn personal_for_you_keys_are_refused_with_guidance() {
        let manager = manager();
        let error = manager
            .set_api_key("ck_live_personal_key_example")
            .expect_err("ck_ keys must not store");
        assert!(error.to_string().contains("For you"));
        assert!(error.to_string().contains("Platform"));
        assert!(!manager.has_api_key());
    }

    #[test]
    fn toolkit_names_resolve_to_slugs() {
        let manager = manager();
        manager.set_api_key("sk-test-key-123").unwrap();
        // Slug, display name, spaced/hyphenated variants all land on it.
        for input in [
            "googledrive",
            "Google Drive",
            "google drive",
            "google-drive",
            "GOOGLEDRIVE",
        ] {
            assert_eq!(manager.resolve_toolkit(input).unwrap(), "googledrive");
        }
        assert_eq!(manager.resolve_toolkit("Slack").unwrap(), "slack");
        // Unknown names pass through lowercased so provisioning (with its
        // guidance on failure) still gets a chance — never a dead "invalid".
        assert_eq!(
            manager.resolve_toolkit("Some New Thing").unwrap(),
            "some new thing"
        );
        assert!(manager.resolve_toolkit("   ").is_err());
    }

    #[test]
    fn api_key_round_trips_through_keyring_only() {
        let manager = manager();
        assert!(!manager.has_api_key());
        assert!(manager.status().health == ConnectorHealth::Disconnected);
        manager.set_api_key("  sk-test-key-123  ").unwrap();
        assert!(manager.has_api_key());
        // Short/placeholder values are refused without echo.
        assert!(manager.set_api_key("   ").is_err());
        manager.clear_api_key().unwrap();
        assert!(!manager.has_api_key());
    }

    struct RecordingClient {
        last_user: std::sync::Mutex<Option<Option<String>>>,
    }

    impl ComposioClient for RecordingClient {
        fn list_toolkits(&self, _: &str) -> Result<Vec<ToolkitInfo>, KeresError> {
            Ok(vec![])
        }
        fn list_tools(
            &self,
            _: &str,
            _: Option<&str>,
            _: usize,
        ) -> Result<Vec<ToolInfo>, KeresError> {
            Ok(vec![])
        }
        fn get_tool(&self, _: &str, slug: &str) -> Result<ToolInfo, KeresError> {
            Err(KeresError::connector_not_found(format!("tool {slug}")))
        }
        fn execute(
            &self,
            _: &str,
            user_id: Option<&str>,
            _: &ExecuteRequest,
        ) -> Result<ExecuteResult, KeresError> {
            *self.last_user.lock().expect("user lock") = Some(user_id.map(str::to_string));
            Ok(ExecuteResult {
                successful: true,
                data: serde_json::json!({}),
                error: None,
                error_code: None,
            })
        }
        fn list_accounts(
            &self,
            _: &str,
            _: Option<&str>,
        ) -> Result<Vec<ConnectedAccount>, KeresError> {
            Ok(vec![])
        }
        fn list_auth_configs(
            &self,
            _: &str,
            _: Option<&str>,
        ) -> Result<Vec<AuthConfig>, KeresError> {
            Ok(vec![])
        }
        fn create_managed_auth_config(&self, _: &str, _: &str) -> Result<AuthConfig, KeresError> {
            Err(KeresError::connector_invalid_request("unused"))
        }
        fn create_link(&self, _: &str, _: &str, _: &str) -> Result<LinkSession, KeresError> {
            Err(KeresError::connector_invalid_request("unused"))
        }
        fn delete_account(&self, _: &str, _: &str) -> Result<(), KeresError> {
            Ok(())
        }
        fn set_account_status(&self, _: &str, _: &str, _: bool) -> Result<(), KeresError> {
            Ok(())
        }
        fn revoke_account(&self, _: &str, _: &str) -> Result<(), KeresError> {
            Ok(())
        }
    }

    #[test]
    fn pinned_accounts_omit_the_local_user_id() {
        let client = Arc::new(RecordingClient {
            last_user: std::sync::Mutex::new(None),
        });
        let manager =
            ComposioManager::new(Arc::new(InMemoryCredentialStore::new()), client.clone());
        manager.set_api_key("sk-test-key-123").unwrap();
        // Default-account resolution carries the local user id…
        manager
            .execute(&ExecuteRequest {
                tool_slug: "SLACK_SEND_MESSAGE".to_string(),
                arguments: serde_json::json!({}),
                connected_account_id: None,
            })
            .unwrap();
        assert_eq!(
            client.last_user.lock().expect("user lock").clone(),
            Some(Some("keres-local-user".to_string()))
        );
        // …but a pinned (possibly website-created, foreign-owned) account
        // resolves identity from the account, never the local user.
        manager
            .execute(&ExecuteRequest {
                tool_slug: "GMAIL_SEND".to_string(),
                arguments: serde_json::json!({}),
                connected_account_id: Some("ca_website".to_string()),
            })
            .unwrap();
        assert_eq!(
            client.last_user.lock().expect("user lock").clone(),
            Some(None)
        );
    }

    #[test]
    fn execution_without_key_is_not_configured() {
        let manager = manager();
        let request = ExecuteRequest {
            tool_slug: "SLACK_SEND_MESSAGE".to_string(),
            arguments: serde_json::json!({}),
            connected_account_id: None,
        };
        let error = manager.execute(&request).unwrap_err();
        assert_eq!(error.code, "CONNECTOR_NOT_CONFIGURED");
    }

    #[test]
    fn result_preview_is_bounded() {
        let result = ExecuteResult {
            successful: true,
            data: serde_json::json!({"text": "x".repeat(100_000)}),
            error: None,
            error_code: None,
        };
        let preview = ComposioManager::preview_result(&result);
        assert!(preview.chars().count() <= MAX_RESULT_PREVIEW_CHARS + 20);
        assert!(preview.contains("truncated"));
    }

    #[test]
    fn service_connect_provisions_managed_oauth_when_missing() {
        let manager = manager();
        manager.set_api_key("sk-test-key-123").unwrap();
        // Unknown toolkit: nothing listed, so the stub provisions one.
        let (config, session) = manager.connect_service("github").unwrap();
        assert_eq!(config.id, "ac_new_github");
        assert_eq!(session.redirect_url, "https://example.com/connect");
    }

    #[test]
    fn service_connect_prefers_managed_oauth() {
        let manager = manager();
        manager.set_api_key("sk-test-key-123").unwrap();
        let preferred = manager.default_auth_config_for("Slack").unwrap().unwrap();
        assert_eq!(preferred.id, "ac_oauth");
        let (_, session) = manager.connect_service("slack").unwrap();
        assert_eq!(session.redirect_url, "https://example.com/connect");
        assert!(manager
            .default_auth_config_for("unknown-toolkit-xyz")
            .unwrap()
            .is_none());
        // Nothing pre-existing: the managed sign-in is provisioned, not refused.
        let (provisioned, _) = manager.connect_service("unknown-toolkit-xyz").unwrap();
        assert_eq!(provisioned.id, "ac_new_unknown-toolkit-xyz");
    }

    struct ConnectingStub;
    impl ComposioClient for ConnectingStub {
        fn list_toolkits(&self, _: &str) -> Result<Vec<ToolkitInfo>, KeresError> {
            Ok(vec![])
        }
        fn list_tools(
            &self,
            _: &str,
            _: Option<&str>,
            _: usize,
        ) -> Result<Vec<ToolInfo>, KeresError> {
            Ok(vec![])
        }
        fn get_tool(&self, _: &str, slug: &str) -> Result<ToolInfo, KeresError> {
            Err(KeresError::connector_not_found(format!("tool {slug}")))
        }
        fn execute(
            &self,
            _: &str,
            _: Option<&str>,
            _: &ExecuteRequest,
        ) -> Result<ExecuteResult, KeresError> {
            Err(KeresError::connector_invalid_request("unused"))
        }
        fn list_accounts(
            &self,
            _: &str,
            _: Option<&str>,
        ) -> Result<Vec<ConnectedAccount>, KeresError> {
            Ok(vec![ConnectedAccount {
                id: "ca_pending".to_string(),
                toolkit: "gmail".to_string(),
                status: crate::integrations::composio::model::AccountStatus::Connecting,
                auth_config_id: None,
                is_disabled: false,
            }])
        }
        fn list_auth_configs(
            &self,
            _: &str,
            _: Option<&str>,
        ) -> Result<Vec<AuthConfig>, KeresError> {
            Ok(vec![])
        }
        fn create_managed_auth_config(
            &self,
            _: &str,
            toolkit: &str,
        ) -> Result<AuthConfig, KeresError> {
            Ok(AuthConfig {
                id: "ac_new".to_string(),
                toolkit: toolkit.to_string(),
                name: String::new(),
                auth_scheme: "OAUTH2".to_string(),
                is_composio_managed: true,
                status: "ENABLED".to_string(),
            })
        }
        fn create_link(&self, _: &str, _: &str, _: &str) -> Result<LinkSession, KeresError> {
            Ok(LinkSession {
                id: "ca_new".to_string(),
                redirect_url: "https://example.com/connect".to_string(),
            })
        }
        fn delete_account(&self, _: &str, _: &str) -> Result<(), KeresError> {
            Ok(())
        }
        fn set_account_status(&self, _: &str, _: &str, _: bool) -> Result<(), KeresError> {
            Ok(())
        }
        fn revoke_account(&self, _: &str, _: &str) -> Result<(), KeresError> {
            Ok(())
        }
    }

    #[test]
    fn repeat_connect_clicks_do_not_stack_pending_rows() {
        let manager = ComposioManager::new(
            Arc::new(InMemoryCredentialStore::new()),
            Arc::new(ConnectingStub),
        );
        manager.set_api_key("sk-test-key-123").unwrap();
        let error = manager.connect_service("gmail").unwrap_err();
        assert_eq!(error.code, "CONNECTOR_INVALID_REQUEST");
        assert!(error.message.contains("already in progress"));
        // Other toolkits are unaffected by gmail's pending row: slack
        // connects normally (provisions + links) instead of refusing.
        let (_, session) = manager.connect_service("slack").unwrap();
        assert_eq!(session.id, "ca_new");
    }

    #[test]
    fn disconnect_validates_references() {
        let manager = manager();
        manager.set_api_key("sk-test-key-123").unwrap();
        assert!(manager.disconnect("  ").is_err());
        assert!(manager.disconnect("ca_123").is_ok());
    }
}
