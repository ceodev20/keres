//! Agent definitions and execution records (Stage 19).
//!
//! An agent definition is persistent configuration: what the agent is allowed
//! and intended to do (AGENT_ARCHITECTURE §5). It is deliberately small —
//! a name, one bound profile, one AI provider binding, a permission preset,
//! and runtime-enforced limits. Execution state lives in memory; finished
//! executions persist as separate records. The two must never merge
//! (AGENT_RUNTIME §7): a run can never silently rewrite what an agent is.

use serde::{Deserialize, Serialize};

use crate::config::McpAccessPreset;

pub const AGENT_SCHEMA_VERSION: u32 = 1;

/// Hard clamps for user-editable limits. The definition defaults are bounded;
/// even a hostile or buggy definition cannot disable the runtime's limits.
pub const MAX_STEPS_DEFAULT: u32 = 50;
pub const MAX_STEPS_CEILING: u32 = 200;
pub const MAX_TOOL_CALLS_DEFAULT: u32 = 150;
pub const MAX_TOOL_CALLS_CEILING: u32 = 500;
pub const MAX_RUNTIME_MS_DEFAULT: u64 = 10 * 60 * 1000;
pub const MAX_RUNTIME_MS_CEILING: u64 = 60 * 60 * 1000;
/// Retry budget shared by model-transport retries and session reconnection
/// attempts (ADR-020 D2). Ceilings keep recovery bounded by construction.
pub const MAX_RETRIES_DEFAULT: u32 = 2;
pub const MAX_RETRIES_CEILING: u32 = 10;
pub const RETRY_DELAY_MS_DEFAULT: u64 = 1_000;
pub const RETRY_DELAY_MS_CEILING: u64 = 30_000;

/// Which AI provider backs an agent's reasoning. Variants map 1:1 to adapter
/// instances in [`crate::agent::provider`] / [`crate::agent::manager`].
///
/// Opencode-style catalog (Stage 22 UX round): every OpenAI-compatible cloud
/// provider is its own choice with a BUILT-IN default base URL, so the user
/// pastes only an API key. `openai_compatible` remains as the explicit
/// custom/self-hosted escape hatch (and keeps legacy definitions working).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProviderKind {
    /// Deterministic scripted provider. Test-support only; production IPC
    /// refuses binding an agent to it.
    Mock,
    // --- Native adapters ----------------------------------------------------
    /// OpenAI-compatible chat API pointed at a CUSTOM endpoint (Ollama,
    /// vLLM, LM Studio, gateways). Requires a base URL for new setups;
    /// the built-in default keeps legacy agents running.
    #[serde(rename = "openai_compatible")]
    OpenAiCompatible,
    Anthropic,
    Google,
    // --- OpenAI-compatible cloud providers (key-only setup) -----------------
    Openai,
    Openrouter,
    Xai,
    Groq,
    Deepseek,
    Mistral,
    Together,
    Fireworks,
    /// Ollama's hosted inference (https://ollama.com) — same keyless-local
    /// catalog, no local install.
    OllamaCloud,
    /// OpenCode Go subscription (OpenCode Zen Go), OpenAI-compatible.
    #[serde(rename = "opencode_go")]
    OpenCodeGo,
    /// Keres-managed inference for signed-in plans. The concrete upstream
    /// provider/model is never exposed to the client.
    Managed,
    // --- Local runtimes (URL pre-filled; no API key required) ---------------
    OllamaLocal,
    LmStudio,
    Vllm,
    // --- Built-in local model (retired, ADR-027) ------------------------------
    /// Retired: the llama-server sidecar added setup/quality friction and is
    /// no longer offered for new agents. The variant stays for parsing legacy
    /// definitions; IPC refuses new bindings (see commands::agent).
    KeresLocal,
}

