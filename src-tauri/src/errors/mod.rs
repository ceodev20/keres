use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ErrorCategory {
    Configuration,
    Storage,
    Runtime,
    Process,
    Profile,
    Engine,
    Fingerprint,
    Network,
    Session,
    Automation,
    Mcp,
    Gateway,
    Agent,
    Task,
    Enterprise,
    Cloud,
    Lab,
    Updates,
    Ipc,
    Platform,
    Security,
    Internal,
}

impl std::fmt::Display for ErrorCategory {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let name = match self {
            ErrorCategory::Configuration => "CONFIGURATION",
            ErrorCategory::Storage => "STORAGE",
            ErrorCategory::Runtime => "RUNTIME",
            ErrorCategory::Process => "PROCESS",
            ErrorCategory::Profile => "PROFILE",
            ErrorCategory::Engine => "ENGINE",
            ErrorCategory::Fingerprint => "FINGERPRINT",
            ErrorCategory::Network => "NETWORK",
            ErrorCategory::Session => "SESSION",
            ErrorCategory::Automation => "AUTOMATION",
            ErrorCategory::Mcp => "MCP",
            ErrorCategory::Gateway => "GATEWAY",
            ErrorCategory::Agent => "AGENT",
            ErrorCategory::Task => "TASK",
            ErrorCategory::Enterprise => "ENTERPRISE",
            ErrorCategory::Cloud => "CLOUD",
            ErrorCategory::Lab => "LAB",
            ErrorCategory::Updates => "UPDATES",
            ErrorCategory::Ipc => "IPC",
            ErrorCategory::Platform => "PLATFORM",
            ErrorCategory::Security => "SECURITY",
            ErrorCategory::Internal => "INTERNAL",
        };
        write!(f, "{name}")
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Recoverability {
    Recoverable,
    Fatal,
}

#[derive(Debug, Clone)]
pub struct KeresError {
    pub code: &'static str,
    pub category: ErrorCategory,
    pub message: String,
    pub context: Option<String>,
    pub recoverability: Recoverability,
}

impl KeresError {
    pub fn new(code: &'static str, category: ErrorCategory, message: impl Into<String>) -> Self {
        Self {
            code,
            category,
            message: message.into(),
            context: None,
            recoverability: Recoverability::Recoverable,
        }
    }

    // The following constructors are part of the Keres error taxonomy defined
    // in ERROR_HANDLING.md. They are exercised starting from Stage 2 but are
    // established here so the error model is stable from the foundation.
    #[allow(dead_code)]
    pub fn fatal(mut self) -> Self {
        self.recoverability = Recoverability::Fatal;
        self
    }

    pub fn with_context(mut self, context: impl Into<String>) -> Self {
        self.context = Some(context.into());
        self
    }

    pub fn configuration(message: impl Into<String>) -> Self {
        Self::new(
            "INVALID_CONFIGURATION",
            ErrorCategory::Configuration,
            message,
        )
    }

    pub fn storage(message: impl Into<String>) -> Self {
        Self::new("STORAGE_ERROR", ErrorCategory::Storage, message)
    }

    pub fn io(context: impl Into<String>, source: impl std::fmt::Display) -> Self {
        Self::storage(source.to_string()).with_context(context)
    }

    pub fn invalid_argument(message: impl Into<String>) -> Self {
        Self::new("IPC_INVALID_ARGUMENT", ErrorCategory::Ipc, message)
    }

    #[allow(dead_code)]
    pub fn platform(message: impl Into<String>) -> Self {
        Self::new("PLATFORM_UNSUPPORTED", ErrorCategory::Platform, message)
    }

    #[allow(dead_code)]
    pub fn security(message: impl Into<String>) -> Self {
        Self::new("PERMISSION_DENIED", ErrorCategory::Security, message)
    }

    pub fn internal(message: impl Into<String>) -> Self {
        Self::new("INTERNAL_ERROR", ErrorCategory::Internal, message)
    }

    /// An MCP tool argument failed schema or semantic validation. Never
    /// includes the raw argument payload (it may contain page content).
    /// Forward contract: handlers currently surface argument problems as
    /// JSON-RPC invalid-params; this code is reserved for typed surfaces.
    #[allow(dead_code)]
    pub fn mcp_invalid_argument(message: impl Into<String>) -> Self {
        Self::new("MCP_INVALID_ARGUMENT", ErrorCategory::Mcp, message)
    }

