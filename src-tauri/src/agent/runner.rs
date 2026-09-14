//! Agent run loop — the Runner (ADR-028, step 2).
//!
//! Everything the turn loop needs to orchestrate a bounded agent run lives
//! here: the [`LoopIo`] seam (production `RunContext` in `agent::runtime`
//! implements it; hermetic fakes implement it in tests), the [`LoopOutcome`]
//! vocabulary, and [`run_agent_loop`] itself — limits, phases, retries,
//! backoff, history budgeting, completion detection. Runtime-specific
//! machinery (browser sessions, snapshots, the permission pipeline, tool
//! handlers, replay) stays in `agent::runtime`; loop-behavior policy lives
//! in `agent::run_guardrails`; task-phase milestones in
//! `agent::specialists`.
//!
//! Step-2 move is behavior-neutral: the code is byte-identical to the loop
//! that lived in `agent::runtime`, and the hermetic suite pins it.

use std::time::{Duration, Instant};

use crate::agent::model::{
    ExecutionLimits, ExecutionRecord, ObservationLevel, StepRecord, StepStatus,
};
use crate::agent::provider::{ChatMessage, ChatResponse, NormalizedToolCall, ToolSpec};
use crate::agent::run_guardrails::{
    is_probe_tool, FailurePolicy, GuardVerdict, ProbePolicy, SamePagePolicy, StallPolicy,
};
use crate::agent::specialists::{is_interacting_tool, TaskPhase, NAVIGATE_FALLTHROUGH_TURNS};
use crate::agent::state::ExecutionPhase;
use crate::agent::{events::AgentEvent, tools};
use crate::config::McpAccessPreset;
use crate::errors::KeresError;

use super::runtime::{
    enforce_history_budget, host_of_url, is_permission_denial, preset_line, remaining_ms,
    remaining_secs, truncate_chars,
};

/// Prefix identifying a collapsed repeat observation (small-model round).
/// Production observe() emits it with an always-visible ref digest; the
/// loop counts these to power the deterministic stall breaker.
pub(crate) const UNCHANGED_MARKER: &str = "[observation unchanged since the previous step.";
/// Context bounds: observations are truncated so a huge page cannot exhaust
/// memory or provider context (AGENT_RUNTIME §70/§71).
pub(crate) const MAX_OBSERVATION_CHARS: usize = 6_000;

/// Consecutive auto-only turns (no model turn in between) before the loop
/// forces a model turn. The deterministic scaffolding is a bootstrap, not a
/// driver — this guarantees a healthy model always gets to act even if a
/// scaffolding guard ever misfires again.
const MAX_CONSECUTIVE_AUTO_TURNS: u32 = 8;
/// Blank model turns (no text, no tool calls) tolerated before the run ends.
/// Throttled providers return contentless completions; one blank turn must
/// not kill a healthy run (observed live).
pub(crate) const MAX_EMPTY_TURNS: u32 = 2;
/// Reprompt after a blank turn: short, directive, no new information.
const EMPTY_TURN_NUDGE: &str = "[system] Your last reply was empty. Reply now with exactly one tool call toward the goal, or call finish with your summary.";
/// Provider 429 (rate-limited) retries: three escalating attempts at a 10 s
/// base (10 s → 20 s → 40 s) ride a dedicated budget so a burst of small-model
/// turns survives free-tier throttling without eating the generic retry budget.
const RATE_LIMIT_MAX_RETRIES: u32 = 3;
const RATE_LIMIT_BACKOFF_MS: u64 = 10_000;
/// Backoff shaping for provider/session retries.
const BACKOFF_MAX_MS: u64 = 10_000;
const BACKOFF_SLEEP_SLICE_MS: u64 = 50;
/// Hard ceiling for one model completion round-trip (ADR-020 D3).
const MODEL_TIMEOUT_CEILING_SECS: u64 = 120;
/// History budget derived from the declared context window (conservative
/// default when unknown; hard ceiling regardless of declarations).
const CONTEXT_RESERVE_TOKENS: u64 = 4_096;
const CONTEXT_BUDGET_CEILING_TOKENS: usize = 32_000;
const CONTEXT_BUDGET_FALLBACK_TOKENS: usize = 12_000;
const CONTEXT_BUDGET_FLOOR_TOKENS: usize = 2_000;

/// Control-plane finish tool (short alias; the catalog owns the definition).
pub(crate) const FINISH: &str = tools::FINISH_TOOL;

// --- LoopIo: the seam between orchestration and the world -------------------

/// Everything the loop core needs from the outside. Implemented by
/// RunContext (production, in `agent::runtime`) and scripted fakes
/// (hermetic tests).
pub(crate) trait LoopIo {
    fn cancelled(&self) -> bool;

    /// Whether the user requested a pause. Checked at loop safe points;
    /// `false` by default so tests that never pause need no override.
    fn pause_flag(&self) -> bool {
        false
    }

    /// Validates + applies a phase transition (rejecting invalid ones) and
    /// publishes the change.
    fn enter_phase(&mut self, to: ExecutionPhase);

