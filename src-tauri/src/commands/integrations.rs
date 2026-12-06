//! External-integration IPC commands (Stage 25).
//!
//! Every command fronts the Composio boundary; nothing here touches key
//! material. The API key travels over IPC once into the OS keyring and is
//! never returned. Reads guard as `ConnectorRead`; mutations guard as the
//! matching `ConnectorCreate/Update/Delete` so Managers+ control connections
//! while Members keep read visibility (Stage 18 matrix).

use serde::{Deserialize, Serialize};
use tauri::State;

use crate::auth::manager::TrialStatus;
use crate::enterprise::authz::Permission;
use crate::enterprise::model::ResourceKind;
use crate::errors::{KeresError, KeresErrorDto};
use crate::integrations::composio::{
    AccountStatus, AuthConfig, ConnectedAccount, ConnectorHealth, ExecuteRequest, ToolActionClass,
    ToolkitAuth,
};
use crate::state::AppState;

fn validate_api_key(key: &str) -> Result<(), KeresErrorDto> {
    // Length-check the normalized value so a paste with quotes/Bearer
    // padding is judged on the key itself, not the wrapping.
    if crate::integrations::composio::manager::ComposioManager::normalize_api_key(key).len() < 8 {
        return Err(KeresErrorDto::from(KeresError::connector_invalid_request(
            "paste the full API key from the Composio dashboard",
        )));
    }
    Ok(())
}

fn validate_id(id: &str, what: &str) -> Result<(), KeresErrorDto> {
    let id = id.trim();
    if id.is_empty() || id.len() > 160 || id.contains(char::is_whitespace) {
        return Err(KeresErrorDto::from(KeresError::connector_invalid_request(
            format!("the {what} reference is invalid"),
        )));
    }
    Ok(())
}

// --- status ------------------------------------------------------------------

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IntegrationsStatusDto {
    pub configured: bool,
    pub health: &'static str,
    pub account_count: usize,
    /// Saved-key length (diagnostic for truncated pastes). Never the key.
    pub key_len: Option<usize>,
    /// "managed" (Keres platform) or "byo" (own Composio key).
    pub mode: String,
}

fn health_str(health: ConnectorHealth) -> &'static str {
    health.as_str()
}

#[tauri::command]
pub fn integrations_status(
    state: State<'_, AppState>,
) -> Result<IntegrationsStatusDto, KeresErrorDto> {
    let enterprise = state.workspace().enterprise.clone();
    enterprise
        .guarded(
            "connector.status",
            Permission::ConnectorRead,
            None,
            None,
            || {
                let status = state.composio.status();
                Ok(IntegrationsStatusDto {
                    configured: status.configured,
                    health: health_str(status.health),
                    account_count: status.account_count,
                    key_len: status.key_len,
                    mode: status.mode,
                })
            },
        )
        .map_err(KeresErrorDto::from)
}

/// Current transport preference: "auto", "managed", or "byo" (ADR-072).
#[tauri::command]
pub fn integrations_mode(state: State<'_, AppState>) -> Result<String, KeresErrorDto> {
    Ok(match state.composio.configured_mode() {
        crate::config::IntegrationMode::Auto => "auto",
        crate::config::IntegrationMode::Managed => "managed",
        crate::config::IntegrationMode::Byo => "byo",
    }
    .to_string())
}

/// Switch integration transport. `auto` keeps a saved BYO key (legacy) and
/// otherwise uses Keres-managed integrations.
#[tauri::command]
pub fn integrations_set_mode(
    state: State<'_, AppState>,
    mode: String,
) -> Result<(), KeresErrorDto> {
    let parsed = match mode.trim().to_ascii_lowercase().as_str() {
        "auto" => crate::config::IntegrationMode::Auto,
        "managed" => crate::config::IntegrationMode::Managed,
        "byo" => crate::config::IntegrationMode::Byo,
        _ => {
            return Err(KeresErrorDto::from(KeresError::connector_invalid_request(
                "choose auto, managed, or byo",
            )))
        }
    };
    {
        let workspace = state.workspace();
        let mut config = workspace
            .config
            .write()
            .map_err(|_| KeresErrorDto::from(KeresError::internal("config lock poisoned")))?;
        config.integrations.mode = parsed;
        workspace
            .config_manager
            .save(&config)
            .map_err(|error| error.to_dto())?;
    }
    state.composio.set_mode(parsed);
    log::info!("integration transport mode updated ({mode})");
    Ok(())
}