    /// The MCP connection is not authorized to invoke the requested tool.
    pub fn mcp_permission_denied(tool: impl std::fmt::Display) -> Self {
        Self::new(
            "MCP_PERMISSION_DENIED",
            ErrorCategory::Mcp,
            format!("tool {tool} requires an access level not granted to this connection"),
        )
    }

    /// The requested MCP tool does not exist.
    #[allow(dead_code)]
    pub fn mcp_tool_not_found(tool: impl std::fmt::Display) -> Self {
        Self::new(
            "MCP_TOOL_NOT_FOUND",
            ErrorCategory::Mcp,
            format!("unknown tool: {tool}"),
        )
    }

    /// Transport-level MCP failure (listener, framing, discovery).
    #[allow(dead_code)]
    pub fn mcp_transport(message: impl Into<String>) -> Self {
        Self::new("MCP_TRANSPORT_ERROR", ErrorCategory::Mcp, message)
    }

    /// Reserved for the Human-in-the-Loop architecture (Stage 23). Returned
    /// when a policy classifies an action as requiring human approval; the
    /// approval flow itself does not exist yet.
    #[allow(dead_code)]
    pub fn mcp_approval_required(action: impl Into<String>) -> Self {
        Self::new(
            "APPROVAL_REQUIRED",
            ErrorCategory::Mcp,
            format!("{} requires explicit user approval", action.into()),
        )
    }

    /// Gateway (Stage 12): a connection attempted an operation above its
    /// authorized tier or on a session it may not touch. The Automation
    /// Manager's own permission pipeline stays authoritative underneath; this
    /// is the surface-level defense-in-depth check.
    pub fn gateway_permission_denied(reason: impl std::fmt::Display) -> Self {
        Self::new(
            "GATEWAY_PERMISSION_DENIED",
            ErrorCategory::Gateway,
            format!("gateway permission denied: {reason}"),
        )
    }

    pub fn gateway_invalid_request(message: impl Into<String>) -> Self {
        Self::new("GATEWAY_INVALID_REQUEST", ErrorCategory::Gateway, message)
    }

    pub fn gateway_server_busy(limit: usize) -> Self {
        Self::new(
            "GATEWAY_SERVER_BUSY",
            ErrorCategory::Gateway,
            format!("too many concurrent operations; the limit is {limit}"),
        )
    }

    pub fn gateway_transport(message: impl Into<String>) -> Self {
        Self::new("GATEWAY_TRANSPORT_ERROR", ErrorCategory::Gateway, message)
    }

    /// Agent layer (Stage 19). An agent id was referenced but does not exist.
    pub fn agent_not_found(id: impl std::fmt::Display) -> Self {
        Self::new(
            "AGENT_NOT_FOUND",
            ErrorCategory::Agent,
            format!("agent {id} does not exist"),
        )
    }

    /// An agent definition failed validation or storage rejected its schema.
    #[allow(dead_code)]
    pub fn agent_invalid(message: impl Into<String>) -> Self {
        Self::new("AGENT_INVALID", ErrorCategory::Agent, message)
    }

    /// The agent already has a running execution; one at a time per agent.
    pub fn agent_already_running(id: impl std::fmt::Display) -> Self {
        Self::new(
            "AGENT_ALREADY_RUNNING",
            ErrorCategory::Agent,
            format!("agent {id} is already running"),
        )
    }

    /// The bound profile is locked by another session/runtime. Never adopted
    /// silently — profile concurrency rules stay authoritative.
    pub fn profile_busy(profile_id: impl std::fmt::Display) -> Self {
        Self::new(
            "PROFILE_BUSY",
            ErrorCategory::Agent,
            format!("the profile {profile_id} is already in use"),
        )
    }

    /// An execution id was referenced but does not exist.
    pub fn execution_not_found(id: impl std::fmt::Display) -> Self {
        Self::new(
            "EXECUTION_NOT_FOUND",
            ErrorCategory::Agent,
            format!("execution {id} does not exist"),
        )
    }