impl ProviderKind {
    /// Stable wire id (`ai::<id>` keyring service namespace + providers.json
    /// keys). Same values the frontend union uses.
    pub fn as_str(&self) -> &'static str {
        match self {
            ProviderKind::Mock => "mock",
            ProviderKind::OpenAiCompatible => "openai_compatible",
            ProviderKind::Anthropic => "anthropic",
            ProviderKind::Google => "google",
            ProviderKind::Openai => "openai",
            ProviderKind::Openrouter => "openrouter",
            ProviderKind::Xai => "xai",
            ProviderKind::Groq => "groq",
            ProviderKind::Deepseek => "deepseek",
            ProviderKind::Mistral => "mistral",
            ProviderKind::Together => "together",
            ProviderKind::Fireworks => "fireworks",
            ProviderKind::OllamaCloud => "ollama_cloud",
            ProviderKind::OpenCodeGo => "opencode_go",
            ProviderKind::Managed => "managed",
            ProviderKind::OllamaLocal => "ollama_local",
            ProviderKind::LmStudio => "lm_studio",
            ProviderKind::Vllm => "vllm",
            ProviderKind::KeresLocal => "keres_local",
        }
    }

    /// Human-facing label used by the UI. Never a product claim about quality.
    pub fn display_name(&self) -> &'static str {
        match self {
            ProviderKind::Mock => "Mock (testing)",
            ProviderKind::OpenAiCompatible => "Custom endpoint",
            ProviderKind::Anthropic => "Anthropic",
            ProviderKind::Google => "Google Gemini",
            ProviderKind::Openai => "OpenAI",
            ProviderKind::Openrouter => "OpenRouter",
            ProviderKind::Xai => "xAI Grok",
            ProviderKind::Groq => "Groq",
            ProviderKind::Deepseek => "DeepSeek",
            ProviderKind::Mistral => "Mistral AI",
            ProviderKind::Together => "Together AI",
            ProviderKind::Fireworks => "Fireworks AI",
            ProviderKind::OllamaCloud => "Ollama Cloud",
            ProviderKind::OpenCodeGo => "OpenCode Go",
            ProviderKind::Managed => "Managed AI",
            ProviderKind::OllamaLocal => "Ollama (this machine)",
            ProviderKind::LmStudio => "LM Studio (this machine)",
            ProviderKind::Vllm => "vLLM (this machine)",
            ProviderKind::KeresLocal => "Keres Local (built-in)",
        }
    }

    /// Built-in endpoint for OpenAI-compatible kinds (`None` for native-adapter
    /// kinds, which carry their own defaults, and Mock). A non-secret override
    /// in providers.json always wins over this value.
    pub fn default_base_url(&self) -> Option<&'static str> {
        match self {
            ProviderKind::OpenAiCompatible | ProviderKind::Openai => {
                Some("https://api.openai.com/v1")
            }
            ProviderKind::Openrouter => Some("https://openrouter.ai/api/v1"),
            ProviderKind::Xai => Some("https://api.x.ai/v1"),
            ProviderKind::Groq => Some("https://api.groq.com/openai/v1"),
            ProviderKind::Deepseek => Some("https://api.deepseek.com/v1"),
            ProviderKind::Mistral => Some("https://api.mistral.ai/v1"),
            ProviderKind::Together => Some("https://api.together.xyz/v1"),
            ProviderKind::Fireworks => Some("https://api.fireworks.ai/inference/v1"),
            ProviderKind::OllamaCloud => Some("https://ollama.com/v1"),
            ProviderKind::OpenCodeGo => Some("https://opencode.ai/zen/go/v1"),
            ProviderKind::Managed => None,
            ProviderKind::OllamaLocal => Some("http://localhost:11434/v1"),
            ProviderKind::LmStudio => Some("http://localhost:1234/v1"),
            ProviderKind::Vllm => Some("http://localhost:8000/v1"),
            // The sidecar binds a dynamic free port; the endpoint comes from
            // SidecarManager at run time, never from a static default.
            ProviderKind::KeresLocal => None,
            ProviderKind::Mock | ProviderKind::Anthropic | ProviderKind::Google => None,
        }
    }

    /// Runs on this machine — connects to a loopback runtime where an API key
    /// is not required (a harmless placeholder is stored instead so the
    /// existing credential plumbing stays uniform).
    pub fn is_local(&self) -> bool {
        matches!(
            self,
            ProviderKind::OllamaLocal
                | ProviderKind::LmStudio
                | ProviderKind::Vllm
                | ProviderKind::KeresLocal
        )
    }

    /// Every provider the user may select (mock excluded, built-in local
    /// model retired by ADR-027 — cloud/self-hosted providers only, to remove
    /// a second LLM-quality friction surface). Single source of truth for the
    /// adapter registry and status listing.
    pub const USER_SELECTABLE: [ProviderKind; 16] = [
        ProviderKind::Openai,
        ProviderKind::Anthropic,
        ProviderKind::Google,
        ProviderKind::Openrouter,
        ProviderKind::Xai,
        ProviderKind::Groq,
        ProviderKind::Deepseek,
        ProviderKind::Mistral,
        ProviderKind::Together,
        ProviderKind::Fireworks,
        ProviderKind::OllamaCloud,
        ProviderKind::OpenCodeGo,
        ProviderKind::OllamaLocal,
        ProviderKind::LmStudio,
        ProviderKind::Vllm,
        ProviderKind::OpenAiCompatible,
    ];

    /// Retired provider kinds that parse for legacy definitions but are
    /// refused for new/updated agents.
    pub fn is_retired(&self) -> bool {
        matches!(self, ProviderKind::KeresLocal)
    }

    /// Kinds served by one shared OpenAI-compatible adapter shape (one
    /// instance per kind, carrying its built-in default base URL).
    pub const OPENAI_COMPAT_KINDS: [ProviderKind; 15] = [
        ProviderKind::OpenAiCompatible,
        ProviderKind::Openai,
        ProviderKind::Openrouter,
        ProviderKind::Xai,
        ProviderKind::Groq,
        ProviderKind::Deepseek,
        ProviderKind::Mistral,
        ProviderKind::Together,
        ProviderKind::Fireworks,
        ProviderKind::OllamaCloud,
        ProviderKind::OpenCodeGo,
        ProviderKind::OllamaLocal,
        ProviderKind::LmStudio,
        ProviderKind::Vllm,
        ProviderKind::KeresLocal,
    ];
}

