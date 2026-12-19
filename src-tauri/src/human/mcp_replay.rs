//! MCP workflow replay — saved recordings as callable agent skills.
//!
//! An MCP agent driving every step itself burns tokens re-discovering what a
//! recording already knows. These tools invert that: `workflow_list` /
//! `workflow_get` let the agent find a recorded workflow, and
//! `workflow_replay` executes it server-side through the same
//! [`crate::human::playback::playback_recording_with_ai`] driver the desktop
//! uses — deterministic Tier-1 fast replay with per-step resilience, restarts,
//! and optional skips. Model repair is intentionally off here (`ai_manager:
//! None`): the calling agent is itself the Tier-2/3 repair layer and receives
//! a structured failure (failed step + error + what completed) to work with.
//!
//! Safety boundaries (AGENTS.md §15, §19):
//! - Replay runs only inside an MCP-owned (`ApiClient`) session and only when
//!   the session's profile matches the recording's profile. Cross-profile and
//!   desktop-user sessions are refused — never adopt foreign permissions.
//! - Step `value`s (fills, URLs typed, uploads) are redacted from `get`
//!   responses: the agent needs structure to decide, not secrets to read.
//! - Extracted variables leave the runtime ONLY through the explicit
//!   `return_variables` allow-list. Everything else stays server-side.
//! - Recordings containing `Ai` steps are refused with a naming error: they
//!   need a provider-wired desktop replay, not a provider-less tool call.

use std::collections::HashMap;
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::automation::manager::AutomationManager;
use crate::errors::KeresError;
use crate::human::playback::{playback_recording_with_ai, PlaybackRunOptions};
use crate::human::recording::{HumanRecording, HumanRecordingStore, HumanStepKind};
use crate::session::manager::SessionManager;
use crate::session::model::{PageState, SessionDescriptor, SessionOwner};

/// Slim workflow metadata for agents: structure and provenance, never step
/// values or filesystem paths (AGENTS.md §15).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkflowSummary {
    pub recording_id: String,
    pub name: String,
    pub profile_id: String,
    pub engine: Option<String>,
    pub status: String,
    pub steps: usize,
    pub variables: Vec<String>,
    pub warnings: Vec<String>,
    pub created_at_ms: u64,
    pub updated_at_ms: u64,
}

pub fn summarize(recording: &HumanRecording) -> WorkflowSummary {
    WorkflowSummary {
        recording_id: recording.recording_id.clone(),
        name: recording.name.clone(),
        profile_id: recording.profile_id.clone(),
        engine: recording.engine.clone(),
        status: recording.status.clone(),
        steps: recording.steps.len(),
        variables: recording.variable_names(),
        warnings: recording.warnings.clone(),
        created_at_ms: recording.created_at_ms,
        updated_at_ms: recording.updated_at_ms,
    }
}

/// Full step structure with secret-bearing fields redacted: fill/type/select/
/// upload `value`s and multi-select `meta["values"]` never leave the runtime
/// through `workflow_get`. Replay executes server-side with the real values.
pub fn redacted_detail(recording: &HumanRecording) -> HumanRecording {
    let mut detail = recording.clone();
    for step in &mut detail.steps {
        if step.value.is_some() {
            step.value = Some("[redacted]".to_string());
        }
        if let Some(values) = step.meta.get_mut("values") {
            let _ = std::mem::replace(values, "[redacted]".to_string());
        }
    }
    detail
}

/// Sequence numbers of `Ai` steps: provider-wired steps a provider-less MCP
/// replay cannot execute honestly.
pub fn ai_step_seqs(recording: &HumanRecording) -> Vec<u32> {
    recording
        .steps
        .iter()
        .filter(|s| s.kind == HumanStepKind::Ai)
        .map(|s| s.seq)
        .collect()
}

/// Keeps only the explicitly requested variables that the run produced.
/// Everything else stays server-side (§19: no secret exfiltration by default).
pub fn select_return_vars(
    all: &HashMap<String, String>,
    requested: &[String],
) -> HashMap<String, String> {
    requested
        .iter()
        .filter_map(|name| all.get(name).map(|value| (name.clone(), value.clone())))
        .collect()
}

/// Arguments for one server-side workflow run.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkflowReplayRequest {
    pub recording_id: String,
    pub session_id: String,
    pub page_id: Option<String>,
    pub variables: HashMap<String, String>,
    pub return_variables: Vec<String>,
}

/// Structured outcome: enough for the calling agent to continue (values it
/// asked for), repair (failed step + error), or report (counts + warnings).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkflowReplayOutcome {
    pub completed: usize,
    pub total: usize,
    pub failed_step: Option<u32>,
    pub error: Option<String>,
    pub variables: HashMap<String, String>,
    pub repaired: usize,
    pub skipped: usize,
    pub restarted: usize,
    pub recording_warnings: Vec<String>,
}