    /// A runtime-enforced execution limit was reached (steps, tool calls,
    /// wall clock). Limits are hard boundaries, never model-negotiable.
    /// The Stage 19 runtime reports limit hits as a structured execution
    /// status; this typed constructor is reserved for command surfaces.
    #[allow(dead_code)]
    pub fn execution_limit_reached(limit: impl std::fmt::Display) -> Self {
        Self::new(
            "EXECUTION_LIMIT_REACHED",
            ErrorCategory::Agent,
            format!("execution stopped: {limit} limit reached"),
        )
    }

    /// No credentials are stored for the referenced AI provider.
    pub fn provider_not_configured(provider: impl std::fmt::Display) -> Self {
        Self::new(
            "PROVIDER_NOT_CONFIGURED",
            ErrorCategory::Agent,
            format!("the AI provider {provider} has no API key configured"),
        )
    }

    /// Provider authentication failed (invalid/revoked key). The key material
    /// itself never appears in the message.
    pub fn provider_auth_failed(provider: impl std::fmt::Display) -> Self {
        Self::new(
            "PROVIDER_AUTH_FAILED",
            ErrorCategory::Agent,
            format!("the AI provider {provider} rejected the configured API key"),
        )
    }

    /// The provider is rate limiting Keres. Distinct from generic failure so
    /// the runtime can classify it honestly instead of retry-spamming.
    #[allow(dead_code)]
    pub fn provider_rate_limited(provider: impl std::fmt::Display) -> Self {
        Self::new(
            "PROVIDER_RATE_LIMITED",
            ErrorCategory::Agent,
            format!("the AI provider {provider} is rate limiting requests"),
        )
    }

    /// The selected model cannot fulfill a required capability (e.g. tool
    /// calling). Never silently downgraded (AI_PROVIDER_ARCHITECTURE §100).
    pub fn model_capability_unsupported(model: impl std::fmt::Display, capability: &str) -> Self {
        Self::new(
            "MODEL_CAPABILITY_UNSUPPORTED",
            ErrorCategory::Agent,
            format!("model {model} does not support {capability}"),
        )
    }

    // --- Stage 22: permissions & human-in-the-loop (ADR-022) -----------------

    /// The permission engine refused an action by policy (explicit rule,
    /// domain rules, or a policy that turned to DENY while an approval was
    /// pending). Distinct from tier denials so audits can tell them apart.
    pub fn agent_policy_denied(
        tool: impl std::fmt::Display,
        reason: impl std::fmt::Display,
    ) -> Self {
        Self::new(
            "AGENT_POLICY_DENIED",
            ErrorCategory::Agent,
            format!("'{tool}' was blocked by this agent's permission policy: {reason}"),
        )
    }

    /// The human denied an approval request.
    pub fn agent_approval_denied(tool: impl std::fmt::Display) -> Self {
        Self::new(
            "AGENT_APPROVAL_DENIED",
            ErrorCategory::Agent,
            format!("'{tool}' was not approved by the user"),
        )
    }

    /// A compiled replay reached a step whose recorded value the model
    /// invented and which cannot be regenerated deterministically (ADR-037
    /// D3). Recoverable by continuing the run with AI; the recorded value
    /// is named so the handoff can re-derive it.
    pub fn replay_intelligence_required(
        tool: impl std::fmt::Display,
        detail: impl std::fmt::Display,
    ) -> Self {
        Self::new(
            "REPLAY_INTELLIGENCE_REQUIRED",
            ErrorCategory::Agent,
            format!("replay of '{tool}' needs AI judgment; continue this run with AI instead ({detail})"),
        )
    }

    /// An approval request expired before a decision arrived.
    pub fn agent_approval_expired(tool: impl std::fmt::Display) -> Self {
        Self::new(
            "AGENT_APPROVAL_EXPIRED",
            ErrorCategory::Agent,
            format!("approval for '{tool}' expired before a decision; ask again if still required"),
        )
    }

    /// An approval request was cancelled (stop/emergency stop/shutdown).
    pub fn agent_approval_cancelled(tool: impl std::fmt::Display) -> Self {
        Self::new(
            "AGENT_APPROVAL_CANCELLED",
            ErrorCategory::Agent,
            format!("the approval for '{tool}' was cancelled because the execution stopped"),
        )
    }