/// Non-secret provider connection settings. Secrets live exclusively in the
/// OS keyring under `ai::<provider>` (ADR-019 D2); this document never holds
/// key material.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderSettingsDocument {
    pub schema_version: u32,
    /// Base URL override per provider kind. Used to point the
    /// OpenAI-compatible adapter at local/self-hosted endpoints.
    pub base_urls: std::collections::HashMap<String, String>,
    /// Model chosen per provider kind. Without this the runtime took the
    /// FIRST model the provider's catalog listed, which is arbitrary: a
    /// 464-model aggregator led with a flagship that a free account cannot
    /// afford (402) while a working model sat further down the same list
    /// (observed live). The user's choice is authoritative; the catalog is
    /// only ever a fallback. Serde-defaulted so existing settings files keep
    /// parsing.
    #[serde(default)]
    pub models: std::collections::HashMap<String, String>,
    /// Provider used when an agent's bound provider has no usable credentials.
    /// `None` preserves the previous behaviour (first configured provider).
    #[serde(default)]
    pub default_provider: Option<String>,
    /// Optional explicit fallback order after the default. Providers not
    /// listed still participate last, in catalog order.
    #[serde(default)]
    pub fallback_order: Vec<String>,
}

impl Default for ProviderSettingsDocument {
    fn default() -> Self {
        Self {
            schema_version: AGENT_SCHEMA_VERSION,
            base_urls: std::collections::HashMap::new(),
            models: std::collections::HashMap::new(),
            default_provider: None,
            fallback_order: Vec::new(),
        }
    }
}

/// Runtime-enforced execution limits. Defaults are conservative; ceilings are
/// absolute (AGENT_RUNTIME §59: these are hard boundaries). New fields carry
/// serde defaults so Stage 19 definitions (schema v1) keep parsing unchanged.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExecutionLimits {
    pub max_steps: u32,
    pub max_tool_calls: u32,
    pub max_runtime_ms: u64,
    #[serde(default = "default_max_retries")]
    pub max_retries: u32,
    #[serde(default = "default_retry_delay_ms")]
    pub retry_delay_ms: u64,
}

fn default_max_retries() -> u32 {
    MAX_RETRIES_DEFAULT
}

fn default_retry_delay_ms() -> u64 {
    RETRY_DELAY_MS_DEFAULT
}

impl Default for ExecutionLimits {
    fn default() -> Self {
        Self {
            max_steps: MAX_STEPS_DEFAULT,
            max_tool_calls: MAX_TOOL_CALLS_DEFAULT,
            max_runtime_ms: MAX_RUNTIME_MS_DEFAULT,
            max_retries: MAX_RETRIES_DEFAULT,
            retry_delay_ms: RETRY_DELAY_MS_DEFAULT,
        }
    }
}

