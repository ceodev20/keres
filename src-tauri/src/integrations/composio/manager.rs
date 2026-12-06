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
//! - Provider credentials (e.g. an Apify API key) travel over IPC once,
//!   are POSTed straight to Composio (which stores them on the connected
//!   account), and are never persisted, logged, echoed in errors, or
//!   returned. Only field *names* and value *lengths* are ever validated.
//! - Nothing returned to agents, tasks, IPC, logs, or audit contains key
//!   material. Identifiers (account nanoids) are the only references.

use std::sync::Arc;

use super::client::ComposioClient;
use super::client::RemoteConfig;
use super::model::{
    AuthConfig, ConnectedAccount, ConnectorHealth, ExecuteRequest, ExecuteResult, LinkSession,
    ToolInfo, ToolkitAuth, ToolkitInfo, UploadedFile, MAX_CREDENTIAL_FIELDS,
    MAX_CREDENTIAL_FIELD_NAME_LEN, MAX_CREDENTIAL_VALUE_LEN, MAX_RESULT_PREVIEW_CHARS,
};
use crate::config::IntegrationMode;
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
    /// Managed vs BYO transport (ADR-072). `Auto` keeps legacy saved keys on
    /// the BYO path; new setups use the backend-managed platform account.
    mode: std::sync::RwLock<IntegrationMode>,
    /// Cloud-runner override: job-scoped remote credentials injected by the
    /// runner when the bundle carries no Composio key.
    remote_override: std::sync::RwLock<Option<RemoteConfig>>,
    /// Entitlement gate installed by the runtime (desktop + CLI). `None` in
    /// unit tests, which bypass by construction; both production runtimes
    /// install it, so every `execute` —?" IPC, recorder, CLI —?" passes through
    /// the Pro-or-grandfathered check exactly once, inside the enterprise
    /// audit of the calling command.
    auth_gate: std::sync::RwLock<Option<Arc<crate::auth::AuthManager>>>,
    /// Serializes on-demand auth-config creation so two clicks cannot create
    /// duplicate project-level configs.
    auth_config_lock: std::sync::Mutex<()>,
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
            mode: std::sync::RwLock::new(IntegrationMode::Byo),
            remote_override: std::sync::RwLock::new(None),
            auth_gate: std::sync::RwLock::new(None),
            auth_config_lock: std::sync::Mutex::new(()),
        }
    }

    /// Set the transport mode (ADR-072). Called at startup from config and
    /// when the user flips the Developer Mode setting.
    pub fn set_mode(&self, mode: IntegrationMode) {
        if let Ok(mut guard) = self.mode.write() {
            *guard = mode;
        }
    }

    pub fn configured_mode(&self) -> IntegrationMode {
        self.mode.read().map(|guard| *guard).unwrap_or_default()
    }

    /// Auto means: keep using a saved BYO key (grandfathered), otherwise the
    /// Keres-managed platform account.
    /// The default surface is Keres-managed (ADR-072): a saved legacy key is
    /// NOT used automatically any more — it would silently keep users on the
    /// BYO path after the platform key was configured. BYO is an explicit
    /// Developer Mode choice.
    pub fn effective_mode(&self) -> IntegrationMode {
        match self.configured_mode() {
            IntegrationMode::Byo => IntegrationMode::Byo,
            _ => IntegrationMode::Managed,
        }
    }

    /// Cloud runner: job-scoped backend credentials (no user session here).
    pub fn set_remote_override(&self, remote: Option<RemoteConfig>) {
        if let Ok(mut guard) = self.remote_override.write() {
            *guard = remote;
        }
    }

    /// Resolve transport credentials for one call. BYO returns the keyring
    /// key; Managed returns a placeholder (the proxy ignores it) and points
    /// the client at the Keres backend with the account session.
    fn key_for_call(&self) -> Result<String, KeresError> {
        match self.effective_mode() {
            IntegrationMode::Byo => {
                self.client.set_remote(None);
                self.api_key()
            }
            IntegrationMode::Managed | IntegrationMode::Auto => {
                if let Ok(guard) = self.remote_override.read() {
                    if let Some(remote) = guard.clone() {
                        self.client.set_remote(Some(remote));
                        return Ok(String::new());
                    }
                }
                let auth = self
                    .auth_gate
                    .read()
                    .ok()
                    .and_then(|guard| guard.clone())
                    .ok_or_else(|| {
                        KeresError::new(
                            "AUTH_SIGN_IN_REQUIRED",
                            crate::errors::ErrorCategory::Security,
                            "Sign in to Keres to use app integrations.".to_string(),
                        )
                    })?;
                if !auth.is_signed_in() {
                    return Err(KeresError::new(
                        "AUTH_SIGN_IN_REQUIRED",
                        crate::errors::ErrorCategory::Security,
                        "Sign in to Keres to use app integrations.".to_string(),
                    ));
                }
                let backend = auth.backend_info();
                let url = backend.url.unwrap_or_default();
                let mut token = auth.personal_feed_token().unwrap_or_default();
                if token.trim().is_empty() {
                    let _ = auth.refresh_entitlements();
                    token = auth.personal_feed_token().unwrap_or_default();
                }
                if token.trim().is_empty() || url.trim().is_empty() {
                    return Err(KeresError::connector_auth_required(
                        "Sign in again to use app integrations.",
                    ));
                }
                self.client.set_remote(Some(RemoteConfig {
                    base_url: url,
                    token,
                    extra_headers: Vec::new(),
                }));
                Ok(String::new())
            }
        }
    }

    /// Installs the entitlement gate (ADR-038 D1/D2). Called once by each
    /// production runtime right after construction.
    pub fn set_auth_gate(&self, auth: Arc<crate::auth::AuthManager>) {
        if let Ok(mut gate) = self.auth_gate.write() {
            *gate = Some(auth);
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
        let mode = match self.effective_mode() {
            IntegrationMode::Managed => "managed",
            _ => "byo",
        };
        let managed = mode == "managed";
        // Length only, never the value: a short saved key is the classic
        // truncated-paste failure, and the UI can say so honestly.
        let key_len = if managed {
            None
        } else {
            match self.credentials.get(API_KEY_CREDENTIAL_ID) {
                Ok(Some((_, key))) => Some(key.trim().len()),
                Ok(None) | Err(_) => None,
            }
        };
        let configured = managed || self.has_api_key();
        if !configured {
            return ComposioStatus {
                configured: false,
                health: ConnectorHealth::Disconnected,
                account_count: 0,
                key_len: None,
                mode: mode.to_string(),
            };
        }
        match self.probe() {
            Ok(count) => ComposioStatus {
                configured: true,
                health: ConnectorHealth::Healthy,
                account_count: count,
                key_len,
                mode: mode.to_string(),
            },
            Err(error) if error.code == "CONNECTOR_AUTH_REQUIRED" => ComposioStatus {
                configured: !managed,
                health: ConnectorHealth::AuthRequired,
                account_count: 0,
                key_len,
                mode: mode.to_string(),
            },
            Err(error) if error.code == "AUTH_SIGN_IN_REQUIRED" => ComposioStatus {
                configured: false,
                health: ConnectorHealth::Disconnected,
                account_count: 0,
                key_len,
                mode: mode.to_string(),
            },
            Err(_) => ComposioStatus {
                configured: true,
                health: ConnectorHealth::Degraded,
                account_count: 0,
                key_len,
                mode: mode.to_string(),
            },
        }
    }

    fn probe(&self) -> Result<usize, KeresError> {
        let key = self.key_for_call()?;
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
        let key = self.key_for_call()?;
        self.client.list_toolkits(&key)
    }

    pub fn list_tools(
        &self,
        toolkit: Option<&str>,
        limit: usize,
    ) -> Result<Vec<ToolInfo>, KeresError> {
        let key = self.key_for_call()?;
        let tools = self.client.list_tools(&key, toolkit, limit)?;
        Ok(tools
            .into_iter()
            .filter(|tool| !tool.slug.trim().is_empty())
            .collect())
    }

    /// Fetches one tool's schema. Powers the recorder's composio_get_tool
    /// (read exact inputs before executing) and delivery preflight
    /// (validate before invoking); not on the hot path.
    pub fn get_tool(&self, tool_slug: &str) -> Result<ToolInfo, KeresError> {
        let key = self.key_for_call()?;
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
        // Key first: "not connected" is the honest answer for a keyless
        // setup, and a call that fails here must never burn a trial run.
        let key = self.key_for_call()?;
        // ADR-039 taste-then-pay: Pro unlimited; grandfathered pre-existing
        // setups unlimited; everyone else runs against the monthly trial
        // meter (10 runs, then ENTITLEMENT_REQUIRED naming the quota).
        if let Some(auth) = self.auth_gate.read().ok().and_then(|gate| gate.clone()) {
            // Managed mode never claims a legacy saved key's grandfathering:
            // the platform allowance is the meter (and the server enforces it
            // again). BYO keeps the original key/doc semantics.
            let byo_key = self.effective_mode() == IntegrationMode::Byo && self.has_api_key();
            auth.integrations_run_allowed(byo_key)?;
        }
        let pinned = request
            .connected_account_id
            .as_deref()
            .is_some_and(|id| !id.trim().is_empty());
        let user = (!pinned).then_some(self.user_id.as_str());
        self.client.execute(&key, user, request)
    }

    /// Stages a local file for a `FileUploadable` input. The caller owns
    /// filesystem resolution and size checks; this method only carries the
    /// bytes to Composio and returns the opaque reference.
    pub fn upload_file(
        &self,
        tool_slug: &str,
        filename: &str,
        mimetype: &str,
        bytes: &[u8],
    ) -> Result<UploadedFile, KeresError> {
        let key = self.key_for_call()?;
        let toolkit = tool_slug
            .split('_')
            .next()
            .unwrap_or("unknown")
            .to_ascii_lowercase();
        self.client
            .upload_file(&key, &toolkit, tool_slug, filename, mimetype, bytes)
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
        let key = self.key_for_call()?;
        self.client.list_accounts(&key, None)
    }

    /// Auth configs for a toolkit (how users can authenticate with it).
    /// Powers the OAuth-first service picker: no dashboard ids for users.
    pub fn list_auth_configs(&self, toolkit: Option<&str>) -> Result<Vec<AuthConfig>, KeresError> {
        let key = self.key_for_call()?;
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
        self.resolve_toolkit_detailed(input).map(|(slug, _)| slug)
    }

    /// Resolve plus whether the live catalog actually contains the toolkit.
    /// The flag lets failure paths tell "Composio never heard of this"
    /// apart from "Composio hiccuped while describing it" — different
    /// errors, different fixes.
    pub(crate) fn resolve_toolkit_detailed(
        &self,
        input: &str,
    ) -> Result<(String, bool), KeresError> {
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
                .map(|toolkit| (toolkit.slug.clone(), true))
                .unwrap_or((lowered, false))),
            Err(error) => {
                log::info!("toolkit resolve fell back to typed name: {error}");
                Ok((lowered, false))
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
        let _guard = self.auth_config_lock.lock().ok();
        if let Some(config) = self.default_auth_config_for(toolkit)? {
            return Ok(config);
        }
        let key = self.key_for_call()?;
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
        // whatever the user wrote. The known flag travels to the failure
        // path so it can blame the catalog or the network correctly.
        let (wanted, known) = self.resolve_toolkit_detailed(toolkit)?;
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
        let (config, session) = match self.ensure_auth_config_for(&wanted) {
            Ok(config) => {
                let session = self.create_link(&config.id)?;
                (config, session)
            }
            Err(error) => self.fallback_connect(&wanted, known, error)?,
        };
        Ok((config, session))
    }

    /// Second chance after managed-OAuth provisioning fails: ask the
    /// toolkit how it DOES sign in and complete whatever needs no dashboard.
    /// Credential schemes (API keys and friends) become key guidance for
    /// the inline form; unmanaged OAuth with no creation requirements
    /// (e.g. DCR toolkits like apify_mcp) gets a custom config provisioned
    /// and links immediately — one click, same as managed. Anything needing
    /// the user's own app credentials keeps the honest dashboard guidance.
    fn fallback_connect(
        &self,
        toolkit: &str,
        known: bool,
        error: KeresError,
    ) -> Result<(AuthConfig, LinkSession), KeresError> {
        let auth = match self.toolkit_auth(toolkit) {
            Ok(auth) => auth,
            Err(_) if known => {
                return Err(KeresError::connector_provider_error(format!(
                    "couldn't read how {toolkit} signs in right now — check your connection and try again"
                )));
            }
            Err(detail) if detail.code == "CONNECTOR_NOT_FOUND" => return Err(detail),
            Err(_) => return Err(map_provision_failure(toolkit, error)),
        };
        let mut credentials: Vec<String> = auth
            .credential_methods()
            .map(|method| describe_scheme(&method.mode).to_string())
            .collect();
        credentials.sort();
        credentials.dedup();
        if let Some(first) = credentials.first() {
            return Err(KeresError::connector_auth_required(format!(
                "{} does not use browser sign-in — connect it with {} instead: pick the service again and paste the key",
                auth.name, first,
            )));
        }
        // Prefer plain OAuth2/OAuth1, then any other browser flow Composio
        // can complete without app credentials (DCR registers dynamically).
        let oauth = auth
            .methods
            .iter()
            .filter(|method| method.is_oauth_flow() && method.creation_required.is_empty())
            .min_by_key(|method| match method.mode.as_str() {
                "OAUTH2" => 0,
                "OAUTH1" => 1,
                _ => 2,
            });
        if let Some(method) = oauth {
            let key = self.key_for_call()?;
            let config = self
                .client
                .create_custom_auth_config(
                    &key,
                    toolkit,
                    &method.mode,
                    &format!("Keres {}", auth.name),
                )
                .map_err(|failure| map_provision_failure(toolkit, failure))?;
            let session = self.create_link(&config.id)?;
            return Ok((config, session));
        }
        Err(map_provision_failure(toolkit, error))
    }

    /// How a toolkit signs in, resolved against the live catalog: whether
    /// Composio manages browser sign-in for it, and which credential
    /// methods it offers with which fields. Powers the key-connect form.
    pub fn toolkit_auth(&self, toolkit: &str) -> Result<ToolkitAuth, KeresError> {
        let wanted = self.resolve_toolkit(toolkit)?;
        let key = self.key_for_call()?;
        self.client.get_toolkit_auth(&key, &wanted).map_err(|error| {
            if error.code == "CONNECTOR_NOT_FOUND" {
                KeresError::connector_not_found(format!(
                    "service {wanted} is not in the Composio catalog — check the spelling, or register it as a custom toolkit in the Composio dashboard"
                ))
            } else {
                error
            }
        })
    }

    /// Existing custom (non-managed) auth config for a toolkit + scheme, so
    /// repeated key connects reuse one config instead of stacking a new
    /// `ac_…` row per click — the same duplicate-row concern as the OAuth
    /// pending-guard, one layer down.
    pub fn default_custom_config_for(
        &self,
        toolkit: &str,
        scheme: &str,
    ) -> Result<Option<AuthConfig>, KeresError> {
        let wanted = toolkit.trim().to_ascii_lowercase();
        let scheme = scheme.trim().to_ascii_uppercase();
        Ok(self
            .list_auth_configs(Some(&wanted))?
            .into_iter()
            .filter(|config| config.is_enabled() && config.toolkit.to_ascii_lowercase() == wanted)
            .find(|config| {
                !config.is_composio_managed
                    && config.auth_scheme.trim().to_ascii_uppercase() == scheme
            }))
    }

    /// Connects a credential-scheme service (API key, bearer, Basic) by
    /// sending the user's provider credentials directly to Composio. The
    /// full chain the old flow could not do for services like Apify:
    /// resolve → read the toolkit's own field list → validate names/values
    /// against it → reuse or create a custom auth config → create the
    /// connected account in one call. Values are memory-only: validated by
    /// length, never logged, never echoed, never stored.
    pub fn connect_with_key(
        &self,
        toolkit: &str,
        mode: &str,
        fields: &[(String, String)],
    ) -> Result<ConnectedAccount, KeresError> {
        use super::model::{is_credential_scheme, normalize_auth_mode};
        let wanted = self.resolve_toolkit(toolkit)?;
        let scheme = normalize_auth_mode(mode);
        if !is_credential_scheme(&scheme) {
            return Err(KeresError::connector_invalid_request(format!(
                "{wanted} does not connect with a pasted credential — use browser sign-in"
            )));
        }
        if fields.len() > MAX_CREDENTIAL_FIELDS {
            return Err(KeresError::connector_invalid_request(
                "too many credential fields",
            ));
        }
        // Field NAMES come from Composio's live detail, never from the
        // caller: unknown names are refused (a typo must fail loudly, not
        // post a key Composio will ignore), required ones must be present.
        let auth = self.toolkit_auth(&wanted)?;
        let method = auth
            .methods
            .iter()
            .find(|method| method.mode.eq_ignore_ascii_case(&scheme))
            .ok_or_else(|| {
                KeresError::connector_invalid_request(format!(
                    "{wanted} does not offer {} sign-in through Composio",
                    describe_scheme(&scheme),
                ))
            })?;
        let mut values: Vec<(String, String)> = Vec::with_capacity(fields.len());
        for (name, value) in fields {
            let name = name.trim();
            if name.is_empty()
                || name.len() > MAX_CREDENTIAL_FIELD_NAME_LEN
                || !name
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-' || c == '.')
            {
                return Err(KeresError::connector_invalid_request(
                    "a credential field name is invalid",
                ));
            }
            if !method.fields.iter().any(|field| field.name == name) {
                return Err(KeresError::connector_invalid_request(format!(
                    "{wanted} does not ask for a credential called '{name}'"
                )));
            }
            let value = value.trim();
            if value.is_empty() || value.len() > MAX_CREDENTIAL_VALUE_LEN {
                return Err(KeresError::connector_invalid_request(format!(
                    "the value for '{name}' looks incomplete"
                )));
            }
            if !values.iter().any(|seen: &(String, String)| seen.0 == name) {
                values.push((name.to_string(), value.to_string()));
            }
        }
        for field in method.fields.iter().filter(|field| field.required) {
            if !values.iter().any(|seen| seen.0 == field.name) {
                return Err(KeresError::connector_invalid_request(format!(
                    "{wanted} needs '{}' — paste it to connect",
                    field.label_or_name()
                )));
            }
        }
        let key = self.key_for_call()?;
        // A config-creation failure is plumbing (scheme refused, scoped
        // project key), not a bad credential — keep the provisioning
        // mapping, not the rejection one.
        let config = match self.default_custom_config_for(&wanted, &scheme)? {
            Some(config) => config,
            None => self
                .client
                .create_custom_auth_config(&key, &wanted, &scheme, &format!("Keres {}", auth.name))
                .map_err(|error| map_provision_failure(&wanted, error))?,
        };
        self.client
            .create_account_with_key(&key, &self.user_id, &wanted, &config.id, &scheme, &values)
            .map_err(|error| map_key_connect_failure(&wanted, error))
    }

    /// Test-only raw REST passthrough for live shape probing (arbitrary
    /// method/path/body, raw JSON or normalized error back untouched).
    /// Probe bodies contain no secret values — only shape keys.
    #[cfg(test)]
    pub fn debug_raw(
        &self,
        method: &str,
        path: &str,
        body: Option<serde_json::Value>,
    ) -> Result<serde_json::Value, KeresError> {
        let key = self.key_for_call()?;
        self.client.debug_raw(&key, method, path, body)
    }

    /// Starts a hosted Connect Link flow. Returns the URL the user must open;
    /// the frontend opens it in a browser and polls `list_accounts` until the
    /// new ACTIVE account appears (no local callback server on desktop).
    pub fn create_link(&self, auth_config_id: &str) -> Result<LinkSession, KeresError> {
        let key = self.key_for_call()?;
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
        let key = self.key_for_call()?;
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
        let key = self.key_for_call()?;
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

/// User-facing noun for a credential scheme ("an API key", not "API_KEY").
fn describe_scheme(scheme: &str) -> &'static str {
    match scheme.trim().to_ascii_uppercase().as_str() {
        "API_KEY" => "an API key",
        "BEARER_TOKEN" => "a bearer token",
        "BASIC" => "a username and password",
        _ => "its sign-in credential",
    }
}

/// Translates a key-connect account-creation failure into guidance. The
/// request envelope is fixed and ours — the only variable part is the
/// pasted credential — so a provider-side refusal means the credential,
/// not the plumbing. The message is therefore fixed text naming the
/// toolkit: Composio's own detail is deliberately NOT appended, because a
/// provider message can echo the submitted value in shapes the transport
/// screen does not recognize. Transport/rate errors pass through honestly.
fn map_key_connect_failure(toolkit: &str, error: KeresError) -> KeresError {
    match error.code {
        "CONNECTOR_PERMISSION_DENIED" | "CONNECTOR_AUTH_REQUIRED" => {
            KeresError::connector_permission_denied(format!(
                "Composio refused to connect {toolkit}: the saved key may be scoped without account permissions — use a full-access project key"
            ))
        }
        "CONNECTOR_TIMEOUT" | "CONNECTOR_NETWORK_ERROR" | "CONNECTOR_RATE_LIMITED" => error,
        _ => KeresError::connector_auth_required(format!(
            "{toolkit} rejected those credentials — check the key and try again"
        )),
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
    /// "managed" = Keres platform account via the backend proxy;
    /// "byo" = the user's own Composio key (Developer Mode).
    pub mode: String,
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
    use crate::integrations::composio::model::{AuthField, AuthMethod};
    use crate::network::credential_store::InMemoryCredentialStore;

    struct StubClient {
        fail_managed: bool,
        reject_keys: bool,
        fail_detail: bool,
    }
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
                ToolkitInfo {
                    slug: "apify_mcp".to_string(),
                    name: "Apify MCP".to_string(),
                },
                ToolkitInfo {
                    slug: "needyoauth".to_string(),
                    name: "Needy OAuth".to_string(),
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
            if self.fail_managed {
                return Err(KeresError::connector_invalid_request(format!(
                    "managed OAuth is not available for {toolkit}"
                )));
            }
            Ok(AuthConfig {
                id: format!("ac_new_{toolkit}"),
                toolkit: toolkit.to_string(),
                name: "Managed OAuth".to_string(),
                auth_scheme: "OAUTH2".to_string(),
                is_composio_managed: true,
                status: "ENABLED".to_string(),
            })
        }
        fn get_toolkit_auth(&self, _: &str, slug: &str) -> Result<ToolkitAuth, KeresError> {
            if self.fail_detail {
                return Err(KeresError::connector_provider_error("boom"));
            }
            match slug {
                "apify" => Ok(ToolkitAuth {
                    slug: "apify".to_string(),
                    name: "Apify".to_string(),
                    managed_oauth: false,
                    methods: vec![AuthMethod {
                        mode: "API_KEY".to_string(),
                        name: "API key".to_string(),
                        hint_url: Some(
                            "https://console.apify.com/account/integrations".to_string(),
                        ),
                        fields: vec![AuthField {
                            name: "api_key".to_string(),
                            label: "API token".to_string(),
                            secret: true,
                            required: true,
                        }],
                        creation_required: vec![],
                    }],
                    guide_url: None,
                }),
                "apify_mcp" => Ok(ToolkitAuth {
                    slug: "apify_mcp".to_string(),
                    name: "Apify MCP".to_string(),
                    managed_oauth: false,
                    methods: vec![AuthMethod {
                        mode: "DCR_OAUTH".to_string(),
                        name: "Apify MCP DCR OAuth".to_string(),
                        hint_url: None,
                        fields: vec![],
                        creation_required: vec![],
                    }],
                    guide_url: None,
                }),
                "needyoauth" => Ok(ToolkitAuth {
                    slug: "needyoauth".to_string(),
                    name: "Needy OAuth".to_string(),
                    managed_oauth: false,
                    methods: vec![AuthMethod {
                        mode: "OAUTH2".to_string(),
                        name: "OAuth2".to_string(),
                        hint_url: None,
                        fields: vec![],
                        creation_required: vec!["client_id".to_string()],
                    }],
                    guide_url: None,
                }),
                "slack" => Ok(ToolkitAuth {
                    slug: "slack".to_string(),
                    name: "Slack".to_string(),
                    managed_oauth: true,
                    methods: vec![AuthMethod {
                        mode: "API_KEY".to_string(),
                        name: "API key".to_string(),
                        hint_url: None,
                        fields: vec![AuthField {
                            name: "api_key".to_string(),
                            label: "API key".to_string(),
                            secret: true,
                            required: true,
                        }],
                        creation_required: vec![],
                    }],
                    guide_url: None,
                }),
                _ => Err(KeresError::connector_not_found(format!("toolkit {slug}"))),
            }
        }
        fn create_custom_auth_config(
            &self,
            _: &str,
            toolkit: &str,
            auth_scheme: &str,
            _: &str,
        ) -> Result<AuthConfig, KeresError> {
            Ok(AuthConfig {
                id: format!("ac_custom_{toolkit}"),
                toolkit: toolkit.to_string(),
                name: "Keres key".to_string(),
                auth_scheme: auth_scheme.to_string(),
                is_composio_managed: false,
                status: "ENABLED".to_string(),
            })
        }
        fn create_account_with_key(
            &self,
            _: &str,
            _: &str,
            toolkit: &str,
            auth_config_id: &str,
            _: &str,
            fields: &[(String, String)],
        ) -> Result<ConnectedAccount, KeresError> {
            if self.reject_keys {
                // Mimics Composio's credential-validation rejection. The
                // value must never survive into the surfaced error.
                let _ = fields;
                return Err(KeresError::connector_invalid_request(
                    "ConnectedAccount_CredentialValidationRejected",
                ));
            }
            Ok(ConnectedAccount {
                id: format!("ca_key_{auth_config_id}"),
                toolkit: toolkit.to_string(),
                status: crate::integrations::composio::model::AccountStatus::Active,
                auth_config_id: Some(auth_config_id.to_string()),
                is_disabled: false,
            })
        }
        #[cfg(test)]
        fn debug_raw(
            &self,
            _: &str,
            _: &str,
            _: &str,
            _: Option<serde_json::Value>,
        ) -> Result<serde_json::Value, KeresError> {
            Err(KeresError::connector_invalid_request("unused"))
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
            Arc::new(StubClient {
                fail_managed: false,
                reject_keys: false,
                fail_detail: false,
            }),
        )
    }

    fn key_manager(fail_managed: bool, reject_keys: bool, fail_detail: bool) -> ComposioManager {
        ComposioManager::new(
            Arc::new(InMemoryCredentialStore::new()),
            Arc::new(StubClient {
                fail_managed,
                reject_keys,
                fail_detail,
            }),
        )
    }

    #[test]
    fn auto_mode_uses_managed_even_when_a_legacy_key_exists() {
        let manager = manager();
        manager.set_mode(IntegrationMode::Auto);
        assert_eq!(manager.effective_mode(), IntegrationMode::Managed);
        manager.set_api_key("sk-test-key-123").unwrap();
        assert_eq!(manager.effective_mode(), IntegrationMode::Managed);
        manager.set_mode(IntegrationMode::Byo);
        assert_eq!(manager.effective_mode(), IntegrationMode::Byo);
    }

    #[test]
    fn managed_mode_requires_sign_in_unless_the_runner_supplies_credentials() {
        let manager = manager();
        manager.set_mode(IntegrationMode::Managed);
        let error = manager.list_accounts().unwrap_err();
        assert_eq!(error.code, "AUTH_SIGN_IN_REQUIRED");

        manager.set_remote_override(Some(RemoteConfig {
            base_url: "https://backend.example".to_string(),
            token: "machine-token".to_string(),
            extra_headers: vec![("x-keres-job-id".to_string(), "cj_1".to_string())],
        }));
        assert_eq!(manager.list_accounts().unwrap().len(), 0);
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

    /// ADR-038: `execute` passes for Pro, and for Free with a saved key
    /// (grandfathered pre-existing setup); Free with no key is refused with
    /// upgrade copy. No gate installed (unit tests) behaves as before.
    #[test]
    fn execute_gate_is_trial_metered() {
        use crate::auth::manager::AuthManager;
        use crate::auth::model::Plan;
        use crate::auth::provider::MockAuthProvider;

        fn gated(plan: Plan) -> (tempfile::TempDir, ComposioManager) {
            let dir = tempfile::tempdir().unwrap();
            let auth = Arc::new(AuthManager::with_clock(
                dir.path().to_path_buf(),
                Arc::new(InMemoryCredentialStore::new()),
                Arc::new(MockAuthProvider::with_plan(plan)),
                Arc::new(|| 1_000_000u64),
            ));
            // The plan only takes effect signed in (signed-out evaluates
            // as Free, by design).
            let link = auth.begin_sign_in(None).unwrap();
            assert!(auth.poll_sign_in(&link.link_id).unwrap());
            let manager = manager();
            manager.set_auth_gate(auth);
            (dir, manager)
        }
        fn request() -> ExecuteRequest {
            ExecuteRequest {
                tool_slug: "SLACK_SEND_MESSAGE".to_string(),
                arguments: serde_json::json!({}),
                connected_account_id: None,
            }
        }

        // No gate installed: historic behavior (key required by the API
        // layer, no entitlement involved).
        assert!(manager().execute(&request()).is_err());

        // Free + saved key, no trial doc: grandfathered pre-existing setup,
        // runs unlimited.
        let (_tmp, keyed) = gated(Plan::Free);
        keyed.set_api_key("sk-test-key-123").unwrap();
        assert!(keyed.execute(&request()).is_ok());

        // Free + no key: the key lookup speaks first ("not connected"),
        // never the paywall — and it burns no trial run.
        let (_tmp, fresh) = gated(Plan::Free);
        let error = fresh.execute(&request()).unwrap_err();
        assert_eq!(error.code, "CONNECTOR_NOT_CONFIGURED");

        // Pro + no key yet: passes the gate, fails later at the key lookup.
        let (_tmp, pro) = gated(Plan::Pro);
        let error = pro.execute(&request()).unwrap_err();
        assert_ne!(error.code, "ENTITLEMENT_REQUIRED");
    }

    /// Suspension floor (ADR-041 D2g): a ban beats grandfathering — a
    /// saved key must not keep executing while suspended, and no new
    /// trial enrollment happens either.
    #[test]
    fn suspended_machine_executes_nothing_even_grandfathered() {
        use crate::auth::manager::AuthManager;
        let keyed = manager();
        keyed.set_api_key("sk-test-key-123").unwrap();
        let (_dir, auth) = AuthManager::suspended_harness_for_tests();
        let error = auth.integrations_trial_enroll().unwrap_err();
        assert_eq!(error.code, "ACCOUNT_SUSPENDED");
        keyed.set_auth_gate(Arc::new(auth));
        let error = keyed
            .execute(&ExecuteRequest {
                tool_slug: "SLACK_SEND_MESSAGE".to_string(),
                arguments: serde_json::json!({}),
                connected_account_id: None,
            })
            .unwrap_err();
        assert_eq!(error.code, "ACCOUNT_SUSPENDED");
        assert!(error.message.contains("Nope."));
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
        fn get_toolkit_auth(&self, _: &str, slug: &str) -> Result<ToolkitAuth, KeresError> {
            Err(KeresError::connector_not_found(format!("toolkit {slug}")))
        }
        fn create_custom_auth_config(
            &self,
            _: &str,
            _: &str,
            _: &str,
            _: &str,
        ) -> Result<AuthConfig, KeresError> {
            Err(KeresError::connector_invalid_request("unused"))
        }
        fn create_account_with_key(
            &self,
            _: &str,
            _: &str,
            _: &str,
            _: &str,
            _: &str,
            _: &[(String, String)],
        ) -> Result<ConnectedAccount, KeresError> {
            Err(KeresError::connector_invalid_request("unused"))
        }
        #[cfg(test)]
        fn debug_raw(
            &self,
            _: &str,
            _: &str,
            _: &str,
            _: Option<serde_json::Value>,
        ) -> Result<serde_json::Value, KeresError> {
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
        fn get_toolkit_auth(&self, _: &str, slug: &str) -> Result<ToolkitAuth, KeresError> {
            Err(KeresError::connector_not_found(format!("toolkit {slug}")))
        }
        fn create_custom_auth_config(
            &self,
            _: &str,
            _: &str,
            _: &str,
            _: &str,
        ) -> Result<AuthConfig, KeresError> {
            Err(KeresError::connector_invalid_request("unused"))
        }
        fn create_account_with_key(
            &self,
            _: &str,
            _: &str,
            _: &str,
            _: &str,
            _: &str,
            _: &[(String, String)],
        ) -> Result<ConnectedAccount, KeresError> {
            Err(KeresError::connector_invalid_request("unused"))
        }
        #[cfg(test)]
        fn debug_raw(
            &self,
            _: &str,
            _: &str,
            _: &str,
            _: Option<serde_json::Value>,
        ) -> Result<serde_json::Value, KeresError> {
            Err(KeresError::connector_invalid_request("unused"))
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

    fn key_fields() -> Vec<(String, String)> {
        vec![("api_key".to_string(), "apify-secret-token".to_string())]
    }

    #[test]
    fn toolkit_auth_names_apify_key_sign_in() {
        let manager = manager();
        manager.set_api_key("sk-test-key-123").unwrap();
        let auth = manager.toolkit_auth("apify").unwrap();
        assert!(!auth.managed_oauth);
        let methods: Vec<&AuthMethod> = auth.credential_methods().collect();
        assert_eq!(methods.len(), 1);
        assert_eq!(methods[0].mode, "API_KEY");
        assert_eq!(methods[0].fields.len(), 1);
        assert!(methods[0].fields[0].secret);
        assert!(methods[0].fields[0].required);
        // Managed services can offer both paths; the UI prefers the
        // one-click link and reserves the form for key-only services.
        let slack = manager.toolkit_auth("slack").unwrap();
        assert!(slack.managed_oauth);
        assert_eq!(slack.credential_methods().count(), 1);
        // Truly unknown services stay honest, not "available".
        let error = manager.toolkit_auth("some-new-thing").unwrap_err();
        assert_eq!(error.code, "CONNECTOR_NOT_FOUND");
    }

    #[test]
    fn key_connect_reuses_the_existing_custom_config() {
        let manager = manager();
        manager.set_api_key("sk-test-key-123").unwrap();
        // The stub lists ac_key (API_KEY, custom) for slack: no new config.
        let account = manager
            .connect_with_key("slack", "api_key", &key_fields())
            .unwrap();
        assert_eq!(account.id, "ca_key_ac_key");
        assert_eq!(account.toolkit, "slack");
        assert_eq!(
            account.status,
            crate::integrations::composio::model::AccountStatus::Active
        );
    }

    #[test]
    fn key_connect_provisions_a_custom_config_for_apify() {
        let manager = manager();
        manager.set_api_key("sk-test-key-123").unwrap();
        // Apify has no pre-existing config: one custom config is created,
        // then the account is created against it.
        let account = manager
            .connect_with_key("Apify", "API_KEY", &key_fields())
            .unwrap();
        assert_eq!(account.id, "ca_key_ac_custom_apify");
        assert_eq!(account.toolkit, "apify");
    }

    #[test]
    fn key_connect_refuses_bad_modes_and_fields() {
        let manager = manager();
        manager.set_api_key("sk-test-key-123").unwrap();
        // OAuth modes stay on the browser flow.
        let error = manager
            .connect_with_key("apify", "oauth2", &key_fields())
            .unwrap_err();
        assert!(error.message.contains("browser sign-in"));
        // Unknown field names fail loudly (never silently dropped keys).
        let error = manager
            .connect_with_key(
                "apify",
                "api_key",
                &[("api-key-typo".to_string(), "x".to_string())],
            )
            .unwrap_err();
        assert!(error.message.contains("api-key-typo"));
        // Missing required fields name the label, not the wire name.
        let error = manager
            .connect_with_key("apify", "api_key", &[])
            .unwrap_err();
        assert!(error.message.contains("API token"));
        // Empty values are incomplete pastes, not credentials.
        let error = manager
            .connect_with_key(
                "apify",
                "api_key",
                &[("api_key".to_string(), "   ".to_string())],
            )
            .unwrap_err();
        assert!(error.message.contains("incomplete"));
        // Modes the toolkit does not offer stay guidance, not a form post.
        let error = manager
            .connect_with_key("slack", "basic", &key_fields())
            .unwrap_err();
        assert!(error.message.contains("does not offer"));
    }

    #[test]
    fn key_rejection_never_echoes_the_secret() {
        let manager = key_manager(false, true, false);
        manager.set_api_key("sk-test-key-123").unwrap();
        let secret = "apify-live-secret-abc123";
        let error = manager
            .connect_with_key(
                "apify",
                "api_key",
                &[("api_key".to_string(), secret.to_string())],
            )
            .unwrap_err();
        assert_eq!(error.code, "CONNECTOR_AUTH_REQUIRED");
        assert!(error.message.contains("Apify") || error.message.contains("apify"));
        assert!(!error.message.contains(secret));
        assert!(!error.to_string().contains(secret));
    }

    #[test]
    fn managed_failure_falls_back_to_key_guidance() {
        let manager = key_manager(true, false, false);
        manager.set_api_key("sk-test-key-123").unwrap();
        // Managed provisioning fails for apify, but the toolkit offers an
        // API key: the error must route to the key form, not a dead end.
        let error = manager.connect_service("apify").unwrap_err();
        assert_eq!(error.code, "CONNECTOR_AUTH_REQUIRED");
        assert!(error.message.contains("API key"));
        // Truly unknown services keep the honest not-found error.
        let error = manager.connect_service("some-new-thing").unwrap_err();
        assert_eq!(error.code, "CONNECTOR_NOT_FOUND");
    }

    #[test]
    fn managed_failure_auto_links_unmanaged_oauth() {
        // apify_mcp (DCR, no creation requirements): managed provisioning
        // fails, but the fallback provisions a custom config and links —
        // one click, no dashboard.
        let manager = key_manager(true, false, false);
        manager.set_api_key("sk-test-key-123").unwrap();
        let (config, session) = manager.connect_service("apify_mcp").unwrap();
        assert_eq!(config.id, "ac_custom_apify_mcp");
        assert_eq!(config.auth_scheme, "DCR_OAUTH");
        assert!(session.redirect_url.starts_with("https://"));
    }

    #[test]
    fn oauth_needing_app_credentials_keeps_dashboard_guidance() {
        // OAUTH2 with required creation fields cannot be self-provisioned:
        // the error must name the dashboard action, never attempt a link.
        let manager = key_manager(true, false, false);
        manager.set_api_key("sk-test-key-123").unwrap();
        let error = manager.connect_service("needyoauth").unwrap_err();
        assert_eq!(error.code, "CONNECTOR_INVALID_REQUEST");
        assert!(error.message.contains("dashboard"));
    }

    #[test]
    fn known_service_with_failed_detail_blames_the_fetch() {
        // Google Drive resolves from the stub catalog and has no stub auth
        // config, but both provisioning and the detail fetch fail: the
        // error must blame the hiccup, never the service's existence or
        // the stale dashboard trip.
        let manager = key_manager(true, false, true);
        manager.set_api_key("sk-test-key-123").unwrap();
        let error = manager.connect_service("Google Drive").unwrap_err();
        assert_eq!(error.code, "CONNECTOR_PROVIDER_ERROR");
        assert!(error
            .message
            .contains("couldn't read how googledrive signs in"));
        assert!(!error.message.contains("dashboard"));
    }
}
