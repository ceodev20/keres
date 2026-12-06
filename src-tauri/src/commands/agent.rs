//! Agent IPC commands (Stage 19).
//!
//! Sensitive operations pass through enterprise authorization + audit
//! (`guarded`), exactly like profile operations. Provider credentials travel
//! over IPC once and land directly in the OS keyring; nothing returns them.

use serde::Deserialize;
use tauri::State;

use crate::agent::model::{
    AgentDefinition, ExecutionLimits, ExecutionRecord, ProviderKind, AGENT_SCHEMA_VERSION,
};
use crate::agent::runtime::ExecutionDescriptor;
use crate::enterprise::authz::Permission;
use crate::enterprise::model::ResourceKind;
use crate::errors::{KeresError, KeresErrorDto};
use crate::state::AppState;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateAgentRequest {
    pub name: String,
    #[serde(default)]
    pub description: String,
    pub profile_id: String,
    pub provider_id: ProviderKind,
    pub model: String,
    pub permission_preset: crate::config::McpAccessPreset,
    /// Stage 22 human-approval policy layered under the preset ceiling.
    #[serde(default)]
    pub approval_policy: Option<crate::agent::policy::ApprovalPolicy>,
    #[serde(default)]
    pub observation_level: Option<crate::agent::model::ObservationLevel>,
    #[serde(default)]
    pub limits: Option<LimitsRequest>,
    #[serde(default)]
    pub memory_policy: Option<crate::agent::memory::MemoryPolicy>,
}

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LimitsRequest {
    pub max_steps: u32,
    pub max_tool_calls: u32,
    pub max_runtime_ms: u64,
    #[serde(default = "default_max_retries")]
    pub max_retries: u32,
    #[serde(default = "default_retry_delay_ms")]
    pub retry_delay_ms: u64,
}

fn default_max_retries() -> u32 {
    crate::agent::model::MAX_RETRIES_DEFAULT
}

fn default_retry_delay_ms() -> u64 {
    crate::agent::model::RETRY_DELAY_MS_DEFAULT
}

impl From<CreateAgentRequest> for AgentDefinition {
    fn from(request: CreateAgentRequest) -> Self {
        let now = crate::runtime::model::now_millis();
        Self {
            id: crate::runtime::id::next_agent_id(),
            name: request.name,
            description: request.description,
            profile_id: request.profile_id,
            provider_id: request.provider_id,
            model: request.model,
            permission_preset: request.permission_preset,
            approval_policy: request.approval_policy.unwrap_or_default().sanitized(),
            observation_level: request
                .observation_level
                .unwrap_or(crate::agent::model::ObservationLevel::Standard),
            memory_policy: request.memory_policy.unwrap_or_default(),
            limits: request
                .limits
                .map_or_else(ExecutionLimits::default, |limits| {
                    ExecutionLimits::sanitized(
                        limits.max_steps,
                        limits.max_tool_calls,
                        limits.max_runtime_ms,
                        limits.max_retries,
                        limits.retry_delay_ms,
                    )
                }),
            created_at_ms: now,
            updated_at_ms: now,
            schema_version: AGENT_SCHEMA_VERSION,
        }
    }
}

fn validate_agent_id(id: &str) -> Result<(), KeresErrorDto> {
    if id.trim().is_empty() {
        return Err(KeresErrorDto::from(KeresError::invalid_argument(
            "agent_id must not be empty",
        )));
    }
    Ok(())
}

/// The mock provider is a test fixture; production agents cannot bind to it.
/// The built-in local model is retired (ADR-027): new agents must use a cloud
/// or self-hosted LLM provider to avoid a second quality-friction surface.
fn reject_mock(kind: ProviderKind) -> Result<(), KeresError> {
    if kind == ProviderKind::Mock {
        return Err(KeresError::invalid_argument(
            "the mock AI provider is only available in tests",
        ));
    }
    if kind.is_retired() {
        return Err(KeresError::invalid_argument(
            "Keres Local is retired — connect a cloud LLM provider (OpenAI, Anthropic, Google, DeepSeek, …) or a self-hosted endpoint instead",
        ));
    }
    Ok(())
}