impl ExecutionLimits {
    /// Clamps a proposed limit into the supported range so no stored
    /// definition can exceed the runtime's hard boundaries.
    #[allow(clippy::too_many_arguments)]
    pub fn sanitized(
        max_steps: u32,
        max_tool_calls: u32,
        max_runtime_ms: u64,
        max_retries: u32,
        retry_delay_ms: u64,
    ) -> Self {
        Self {
            max_steps: max_steps.clamp(1, MAX_STEPS_CEILING),
            max_tool_calls: max_tool_calls.clamp(1, MAX_TOOL_CALLS_CEILING),
            max_runtime_ms: max_runtime_ms.clamp(1_000, MAX_RUNTIME_MS_CEILING),
            max_retries: max_retries.clamp(0, MAX_RETRIES_CEILING),
            retry_delay_ms: retry_delay_ms.clamp(0, RETRY_DELAY_MS_CEILING),
        }
    }
}

/// How much page detail each observation carries (Stage 20 §7; ADR-020).
/// Minimal = URL/title/element-count digest — cheap turns after navigation
/// or waits. Standard = the bounded interactive-element snapshot. Visual
/// (screenshot-to-model) is a documented non-goal until vision input exists.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ObservationLevel {
    /// URL, title, and a structural digest only.
    Minimal,
    /// Bounded interactive-element snapshot with ref ids.
    #[default]
    Standard,
}

impl ObservationLevel {
    pub fn as_str(self) -> &'static str {
        match self {
            ObservationLevel::Minimal => "minimal",
            ObservationLevel::Standard => "standard",
        }
    }
}

/// The persistent agent configuration (schema v1).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AgentDefinition {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
    /// Exactly one bound profile this stage. Multi-profile sets are a later
    /// stage's explicit authorization problem (AGENT_ARCHITECTURE §12).
    pub profile_id: String,
    pub provider_id: ProviderKind,
    pub model: String,
    pub permission_preset: McpAccessPreset,
    pub limits: ExecutionLimits,
    /// Observation detail requested by the loop (Stage 20 §7).
    #[serde(default)]
    pub observation_level: ObservationLevel,
    /// Long-term memory policy (Stage 21, ADR-021). Disabled by default so
    /// existing agents change nothing until the user opts in.
    #[serde(default)]
    pub memory_policy: crate::agent::memory::MemoryPolicy,
    /// Human-approval policy layered under the access-preset ceiling
    /// (Stage 22, ADR-022 D1). Defaults to Balanced so legacy definitions
    /// parse unchanged; the ceiling still applies first either way.
    #[serde(default)]
    pub approval_policy: crate::agent::policy::ApprovalPolicy,
    pub created_at_ms: u64,
    pub updated_at_ms: u64,
    pub schema_version: u32,
}

impl AgentDefinition {
    /// Validates user-controlled fields. Storage-independent so both create
    /// and update paths share exactly one rule set.
    pub fn validate(&self) -> Result<(), crate::errors::KeresError> {
        let name = self.name.trim();
        if name.is_empty() {
            return Err(crate::errors::KeresError::invalid_argument(
                "agent name must not be empty",
            ));
        }
        if name.len() > 100 {
            return Err(crate::errors::KeresError::invalid_argument(
                "agent name must be 100 characters or fewer",
            ));
        }
        if self.description.len() > 500 {
            return Err(crate::errors::KeresError::invalid_argument(
                "agent description must be 500 characters or fewer",
            ));
        }
        if self.profile_id.trim().is_empty() {
            return Err(crate::errors::KeresError::invalid_argument(
                "an agent needs a browser profile",
            ));
        }
        if self.model.trim().is_empty() {
            return Err(crate::errors::KeresError::invalid_argument(
                "an agent needs a model",
            ));
        }
        Ok(())
    }

    /// IPC-safe summary: identifiers and choices only, never paths or
    /// credentials.
    pub fn summary(&self) -> AgentSummary {
        AgentSummary {
            id: self.id.clone(),
            name: self.name.clone(),
            description: self.description.clone(),
            profile_id: self.profile_id.clone(),
            provider_id: self.provider_id,
            model: self.model.clone(),
            permission_preset: self.permission_preset,
            approval_policy: self.approval_policy.clone(),
            created_at_ms: self.created_at_ms,
            updated_at_ms: self.updated_at_ms,
        }
    }
}