    /// Produces the current observation text at the requested level.
    fn observe(&mut self, level: ObservationLevel) -> String;

    /// One provider completion round-trip. The caller derives the timeout
    /// from the remaining deadline; implementations must honor it.
    fn complete(
        &mut self,
        messages: Vec<ChatMessage>,
        tool_specs: &[ToolSpec],
        timeout_secs: u64,
    ) -> Result<ChatResponse, KeresError>;

    /// Executes one authorized tool call; returns serialized observation
    /// data. `remaining_ms` bounds long waits (ADR-020 D3).
    fn invoke_tool(
        &mut self,
        call: &NormalizedToolCall,
        max_tier: crate::mcp::preset::ToolTier,
        remaining_ms: u64,
    ) -> Result<String, KeresError>;

    /// Best-effort restoration of browser liveness (page re-resolution)
    /// after a session interruption. Never retries the action itself.
    fn reconnect(&mut self) -> Result<(), KeresError>;

    /// Publishes a sanitized event (bus + trace in production).
    fn emit(&mut self, event: &AgentEvent);

    // Run-parameter readers (kept narrow so the core never downcasts).
    fn preset(&self) -> McpAccessPreset;
    fn observation_level(&self) -> ObservationLevel;
    fn context_window(&self) -> Option<u64>;
    /// LITE mode for small-context models: compressed tool specs, compact
    /// prompt, short completions. Default off (hermetic fakes unchanged).
    fn lite_mode(&self) -> bool {
        false
    }

    /// Deterministic click executor (Rust-as-hands): returns a synthetic
    /// click call when the goal names an explicit target, a unique confident
    /// element match exists, and policy ALLOWS the click. Executed by the
    /// loop like a model tool call (same permission/audit/step pipeline).
    fn plan_auto_action(&mut self, _goal: &str) -> Option<NormalizedToolCall> {
        None
    }

    /// Current page URL (for the no-progress breaker). `None` when no page
    /// is active or the impl cannot resolve it; the loop then falls back to
    /// observation-text detection only.
    fn page_url(&self) -> Option<String> {
        None
    }

    /// Records that a deterministic click on `ref_id` completed (prevents
    /// repeat clicks on the same target).
    fn note_auto_action(&mut self, _ref_id: &str) {}
    /// A form submit completed since the last turn boundary (consumed on
    /// read). Drives the INTERACT → VERIFY specialist transition. Default
    /// false so hermetic fakes stay unchanged.
    fn take_submit_completed(&mut self) -> bool {
        false
    }
    /// Recording/playback: append the terminal `finish` call to any active
    /// task recording. Default no-op so hermetic fakes stay unchanged.
    fn note_finish(&mut self, _summary: &str, _success: bool) {}
    fn execution_id(&self) -> String;
    fn goal(&self) -> String;

    // Stage 21 seams (ADR-021). Memory is a capability beside the loop; the
    // core only sees rendered text and tool results.
    /// The `<retrieved_memory>` block for this run's goal — empty when
    /// memory is disabled, unavailable, or has no relevant items.
    fn memory_context(&self) -> String;

    /// Condenses evicted history into a short handoff note (one bounded
    /// provider call). `None` = use the static marker instead.
    fn summarize_history(&mut self, evicted: &[ChatMessage], deadline: Instant) -> Option<String>;
}