#[tauri::command]
pub async fn agent_create(
    state: State<'_, AppState>,
    request: CreateAgentRequest,
) -> Result<AgentDefinition, KeresErrorDto> {
    reject_mock(request.provider_id).map_err(KeresErrorDto::from)?;
    // The bound profile must exist before we accept the definition.
    {
        let profiles = state.workspace().profiles.clone();
        let profile_id = request.profile_id.clone();
        let exists =
            tauri::async_runtime::spawn_blocking(move || profiles.get(&profile_id).is_ok())
                .await
                .unwrap_or(false);
        if !exists {
            return Err(KeresErrorDto::from(KeresError::new(
                "PROFILE_NOT_FOUND",
                crate::errors::ErrorCategory::Profile,
                "the selected browser profile does not exist",
            )));
        }
    }
    let store = state.workspace().agents.store_clone();
    let enterprise = state.workspace().enterprise.clone();
    let mut definition = AgentDefinition::from(request);
    tauri::async_runtime::spawn_blocking(move || {
        definition.id = crate::runtime::id::next_agent_id();
        let saved =
            enterprise.guarded("agent.create", Permission::AgentCreate, None, None, || {
                store.create(definition.clone())
            })?;
        let _ = enterprise.register_resource(ResourceKind::Agent, &saved.id);
        Ok::<_, KeresError>(saved)
    })
    .await
    .map_err(|error| {
        KeresErrorDto::from(KeresError::internal(format!(
            "agent create task panicked: {error}"
        )))
    })?
    .map_err(Into::into)
}

#[tauri::command]
pub async fn agent_update(
    state: State<'_, AppState>,
    agent_id: String,
    request: CreateAgentRequest,
) -> Result<AgentDefinition, KeresErrorDto> {
    validate_agent_id(&agent_id)?;
    reject_mock(request.provider_id).map_err(KeresErrorDto::from)?;
    let store = state.workspace().agents.store_clone();
    let enterprise = state.workspace().enterprise.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let existing = store.load(&agent_id)?;
        let mut definition = AgentDefinition::from(request);
        definition.id = existing.id;
        definition.created_at_ms = existing.created_at_ms;
        definition.updated_at_ms = crate::runtime::model::now_millis();
        enterprise.guarded(
            "agent.update",
            Permission::AgentUpdate,
            Some(ResourceKind::Agent),
            Some(&agent_id),
            || store.save(definition),
        )
    })
    .await
    .map_err(|error| {
        KeresErrorDto::from(KeresError::internal(format!(
            "agent update task panicked: {error}"
        )))
    })?
    .map_err(Into::into)
}

#[tauri::command]
pub async fn agent_delete(
    state: State<'_, AppState>,
    agent_id: String,
) -> Result<(), KeresErrorDto> {
    validate_agent_id(&agent_id)?;
    if state.workspace().agents.is_agent_running(&agent_id) {
        return Err(KeresErrorDto::from(KeresError::agent_already_running(
            &agent_id,
        )));
    }
    let store = state.workspace().agents.store_clone();
    let enterprise = state.workspace().enterprise.clone();
    tauri::async_runtime::spawn_blocking(move || {
        enterprise.guarded(
            "agent.delete",
            Permission::AgentDelete,
            Some(ResourceKind::Agent),
            Some(&agent_id),
            || store.delete(&agent_id),
        )?;
        let _ = enterprise.remove_resource(ResourceKind::Agent, &agent_id);
        Ok::<(), KeresError>(())
    })
    .await
    .map_err(|error| {
        KeresErrorDto::from(KeresError::internal(format!(
            "agent delete task panicked: {error}"
        )))
    })?
    .map_err(Into::into)
}