/// Wire-shape list item for the frontend.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentSummary {
    pub id: String,
    pub name: String,
    pub description: String,
    pub profile_id: String,
    pub provider_id: ProviderKind,
    pub model: String,
    pub permission_preset: McpAccessPreset,
    pub approval_policy: crate::agent::policy::ApprovalPolicy,
    pub created_at_ms: u64,
    pub updated_at_ms: u64,
}

/// Terminal execution statuses persisted to disk. `Running` exists only in
/// memory; a crash mid-run leaves no record rather than a fake one. The
/// placeholder status inside [`ExecutionRecord::running`] is never persisted
/// and never serialized to the wire (live runs use `ExecutionDescriptor`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExecutionStatus {
    Completed,
    PartialSuccess,
    Failed,
    Cancelled,
    LimitReached,
    /// Global deadline exhausted (distinct from step/tool ceilings).
    TimedOut,
}

/// Structured failure classification (AGENT_RUNTIME §82). Codes stay
/// categorical; messages carry context but never page content or secrets.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FailureCategory {
    ValidationError,
    PermissionDenied,
    ProfileUnavailable,
    BrowserError,
    ModelError,
    NetworkError,
    Cancelled,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FailureInfo {
    pub category: FailureCategory,
    pub code: Option<String>,
    pub message: String,
}

/// One recorded loop step. Metadata only — operation name + outcome. Page
/// content (snapshots, evaluate payloads) is intentionally excluded so
/// execution records cannot become a sensitive-data store (AGENTS.md §22).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StepRecord {
    pub seq: u32,
    pub tool: String,
    pub status: StepStatus,
    pub error_code: Option<String>,
    pub duration_ms: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StepStatus {
    Completed,
    Failed,
    Denied,
}

/// Per-execution model usage, summed from provider-reported figures on every
/// provider call the run makes (loop turns, history summarization, scoped
/// repairs). Totals match provider billing: `input_tokens`/`output_tokens`
/// are exactly what the provider reported. Calls with no usage block count
/// as `unmeasured_calls` instead of being guessed — the UI renders those
/// runs with an explicit `~` rather than a fake exact number.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelUsage {
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub model_calls: u32,
    pub unmeasured_calls: u32,
}

impl ModelUsage {
    /// Folds one provider response into the totals. A response with no
    /// usage figures still counts the call (honest `~`, never zero-fill).
    pub fn note(&mut self, input: Option<u64>, output: Option<u64>) {
        self.model_calls = self.model_calls.saturating_add(1);
        match (input, output) {
            (Some(input), Some(output)) => {
                self.input_tokens = self.input_tokens.saturating_add(input);
                self.output_tokens = self.output_tokens.saturating_add(output);
            }
            (Some(input), None) => {
                self.input_tokens = self.input_tokens.saturating_add(input);
                self.unmeasured_calls = self.unmeasured_calls.saturating_add(1);
            }
            (None, Some(output)) => {
                self.output_tokens = self.output_tokens.saturating_add(output);
                self.unmeasured_calls = self.unmeasured_calls.saturating_add(1);
            }
            (None, None) => {
                self.unmeasured_calls = self.unmeasured_calls.saturating_add(1);
            }
        }
    }

    /// True when every call reported figures — the total is exact.
    pub fn is_exact(&self) -> bool {
        self.unmeasured_calls == 0
    }
}

/// Usage attributed to one (provider, model) pair. Agent executions carry
/// exactly one slice; human replays — which may rotate across providers
/// mid-run — carry one per answering model so each slice prices correctly.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UsageSlice {
    pub provider: String,
    pub model: String,
    pub usage: ModelUsage,
}

impl UsageSlice {
    /// Billed cost for this slice in micro-dollars; `None` = no known
    /// price (tokens still display).
    pub fn cost(&self) -> Option<(u64, bool)> {
        crate::agent::pricing::cost_for_slice(&self.provider, &self.model, &self.usage)
    }
}