    /// An approval id was referenced but is not pending (unknown or already
    /// resolved — first decision wins, replays are structured errors).
    pub fn approval_not_found(id: impl std::fmt::Display) -> Self {
        Self::new(
            "APPROVAL_NOT_FOUND",
            crate::errors::ErrorCategory::Agent,
            format!("approval {id} is not pending"),
        )
    }

    // --- Stage 23: task system ------------------------------------------------

    /// A task id was referenced but does not exist.
    pub fn task_not_found(id: impl std::fmt::Display) -> Self {
        Self::new(
            "TASK_NOT_FOUND",
            ErrorCategory::Task,
            format!("task {id} does not exist"),
        )
    }

    /// A task definition failed validation or storage rejected its schema.
    pub fn task_invalid(message: impl Into<String>) -> Self {
        Self::new("TASK_INVALID", ErrorCategory::Task, message)
    }

    /// A lifecycle transition was refused (e.g. queueing a running task).
    pub fn task_state_invalid(from: impl std::fmt::Display, to: impl std::fmt::Display) -> Self {
        Self::new(
            "TASK_STATE_INVALID",
            ErrorCategory::Task,
            format!("a task cannot move from {from} to {to}"),
        )
    }

    /// The task already has a queued or running attempt.
    pub fn task_already_queued(id: impl std::fmt::Display) -> Self {
        Self::new(
            "TASK_ALREADY_QUEUED",
            ErrorCategory::Task,
            format!("task {id} is already queued or running"),
        )
    }

    /// Pre-activation validation failed. The message lists the human-readable
    /// issues (TASK_ARCHITECTURE §138); it never contains page content.
    pub fn task_validation_failed(issues: &[String]) -> Self {
        Self::new(
            "TASK_VALIDATION_FAILED",
            ErrorCategory::Task,
            format!("this task is not ready yet: {}", issues.join("; ")),
        )
    }

    /// Global task-attempt concurrency cap reached.
    #[allow(dead_code)]
    pub fn task_concurrency_limit(limit: usize) -> Self {
        Self::new(
            "TASK_CONCURRENCY_LIMIT",
            ErrorCategory::Task,
            format!("too many tasks are running; the limit is {limit}"),
        )
    }

    /// An attempt id was referenced but does not exist.
    pub fn task_attempt_not_found(id: impl std::fmt::Display) -> Self {
        Self::new(
            "TASK_ATTEMPT_NOT_FOUND",
            ErrorCategory::Task,
            format!("task attempt {id} does not exist"),
        )
    }

    /// Persisted task data could not be parsed (wrong schema/corruption).
    /// Never silently rewritten.
    #[allow(dead_code)]
    pub fn task_data_corrupted(context: impl std::fmt::Display) -> Self {
        Self::new(
            "TASK_DATA_CORRUPTED",
            ErrorCategory::Task,
            "task data could not be read",
        )
        .with_context(context.to_string())
    }

    /// A task was written by a newer Keres build than this runner supports.
    pub fn task_schema_unsupported(found: u32, supported: u32) -> Self {
        Self::new(
            "TASK_SCHEMA_UNSUPPORTED",
            ErrorCategory::Task,
            format!("this task uses schema {found}, but this build supports up to {supported}"),
        )
    }

    /// Schedules arrive with the Stage 24 scheduler; a supplied schedule
    /// reference is refused rather than silently ignored.
    #[allow(dead_code)]
    pub fn task_schedule_unsupported() -> Self {
        Self::new(
            "TASK_SCHEDULE_UNSUPPORTED",
            ErrorCategory::Task,
            "scheduled tasks are not available yet; run the task manually for now",
        )
    }

    /// A schedule definition failed validation. The message is human-readable
    /// (what is wrong + what to do next); it never contains page content.
    pub fn schedule_invalid(message: impl Into<String>) -> Self {
        Self::new("SCHEDULE_INVALID", ErrorCategory::Task, message)
    }

    /// A schedule control was refused for the task's current state (e.g.
    /// pausing a task with no schedule).
    pub fn schedule_state_invalid(detail: impl Into<String>) -> Self {
        Self::new("SCHEDULE_STATE_INVALID", ErrorCategory::Task, detail)
    }