#[tauri::command]
pub async fn agent_list(
    state: State<'_, AppState>,
) -> Result<Vec<crate::agent::model::AgentSummary>, KeresErrorDto> {
    let store = state.workspace().agents.store_clone();
    tauri::async_runtime::spawn_blocking(move || {
        let summaries: Vec<crate::agent::model::AgentSummary> =
            store.list()?.iter().map(AgentDefinition::summary).collect();
        Ok::<_, KeresError>(summaries)
    })
    .await
    .map_err(|error| {
        KeresErrorDto::from(KeresError::internal(format!(
            "agent list task panicked: {error}"
        )))
    })?
    .map_err(Into::into)
}

#[tauri::command]
pub async fn agent_get(
    state: State<'_, AppState>,
    agent_id: String,
) -> Result<AgentDefinition, KeresErrorDto> {
    validate_agent_id(&agent_id)?;
    let store = state.workspace().agents.store_clone();
    tauri::async_runtime::spawn_blocking(move || store.load(&agent_id))
        .await
        .map_err(|error| {
            KeresErrorDto::from(KeresError::internal(format!(
                "agent get task panicked: {error}"
            )))
        })?
        .map_err(Into::into)
}

#[tauri::command]
pub async fn agent_run(
    state: State<'_, AppState>,
    agent_id: String,
    goal: String,
) -> Result<ExecutionDescriptor, KeresErrorDto> {
    validate_agent_id(&agent_id)?;
    let service = state.workspace().agents.clone();
    let enterprise = state.workspace().enterprise.clone();
    tauri::async_runtime::spawn_blocking(move || {
        enterprise.enforce_local(
            Permission::AgentExecute,
            Some((&ResourceKind::Agent, &agent_id)),
        )?;
        service.run(&agent_id, &goal)
    })
    .await
    .map_err(|error| {
        KeresErrorDto::from(KeresError::internal(format!(
            "agent run task panicked: {error}"
        )))
    })?
    .map_err(Into::into)
}

/// Distills a raw user prompt through the agent's configured AI into a
/// structured, agent-friendly goal (see `agent::interpreter`). Read-only: it
/// never launches a browser or starts an execution. The enterprise gate rides
/// the same `AgentExecute` seam as running an agent.
#[tauri::command]
pub async fn agent_interpret_prompt(
    state: State<'_, AppState>,
    agent_id: String,
    prompt: String,
) -> Result<crate::agent::interpreter::InterpretedPrompt, KeresErrorDto> {
    validate_agent_id(&agent_id)?;
    if prompt.trim().is_empty() {
        return Err(KeresErrorDto::from(KeresError::invalid_argument(
            "prompt must not be empty",
        )));
    }
    let service = state.workspace().agents.clone();
    let enterprise = state.workspace().enterprise.clone();
    tauri::async_runtime::spawn_blocking(move || {
        enterprise.enforce_local(
            Permission::AgentExecute,
            Some((&ResourceKind::Agent, &agent_id)),
        )?;
        service.interpret_prompt(&agent_id, &prompt)
    })
    .await
    .map_err(|error| {
        KeresErrorDto::from(KeresError::internal(format!(
            "agent interpret task panicked: {error}"
        )))
    })?
    .map_err(Into::into)
}

#[tauri::command]
pub async fn agent_cancel(
    state: State<'_, AppState>,
    execution_id: String,
) -> Result<(), KeresErrorDto> {
    if execution_id.trim().is_empty() {
        return Err(KeresErrorDto::from(KeresError::invalid_argument(
            "execution_id must not be empty",
        )));
    }
    let service = state.workspace().agents.clone();
    let enterprise = state.workspace().enterprise.clone();
    tauri::async_runtime::spawn_blocking(move || {
        enterprise.enforce_local(Permission::AgentExecute, None::<(&ResourceKind, &str)>)?;
        service.cancel(&execution_id)
    })
    .await
    .map_err(|error| {
        KeresErrorDto::from(KeresError::internal(format!(
            "agent cancel task panicked: {error}"
        )))
    })?
    .map_err(Into::into)
}