/// A finished execution attempt (AGENT_RUNTIME §78 result builder).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExecutionRecord {
    pub execution_id: String,
    pub agent_id: String,
    pub agent_name: String,
    pub goal: String,
    pub status: ExecutionStatus,
    pub started_at_ms: u64,
    pub finished_at_ms: u64,
    pub steps: Vec<StepRecord>,
    /// The agent's own final answer via the `finish` tool, when provided.
    pub result_summary: Option<String>,
    /// Step-by-step run history ("Step 1/8: Opening …", "✓"/"✗" markers).
    /// Structural lines only — never prompts, answers, or page content, so
    /// persisted history cannot become a secret store (AGENTS.md §22).
    /// Empty for executions that predate it (`#[serde(default)]`).
    #[serde(default)]
    pub run_log: Vec<String>,
    pub failure: Option<FailureInfo>,
    pub limit_hit: Option<String>,
    /// Provider-billed tokens this run spent (see [`ModelUsage`]). Zero for
    /// executions that predate tracking and for LLM-free replays.
    #[serde(default)]
    pub usage: ModelUsage,
    /// Model id that billed this run (from the agent definition at finish).
    /// Empty for executions that predate tracking.
    #[serde(default)]
    pub model: String,
    /// Provider wire id (`anthropic`, `openai`, `ollama_local`, …).
    #[serde(default)]
    pub provider: String,
    /// Billed cost in micro-dollars at finish-time list prices
    /// (`crate::agent::pricing`). `None` = model has no known price: the UI
    /// shows tokens only. Never re-priced afterwards.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cost_micro_usd: Option<u64>,
    /// False when the price was approximate (marketplace route) or some
    /// calls reported no usage: the UI renders `~`.
    #[serde(default = "cost_exact_default")]
    pub cost_exact: bool,
}

fn cost_exact_default() -> bool {
    true
}

impl ExecutionRecord {
    /// Live wire shape while an execution runs (never persisted with this
    /// status).
    pub fn running(execution_id: &str, agent: &AgentDefinition, goal: &str) -> Self {
        Self {
            execution_id: execution_id.to_string(),
            agent_id: agent.id.clone(),
            agent_name: agent.name.clone(),
            goal: goal.to_string(),
            status: ExecutionStatus::Completed,
            started_at_ms: crate::runtime::model::now_millis(),
            finished_at_ms: 0,
            steps: Vec::new(),
            result_summary: None,
            run_log: Vec::new(),
            failure: None,
            limit_hit: None,
            usage: ModelUsage::default(),
            model: agent.model.clone(),
            provider: agent.provider_id.as_str().to_string(),
            cost_micro_usd: None,
            cost_exact: true,
        }
    }

    /// Seals provider spend onto a finished record: copies the run's
    /// accumulated usage and prices it once at current list prices.
    pub fn seal_usage(&mut self, provider: ProviderKind, model: &str, usage: &ModelUsage) {
        self.usage = usage.clone();
        self.model = model.to_string();
        self.provider = provider.as_str().to_string();
        match crate::agent::pricing::cost_micro_usd(provider, model, usage) {
            Some((micro, exact)) => {
                self.cost_micro_usd = Some(micro);
                self.cost_exact = exact;
            }
            None => {
                self.cost_micro_usd = None;
                self.cost_exact = usage.is_exact();
            }
        }
    }
}

/// In-memory live state for one running execution.
#[derive(Debug, Clone)]
pub struct RunningExecution {
    pub record: ExecutionRecord,
    /// Set by the worker at its next safe point (cooperative cancellation).
    pub cancel: std::sync::Arc<std::sync::atomic::AtomicBool>,
    /// Set by the worker after persisting its final record; the runtime
    /// sweeps finished entries lazily (threads cannot borrow the map).
    pub done: std::sync::Arc<std::sync::atomic::AtomicBool>,
    /// Live state-machine phase (`agent::state::ExecutionPhase` discriminant)
    /// so `list_running` reflects progress without joining the worker.
    pub phase: std::sync::Arc<std::sync::atomic::AtomicU8>,
    /// User pause request; honored at loop safe points (Stage 22).
    pub pause: std::sync::Arc<std::sync::atomic::AtomicBool>,
    /// Action id of the in-flight automation operation, when any — the
    /// emergency-stop target (Stage 22, ADR-022 D6).
    pub current_action: std::sync::Arc<std::sync::Mutex<Option<String>>>,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> AgentDefinition {
        AgentDefinition {
            id: crate::runtime::id::next_agent_id(),
            name: "Test agent".to_string(),
            description: String::new(),
            profile_id: "profile_1".to_string(),
            provider_id: ProviderKind::OpenAiCompatible,
            model: "gpt-4o-mini".to_string(),
            permission_preset: McpAccessPreset::BrowseAndInteract,
            limits: ExecutionLimits::default(),
            observation_level: ObservationLevel::Standard,
            memory_policy: crate::agent::memory::MemoryPolicy::default(),
            approval_policy: crate::agent::policy::ApprovalPolicy::default(),
            created_at_ms: 1_000,
            updated_at_ms: 1_000,
            schema_version: AGENT_SCHEMA_VERSION,
        }
    }