// --- API key -------------------------------------------------------------------

#[tauri::command]
pub fn integrations_set_key(
    state: State<'_, AppState>,
    api_key: String,
) -> Result<(), KeresErrorDto> {
    validate_api_key(&api_key)?;
    let enterprise = state.workspace().enterprise.clone();
    let auth = state.auth.clone();
    enterprise
        .guarded(
            "connector.key_set",
            Permission::ConnectorUpdate,
            None,
            None,
            || {
                // ADR-039 taste-then-pay: saving a key enrolls the free
                // trial (connects are free); runs are metered at execute.
                auth.integrations_trial_enroll()?;
                state.composio.set_api_key(&api_key)?;
                let _ = enterprise.register_resource(ResourceKind::Connector, "composio");
                Ok(())
            },
        )
        .map_err(KeresErrorDto::from)
}

#[tauri::command]
pub fn integrations_clear_key(state: State<'_, AppState>) -> Result<(), KeresErrorDto> {
    let enterprise = state.workspace().enterprise.clone();
    enterprise
        .guarded(
            "connector.key_clear",
            Permission::ConnectorDelete,
            None,
            None,
            || {
                state.composio.clear_api_key()?;
                let _ = enterprise.remove_resource(ResourceKind::Connector, "composio");
                Ok(())
            },
        )
        .map_err(KeresErrorDto::from)
}

#[tauri::command]
pub fn integrations_test(state: State<'_, AppState>) -> Result<usize, KeresErrorDto> {
    let enterprise = state.workspace().enterprise.clone();
    enterprise
        .guarded(
            "connector.test",
            Permission::ConnectorRead,
            None,
            None,
            || state.composio.test_connection(),
        )
        .map_err(KeresErrorDto::from)
}

// --- catalog ---------------------------------------------------------------------

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolkitDto {
    pub slug: String,
    pub name: String,
}

#[tauri::command]
pub fn integrations_toolkits(state: State<'_, AppState>) -> Result<Vec<ToolkitDto>, KeresErrorDto> {
    let enterprise = state.workspace().enterprise.clone();
    enterprise
        .guarded(
            "connector.toolkits",
            Permission::ConnectorRead,
            None,
            None,
            || {
                Ok(state
                    .composio
                    .list_toolkits()?
                    .into_iter()
                    .map(|toolkit| ToolkitDto {
                        slug: toolkit.slug,
                        name: toolkit.name,
                    })
                    .collect())
            },
        )
        .map_err(KeresErrorDto::from)
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolDto {
    pub slug: String,
    pub toolkit: String,
    pub name: String,
    pub description: String,
    pub action_class: &'static str,
}

fn action_class_str(class: ToolActionClass) -> &'static str {
    match class {
        ToolActionClass::Read => "read",
        ToolActionClass::Write => "write",
        ToolActionClass::Destructive => "destructive",
    }
}

#[tauri::command]
pub fn integrations_tools(
    state: State<'_, AppState>,
    toolkit: Option<String>,
    limit: Option<usize>,
) -> Result<Vec<ToolDto>, KeresErrorDto> {
    if let Some(toolkit) = toolkit.as_deref() {
        if toolkit.len() > 80 {
            return Err(KeresErrorDto::from(KeresError::connector_invalid_request(
                "the toolkit reference is invalid",
            )));
        }
    }
    let enterprise = state.workspace().enterprise.clone();
    enterprise
        .guarded(
            "connector.tools",
            Permission::ConnectorRead,
            None,
            None,
            || {
                Ok(state
                    .composio
                    .list_tools(toolkit.as_deref(), limit.unwrap_or(100).clamp(1, 200))?
                    .into_iter()
                    .map(|tool| ToolDto {
                        slug: tool.slug,
                        toolkit: tool.toolkit,
                        name: tool.name,
                        description: truncate(tool.description, 280),
                        action_class: action_class_str(tool.action_class),
                    })
                    .collect())
            },
        )
        .map_err(KeresErrorDto::from)
}

// --- connected accounts --------------------------------------------------------------

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConnectedAccountDto {
    pub id: String,
    pub toolkit: String,
    pub status: &'static str,
    pub disabled: bool,
}

fn to_dto(account: ConnectedAccount) -> ConnectedAccountDto {
    ConnectedAccountDto {
        id: account.id,
        toolkit: account.toolkit,
        status: account_status_str(account.status),
        disabled: account.is_disabled,
    }
}