// --- Stage 22: permissions & human-in-the-loop -------------------------------

/// Pauses one running execution at its next safe point.
#[tauri::command]
pub async fn agent_pause(
    state: State<'_, AppState>,
    execution_id: String,
) -> Result<(), KeresErrorDto> {
    validate_execution_id(&execution_id)?;
    let service = state.workspace().agents.clone();
    let enterprise = state.workspace().enterprise.clone();
    tauri::async_runtime::spawn_blocking(move || {
        enterprise.guarded(
            "agent.pause",
            Permission::AgentExecute,
            Some(ResourceKind::Agent),
            None,
            || service.pause(&execution_id),
        )
    })
    .await
    .map_err(|error| {
        KeresErrorDto::from(KeresError::internal(format!(
            "agent pause task panicked: {error}"
        )))
    })?
    .map_err(Into::into)
}

/// Resumes a paused execution.
#[tauri::command]
pub async fn agent_resume(
    state: State<'_, AppState>,
    execution_id: String,
) -> Result<(), KeresErrorDto> {
    validate_execution_id(&execution_id)?;
    let service = state.workspace().agents.clone();
    let enterprise = state.workspace().enterprise.clone();
    tauri::async_runtime::spawn_blocking(move || {
        enterprise.guarded(
            "agent.resume",
            Permission::AgentExecute,
            Some(ResourceKind::Agent),
            None,
            || service.resume(&execution_id),
        )
    })
    .await
    .map_err(|error| {
        KeresErrorDto::from(KeresError::internal(format!(
            "agent resume task panicked: {error}"
        )))
    })?
    .map_err(Into::into)
}