    #[test]
    fn definition_serializes_camel_case_with_schema_version() {
        let json = serde_json::to_value(sample()).unwrap();
        assert_eq!(json["schemaVersion"], 1);
        assert_eq!(json["profileId"], "profile_1");
        assert_eq!(json["permissionPreset"], "browse_and_interact");
        assert_eq!(json["providerId"], "openai_compatible");
        assert_eq!(json["limits"]["maxSteps"], MAX_STEPS_DEFAULT);
        assert_eq!(json["limits"]["maxRetries"], MAX_RETRIES_DEFAULT);
        assert_eq!(json["observationLevel"], "standard");
    }

    #[test]
    fn execution_run_log_defaults_empty_for_older_records() {
        // History written before run_log existed must read back, not fail.
        let raw = serde_json::json!({
            "executionId": "exec_1", "agentId": "a", "agentName": "n",
            "goal": "g", "status": "completed",
            "startedAtMs": 1, "finishedAtMs": 2, "steps": [],
        });
        let parsed: ExecutionRecord = serde_json::from_value(raw).unwrap();
        assert!(parsed.run_log.is_empty());
        // And a populated log round-trips under camelCase.
        let mut with_log = ExecutionRecord::running("exec_2", &sample(), "g");
        with_log.run_log = vec!["Step 1/1: Opening https://a.example".to_string()];
        let json = serde_json::to_value(&with_log).unwrap();
        assert_eq!(json["runLog"][0], "Step 1/1: Opening https://a.example");
        let back: ExecutionRecord = serde_json::from_value(json).unwrap();
        assert_eq!(back.run_log.len(), 1);
    }

    #[test]
    fn usage_note_sums_reported_and_flags_unmeasured() {
        let mut usage = ModelUsage::default();
        usage.note(Some(100), Some(20));
        usage.note(Some(50), None);
        usage.note(None, None);
        assert_eq!(usage.model_calls, 3);
        assert_eq!(usage.input_tokens, 150);
        assert_eq!(usage.output_tokens, 20);
        assert_eq!(usage.input_tokens + usage.output_tokens, 170);
        assert_eq!(usage.unmeasured_calls, 2);
        assert!(!usage.is_exact());
        let mut exact = ModelUsage::default();
        exact.note(Some(10), Some(5));
        assert!(exact.is_exact());
    }

    #[test]
    fn seal_usage_prices_once_and_keeps_model() {
        let mut record = ExecutionRecord::running("exec_1", &sample(), "goal");
        let mut usage = ModelUsage::default();
        usage.note(Some(10_000), Some(2_000));
        record.seal_usage(ProviderKind::Anthropic, "claude-sonnet-4-5", &usage);
        assert_eq!(
            (record.usage.input_tokens + record.usage.output_tokens),
            12_000
        );
        assert_eq!(record.model, "claude-sonnet-4-5");
        assert_eq!(record.provider, "anthropic");
        assert_eq!(record.cost_micro_usd, Some(60_000));
        assert!(record.cost_exact);
    }

    #[test]
    fn seal_usage_without_price_keeps_tokens_only() {
        let mut record = ExecutionRecord::running("exec_1", &sample(), "goal");
        let mut usage = ModelUsage::default();
        usage.note(Some(100), Some(50));
        record.seal_usage(ProviderKind::Openai, "gpt-99-ultra", &usage);
        assert_eq!(record.cost_micro_usd, None);
        assert_eq!(
            (record.usage.input_tokens + record.usage.output_tokens),
            150
        );
    }

    #[test]
    fn strict_rejects_unknown_fields_and_wrong_schema() {
        let raw = serde_json::json!({
            "id": "agent_1", "name": "x", "profileId": "p",
            "providerId": "anthropic", "model": "m",
            "permissionPreset": "observe_only",
            "limits": {"maxSteps": 5, "maxToolCalls": 5, "maxRuntimeMs": 1000},
            "createdAtMs": 1, "updatedAtMs": 1, "schemaVersion": 99,
            "surprise": true
        });
        let parsed: Result<AgentDefinition, _> = serde_json::from_value(raw);
        assert!(parsed.is_err());
    }