    /// The referenced agent cannot start a new run right now.
    #[allow(dead_code)]
    pub fn task_agent_unavailable(reason: impl std::fmt::Display) -> Self {
        Self::new(
            "TASK_AGENT_UNAVAILABLE",
            ErrorCategory::Task,
            format!("the agent for this task cannot start: {reason}"),
        )
    }

    /// Every retry attempt was made and the task still failed.
    #[allow(dead_code)]
    pub fn task_retry_exhausted(attempts: u32) -> Self {
        Self::new(
            "TASK_RETRY_EXHAUSTED",
            ErrorCategory::Task,
            format!("the task failed after {attempts} attempt(s)"),
        )
    }

    /// Enterprise layer (Stage 18). Authorization failed closed: the actor is
    /// not a member of the owning organization, lacks workspace access, or the
    /// authorization context could not be resolved. Never fails open.
    pub fn enterprise_permission_denied(reason: impl std::fmt::Display) -> Self {
        Self::new(
            "PERMISSION_DENIED",
            ErrorCategory::Enterprise,
            format!("permission denied: {reason}"),
        )
    }

    /// An organization policy forbids the requested operation.
    pub fn policy_violation(message: impl Into<String>) -> Self {
        Self::new("POLICY_VIOLATION", ErrorCategory::Enterprise, message)
    }

    /// A user attempted to change a configuration field pinned by an
    /// organization policy (managed settings).
    pub fn settings_pinned(field: impl std::fmt::Display) -> Self {
        Self::new(
            "SETTINGS_PINNED",
            ErrorCategory::Enterprise,
            format!("the setting {field} is managed by your organization's policy"),
        )
    }

    /// An enterprise record was referenced but does not exist.
    pub fn enterprise_not_found(kind: impl std::fmt::Display, id: impl std::fmt::Display) -> Self {
        let code: &'static str = match kind.to_string().as_str() {
            "organization" => "ORGANIZATION_NOT_FOUND",
            "workspace" => "WORKSPACE_NOT_FOUND",
            "user" => "USER_NOT_FOUND",
            _ => "RESOURCE_NOT_FOUND",
        };
        Self::new(
            code,
            ErrorCategory::Enterprise,
            format!("{kind} {id} does not exist"),
        )
    }

    /// Enterprise data on disk is unreadable or uses an unsupported schema.
    /// Never silently rewritten (profile-data convention).
    #[allow(dead_code)]
    pub fn enterprise_data_corrupted(message: impl Into<String>) -> Self {
        Self::new(
            "ENTERPRISE_DATA_CORRUPTED",
            ErrorCategory::Enterprise,
            message,
        )
    }

    /// Writing an audit event failed. The triggering operation still reports
    /// its own result; audit failure is surfaced and never swallowed.
    #[allow(dead_code)]
    pub fn audit_write_failed(message: impl Into<String>) -> Self {
        Self::new("AUDIT_WRITE_FAILED", ErrorCategory::Enterprise, message)
    }

    // --- Stage 25: external connectors (Composio integration boundary) -----
    // Connector errors use normalized Keres codes (CONNECTOR_ARCHITECTURE
    // §75) under the Enterprise category: connectors are governed by the
    // enterprise permission/resource model, and no new error category is
    // introduced for one integration. Messages never contain key material,
    // tokens, or provider credentials.

    /// No Composio API key is configured. The user must connect first.
    pub fn connector_not_configured() -> Self {
        Self::new(
            "CONNECTOR_NOT_CONFIGURED",
            ErrorCategory::Enterprise,
            "external integrations are not connected yet; add a Composio API key in Settings → Integrations",
        )
    }

    /// The Composio API key was rejected, or a connected account needs
    /// re-authentication. Never includes the key itself.
    pub fn connector_auth_required(detail: impl std::fmt::Display) -> Self {
        Self::new(
            "CONNECTOR_AUTH_REQUIRED",
            ErrorCategory::Enterprise,
            format!("the external connection needs attention: {detail}"),
        )
    }

    /// The connector/account refused the action (policy, scope, ownership).
    pub fn connector_permission_denied(detail: impl std::fmt::Display) -> Self {
        Self::new(
            "CONNECTOR_PERMISSION_DENIED",
            ErrorCategory::Enterprise,
            format!("the external service refused this action: {detail}"),
        )
    }