/// Pending approval requests across all executions (oldest first).
#[tauri::command]
pub async fn agent_approvals_list(
    state: State<'_, AppState>,
) -> Result<Vec<crate::agent::approvals::ApprovalRequest>, KeresErrorDto> {
    let service = state.workspace().agents.clone();
    tauri::async_runtime::spawn_blocking(move || Ok::<_, KeresError>(service.approvals_list()))
        .await
        .map_err(|error| {
            KeresErrorDto::from(KeresError::internal(format!(
                "approval list task panicked: {error}"
            )))
        })?
        .map_err(Into::into)
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ApprovalDecisionRequest {
    pub approval_id: String,
    /// `true` = approve and resume the action; `false` = deny it.
    pub approve: bool,
}

/// Delivers the first human decision for an approval request. The waiting
/// execution re-validates binding + policy before executing anything.
#[tauri::command]
pub async fn agent_approval_decide(
    state: State<'_, AppState>,
    request: ApprovalDecisionRequest,
) -> Result<crate::agent::approvals::ApprovalRequest, KeresErrorDto> {
    validate_execution_id(&request.approval_id)?;
    let service = state.workspace().agents.clone();
    let enterprise = state.workspace().enterprise.clone();
    tauri::async_runtime::spawn_blocking(move || {
        enterprise.guarded(
            "agent.approval_decide",
            Permission::AgentExecute,
            Some(ResourceKind::Agent),
            None,
            || service.approval_decide(&request.approval_id, request.approve),
        )
    })
    .await
    .map_err(|error| {
        KeresErrorDto::from(KeresError::internal(format!(
            "approval decide task panicked: {error}"
        )))
    })?
    .map_err(Into::into)
}

fn validate_execution_id(value: &str) -> Result<(), KeresErrorDto> {
    if value.trim().is_empty() {
        return Err(KeresErrorDto::from(KeresError::invalid_argument(
            "identifier must not be empty",
        )));
    }
    Ok(())
}

#[tauri::command]
pub async fn agent_running(
    state: State<'_, AppState>,
) -> Result<Vec<ExecutionDescriptor>, KeresErrorDto> {
    let service = state.workspace().agents.clone();
    tauri::async_runtime::spawn_blocking(move || Ok::<_, KeresError>(service.list_running()))
        .await
        .map_err(|error| {
            KeresErrorDto::from(KeresError::internal(format!(
                "agent running task panicked: {error}"
            )))
        })?
        .map_err(Into::into)
}

#[tauri::command]
pub async fn agent_executions(
    state: State<'_, AppState>,
    agent_id: String,
) -> Result<Vec<ExecutionRecord>, KeresErrorDto> {
    validate_agent_id(&agent_id)?;
    let store = state.workspace().agents.store_clone();
    tauri::async_runtime::spawn_blocking(move || store.list_executions(&agent_id))
        .await
        .map_err(|error| {
            KeresErrorDto::from(KeresError::internal(format!(
                "agent executions task panicked: {error}"
            )))
        })?
        .map_err(Into::into)
}

/// One finished execution record (stage20.md §25 `getExecution`).
#[tauri::command]
pub async fn agent_execution_get(
    state: State<'_, AppState>,
    agent_id: String,
    execution_id: String,
) -> Result<ExecutionRecord, KeresErrorDto> {
    validate_agent_id(&agent_id)?;
    let store = state.workspace().agents.store_clone();
    tauri::async_runtime::spawn_blocking(move || store.load_execution(&agent_id, &execution_id))
        .await
        .map_err(|error| {
            KeresErrorDto::from(KeresError::internal(format!(
                "agent execution get task panicked: {error}"
            )))
        })?
        .map_err(Into::into)
}

/// Sanitized step-level trace for one execution (stage20.md §25
/// `getExecutionTrace`). Tolerates torn lines from crashed runs.
#[tauri::command]
pub async fn agent_execution_trace(
    state: State<'_, AppState>,
    agent_id: String,
    execution_id: String,
) -> Result<Vec<crate::agent::trace::TraceEvent>, KeresErrorDto> {
    validate_agent_id(&agent_id)?;
    let store = state.workspace().agents.store_clone();
    tauri::async_runtime::spawn_blocking(move || store.read_trace(&agent_id, &execution_id))
        .await
        .map_err(|error| {
            KeresErrorDto::from(KeresError::internal(format!(
                "agent trace task panicked: {error}"
            )))
        })?
        .map_err(Into::into)
}

/// Deletes one finished execution (record + step trace). Unknown ids report
/// honestly (`false`), never 404. Still-running executions are refused.
#[tauri::command]
pub async fn agent_execution_delete(
    state: State<'_, AppState>,
    agent_id: String,
    execution_id: String,
) -> Result<bool, KeresErrorDto> {
    validate_agent_id(&agent_id)?;
    validate_execution_id(&execution_id)?;
    let service = state.workspace().agents.clone();
    let enterprise = state.workspace().enterprise.clone();
    tauri::async_runtime::spawn_blocking(move || {
        enterprise.guarded(
            "agent.execution_delete",
            Permission::AgentUpdate,
            Some(ResourceKind::Agent),
            Some(&agent_id),
            || service.execution_delete(&agent_id, &execution_id),
        )
    })
    .await
    .map_err(|error| {
        KeresErrorDto::from(KeresError::internal(format!(
            "agent execution delete task panicked: {error}"
        )))
    })?
    .map_err(Into::into)
}

/// Deletes every finished execution for one agent ("clear history").
/// Refused while the agent still has a running execution.
#[tauri::command]
pub async fn agent_executions_clear(
    state: State<'_, AppState>,
    agent_id: String,
) -> Result<usize, KeresErrorDto> {
    validate_agent_id(&agent_id)?;
    let service = state.workspace().agents.clone();
    let enterprise = state.workspace().enterprise.clone();
    tauri::async_runtime::spawn_blocking(move || {
        enterprise.guarded(
            "agent.executions_clear",
            Permission::AgentUpdate,
            Some(ResourceKind::Agent),
            Some(&agent_id),
            || service.executions_clear(&agent_id),
        )
    })
    .await
    .map_err(|error| {
        KeresErrorDto::from(KeresError::internal(format!(
            "agent executions clear task panicked: {error}"
        )))
    })?
    .map_err(Into::into)
}

// --- Agent memory management (Stage 21, ADR-021) ------------------------------

/// Inspection API: what does this agent remember? Newest first, live items
/// only (expired items are swept as a side effect).
#[tauri::command]
pub async fn agent_memory_list(
    state: State<'_, AppState>,
    agent_id: String,
) -> Result<Vec<crate::agent::memory::MemoryItem>, KeresErrorDto> {
    validate_agent_id(&agent_id)?;
    let service = state.workspace().agents.clone();
    tauri::async_runtime::spawn_blocking(move || service.memory_list(&agent_id))
        .await
        .map_err(|error| {
            KeresErrorDto::from(KeresError::internal(format!(
                "agent memory list task panicked: {error}"
            )))
        })?
        .map_err(Into::into)
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MemoryNoteRequest {
    pub content: String,
    #[serde(default)]
    pub kind: Option<crate::agent::memory::MemoryKind>,
    #[serde(default)]
    pub importance: Option<crate::agent::memory::MemoryImportance>,
}

/// Stores an explicitly user-authored memory note (source=user, explicit).
#[tauri::command]
pub async fn agent_memory_add(
    state: State<'_, AppState>,
    agent_id: String,
    request: MemoryNoteRequest,
) -> Result<crate::agent::memory::MemoryItem, KeresErrorDto> {
    validate_agent_id(&agent_id)?;
    let service = state.workspace().agents.clone();
    let enterprise = state.workspace().enterprise.clone();
    tauri::async_runtime::spawn_blocking(move || {
        enterprise.guarded(
            "agent.memory_add",
            Permission::AgentUpdate,
            Some(ResourceKind::Agent),
            Some(&agent_id),
            || {
                service.memory_add_note(
                    &agent_id,
                    &request.content,
                    request.kind,
                    request.importance,
                )
            },
        )
    })
    .await
    .map_err(|error| {
        KeresErrorDto::from(KeresError::internal(format!(
            "agent memory add task panicked: {error}"
        )))
    })?
    .map_err(Into::into)
}

/// Deletes one memory item. Unknown ids report honestly (`false`), never 404.
#[tauri::command]
pub async fn agent_memory_delete(
    state: State<'_, AppState>,
    agent_id: String,
    memory_id: String,
) -> Result<bool, KeresErrorDto> {
    validate_agent_id(&agent_id)?;
    if memory_id.trim().is_empty() {
        return Err(KeresErrorDto::from(KeresError::invalid_argument(
            "memory_id must not be empty",
        )));
    }
    let service = state.workspace().agents.clone();
    let enterprise = state.workspace().enterprise.clone();
    tauri::async_runtime::spawn_blocking(move || {
        enterprise.guarded(
            "agent.memory_delete",
            Permission::AgentUpdate,
            Some(ResourceKind::Agent),
            Some(&agent_id),
            || service.memory_delete(&agent_id, &memory_id),
        )
    })
    .await
    .map_err(|error| {
        KeresErrorDto::from(KeresError::internal(format!(
            "agent memory delete task panicked: {error}"
        )))
    })?
    .map_err(Into::into)
}

/// Clears every item for one agent ("forget everything").
#[tauri::command]
pub async fn agent_memory_clear(
    state: State<'_, AppState>,
    agent_id: String,
) -> Result<usize, KeresErrorDto> {
    validate_agent_id(&agent_id)?;
    let service = state.workspace().agents.clone();
    let enterprise = state.workspace().enterprise.clone();
    tauri::async_runtime::spawn_blocking(move || {
        enterprise.guarded(
            "agent.memory_clear",
            Permission::AgentUpdate,
            Some(ResourceKind::Agent),
            Some(&agent_id),
            || service.memory_clear(&agent_id),
        )
    })
    .await
    .map_err(|error| {
        KeresErrorDto::from(KeresError::internal(format!(
            "agent memory clear task panicked: {error}"
        )))
    })?
    .map_err(Into::into)
}

// --- AI provider management --------------------------------------------------

#[tauri::command]
pub async fn ai_provider_status(
    state: State<'_, AppState>,
) -> Result<Vec<crate::agent::provider::AdapterStatus>, KeresErrorDto> {
    let agents = state.workspace().agents.clone();
    tauri::async_runtime::spawn_blocking(move || Ok::<_, KeresError>(agents.provider_status()))
        .await
        .map_err(|error| {
            KeresErrorDto::from(KeresError::internal(format!(
                "ai status task panicked: {error}"
            )))
        })?
        .map_err(Into::into)
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConfigureProviderRequest {
    pub provider_id: ProviderKind,
    pub api_key: String,
}

#[tauri::command]
pub async fn ai_provider_configure(
    state: State<'_, AppState>,
    request: ConfigureProviderRequest,
) -> Result<(), KeresErrorDto> {
    reject_mock(request.provider_id).map_err(KeresErrorDto::from)?;
    let providers = state.workspace().agents.providers();
    tauri::async_runtime::spawn_blocking(move || {
        providers.set_credentials(request.provider_id, &request.api_key)
    })
    .await
    .map_err(|error| {
        KeresErrorDto::from(KeresError::internal(format!(
            "ai configure task panicked: {error}"
        )))
    })?
    .map_err(Into::into)
}

#[tauri::command]
pub async fn ai_provider_disconnect(
    state: State<'_, AppState>,
    provider_id: ProviderKind,
) -> Result<(), KeresErrorDto> {
    let providers = state.workspace().agents.providers();
    tauri::async_runtime::spawn_blocking(move || providers.clear_credentials(provider_id))
        .await
        .map_err(|error| {
            KeresErrorDto::from(KeresError::internal(format!(
                "ai disconnect task panicked: {error}"
            )))
        })?
        .map_err(Into::into)
}

#[tauri::command]
pub async fn ai_provider_test(
    state: State<'_, AppState>,
    provider_id: ProviderKind,
) -> Result<Vec<String>, KeresErrorDto> {
    let providers = state.workspace().agents.providers();
    tauri::async_runtime::spawn_blocking(move || providers.test(provider_id))
        .await
        .map_err(|error| {
            KeresErrorDto::from(KeresError::internal(format!(
                "ai test task panicked: {error}"
            )))
        })?
        .map_err(Into::into)
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BaseUrlRequest {
    pub provider_id: ProviderKind,
    #[serde(default)]
    pub base_url: Option<String>,
}

#[tauri::command]
pub async fn ai_provider_set_base_url(
    state: State<'_, AppState>,
    request: BaseUrlRequest,
) -> Result<(), KeresErrorDto> {
    let providers = state.workspace().agents.providers();
    tauri::async_runtime::spawn_blocking(move || {
        providers.set_base_url(request.provider_id, request.base_url)
    })
    .await
    .map_err(|error| {
        KeresErrorDto::from(KeresError::internal(format!(
            "ai base url task panicked: {error}"
        )))
    })?
    .map_err(Into::into)
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelChoiceRequest {
    pub provider_id: ProviderKind,
    #[serde(default)]
    pub model: Option<String>,
}

/// Marks one provider as the default fallback target (or clears it).
#[tauri::command]
pub async fn ai_provider_set_default(
    state: State<'_, AppState>,
    provider_id: Option<ProviderKind>,
) -> Result<(), KeresErrorDto> {
    let providers = state.workspace().agents.providers();
    tauri::async_runtime::spawn_blocking(move || providers.set_default_provider(provider_id))
        .await
        .map_err(|error| {
            KeresErrorDto::from(KeresError::internal(format!(
                "ai default provider task panicked: {error}"
            )))
        })?
        .map_err(Into::into)
}

/// Persists the user's model choice for one provider. Without it every run
/// used the provider catalog's first entry, which is arbitrary.
#[tauri::command]
pub async fn ai_provider_set_model(
    state: State<'_, AppState>,
    request: ModelChoiceRequest,
) -> Result<(), KeresErrorDto> {
    let providers = state.workspace().agents.providers();
    tauri::async_runtime::spawn_blocking(move || {
        providers.set_model(request.provider_id, request.model)
    })
    .await
    .map_err(|error| {
        KeresErrorDto::from(KeresError::internal(format!(
            "ai model choice task panicked: {error}"
        )))
    })?
    .map_err(Into::into)
}

// --- Built-in local model sidecar (ADR-023) ---------------------------------

#[tauri::command]
pub async fn sidecar_status(
    state: State<'_, AppState>,
) -> Result<crate::sidecar::SidecarStatus, KeresErrorDto> {
    let sidecar = std::sync::Arc::clone(&state.sidecar);
    tauri::async_runtime::spawn_blocking(move || {
        Ok::<crate::sidecar::SidecarStatus, KeresError>(sidecar.status())
    })
    .await
    .map_err(|error| {
        KeresErrorDto::from(KeresError::internal(format!(
            "sidecar status task panicked: {error}"
        )))
    })?
    .map_err(Into::into)
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SidecarInstallRequest {
    /// `"binary"` or `"model:<model-id>"`.
    pub target: String,
}

#[tauri::command]
pub async fn sidecar_install(
    state: State<'_, AppState>,
    request: SidecarInstallRequest,
) -> Result<crate::sidecar::SidecarStatus, KeresErrorDto> {
    let sidecar = std::sync::Arc::clone(&state.sidecar);
    let target = request.target;
    tauri::async_runtime::spawn_blocking(move || {
        let manifest = crate::sidecar::manifest::fetch_manifest(
            None,
            crate::sidecar::manifest::DEFAULT_SIDECAR_MANIFEST_URL,
        )?;
        if target == "binary" {
            crate::sidecar::manifest::install_sidecar(sidecar.root(), &manifest)?;
        } else if let Some(model_id) = target.strip_prefix("model:") {
            crate::sidecar::manifest::install_model(sidecar.root(), &manifest, model_id)?;
        } else {
            return Err(KeresError::invalid_argument(
                "target must be 'binary' or 'model:<id>'",
            ));
        }
        Ok(sidecar.status())
    })
    .await
    .map_err(|error| {
        KeresErrorDto::from(KeresError::internal(format!(
            "sidecar install task panicked: {error}"
        )))
    })?
    .map_err(Into::into)
}

#[tauri::command]
pub async fn sidecar_start(state: State<'_, AppState>) -> Result<String, KeresErrorDto> {
    let sidecar = std::sync::Arc::clone(&state.sidecar);
    tauri::async_runtime::spawn_blocking(move || {
        let model = sidecar
            .usable_model()
            .ok_or_else(|| {
                KeresError::new(
                    "LOCAL_MODEL_NOT_INSTALLED",
                    crate::errors::ErrorCategory::Agent,
                    "no built-in models are installed yet — download one first",
                )
            })?
            .to_string();
        sidecar.ensure_started(&model)
    })
    .await
    .map_err(|error| {
        KeresErrorDto::from(KeresError::internal(format!(
            "sidecar start task panicked: {error}"
        )))
    })?
    .map_err(Into::into)
}

#[tauri::command]
pub async fn sidecar_stop(state: State<'_, AppState>) -> Result<(), KeresErrorDto> {
    state.sidecar.stop();
    Ok(())
}