    #[test]
    fn validation_requires_name_profile_model() {
        let mut def = sample();
        assert!(def.validate().is_ok());
        def.name = "  ".to_string();
        assert!(def.validate().is_err());
        def.name = "ok".to_string();
        def.profile_id = String::new();
        assert!(def.validate().is_err());
        def.profile_id = "profile_1".to_string();
        def.model = "".to_string();
        assert!(def.validate().is_err());
    }

    #[test]
    fn limits_sanitize_into_ceiling_bounds() {
        let limits = ExecutionLimits::sanitized(u32::MAX, 0, 1, u32::MAX, u64::MAX);
        assert_eq!(limits.max_steps, MAX_STEPS_CEILING);
        assert_eq!(limits.max_tool_calls, 1);
        assert_eq!(limits.max_runtime_ms, 1_000);
        assert_eq!(limits.max_retries, MAX_RETRIES_CEILING);
        assert_eq!(limits.retry_delay_ms, RETRY_DELAY_MS_CEILING);
    }

    #[test]
    fn stage19_definitions_without_new_fields_still_parse() {
        let raw = serde_json::json!({
            "id": "agent_1", "name": "legacy", "profileId": "p",
            "providerId": "anthropic", "model": "m",
            "permissionPreset": "observe_only",
            "limits": {"maxSteps": 5, "maxToolCalls": 5, "maxRuntimeMs": 1000},
            "createdAtMs": 1, "updatedAtMs": 1, "schemaVersion": 1
        });
        let parsed: AgentDefinition = serde_json::from_value(raw).unwrap();
        assert_eq!(parsed.limits.max_retries, MAX_RETRIES_DEFAULT);
        assert_eq!(parsed.limits.retry_delay_ms, RETRY_DELAY_MS_DEFAULT);
        // Observation level defaulted in when absent.
        assert_eq!(parsed.observation_level, ObservationLevel::Standard);
        // Stage 21: memory policy defaults to disabled.
        assert!(!parsed.memory_policy.enabled);
        // Stage 22: approval policy defaults to Balanced with no rules.
        assert_eq!(
            parsed.approval_policy,
            crate::agent::policy::ApprovalPolicy::default()
        );
    }

    #[test]
    fn approval_policy_round_trips_on_the_definition() {
        let mut def = sample();
        def.approval_policy = crate::agent::policy::ApprovalPolicy {
            preset: crate::agent::policy::ApprovalPreset::Safe,
            overrides: Default::default(),
            domains: crate::agent::policy::DomainRules {
                allowed: vec!["example.com".to_string()],
                blocked: vec!["evil.test".to_string()],
            },
        };
        let json = serde_json::to_value(&def).unwrap();
        assert_eq!(json["approvalPolicy"]["preset"], "safe");
        assert_eq!(json["approvalPolicy"]["domains"]["blocked"][0], "evil.test");
        let parsed: AgentDefinition = serde_json::from_value(json).unwrap();
        assert_eq!(parsed, def);
    }

    #[test]
    fn memory_policy_round_trips_on_the_definition() {
        let mut def = sample();
        def.memory_policy = crate::agent::memory::MemoryPolicy {
            enabled: true,
            retention: crate::agent::memory::model::RetentionPreset::Days90,
        };
        let json = serde_json::to_value(&def).unwrap();
        assert_eq!(json["memoryPolicy"]["enabled"], true);
        assert_eq!(json["memoryPolicy"]["retention"], "days_90");
        let parsed: AgentDefinition = serde_json::from_value(json).unwrap();
        assert_eq!(parsed.memory_policy, def.memory_policy);
    }

    #[test]
    fn provider_kinds_round_trip_as_snake_case() {
        for kind in [
            ProviderKind::Mock,
            ProviderKind::OpenAiCompatible,
            ProviderKind::Anthropic,
            ProviderKind::Google,
        ] {
            let json = serde_json::to_string(&kind).unwrap();
            let back: ProviderKind = serde_json::from_str(&json).unwrap();
            assert_eq!(back, kind);
        }
        assert_eq!(
            serde_json::to_string(&ProviderKind::OpenAiCompatible).unwrap(),
            "\"openai_compatible\""
        );
    }
}