#[derive(Debug)]
pub(crate) enum LoopOutcome {
    Finished,
    FinishedWithSummary { summary: String, success: bool },
    Cancelled,
    TimedOut,
    LimitReached(&'static str),
    FinalText(String),
}

/// The Stage 20 orchestration core. Pure control flow: limits, phases,
/// retries/backoff, timeout derivation, history management, completion
/// detection. All I/O goes through [`LoopIo`].
pub(crate) fn run_agent_loop(
    io: &mut dyn LoopIo,
    record: &mut ExecutionRecord,
    limits: &ExecutionLimits,
    deadline: Instant,
) -> Result<LoopOutcome, KeresError> {
    let preset = io.preset();
    let max_tier = crate::mcp::preset::max_tool_tier(preset);
    let observation_level = io.observation_level();
    let context_budget = context_budget_tokens(io.context_window());
    let retry_delay_ms = limits.retry_delay_ms;
    let execution_id = io.execution_id();
    let goal_text = goal_message_for(io);
    // Stage 21: relevant long-term memory rides the goal message so it is
    // visible in every turn's context and survives compaction alongside it.
    let memory_block = io.memory_context();
    let goal_text = if memory_block.is_empty() {
        goal_text
    } else {
        format!("{goal_text}\n\n{memory_block}")
    };

    // Tier filtering mirrors MCP tools/list: tools above the preset are
    // not even offered to the model (defense in depth; the pipeline
    // enforces underneath regardless). LITE mode compresses prose AND drops
    // memory/workspace tools so a tiny model only chooses among browser
    // actions + finish (evidence: 0.5B could not pick `navigate` among the
    // full ~20-tool catalog on a live run).
    let lite = io.lite_mode();
    let tool_specs: Vec<ToolSpec> = tools::catalog()
        .into_iter()
        .filter(|tool| tool.tier <= max_tier)
        .filter(|tool| {
            !lite
                || (tool.name != crate::agent::memory::MEMORY_SEARCH_TOOL
                    && tool.name != crate::agent::memory::MEMORY_SAVE_TOOL
                    && !tools::is_workspace_tool(tool.name)
                    && !tools::is_connector_tool(tool.name))
        })
        .map(|tool| {
            if lite {
                ToolSpec {
                    name: tool.name.to_string(),
                    description: tools::lite_description(tool.description),
                    parameters: tools::lite_parameters(&tool.parameters),
                }
            } else {
                ToolSpec {
                    name: tool.name.to_string(),
                    description: tool.description.to_string(),
                    parameters: tool.parameters,
                }
            }
        })
        .collect();

    io.enter_phase(ExecutionPhase::Running);
    let mut history: Vec<ChatMessage> = vec![ChatMessage::user(goal_text)];
    let mut retry_budget_left = limits.max_retries;
    let mut retries_used: u32 = 0;
    // Dedicated budget for provider 429s (separate from the generic transient
    // retry budget): free tiers throttle bursts for tens of seconds, which the
    // small generic budget cannot cover.
    let mut rate_limit_retries_left: u32 = RATE_LIMIT_MAX_RETRIES;
    let mut unchanged_streak: u32 = 0;
    let mut stall_directed = false;
    // Consecutive failed steps of the SAME tool (small-model loop breaker).
    let mut failure_streak: u32 = 0;
    let mut last_failed_tool: Option<String> = None;
    let mut failure_directed = false;
    // No-progress breaker: consecutive turns stuck on the SAME page with only
    // observation/evaluate churn and no navigation. The snapshot-based
    // unchanged detector never fires when a site's content keeps changing
    // (e.g. emailnator generating new addresses), so the model can burn its
    // whole budget re-observing one page. Track the active URL + whether any
    // state-changing action (click/fill/type/navigate/tab) succeeded since.
    let mut same_page_streak: u32 = 0;
    let mut last_page_url: Option<String> = None;
    let mut progress_directed = false;
    // Probe-churn breaker: consecutive MODEL turns whose tool calls are ALL
    // look-only (snapshot/screenshot/evaluate/scroll). Any acting turn
    // (click/fill/wait/navigate/tab/…) or URL change resets it.
    let mut probe_streak: u32 = 0;
    let mut probe_directed = false;
    // Specialist tracker (ADR-028 step 4): NAVIGATE → INTERACT → VERIFY on
    // observable milestones. Advisory only — transitions push an orientation
    // line; no tool is ever gated by phase.
    let mut task_phase = TaskPhase::Navigate;
    let mut model_turns: u32 = 0;
    // Freshest observation text, for the login-wall check when the probe
    // breaker fires (a parked model is usually staring at a login gate).
    // The seed value is never read — the loop always observes before any
    // breaker can fire — hence the targeted allow.
    #[allow(unused_assignments)]
    let mut last_observation = String::new();
    // Blank-turn resilience (see MAX_EMPTY_TURNS): consecutive contentless
    // model turns so far. Any turn with text or tool calls resets it.
    let mut empty_turns: u32 = 0;
    // Deterministic-action circuit breaker: consecutive turns where ONLY the
    // Rust-as-hands scaffolding acted and the model never got a turn. The
    // scaffolding is a bootstrap, not a driver — after this many auto-only
    // turns the loop forces a model turn so a healthy model always gets to
    // act (observed live: auto-navigate ping-pong starved gemma4 for 50/50
    // steps). Generous: legitimate scaffolding chains (submit-after-fill,
    // one emailnator fix, one click) are far shorter.
    let mut consecutive_auto_turns: u32 = 0;

    loop {
        // Hard boundaries before any external call.
        if io.cancelled() {
            return Ok(LoopOutcome::Cancelled);
        }
        // Stage 22: pause takes effect at safe points — before the next
        // observation/turn and before each new tool call.
        if let Some(outcome) = pause_gate(io, deadline) {
            return Ok(outcome);
        }
        if Instant::now() >= deadline {
            return Ok(LoopOutcome::TimedOut);
        }
        if record.steps.len() >= limits.max_steps as usize {
            return Ok(LoopOutcome::LimitReached("step"));
        }
        let tool_calls_used = record
            .steps
            .iter()
            .filter(|step| step.tool != FINISH)
            .count();
        if tool_calls_used >= limits.max_tool_calls as usize {
            return Ok(LoopOutcome::LimitReached("tool call"));
        }
        // A model stuck retrying one failing tool gets one directive, then an
        // honest early finish instead of burning the whole step budget.
        // Policy lives in `agent::run_guardrails` (ADR-028); the loop only
        // keeps the streak and executes the verdict.
        match FailurePolicy::check(
            failure_streak,
            failure_directed,
            last_failed_tool.as_deref(),
        ) {
            Some(GuardVerdict::Direct(text)) => {
                history.push(ChatMessage::user(text.to_string()));
                failure_directed = true;
            }
            Some(GuardVerdict::Finish(summary)) => {
                return Ok(LoopOutcome::FinishedWithSummary {
                    summary,
                    success: false,
                });
            }
            None => {}
        }

        // Observe. Repeat-collapse now happens INSIDE production observe()
        // (marker + ref digest), so the freshest message always carries
        // actionable targets; the loop counts unchanged turns for the
        // deterministic stall breaker (small-model round).
        let seq = record.steps.len() as u32 + 1;
        let observation_message = io.observe(observation_level);
        io.emit(&AgentEvent::ObservationCreated {
            execution_id: execution_id.clone(),
            seq,
            level: observation_level,
        });
        if observation_message.starts_with(UNCHANGED_MARKER) {
            unchanged_streak += 1;
        } else {
            unchanged_streak = 0;
            stall_directed = false;
        }
        history.push(ChatMessage::user(observation_message.clone()));
        last_observation = observation_message;
        // Stall policy (ADR-028): static page, model keeps re-reading it.
        match StallPolicy::check(unchanged_streak, stall_directed) {
            Some(GuardVerdict::Direct(text)) => {
                history.push(ChatMessage::user(text.to_string()));
                stall_directed = true;
            }
            Some(GuardVerdict::Finish(summary)) => {
                return Ok(LoopOutcome::FinishedWithSummary {
                    summary,
                    success: false,
                });
            }
            None => {}
        }

        // No-progress breaker: count turns stuck on the same URL with no
        // state-changing action. A site whose content keeps mutating (temp
        // email generation, live counters) defeats the unchanged detector, so
        // this URL+action heuristic bounds the loop even when the snapshot
        // render keeps changing. Only a URL change or a successful
        // click/fill/type/navigate/tab resets it.
        let page_url_now = io.page_url();
        let url_changed = page_url_now.as_deref() != last_page_url.as_deref();
        if url_changed {
            same_page_streak = 0;
            progress_directed = false;
            probe_streak = 0;
            probe_directed = false;
        } else if last_page_url.is_some() {
            same_page_streak += 1;
        }
        if let Some(url) = page_url_now {
            last_page_url = Some(url);
        }
        // State-changing success earlier this turn resets the churn counter
        // (see `progress_made` below). If the model just observed/evaluated on
        // the same page for N turns, give it a directive, then finish honestly.
        // Policy lives in `agent::run_guardrails` (ADR-028).
        match SamePagePolicy::check(same_page_streak, progress_directed) {
            Some(GuardVerdict::Direct(text)) => {
                history.push(ChatMessage::user(text.to_string()));
                progress_directed = true;
            }
            Some(GuardVerdict::Finish(summary)) => {
                return Ok(LoopOutcome::FinishedWithSummary {
                    summary,
                    success: false,
                });
            }
            None => {}
        }

        // Probe-churn policy (ADR-028): the model keeps LOOKING
        // (snapshot/evaluate/screenshot/scroll only) without acting —
        // typically a login wall or a page with nothing the goal can use.
        // Checked BEFORE the model turn using the streak from previous turns,
        // mirroring the other policies.
        let probe_host = last_page_url
            .as_deref()
            .and_then(host_of_url)
            .unwrap_or_else(|| "the page".to_string());
        match ProbePolicy::check(probe_streak, probe_directed, &probe_host, &last_observation) {
            Some(GuardVerdict::Direct(text)) => {
                history.push(ChatMessage::user(text.to_string()));
                probe_directed = true;
            }
            Some(GuardVerdict::Finish(summary)) => {
                return Ok(LoopOutcome::FinishedWithSummary {
                    summary,
                    success: false,
                });
            }
            None => {}
        }

        // Deterministic click executor (Rust-as-hands): when the goal names
        // an explicit click target, a unique confident element exists, and
        // policy allows the click, execute it NOW through the normal
        // permission/audit/step pipeline instead of waiting for a (weak)
        // model to notice. Skipped while the circuit breaker is tripped so
        // the model is guaranteed turns.
        let auto_goal = io.goal();
        let mut auto_ran = false;
        let auto_suppressed = consecutive_auto_turns >= MAX_CONSECUTIVE_AUTO_TURNS;
        if auto_suppressed {
            log::info!(
                "execution {execution_id}: {consecutive_auto_turns} consecutive auto-only turns; forcing a model turn"
            );
        }
        if !auto_suppressed {
            if let Some(auto_call) = io.plan_auto_action(&auto_goal) {
                auto_ran = true;
                io.emit(&AgentEvent::ToolRequested {
                    execution_id: execution_id.clone(),
                    seq,
                    tool: auto_call.name.clone(),
                });
                io.enter_phase(ExecutionPhase::ExecutingTool);
                let started = Instant::now();
                let auto_result = io.invoke_tool(&auto_call, max_tier, remaining_ms(deadline));
                io.enter_phase(ExecutionPhase::ProcessingResult);
                let duration_ms = started.elapsed().as_millis() as u64;
                let step_index = record.steps.len() as u32 + 1;
                let (status, observation_text) = match &auto_result {
                    Ok(data) => (StepStatus::Completed, data.clone()),
                    Err(error) if is_permission_denial(error.code) => (
                        StepStatus::Denied,
                        format!("{{\"error\":\"{}\"}}", error.message),
                    ),
                    Err(error) => (
                        StepStatus::Failed,
                        format!("{{\"error\":\"{}\"}}", error.message),
                    ),
                };
                if status == StepStatus::Completed {
                    if let Some(ref_id) = auto_call
                        .arguments
                        .get("target")
                        .and_then(|target| target.get("ref"))
                        .and_then(|value| value.as_str())
                    {
                        io.note_auto_action(ref_id);
                    }
                }
                record.steps.push(StepRecord {
                    seq: step_index,
                    tool: auto_call.name.clone(),
                    status,
                    error_code: auto_result
                        .as_ref()
                        .err()
                        .map(|error| error.code.to_string()),
                    duration_ms,
                });
                update_failure_streak(
                    &auto_call.name,
                    status,
                    &mut failure_streak,
                    &mut last_failed_tool,
                    &mut failure_directed,
                );
                io.emit(&AgentEvent::StepFinished {
                    execution_id: execution_id.clone(),
                    seq: step_index,
                    tool: auto_call.name.clone(),
                    status,
                    duration_ms,
                });
                // The deterministic action is a tool call the model never made, so
                // synthesize the assistant `tool_calls` turn it must precede —
                // strict OpenAI-compatible providers pair tool results with their
                // preceding assistant call and reject an orphaned `tool` message.
                history.push(ChatMessage::assistant_with_tool_calls(
                    "",
                    vec![auto_call.clone()],
                ));
                history.push(ChatMessage::tool_result(
                    auto_call.id.clone(),
                    auto_call.name.clone(),
                    truncate_chars(&observation_text, MAX_OBSERVATION_CHARS),
                ));
                if Instant::now() >= deadline {
                    return Ok(LoopOutcome::TimedOut);
                }
                // Deterministic completion (Rust-as-hands): the goal's explicit
                // click request succeeded, so the task is done — finish properly
                // instead of letting a weak model end the run with garbled prose
                // (observed partial_success runs). This ONLY fires for simple
                // single-click goals: a multi-step task must not be declared
                // complete because the auto-clicker pressed one intermediate
                // button (observed live: an emailnator "Generate New" click ended
                // a full nairaland registration run in 15 seconds).
                if status == StepStatus::Completed && is_terminal_click_goal(&io.goal()) {
                    if let Some(ref_id) = auto_call
                        .arguments
                        .get("target")
                        .and_then(|target| target.get("ref"))
                        .and_then(|value| value.as_str())
                    {
                        let summary = format!(
                            "Opened the target page and clicked the requested element \
                             (ref {ref_id}); task complete."
                        );
                        io.note_finish(&summary, true);
                        return Ok(LoopOutcome::FinishedWithSummary {
                            summary,
                            success: true,
                        });
                    }
                }
            }
        }
        // Deterministic fast path: an auto action (e.g. navigate) succeeded —
        // skip the slow model call this turn and re-observe the result.
        // Only on SUCCESS: a failed/denied auto action falls through so the
        // model can react, and the once-only guards stop infinite replanning.
        if auto_ran
            && record
                .steps
                .last()
                .map(|step| step.status == StepStatus::Completed)
                .unwrap_or(false)
        {
            consecutive_auto_turns += 1;
            continue;
        }
        consecutive_auto_turns = 0;

        // Context + one reasoning turn.
        io.emit(&AgentEvent::TurnStarted {
            execution_id: execution_id.clone(),
            seq,
        });

        let retries_before_turn = retries_used;
        io.enter_phase(ExecutionPhase::WaitingForModel);
        let model_started = Instant::now();
        let response: ChatResponse = loop {
            let timeout_secs = remaining_secs(deadline).min(MODEL_TIMEOUT_CEILING_SECS);
            match io.complete(history.clone(), &tool_specs, timeout_secs.max(1)) {
                Ok(response) => {
                    crate::runtime::metrics::global()
                        .record_agent_model_call(response.input_tokens, response.output_tokens);
                    break response;
                }
                // Provider 429s get their own, more generous backoff so a
                // burst of small-model turns does not kill a run: free tiers
                // throttle for tens of seconds, far beyond the generic
                // retry_delay_ms (observed on ollama.com).
                Err(error)
                    if error.code == "PROVIDER_RATE_LIMITED"
                        && rate_limit_retries_left > 0
                        && Instant::now() < deadline =>
                {
                    rate_limit_retries_left -= 1;
                    retries_used += 1;
                    crate::runtime::metrics::global().record_agent_retry();
                    if !backoff_wait(io, retries_used, RATE_LIMIT_BACKOFF_MS, deadline) {
                        return Ok(LoopOutcome::Cancelled);
                    }
                }
                Err(error) if retry_budget_left > 0 && is_retryable(&error) => {
                    retry_budget_left -= 1;
                    retries_used += 1;
                    crate::runtime::metrics::global().record_agent_retry();
                    if !backoff_wait(io, retries_used, retry_delay_ms, deadline) {
                        return Ok(LoopOutcome::Cancelled);
                    }
                }
                Err(error) => return Err(error),
            }
        };
        if retries_used > retries_before_turn {
            io.emit(&AgentEvent::RecoveryCompleted {
                execution_id: execution_id.clone(),
                attempt: retries_used,
                outcome: "recovered".to_string(),
            });
        }
        io.emit(&AgentEvent::ModelCompleted {
            execution_id: execution_id.clone(),
            seq,
            duration_ms: model_started.elapsed().as_millis() as u64,
        });

        // Post-call overrun check: the child could not extend the deadline,
        // but it may have consumed all of it (ADR-020 D3).
        if Instant::now() >= deadline {
            return Ok(LoopOutcome::TimedOut);
        }

        io.enter_phase(ExecutionPhase::ProcessingResult);
        if response.has_tool_calls() {
            // Record the assistant turn WITH its tool calls: strict
            // OpenAI-compatible providers (DeepSeek observed) require every
            // `tool`-role result to reference a preceding assistant
            // `tool_calls` entry. Reasoning models often return only calls
            // with empty text, so the message is pushed regardless of text.
            history.push(ChatMessage::assistant_with_tool_calls(
                response.text.as_deref().unwrap_or(""),
                response.tool_calls.clone(),
            ));
        } else if let Some(text) = response.text.as_deref().filter(|text| !text.is_empty()) {
            history.push(ChatMessage::assistant(text));
        }
        if std::env::var_os("KERES_TEST_REAL_AGENTS").is_some() {
            eprintln!(
                "[agent-dbg] model turn: text={:?} calls={:?}",
                response
                    .text
                    .as_deref()
                    .unwrap_or("")
                    .chars()
                    .take(220)
                    .collect::<String>(),
                response
                    .tool_calls
                    .iter()
                    .map(|call| format!("{} {:?}", call.name, call.arguments))
                    .collect::<Vec<_>>(),
            );
        }

        // No tool calls: prose answer terminates the run honestly.
        if !response.has_tool_calls() {
            // A contentless turn (no text, no calls) is usually a transient
            // provider hiccup — throttled free tiers return blank completions
            // (observed live: two silent turns in a row). Nudge boundedly
            // before giving up so one blank turn cannot end a healthy run.
            if response.text.as_deref().map(str::is_empty).unwrap_or(true) {
                empty_turns += 1;
                if empty_turns <= MAX_EMPTY_TURNS {
                    log::warn!(
                        "execution {execution_id}: empty model turn {empty_turns}/{MAX_EMPTY_TURNS}; reprompting"
                    );
                    history.push(ChatMessage::user(EMPTY_TURN_NUDGE.to_string()));
                    continue;
                }
            }
            return Ok(match response.text {
                Some(text) => LoopOutcome::FinalText(text),
                None => LoopOutcome::Finished,
            });
        }
        empty_turns = 0;

        // Authorize + execute each requested tool call.
        for call in &response.tool_calls {
            if io.cancelled() {
                return Ok(LoopOutcome::Cancelled);
            }
            // Pause before the next action starts (stage vision §12: pause
            // prevents new actions from executing).
            if let Some(outcome) = pause_gate(io, deadline) {
                return Ok(outcome);
            }
            if Instant::now() >= deadline {
                return Ok(LoopOutcome::TimedOut);
            }

            if call.name == FINISH {
                let summary = call
                    .arguments
                    .get("summary")
                    .and_then(|value| value.as_str())
                    .unwrap_or("")
                    .trim()
                    .to_string();
                let success = call
                    .arguments
                    .get("success")
                    .and_then(|value| value.as_bool())
                    .unwrap_or(true);
                io.note_finish(&summary, success);
                return Ok(LoopOutcome::FinishedWithSummary { summary, success });
            }

            io.emit(&AgentEvent::ToolRequested {
                execution_id: execution_id.clone(),
                seq,
                tool: call.name.clone(),
            });
            io.enter_phase(ExecutionPhase::ExecutingTool);
            let remaining_ms_val = remaining_ms(deadline);
            let started = Instant::now();
            let result = io.invoke_tool(call, max_tier, remaining_ms_val);

            // Session-interrupted calls get one bounded reconnect attempt out
            // of the shared budget (ADR-020 D2). The action itself is never
            // auto-retried: the error becomes an observation the model reacts
            // to on the next turn.
            if let Err(error) = &result {
                let interruptable = is_session_interruption(error)
                    && retry_budget_left > 0
                    && !io.cancelled()
                    && Instant::now() < deadline;
                if interruptable {
                    retry_budget_left -= 1;
                    retries_used += 1;
                    crate::runtime::metrics::global().record_agent_retry();
                    io.enter_phase(ExecutionPhase::Recovering);
                    io.emit(&AgentEvent::RecoveryStarted {
                        execution_id: execution_id.clone(),
                        attempt: retries_used,
                    });
                    let reconnected = io.reconnect();
                    io.emit(&AgentEvent::RecoveryCompleted {
                        execution_id: execution_id.clone(),
                        attempt: retries_used,
                        outcome: if reconnected.is_ok() {
                            "recovered".to_string()
                        } else {
                            "failed".to_string()
                        },
                    });
                }
            }

            // Every tool call funnels through result processing, whether it
            // succeeded, failed, or triggered a recovery attempt.
            io.enter_phase(ExecutionPhase::ProcessingResult);
            let duration_ms = started.elapsed().as_millis() as u64;
            let step_index = record.steps.len() as u32 + 1;
            let (status, observation_text) = match &result {
                Ok(data) => (StepStatus::Completed, data.clone()),
                Err(error) if is_permission_denial(error.code) => (
                    StepStatus::Denied,
                    format!("{{\"error\":\"{}\"}}", error.message),
                ),
                Err(error) => (
                    StepStatus::Failed,
                    format!("{{\"error\":\"{}\"}}", error.message),
                ),
            };
            record.steps.push(StepRecord {
                seq: step_index,
                tool: call.name.clone(),
                status,
                error_code: result.as_ref().err().map(|error| error.code.to_string()),
                duration_ms,
            });
            update_failure_streak(
                &call.name,
                status,
                &mut failure_streak,
                &mut last_failed_tool,
                &mut failure_directed,
            );
            // NOTE: the no-progress counter is reset ONLY by a URL change.
            // Same-page clicks/fills are exactly what the breaker must catch
            // (an agent clicking "Generate New" 30 times on emailnator is
            // churn, not progress). Navigation and tab switches change the
            // active page's URL, so the URL-change reset already covers them.
            io.emit(&AgentEvent::StepFinished {
                execution_id: execution_id.clone(),
                seq: step_index,
                tool: call.name.clone(),
                status,
                duration_ms,
            });
            history.push(ChatMessage::tool_result(
                call.id.clone(),
                call.name.clone(),
                truncate_chars(&observation_text, MAX_OBSERVATION_CHARS),
            ));
            if std::env::var_os("KERES_TEST_REAL_AGENTS").is_some() {
                eprintln!(
                    "[agent-dbg] {status:?} {}({:?}): {}",
                    call.name,
                    call.arguments,
                    observation_text.chars().take(220).collect::<String>(),
                );
            }

            enforce_history_budget(io, &mut history, context_budget, deadline);
        }
        // End of a model turn: a turn with ONLY look-only tools extends the
        // probe streak; any acting tool (or finish, which returns above)
        // resets it. Waits reset too — polling for arriving content is an
        // explicit expectation of change, not idle looking.
        if response
            .tool_calls
            .iter()
            .all(|call| is_probe_tool(&call.name))
        {
            probe_streak += 1;
        } else {
            probe_streak = 0;
            probe_directed = false;
        }
        // Specialist milestones (ADR-028 step 4, advisory): phase flips on
        // what the turn ATTEMPTED plus submit completions, never on guesses.
        // The submit flag is consulted only in Interact so a submit landing
        // during Navigate survives into the phase that can use it.
        model_turns += 1;
        let attempted_interaction = response
            .tool_calls
            .iter()
            .any(|call| is_interacting_tool(&call.name));
        let submitted = matches!(task_phase, TaskPhase::Interact) && io.take_submit_completed();
        let next_phase = match task_phase {
            TaskPhase::Navigate
                if attempted_interaction || model_turns >= NAVIGATE_FALLTHROUGH_TURNS =>
            {
                Some(TaskPhase::Interact)
            }
            TaskPhase::Interact if submitted => Some(TaskPhase::Verify),
            _ => None,
        };
        if let Some(phase) = next_phase {
            task_phase = phase;
            if let Some(line) = phase.announcement() {
                history.push(ChatMessage::user(line.to_string()));
            }
        }
        io.enter_phase(ExecutionPhase::Running);
    }
}

fn goal_message_for(io: &dyn LoopIo) -> String {
    goal_message_inline(&io.goal(), io.preset())
}

fn goal_message_inline(goal: &str, preset: McpAccessPreset) -> String {
    format!("Goal: {goal}\n\n{}", preset_line(preset))
}

/// Tracks consecutive failed steps of the SAME tool. A success (or a different
/// tool) resets the streak; a permission denial is NOT counted as a failure
/// loop (the model must see and react to the denial text).
fn update_failure_streak(
    tool: &str,
    status: StepStatus,
    failure_streak: &mut u32,
    last_failed_tool: &mut Option<String>,
    failure_directed: &mut bool,
) {
    match status {
        StepStatus::Failed => {
            if last_failed_tool.as_deref() == Some(tool) {
                *failure_streak += 1;
            } else {
                *last_failed_tool = Some(tool.to_string());
                *failure_streak = 1;
            }
        }
        _ => {
            *last_failed_tool = None;
            *failure_streak = 0;
            *failure_directed = false;
        }
    }
}

/// Bounded backoff between retry attempts, sliced so cancellation stays
/// responsive. Returns `false` when cancelled mid-wait.
fn backoff_wait(io: &mut dyn LoopIo, attempt: u32, base_delay_ms: u64, deadline: Instant) -> bool {
    io.enter_phase(ExecutionPhase::Recovering);
    io.emit(&AgentEvent::RecoveryStarted {
        execution_id: io.execution_id(),
        attempt,
    });
    let shift = attempt.saturating_sub(1).min(16);
    let delay_ms = base_delay_ms
        .saturating_mul(1u64 << shift)
        .min(BACKOFF_MAX_MS);
    let mut waited = 0u64;
    while waited < delay_ms {
        if io.cancelled() {
            return false;
        }
        if Instant::now() >= deadline {
            break;
        }
        let slice = BACKOFF_SLEEP_SLICE_MS.min(delay_ms - waited);
        std::thread::sleep(Duration::from_millis(slice));
        waited += slice;
    }
    io.enter_phase(ExecutionPhase::WaitingForModel);
    true
}

/// Stage 22 pause gate: blocks at a safe point while the user's pause is
/// set, sliced so cancellation stays responsive. Enters `Paused` (the
/// machine permits it exactly from the safe points this gate runs at) and
/// returns to `Running` before the caller continues. Returns
/// `Some(Cancelled)` when cancellation lands mid-pause.
fn pause_gate(io: &mut dyn LoopIo, deadline: Instant) -> Option<LoopOutcome> {
    if !io.pause_flag() {
        return None;
    }
    io.enter_phase(ExecutionPhase::Paused);
    io.emit(&AgentEvent::ExecutionPaused {
        execution_id: io.execution_id(),
    });
    crate::runtime::metrics::global().record_agent_pause();
    while io.pause_flag() && !io.cancelled() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(BACKOFF_SLEEP_SLICE_MS));
    }
    if io.cancelled() {
        return Some(LoopOutcome::Cancelled);
    }
    if Instant::now() >= deadline {
        // Resume formally so the machine exits Paused; the caller then sees
        // the exhausted deadline and resolves TimedOut.
        io.enter_phase(ExecutionPhase::Running);
        return None;
    }
    io.enter_phase(ExecutionPhase::Running);
    io.emit(&AgentEvent::ExecutionResumed {
        execution_id: io.execution_id(),
    });
    None
}