/// Pure replay guards, separated from the driver so they stay hermetically
/// testable: MCP-owned session only, same profile, no provider-needing steps.
pub fn check_replay_guards(
    session: &SessionDescriptor,
    recording: &HumanRecording,
) -> Result<(), KeresError> {
    if !matches!(&session.owner, SessionOwner::ApiClient { .. }) {
        return Err(KeresError::session_permission_denied(
            "another owner",
            "replay workflows only inside MCP-owned sessions; open the profile with browser_open first",
        ));
    }
    match &session.profile_id {
        Some(profile_id) if *profile_id == recording.profile_id => {}
        _ => {
            return Err(KeresError::invalid_argument(format!(
                "workflow '{}' belongs to profile '{}' and cannot replay in this session's profile",
                recording.recording_id, recording.profile_id,
            )));
        }
    }
    let ai_steps = ai_step_seqs(recording);
    if !ai_steps.is_empty() {
        return Err(KeresError::invalid_argument(format!(
            "workflow '{}' contains AI steps (seq {:?}) that need a provider-wired desktop replay",
            recording.recording_id, ai_steps,
        )));
    }
    Ok(())
}

/// Loads, guards, and replays one recording inside an MCP-owned session.
/// Unknown ids surface the store's `HUMAN_RECORDING_NOT_FOUND`; every other
/// guard comes from [`check_replay_guards`].
pub fn run_workflow(
    automation: &Arc<AutomationManager>,
    sessions: &SessionManager,
    store: &HumanRecordingStore,
    request: &WorkflowReplayRequest,
) -> Result<WorkflowReplayOutcome, KeresError> {
    let recording = store.load(&request.recording_id)?;
    let session = sessions.get_session(&request.session_id)?;
    check_replay_guards(&session, &recording)?;

    // Page resolution mirrors the MCP `resolve_page` rule: explicit page wins
    // when it exists, otherwise the first ready/active page, else the first.
    let pages = sessions.list_pages(&request.session_id)?;
    let page_id = match &request.page_id {
        Some(wanted) => pages
            .iter()
            .find(|p| &p.page_id == wanted)
            .map(|p| p.page_id.clone())
            .ok_or_else(|| KeresError::page_not_found(wanted))?,
        None => pages
            .iter()
            .find(|p| matches!(p.state, PageState::Ready | PageState::Active))
            .or_else(|| pages.first())
            .map(|p| p.page_id.clone())
            .ok_or_else(|| KeresError::page_not_found("the session has no open pages"))?,
    };

    let total = recording.steps.len();
    // MCP replay has no Composio handle on its backend seam: "AI decides"
    // steps there answer from text only, exactly as before. Desktop replay
    // (commands::human) wires the manager, so interactive users get the
    // services path.
    let result = playback_recording_with_ai(
        &recording,
        automation,
        sessions,
        &request.session_id,
        &page_id,
        None,
        &request.variables,
        None,
        None,
        &PlaybackRunOptions::default(),
    );
    let repaired = result
        .ai_fixes
        .iter()
        .filter(|f| f.kind == "repaired")
        .count();
    let skipped = result
        .ai_fixes
        .iter()
        .filter(|f| f.kind == "skipped")
        .count();
    Ok(WorkflowReplayOutcome {
        completed: result.completed,
        total,
        failed_step: result.failed_step,
        error: result.error,
        variables: select_return_vars(&result.variables, &request.return_variables),
        repaired,
        skipped,
        restarted: result.restarts,
        recording_warnings: recording.warnings.clone(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::human::recording::{HumanRecordingStore, HumanStep, HumanStepKind};
    use crate::runtime::model::Engine;
    use crate::session::model::{SessionCapabilities, SessionState};
    use std::collections::BTreeMap;

    fn step(kind: HumanStepKind, seq: u32) -> HumanStep {
        HumanStep {
            dynamic: None,
            alert: None,
            seq,
            kind,
            label: None,
            selector: None,
            locator: None,
            tag: None,
            role: None,
            name: None,
            text: None,
            value: None,
            url: None,
            variable: None,
            attribute: None,
            key: None,
            condition: None,
            resilience: None,
            page_url: None,
            frame_selector: None,
            meta: BTreeMap::new(),
            transform: None,
            script: None,
            run_recording: None,
        }
    }

    fn recording() -> HumanRecording {
        let mut rec = HumanRecording {
            schema_version: 2,
            recording_id: "hrec_test".into(),
            name: "Checkout".into(),
            profile_id: "p1".into(),
            engine: Some("chromium".into()),
            status: "completed".into(),
            created_at_ms: 1,
            updated_at_ms: 2,
            duration_ms: 3,
            steps: vec![],
            ai_fix_budget: None,
            warnings: vec!["setCookie has no replayable form".into()],
        };
        let mut fill = step(HumanStepKind::Fill, 1);
        fill.selector = Some("#pw".into());
        fill.value = Some("s3cret".into());
        let mut extract = step(HumanStepKind::Extract, 2);
        extract.selector = Some("#link".into());
        extract.variable = Some("confirmation".into());
        rec.steps.push(fill);
        rec.steps.push(extract);
        rec
    }

    #[test]
    fn summary_carries_metadata_but_no_values() {
        let summary = summarize(&recording());
        assert_eq!(summary.recording_id, "hrec_test");
        assert_eq!(summary.steps, 2);
        assert_eq!(summary.variables, vec!["confirmation".to_string()]);
        assert_eq!(summary.warnings.len(), 1);
        let json = serde_json::to_value(&summary).expect("json");
        assert!(json.get("value").is_none());
        assert_eq!(json["profileId"], "p1");
    }

    #[test]
    fn detail_redacts_values_but_keeps_structure() {
        let detail = redacted_detail(&recording());
        assert_eq!(detail.steps[0].value.as_deref(), Some("[redacted]"));
        assert_eq!(detail.steps[0].selector.as_deref(), Some("#pw"));
        assert_eq!(detail.steps[1].variable.as_deref(), Some("confirmation"));
    }

    #[test]
    fn ai_steps_are_detected_by_seq() {
        let mut rec = recording();
        assert!(ai_step_seqs(&rec).is_empty());
        let mut ai = step(HumanStepKind::Ai, 7);
        ai.variable = Some("answer".into());
        rec.steps.push(ai);
        assert_eq!(ai_step_seqs(&rec), vec![7]);
    }

    #[test]
    fn return_vars_allow_list_filters() {
        let all: HashMap<String, String> =
            [("a".to_string(), "1".to_string())].into_iter().collect();
        let out = select_return_vars(&all, &["a".to_string(), "missing".to_string()]);
        assert_eq!(out.len(), 1);
        assert_eq!(out["a"], "1");
        assert!(select_return_vars(&all, &[]).is_empty());
    }

    #[test]
    fn store_round_trip_preserves_warnings() {
        let dir = tempfile::tempdir().expect("tempdir");
        let store = HumanRecordingStore::new(dir.path().to_path_buf());
        store.save(&recording()).expect("save");
        let loaded = store.load("hrec_test").expect("load");
        assert_eq!(loaded.warnings.len(), 1);
        assert_eq!(summarize(&loaded).steps, 2);
    }

    fn mcp_session(profile_id: Option<&str>) -> SessionDescriptor {
        SessionDescriptor {
            session_id: "s1".to_string(),
            runtime_id: "rt".to_string(),
            profile_id: profile_id.map(str::to_string),
            engine: Engine::Chromium,
            state: SessionState::Ready,
            owner: SessionOwner::ApiClient {
                id: "mcp_test".to_string(),
            },
            capabilities: SessionCapabilities::for_engine(Engine::Chromium),
            page_count: 1,
            created_at_ms: 1,
            started_at_ms: Some(1),
            last_activity_at_ms: 1,
        }
    }

    #[test]
    fn guards_accept_matching_mcp_session() {
        let session = mcp_session(Some("p1"));
        check_replay_guards(&session, &recording()).expect("accept");
    }

    #[test]
    fn guards_reject_desktop_owned_sessions() {
        let mut session = mcp_session(Some("p1"));
        session.owner = SessionOwner::User { id: None };
        let error = check_replay_guards(&session, &recording()).expect_err("deny");
        assert_eq!(error.code, "SESSION_PERMISSION_DENIED");
    }

    #[test]
    fn guards_reject_profile_mismatch() {
        let session = mcp_session(Some("other_profile"));
        let error = check_replay_guards(&session, &recording()).expect_err("deny");
        assert_eq!(error.code, "IPC_INVALID_ARGUMENT");
        assert!(error.message.contains("p1"));
    }

    #[test]
    fn guards_reject_unbound_sessions() {
        let session = mcp_session(None);
        let error = check_replay_guards(&session, &recording()).expect_err("deny");
        assert_eq!(error.code, "IPC_INVALID_ARGUMENT");
    }

    #[test]
    fn guards_reject_ai_step_workflows() {
        let mut rec = recording();
        let mut ai = step(HumanStepKind::Ai, 7);
        ai.variable = Some("answer".into());
        rec.steps.push(ai);
        let error = check_replay_guards(&mcp_session(Some("p1")), &rec).expect_err("deny");
        assert_eq!(error.code, "IPC_INVALID_ARGUMENT");
        assert!(error.message.contains('7'));
    }
}
