//! Agent runtime events (Stages 19–20).
//!
//! Emitted on `agent://event`. Payloads carry identifiers, tool names,
//! statuses, and durations — never goals' page content, snapshots, prompts,
//! model responses, or credentials (AGENTS.md §22; ADR-019 D5, ADR-020 D4).

use std::sync::RwLock;

use serde::Serialize;

use crate::agent::model::{ExecutionStatus, ModelUsage, ObservationLevel};

pub const AGENT_EVENT_CHANNEL: &str = "agent://event";

#[derive(Debug, Clone, Serialize)]
#[serde(
    tag = "type",
    rename_all = "SCREAMING_SNAKE_CASE",
    rename_all_fields = "camelCase"
)]
pub enum AgentEvent {
    ExecutionStarted {
        execution_id: String,
        agent_id: String,
        profile_id: String,
    },
    /// The execution state machine moved (`ExecutionPhase` label).
    PhaseChanged { execution_id: String, phase: String },
    /// One bounded reasoning turn began.
    TurnStarted { execution_id: String, seq: u32 },
    /// An observation was produced for this turn.
    ObservationCreated {
        execution_id: String,
        seq: u32,
        level: ObservationLevel,
    },
    /// The provider call finished successfully for this turn.
    ModelCompleted {
        execution_id: String,
        seq: u32,
        duration_ms: u64,
    },
    StepFinished {
        execution_id: String,
        seq: u32,
        tool: String,
        status: crate::agent::model::StepStatus,
        duration_ms: u64,
    },
    /// A tool call was requested by the model (before authorization).
    ToolRequested {
        execution_id: String,
        seq: u32,
        tool: String,
    },
    /// A bounded recovery attempt began (retry wait / session reconnect).
    RecoveryStarted { execution_id: String, attempt: u32 },
    /// A recovery attempt ended; `outcome` is `recovered` | `failed`.
    RecoveryCompleted {
        execution_id: String,
        attempt: u32,
        outcome: String,
    },
    ExecutionFinished {
        execution_id: String,
        agent_id: String,
        status: ExecutionStatus,
        error_code: Option<String>,
        /// Provider-billed totals for this run (exact provider figures).
        usage: ModelUsage,
        /// Billed cost in micro-dollars; `None` = no known price.
        cost_micro_usd: Option<u64>,
        cost_exact: bool,
    },
    /// A model-proposed memory passed the admission gate (Stage 21). Carries
    /// ids only — never item content.
    MemorySaved {
        execution_id: String,
        agent_id: String,
        memory_id: String,
        /// `true` when newly stored, `false` when it reinforced a duplicate.
        created: bool,
    },
    /// The admission gate refused a model-proposed save. `reason_code` is
    /// the stable error code (disabled / secret / rate / full / invalid).
    MemoryDenied {
        execution_id: String,
        agent_id: String,
        reason_code: String,
    },
    /// The user deleted one memory item via IPC.
    MemoryDeleted { agent_id: String, memory_id: String },
    /// The user cleared an agent's whole store; `count` items removed.
    MemoryCleared { agent_id: String, count: u32 },
    // --- Stage 22: permissions & human-in-the-loop ---------------------------
    /// The permission engine resolved ASK and created an approval request.
    /// `reason` is the policy reason label — never page content or payloads
    /// (previews live only in the IPC approval request object).
    ApprovalRequested {
        execution_id: String,
        agent_id: String,
        approval_id: String,
        tool: String,
        risk: String,
        reason: String,
    },
    /// An approval request reached a terminal state (`approved` | `denied` |
    /// `expired` | `cancelled`).
    ApprovalResolved {
        execution_id: String,
        agent_id: String,
        approval_id: String,
        outcome: String,
    },
    /// The user paused the execution at a safe point.
    ExecutionPaused { execution_id: String },
    /// The user resumed a paused execution.
    ExecutionResumed { execution_id: String },
}

pub type AgentEventSubscriber = Box<dyn Fn(&AgentEvent) + Send + Sync>;

/// Fan-out bus mirroring the session/profile event buses. There is no
/// unsubscribe because interface layers own one pump for the app lifetime
/// (Stage 12 lesson).
#[derive(Default)]
pub struct AgentEventBus {
    subscribers: RwLock<Vec<AgentEventSubscriber>>,
}

impl AgentEventBus {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn subscribe(&self, subscriber: AgentEventSubscriber) {
        self.subscribers
            .write()
            .expect("agent event subscribers lock")
            .push(subscriber);
    }

    pub fn publish(&self, event: AgentEvent) {
        let subscribers = self
            .subscribers
            .read()
            .expect("agent event subscribers lock");
        for subscriber in subscribers.iter() {
            subscriber(&event);
        }
    }
}