    /// The provider is rate limiting. Carries a retry hint, never a secret.
    pub fn connector_rate_limited(retry_after_secs: Option<u64>) -> Self {
        let message = match retry_after_secs {
            Some(secs) => {
                format!("the external service is rate limiting requests; retry after {secs}s")
            }
            None => "the external service is rate limiting requests".to_string(),
        };
        Self::new("CONNECTOR_RATE_LIMITED", ErrorCategory::Enterprise, message)
    }

    /// The connector call timed out. Safe to retry idempotent operations.
    pub fn connector_timeout(operation: impl std::fmt::Display) -> Self {
        Self::new(
            "CONNECTOR_TIMEOUT",
            ErrorCategory::Enterprise,
            format!("the external service did not respond in time ({operation})"),
        )
    }

    /// Network-level failure reaching Composio or the provider.
    pub fn connector_network_error(detail: impl std::fmt::Display) -> Self {
        Self::new(
            "CONNECTOR_NETWORK_ERROR",
            ErrorCategory::Enterprise,
            format!("could not reach the external service: {detail}"),
        )
    }

    /// The request itself was invalid (unknown tool, bad arguments, missing
    /// account). Retrying without changes will not help.
    pub fn connector_invalid_request(detail: impl std::fmt::Display) -> Self {
        Self::new(
            "CONNECTOR_INVALID_REQUEST",
            ErrorCategory::Enterprise,
            format!("the external integration request was invalid: {detail}"),
        )
    }

    /// The referenced connector, account, toolkit, or tool does not exist.
    pub fn connector_not_found(what: impl std::fmt::Display) -> Self {
        Self::new(
            "CONNECTOR_NOT_FOUND",
            ErrorCategory::Enterprise,
            format!("{what} does not exist"),
        )
    }

    /// The provider failed for its own reasons (5xx, unexpected payload).
    /// Provider internals stay in diagnostic context, never user-facing.
    pub fn connector_provider_error(detail: impl std::fmt::Display) -> Self {
        Self::new(
            "CONNECTOR_PROVIDER_ERROR",
            ErrorCategory::Enterprise,
            format!("the external service failed: {detail}"),
        )
    }

    // --- Stage 26: Keres account, licensing, entitlements -------------------
    // Auth errors live under the Security category: they describe the Keres
    // identity boundary, not enterprise RBAC. Messages never contain tokens,
    // emails are never echoed back, and device/account ids stay out of the
    // user-facing text (they travel in audit metadata instead).

    /// No signed-in Keres account. Local-first features keep working; only
    /// the premium/connected surface requires sign-in.
    pub fn auth_required() -> Self {
        Self::new(
            "AUTH_REQUIRED",
            ErrorCategory::Security,
            "sign in to your Keres account to use this feature; local browsing and automation keep working without an account",
        )
    }

    /// The Keres session expired or was revoked elsewhere.
    ///
    /// Copy matters here: this is the message a long-time user sees, and
    /// "sign in again to continue" reads as "the app stopped working". It
    /// did not — local browsing, automation, and every free feature keep
    /// running; only the account-backed extras (Pro, sync) need a fresh
    /// sign-in.
    pub fn auth_session_invalid() -> Self {
        Self::new(
            "AUTH_SESSION_INVALID",
            ErrorCategory::Security,
            "your Keres sign-in expired — everything local keeps working; sign in again when you want Pro features",
        )
    }

    /// A sign-in link was not completed in time. Not a session problem: the
    /// user just needs a fresh link, and saying "sign in again" here reads
    /// like a scolding.
    pub fn auth_link_expired() -> Self {
        Self::new(
            "AUTH_LINK_EXPIRED",
            ErrorCategory::Security,
            "that sign-in link expired — ask for a new one",
        )
    }

    /// A device was revoked or the device limit was reached. Never includes
    /// device identifiers.
    pub fn auth_device_issue(detail: impl std::fmt::Display) -> Self {
        Self::new(
            "AUTH_DEVICE_ISSUE",
            ErrorCategory::Security,
            format!("there is a problem with this device's registration: {detail}"),
        )
    }

    /// This machine is waiting for owner approval (ADR-040). The app keeps
    /// working with Free features; Pro unlocks after an approved device
    /// approves this one. Never includes device identifiers.
    pub fn auth_device_approval() -> Self {
        Self::new(
            "AUTH_APPROVAL_REQUIRED",
            ErrorCategory::Security,
            "this device is waiting for owner approval; Pro unlocks after an approved device on this account approves it — free features keep working",
        )
    }