fn account_status_str(status: AccountStatus) -> &'static str {
    status.as_str()
}

#[tauri::command]
pub fn integrations_accounts(
    state: State<'_, AppState>,
) -> Result<Vec<ConnectedAccountDto>, KeresErrorDto> {
    let enterprise = state.workspace().enterprise.clone();
    enterprise
        .guarded(
            "connector.accounts",
            Permission::ConnectorRead,
            None,
            None,
            || {
                Ok(state
                    .composio
                    .list_accounts()?
                    .into_iter()
                    .map(to_dto)
                    .collect())
            },
        )
        .map_err(KeresErrorDto::from)
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AuthConfigDto {
    pub id: String,
    pub toolkit: String,
    pub name: String,
    pub auth_scheme: String,
    pub managed: bool,
    pub enabled: bool,
}

fn to_auth_config_dto(config: AuthConfig) -> AuthConfigDto {
    let enabled = config.is_enabled();
    AuthConfigDto {
        id: config.id,
        toolkit: config.toolkit,
        name: config.name,
        auth_scheme: config.auth_scheme,
        managed: config.is_composio_managed,
        enabled,
    }
}

/// Sign-in methods for a service (OAuth-first). Powers the one-click
/// service picker so users never paste dashboard ids.
#[tauri::command]
pub fn integrations_auth_configs(
    state: State<'_, AppState>,
    toolkit: Option<String>,
) -> Result<Vec<AuthConfigDto>, KeresErrorDto> {
    if let Some(toolkit) = toolkit.as_deref() {
        if toolkit.len() > 80 {
            return Err(KeresErrorDto::from(KeresError::connector_invalid_request(
                "the service reference is invalid",
            )));
        }
    }
    let enterprise = state.workspace().enterprise.clone();
    enterprise
        .guarded(
            "connector.auth_configs",
            Permission::ConnectorRead,
            None,
            None,
            || {
                Ok(state
                    .composio
                    .list_auth_configs(toolkit.as_deref())?
                    .into_iter()
                    .map(to_auth_config_dto)
                    .collect())
            },
        )
        .map_err(KeresErrorDto::from)
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LinkSessionDto {
    pub id: String,
    pub redirect_url: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ServiceLinkDto {
    /// Poll key: the connected account id (transitions to ACTIVE on auth).
    pub account_id: String,
    pub redirect_url: String,
    pub toolkit: String,
    pub auth_config_name: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AuthFieldDto {
    pub name: String,
    pub label: String,
    pub secret: bool,
    pub required: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AuthMethodDto {
    pub mode: String,
    pub name: String,
    pub hint_url: Option<String>,
    pub fields: Vec<AuthFieldDto>,
}

/// How a service signs in: managed browser sign-in, pasted-credential
/// methods with the provider's own field names, or both. Lets the UI show
/// a key form for API-key services (Apify and friends) instead of failing
/// on the OAuth-only path. Field labels are display-only; values never
/// come back through this command.
#[tauri::command]
pub fn integrations_toolkit_auth(
    state: State<'_, AppState>,
    toolkit: String,
) -> Result<ToolkitAuthDto, KeresErrorDto> {
    if toolkit.trim().is_empty() || toolkit.len() > 160 {
        return Err(KeresErrorDto::from(KeresError::connector_invalid_request(
            "choose a service from the list, then press Connect",
        )));
    }
    let enterprise = state.workspace().enterprise.clone();
    enterprise
        .guarded(
            "connector.toolkit_auth",
            Permission::ConnectorRead,
            None,
            None,
            || Ok(to_toolkit_auth_dto(state.composio.toolkit_auth(&toolkit)?)),
        )
        .map_err(KeresErrorDto::from)
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolkitAuthDto {
    pub slug: String,
    pub name: String,
    pub managed_oauth: bool,
    pub methods: Vec<AuthMethodDto>,
    pub guide_url: Option<String>,
}

fn to_toolkit_auth_dto(auth: ToolkitAuth) -> ToolkitAuthDto {
    ToolkitAuthDto {
        slug: auth.slug,
        name: auth.name,
        managed_oauth: auth.managed_oauth,
        methods: auth
            .methods
            .into_iter()
            .map(|method| AuthMethodDto {
                mode: method.mode,
                name: method.name,
                hint_url: method.hint_url,
                fields: method
                    .fields
                    .into_iter()
                    .map(|field| AuthFieldDto {
                        name: field.name,
                        label: field.label,
                        secret: field.secret,
                        required: field.required,
                    })
                    .collect(),
            })
            .collect(),
        guide_url: auth.guide_url,
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CredentialFieldDto {
    pub name: String,
    pub value: String,
}

/// Connects a credential-scheme service (API key, bearer, Basic) with
/// pasted provider credentials. The values travel over IPC once, are POSTed
/// straight to Composio (stored on the connected account there), and are
/// never persisted, logged, or returned. Returns the created account —
/// identifiers only, never the credential.
#[tauri::command]
pub fn integrations_connect_with_key(
    state: State<'_, AppState>,
    toolkit: String,
    mode: String,
    fields: Vec<CredentialFieldDto>,
) -> Result<ConnectedAccountDto, KeresErrorDto> {
    if toolkit.trim().is_empty() || toolkit.len() > 160 {
        return Err(KeresErrorDto::from(KeresError::connector_invalid_request(
            "choose a service from the list, then press Connect",
        )));
    }
    // Structural IPC bounds only; the manager revalidates names, values,
    // and the mode against Composio's live toolkit detail.
    if mode.trim().is_empty()
        || mode.len() > 32
        || !mode.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
    {
        return Err(KeresErrorDto::from(KeresError::connector_invalid_request(
            "the sign-in method is invalid",
        )));
    }
    if fields.len() > 10 {
        return Err(KeresErrorDto::from(KeresError::connector_invalid_request(
            "too many credential fields",
        )));
    }
    let owned: Vec<(String, String)> = fields
        .into_iter()
        .map(|field| (field.name, field.value))
        .collect();
    let enterprise = state.workspace().enterprise.clone();
    let auth = state.auth.clone();
    enterprise
        .guarded(
            "connector.connect_with_key",
            Permission::ConnectorCreate,
            None,
            None,
            || {
                // ADR-039 taste-then-pay: new connected accounts enroll the
                // free trial (connects are free); runs are metered at execute.
                auth.integrations_trial_enroll()?;
                Ok(to_dto(
                    state.composio.connect_with_key(&toolkit, &mode, &owned)?,
                ))
            },
        )
        .map_err(KeresErrorDto::from)
}

/// One-click OAuth connect for a service: resolves the default sign-in
/// method (Composio-managed OAuth preferred) and starts the hosted flow.
/// Open `redirectUrl`, then poll `integrations_accounts` for the ACTIVE
/// account.
#[tauri::command]
pub fn integrations_connect_service(
    state: State<'_, AppState>,
    toolkit: String,
) -> Result<ServiceLinkDto, KeresErrorDto> {
    // Length-bound only: the manager resolves display names, slugs, and
    // spaced variants against the live catalog (a whitespace-rejecting id
    // check here was the "service reference is invalid" bug for names like
    // "Google Drive").
    if toolkit.trim().is_empty() || toolkit.len() > 160 {
        return Err(KeresErrorDto::from(KeresError::connector_invalid_request(
            "choose a service from the list, then press Connect",
        )));
    }
    let enterprise = state.workspace().enterprise.clone();
    let auth = state.auth.clone();
    enterprise
        .guarded(
            "connector.connect_service",
            Permission::ConnectorCreate,
            None,
            None,
            || {
                // ADR-039 taste-then-pay: starting a new OAuth flow enrolls
                // the free trial (connects are free); runs are metered.
                auth.integrations_trial_enroll()?;
                let (config, session) = state.composio.connect_service(&toolkit)?;
                Ok(ServiceLinkDto {
                    account_id: session.id,
                    redirect_url: session.redirect_url,
                    // Canonical slug from the resolved auth config, not the
                    // raw typed input ("Google Drive" → "googledrive").
                    toolkit: config.toolkit.clone(),
                    auth_config_name: config.name,
                })
            },
        )
        .map_err(KeresErrorDto::from)
}

/// Starts a hosted Connect Link flow. The frontend opens `redirect_url` in a
/// browser; the account appears under `integrations_accounts` once the user
/// authorizes at the provider (poll from the UI).
#[tauri::command]
pub fn integrations_connect(
    state: State<'_, AppState>,
    auth_config_id: String,
) -> Result<LinkSessionDto, KeresErrorDto> {
    validate_id(&auth_config_id, "integration")?;
    let enterprise = state.workspace().enterprise.clone();
    let auth = state.auth.clone();
    enterprise
        .guarded(
            "connector.connect",
            Permission::ConnectorCreate,
            None,
            None,
            || {
                // ADR-039 taste-then-pay: starting a hosted link flow
                // enrolls the free trial (connects are free); runs metered.
                auth.integrations_trial_enroll()?;
                let session = state.composio.create_link(auth_config_id.trim())?;
                Ok(LinkSessionDto {
                    id: session.id,
                    redirect_url: session.redirect_url,
                })
            },
        )
        .map_err(KeresErrorDto::from)
}

#[tauri::command]
pub fn integrations_disconnect(
    state: State<'_, AppState>,
    account_id: String,
) -> Result<(), KeresErrorDto> {
    validate_id(&account_id, "connected account")?;
    let enterprise = state.workspace().enterprise.clone();
    enterprise
        .guarded(
            "connector.disconnect",
            Permission::ConnectorDelete,
            None,
            None,
            || state.composio.disconnect(account_id.trim()),
        )
        .map_err(KeresErrorDto::from)
}

#[tauri::command]
pub fn integrations_set_account_enabled(
    state: State<'_, AppState>,
    account_id: String,
    enabled: bool,
) -> Result<(), KeresErrorDto> {
    validate_id(&account_id, "connected account")?;
    let enterprise = state.workspace().enterprise.clone();
    enterprise
        .guarded(
            "connector.account_status",
            Permission::ConnectorUpdate,
            None,
            None,
            || {
                state
                    .composio
                    .set_account_enabled(account_id.trim(), enabled)
            },
        )
        .map_err(KeresErrorDto::from)
}

// --- manual execution (UI test action) ------------------------------------------------

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExecuteToolRequest {
    pub tool_slug: String,
    #[serde(default = "empty_object")]
    pub arguments: serde_json::Value,
    #[serde(default)]
    pub connected_account_id: Option<String>,
}

fn empty_object() -> serde_json::Value {
    serde_json::Value::Object(Default::default())
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExecuteToolResultDto {
    pub successful: bool,
    /// Bounded preview of the provider payload (never the full dump).
    pub preview: String,
    pub error: Option<String>,
}

#[tauri::command]
pub fn integrations_execute_tool(
    state: State<'_, AppState>,
    request: ExecuteToolRequest,
) -> Result<ExecuteToolResultDto, KeresErrorDto> {
    let inner = ExecuteRequest {
        tool_slug: request.tool_slug,
        arguments: request.arguments,
        connected_account_id: request.connected_account_id,
    };
    inner.validate().map_err(KeresErrorDto::from)?;
    let enterprise = state.workspace().enterprise.clone();
    enterprise
        .guarded(
            "connector.execute",
            Permission::ConnectorUpdate,
            None,
            None,
            || {
                // Entitlement is enforced inside ComposioManager::execute
                // (ADR-038: Pro or grandfathered by a saved key), the single
                // seam every execute path — IPC, recorder, CLI — funnels
                // through.
                let result = state.composio.execute(&inner)?;
                if result.successful {
                    Ok(ExecuteToolResultDto {
                        successful: true,
                        preview: crate::integrations::composio::ComposioManager::preview_result(
                            &result,
                        ),
                        error: None,
                    })
                } else {
                    Ok(ExecuteToolResultDto {
                        successful: false,
                        preview: String::new(),
                        error: result.error.or(result.error_code),
                    })
                }
            },
        )
        .map_err(KeresErrorDto::from)
}

fn truncate(text: String, limit: usize) -> String {
    let mut out: String = text.chars().take(limit).collect();
    if text.chars().count() > limit {
        out.push('…');
    }
    out
}

/// Free-trial meter for the Settings UI (ADR-039). Local reads only — no
/// network probe, no key material. Pro → unlimited; trial doc → metered
/// runs; key without doc → grandfathered unlimited; neither → unenrolled
/// (the meter appears on first connect).
#[tauri::command]
pub fn integrations_trial(state: State<'_, AppState>) -> Result<TrialStatus, KeresErrorDto> {
    // A legacy BYO key must not make managed mode look grandfathered; only an
    // explicit BYO transport uses the key-shaped meter.
    let byo_key = state.composio.effective_mode() == crate::config::IntegrationMode::Byo
        && state.composio.has_api_key();
    Ok(state.auth.integrations_trial_status(byo_key))
}