// --- classification helpers -------------------------------------------------

/// Transport-class faults worth one bounded retry: provider connectivity plus
/// interrupted browser sessions. Everything else fails immediately.
fn is_retryable(error: &KeresError) -> bool {
    is_transient_provider_error(error) || is_session_interruption(error)
}

fn is_transient_provider_error(error: &KeresError) -> bool {
    matches!(
        error.code,
        // 429 included: Ollama Cloud throttles bursts of small-model turns;
        // a bounded backoff retry is the correct response, not a fatal error.
        "PROVIDER_NETWORK_ERROR"
            | "PROVIDER_TIMEOUT"
            | "PROVIDER_UNAVAILABLE"
            | "PROVIDER_RATE_LIMITED"
    )
}

fn is_session_interruption(error: &KeresError) -> bool {
    matches!(
        error.code,
        "SESSION_INTERRUPTED" | "ENGINE_BIDI_RESPONSE_TIMEOUT"
    )
}

/// History budget derived from the declared context window (conservative
/// default when unknown; hard ceiling regardless of declarations).
fn context_budget_tokens(window: Option<u64>) -> usize {
    let budget = match window {
        Some(window) => window
            .saturating_sub(CONTEXT_RESERVE_TOKENS)
            .min(CONTEXT_BUDGET_CEILING_TOKENS as u64) as usize,
        None => CONTEXT_BUDGET_FALLBACK_TOKENS,
    };
    budget.clamp(CONTEXT_BUDGET_FLOOR_TOKENS, CONTEXT_BUDGET_CEILING_TOKENS)
}

/// Verbs signalling a multi-step task where one auto-click is NEVER the
/// completion. A goal that mentions any of these must keep running until the
/// model finishes it (deterministic completion only fires for short, simple
/// single-click goals — see `is_terminal_click_goal`).
const MULTI_STEP_VERBS: [&str; 25] = [
    "create",
    "register",
    "signup",
    "sign up",
    "fill",
    "save",
    "write",
    "submit",
    "login",
    "log in",
    "logout",
    "log out",
    "tab",
    "after",
    "then",
    "upload",
    "buy",
    "order",
    "book",
    "configure",
    "setup",
    "search",
    "wait",
    "extract",
    "check",
];

/// Whether a goal is a single-action "click X" request that a successful
/// deterministic click fully satisfies. Multi-line, long, or multi-step goals
/// return false so the run continues (a registration/save flow is NOT done
/// because the auto-clicker pressed one button along the way).
pub(crate) fn is_terminal_click_goal(goal: &str) -> bool {
    if goal.contains('\n') || goal.chars().count() > 140 {
        return false;
    }
    let lower = goal.to_lowercase();
    !MULTI_STEP_VERBS.iter().any(|verb| lower.contains(verb))
}