    /// The account owner revoked this machine (ADR-040). Local browsing and
    /// Free features keep working; Pro on this machine is over until the
    /// owner approves it again. Never includes device identifiers.
    pub fn auth_device_revoked() -> Self {
        Self::new(
            "AUTH_DEVICE_REVOKED",
            ErrorCategory::Security,
            "this device was revoked by the account owner; Pro on this machine is disabled — free features keep working",
        )
    }

    /// The operator suspended the whole account (ADR-041). Every machine on
    /// the account drops to Free immediately; local data stays put.
    /// Unsuspend restores Pro on approved devices after a refresh.
    pub fn auth_account_suspended() -> Self {
        Self::new(
            "ACCOUNT_SUSPENDED",
            ErrorCategory::Security,
            "this account has been suspended; Pro is disabled on all of its devices — your local data stays on your machines",
        )
    }

    /// A premium feature needs a Pro entitlement. Names the feature in plain
    /// language ("unlimited profiles", "sync", "CLI access") without leaking
    /// plan internals.
    pub fn entitlement_required(feature: impl std::fmt::Display) -> Self {
        Self::new(
            "ENTITLEMENT_REQUIRED",
            ErrorCategory::Security,
            format!("{feature} needs Keres Pro; sign in with a Pro account to unlock it"),
        )
    }

    /// The cached entitlement could not be revalidated and is past its grace
    /// window. Local/free features keep working.
    pub fn entitlement_expired() -> Self {
        Self::new(
            "ENTITLEMENT_EXPIRED",
            ErrorCategory::Security,
            "we couldn't verify your Pro status right now — check your connection and try again; free features keep working",
        )
    }

    /// The Stage 27 backend is not configured yet (Supabase/Workers stub).
    /// Returned only by the Stage-27 provider path, never for local flows.
    #[allow(dead_code)]
    pub fn backend_not_configured() -> Self {
        Self::new(
            "BACKEND_NOT_CONFIGURED",
            ErrorCategory::Security,
            "the Keres account backend is not available in this build yet",
        )
    }

    pub fn to_dto(&self) -> KeresErrorDto {
        KeresErrorDto {
            code: self.code.to_string(),
            category: self.category,
            message: self.message.clone(),
            context: self.context.clone(),
            recoverable: self.recoverability == Recoverability::Recoverable,
        }
    }
}

impl std::fmt::Display for KeresError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match &self.context {
            Some(context) => write!(f, "{}: {}", self.message, context),
            None => write!(f, "{}", self.message),
        }
    }
}

impl std::error::Error for KeresError {}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KeresErrorDto {
    pub code: String,
    pub category: ErrorCategory,
    pub message: String,
    pub context: Option<String>,
    pub recoverable: bool,
}

impl From<KeresError> for KeresErrorDto {
    fn from(error: KeresError) -> Self {
        error.to_dto()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn display_includes_context() {
        let error = KeresError::configuration("config file is not valid JSON")
            .with_context("C:\\data\\config\\config.json");
        assert_eq!(
            error.to_string(),
            "config file is not valid JSON: C:\\data\\config\\config.json"
        );
    }

    #[test]
    fn dto_serializes_with_expected_field_names() {
        let error = KeresError::invalid_argument("name is required");
        let json = serde_json::to_value(error.to_dto()).unwrap();
        assert_eq!(json["code"], "IPC_INVALID_ARGUMENT");
        assert_eq!(json["category"], "IPC");
        assert_eq!(json["message"], "name is required");
        assert_eq!(json["context"], serde_json::Value::Null);
        assert_eq!(json["recoverable"], true);
    }

    #[test]
    #[allow(clippy::bool_assert_comparison)]
    fn fatal_errors_are_not_recoverable() {
        let error = KeresError::internal("boom").fatal();
        assert_eq!(error.to_dto().recoverable, false);
    }

    #[test]
    #[allow(clippy::bool_assert_comparison)]
    fn storage_error_is_recoverable_by_default() {
        let error = KeresError::storage("disk full");
        assert_eq!(error.to_dto().recoverable, true);
    }
}
