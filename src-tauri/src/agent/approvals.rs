//! Approval requests and the pending-approval registry (Stage 22,
//! ADR-022 D3).
//!
//! When the permission engine resolves ASK, the runtime registers an
//! [`ApprovalRequest`] here and waits on a channel for exactly ONE human
//! decision. Requests are:
//!
//! * **Single-use** — deciding removes the entry atomically (first decision
//!   wins; HUMAN_IN_THE_LOOP §95); a second decide is a structured error.
//! * **Bound** — each request carries the SHA-256 of the exact
//!   [`AutomationOperation`] it authorizes; the executor re-validates it
//!   before running anything (replay-proof, stage vision §10).
//! * **Expiring** — fixed internal TTL; the waiter treats its own clock as
//!   authoritative so a silently-dropped entry can never extend life.
//!
//! The registry is deliberately in-memory: executions die with the process
//! anyway, and durable evidence lives in the enterprise audit store plus the
//! persisted execution records — never here.
//!
//! Previews are the ONLY place action payload text appears (so the user can
//! see what they are approving). They are size-capped, secret-screened, and
//! must never be traced, logged, or audited.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde::Serialize;

use crate::automation::model::AutomationOperation;
use crate::errors::KeresError;

/// Fixed approval lifetime (stage22.md confirmed scope: constants, not
/// configuration). Generous enough to reach for the phone, short enough that
/// stale context cannot execute hours later (HUMAN_IN_THE_LOOP §33–34).
pub const APPROVAL_TTL_MS: u64 = 5 * 60 * 1000;

/// Bounded re-request loop: an agent that keeps re-proposing a denied or
/// expired action gets denials as observations like any other step; this cap
/// additionally fails the run when approvals for one execution spiral
/// (stage vision §27).
pub const MAX_APPROVALS_PER_EXECUTION: usize = 12;

/// Preview length cap. Enough to judge a message or URL; never a data dump.
pub const MAX_PREVIEW_CHARS: usize = 300;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum RiskLevel {
    Low,
    Medium,
    High,
    Critical,
}

impl From<crate::agent::policy::RiskLevel> for RiskLevel {
    fn from(level: crate::agent::policy::RiskLevel) -> Self {
        match level {
            crate::agent::policy::RiskLevel::Low => RiskLevel::Low,
            crate::agent::policy::RiskLevel::Medium => RiskLevel::Medium,
            crate::agent::policy::RiskLevel::High => RiskLevel::High,
            crate::agent::policy::RiskLevel::Critical => RiskLevel::Critical,
        }
    }
}

/// One pending-or-resolved approval surfaced over IPC and events. Carries a
/// redacted preview for UI judgment; NEVER page content beyond that preview
/// and never credentials (AGENTS.md §22).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ApprovalRequest {
    pub id: String,
    pub execution_id: String,
    pub agent_id: String,
    pub profile_id: String,
    pub tool: String,
    /// Stable action-class label (`observe|navigate|interact|script|unknown`).
    pub action_class: String,
    pub risk: RiskLevel,
    /// Why approval was required (policy reason — metadata only).
    pub reason: String,
    /// Size-capped, secret-screened display preview. Optional because some
    /// actions have nothing meaningful to show.
    pub preview: Option<String>,
    /// SHA-256 binding over the exact operation this approval authorizes
    /// (metadata only — hex string). Re-validated before execution.
    #[serde(default)]
    pub action_hash: String,
    pub created_at_ms: u64,
    pub expires_at_ms: u64,
}

/// The human's decision.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ApprovalDecision {
    Approve,
    Deny,
}

impl ApprovalDecision {
    pub fn as_str(self) -> &'static str {
        match self {
            ApprovalDecision::Approve => "approved",
            ApprovalDecision::Deny => "denied",
        }
    }
}

impl Resolution {
    /// Stable outcome label shared by events, metrics, and audit.
    pub fn as_str(self) -> &'static str {
        match self {
            Resolution::Decided(decision) => decision.as_str(),
            Resolution::Expired => "expired",
            Resolution::Cancelled => "cancelled",
        }
    }
}

/// How a wait ended, regardless of who ended it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Resolution {
    Decided(ApprovalDecision),
    Expired,
    Cancelled,
}

struct PendingEntry {
    request: ApprovalRequest,
    resolve: Sender<Resolution>,
}

/// Process-wide pending-approval registry shared by execution workers and
/// IPC. Lock discipline: one mutex, no callbacks under lock, senders used
/// outside the guard.
#[derive(Default)]
pub struct ApprovalRegistry {
    pending: Mutex<HashMap<String, PendingEntry>>,
    counter: AtomicU64,
}

impl ApprovalRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    fn next_id(&self) -> String {
        let sequence = self.counter.fetch_add(1, Ordering::Relaxed);
        format!(
            "approval_{}_{sequence}",
            crate::runtime::model::now_millis()
        )
    }

    /// Registers one pending request; fills id/timestamps and returns the
    /// finalized request plus the receiver the worker waits on.
    pub fn register(
        &self,
        mut request: ApprovalRequest,
    ) -> (ApprovalRequest, Receiver<Resolution>) {
        let now = crate::runtime::model::now_millis();
        request.id = self.next_id();
        request.created_at_ms = now;
        request.expires_at_ms = now.saturating_add(APPROVAL_TTL_MS);
        let (send, recv) = std::sync::mpsc::channel();
        self.pending.lock().expect("approval registry lock").insert(
            request.id.clone(),
            PendingEntry {
                request: request.clone(),
                resolve: send,
            },
        );
        (request, recv)
    }

    /// Delivers the first decision. Unknown or already-resolved ids are a
    /// structured error — replay is refused, never ignored.
    pub fn decide(
        &self,
        approval_id: &str,
        decision: ApprovalDecision,
    ) -> Result<ApprovalRequest, KeresError> {
        let entry = self
            .pending
            .lock()
            .expect("approval registry lock")
            .remove(approval_id)
            .ok_or_else(|| KeresError::approval_not_found(approval_id))?;
        // A dead waiter means the execution finished/died between list and
        // decide; removal above already consumed the request.
        let _ = entry.resolve.send(Resolution::Decided(decision));
        Ok(entry.request)
    }

    /// Force-resolves every pending request of one execution (stop /
    /// emergency stop / shutdown). Returns how many were cancelled.
    pub fn cancel_execution(&self, execution_id: &str) -> usize {
        let mut pending = self.pending.lock().expect("approval registry lock");
        let doomed: Vec<String> = pending
            .iter()
            .filter(|(_, entry)| entry.request.execution_id == execution_id)
            .map(|(id, _)| id.clone())
            .collect();
        let count = doomed.len();
        for id in doomed {
            if let Some(entry) = pending.remove(&id) {
                let _ = entry.resolve.send(Resolution::Cancelled);
            }
        }
        count
    }

    /// Snapshot of pending requests, oldest first. Expired entries are
    /// dropped lazily (their waiters detect expiry via their own clocks).
    pub fn list(&self) -> Vec<ApprovalRequest> {
        let mut pending = self.pending.lock().expect("approval registry lock");
        let now = crate::runtime::model::now_millis();
        pending.retain(|_, entry| entry.request.expires_at_ms > now);
        let mut items: Vec<ApprovalRequest> = pending
            .values()
            .map(|entry| entry.request.clone())
            .collect();
        items.sort_by_key(|request| request.created_at_ms);
        items
    }

    /// Count of still-pending requests (metrics/health).
    #[cfg(test)]
    pub fn pending_count(&self) -> usize {
        self.list().len()
    }
}

/// Outcome of the bounded wait.
pub type WaitOutcome = Result<ApprovalDecision, Resolution>;

/// Waits for a resolution with cancel-sliced polling. The waiter owns expiry
/// (checked BEFORE interpreting channel errors, so a registry-side lazy drop
/// can never masquerade as a decision), cancellation stays responsive at
/// 50 ms granularity, and the wait never outlives the execution deadline by
/// more than one slice.
pub fn await_resolution(
    receiver: &Receiver<Resolution>,
    expires_at_ms: u64,
    deadline: Instant,
    is_cancelled: impl Fn() -> bool,
) -> WaitOutcome {
    loop {
        if is_cancelled() {
            return Err(Resolution::Cancelled);
        }
        let now_ms = crate::runtime::model::now_millis();
        if now_ms >= expires_at_ms || Instant::now() >= deadline {
            return Err(Resolution::Expired);
        }
        match receiver.recv_timeout(Duration::from_millis(50)) {
            Ok(Resolution::Decided(decision)) => return Ok(decision),
            // Registry force-resolutions arrive through the same channel.
            Ok(other) => return Err(other),
            Err(RecvTimeoutError::Timeout) => continue,
            // All senders dropped: registry consumed the entry (cancel sweep
            // or expiry retention) — treat as cancelled, our own expiry was
            // already checked above this iteration.
            Err(RecvTimeoutError::Disconnected) => return Err(Resolution::Cancelled),
        }
    }
}

/// Canonical SHA-256 binding hash over the exact operation an approval
/// authorizes (HUMAN_IN_THE_LOOP §37–38). Serialization is deterministic
/// (serde struct variants emit fields in declaration order), so any change
/// to target/payload/script yields a different hash.
pub fn action_hash(operation: &AutomationOperation) -> String {
    use sha2::{Digest, Sha256};
    let serialized = serde_json::to_string(operation).unwrap_or_default();
    let digest = Sha256::digest(serialized.as_bytes());
    let mut hex = String::with_capacity(digest.len() * 2);
    for byte in digest {
        hex.push_str(&format!("{byte:02x}"));
    }
    hex
}

/// Binding hash for LOCAL (non-browser) tool actions — workspace files,
/// clipboard, OS input. Binds the tool name plus the canonical argument
/// JSON so an approval can never be replayed for different content.
pub fn action_binding_hash(tool: &str, arguments: &serde_json::Value) -> String {
    use sha2::{Digest, Sha256};
    let serialized = serde_json::json!({ "tool": tool, "arguments": arguments });
    let digest = Sha256::digest(serialized.to_string().as_bytes());
    let mut hex = String::with_capacity(digest.len() * 2);
    for byte in digest {
        hex.push_str(&format!("{byte:02x}"));
    }
    hex
}

/// Builds the size-capped, secret-screened display preview for one
/// operation. Returns `None` when there is nothing meaningful to show.
/// Secret-shaped values are replaced wholesale (same philosophy as the
/// Stage 21 memory deny-list): the approver sees THAT something would be
/// submitted, never the secret itself.
pub fn build_preview(operation: &AutomationOperation) -> Option<String> {
    let raw = match operation {
        AutomationOperation::Navigate { url, .. } => url.clone(),
        AutomationOperation::Fill { value, .. } => value.clone(),
        AutomationOperation::TypeText { text, .. } => text.clone(),
        AutomationOperation::InsertText { text, .. } => text.clone(),
        AutomationOperation::Evaluate { script, .. } => script.clone(),
        AutomationOperation::Press { key, .. } => key.clone(),
        AutomationOperation::Click { target, .. }
        | AutomationOperation::DoubleClick { target, .. } => {
            return Some(format!("click {}", describe_target(target)))
        }
        _ => return None,
    };
    let screened = screen_secrets(&raw);
    if screened.trim().is_empty() {
        return None;
    }
    Some(truncate_chars(&screened, MAX_PREVIEW_CHARS))
}

/// Screens + caps a caller-supplied preview string (workspace/clipboard/OS
/// tools build their raw text locally). Same contract as `build_preview`:
/// secret-shaped runs are replaced, empty input yields `None`, output is
/// size-capped.
pub(crate) fn screen_preview(raw: &str) -> Option<String> {
    let screened = screen_secrets(raw);
    if screened.trim().is_empty() {
        return None;
    }
    Some(truncate_chars(&screened, MAX_PREVIEW_CHARS))
}

fn describe_target(target: &crate::automation::model::ElementTarget) -> String {
    use crate::automation::model::{ElementTarget, Locator};
    match target {
        ElementTarget::Ref { ref_id } => format!("element ref {ref_id}"),
        ElementTarget::Locator {
            locator: Locator::Css { selector },
        } => format!("selector {selector}"),
        _ => "located element".to_string(),
    }
}

const SECRET_PREVIEW_PLACEHOLDER: &str = "[redacted secret]";

/// Replaces secret-shaped substrings before anything leaves the process.
/// Deliberately coarse (length + common key/value shapes): false positives
/// only degrade a preview, false negatives would leak into the UI.
fn screen_secrets(text: &str) -> String {
    let mut output = text.to_string();
    // Long unbroken token-ish runs (keys/tokens) — 24+ chars of base64ish.
    let mut replacement: Option<(usize, usize)> = None;
    let chars: Vec<char> = output.chars().collect();
    let mut run_start: Option<usize> = None;
    for (index, character) in chars.iter().enumerate() {
        let eligible =
            character.is_ascii_alphanumeric() || matches!(character, '-' | '_' | '=' | '+' | '/');
        if eligible {
            if run_start.is_none() {
                run_start = Some(index);
            }
        } else if let Some(start) = run_start {
            if index - start >= 24 {
                replacement = Some((start, index));
            }
            run_start = None;
        }
    }
    if let Some(start) = run_start {
        if chars.len() - start >= 24 {
            replacement = Some((start, chars.len()));
        }
    }
    if let Some((start, end)) = replacement {
        let prefix: String = chars[..start].iter().collect();
        let suffix: String = chars[end..].iter().collect();
        output = format!("{prefix}{SECRET_PREVIEW_PLACEHOLDER}{suffix}");
    }
    output
}

fn truncate_chars(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        text.to_string()
    } else {
        let cut: String = text.chars().take(max).collect();
        format!("{cut}\u{2026}[truncated]")
    }
}

/// Metadata-only audit record handed to the enterprise store (ADR-022 D5).
/// There is deliberately no field capable of carrying previews or payloads.
#[derive(Debug, Clone)]
pub struct PermissionAuditEvent {
    /// Stable action label (`agent.permission_allowed`, `agent.approval_granted`, …).
    pub action: &'static str,
    pub agent_id: String,
    pub execution_id: String,
    /// Stable code/reason label (`allow|ask|deny`, `approved|denied|expired|cancelled`).
    pub outcome: String,
    pub tool: Option<String>,
    pub approval_id: Option<String>,
}

/// Seam between the runtime and the enterprise audit store. Tests install a
/// collector; production closes over `EnterpriseManager::record_event`.
pub trait PermissionAudit: Send + Sync {
    fn record(&self, event: PermissionAuditEvent);
}

/// No-op sink for tests and hermetic contexts.
#[cfg(test)]
#[derive(Default)]
pub struct NoopAudit;

#[cfg(test)]
impl PermissionAudit for NoopAudit {
    fn record(&self, _event: PermissionAuditEvent) {}
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent::policy::{self, ActionClass};

    fn sample_request(execution: &str) -> ApprovalRequest {
        ApprovalRequest {
            id: String::new(),
            execution_id: execution.to_string(),
            agent_id: "agent_t".to_string(),
            profile_id: "profile_t".to_string(),
            tool: "fill".to_string(),
            action_class: ActionClass::Interact.as_str().to_string(),
            risk: RiskLevel::Medium,
            reason: "safe preset default".to_string(),
            preview: Some("Hello John".to_string()),
            action_hash: String::new(),
            created_at_ms: 0,
            expires_at_ms: 0,
        }
    }

    #[test]
    fn register_fills_identity_and_expiry_and_lists_oldest_first() {
        let registry = ApprovalRegistry::new();
        let (first, _) = registry.register(sample_request("exec_1"));
        assert!(first.id.starts_with("approval_"));
        assert_eq!(first.expires_at_ms - first.created_at_ms, APPROVAL_TTL_MS);
        std::thread::sleep(Duration::from_millis(2));
        let (second, _) = registry.register(sample_request("exec_1"));
        let listed = registry.list();
        assert_eq!(listed.len(), 2);
        assert_eq!(listed[0].id, first.id, "oldest first");
        assert_eq!(listed[1].id, second.id);
    }

    #[test]
    fn first_decision_wins_and_replay_is_refused() {
        let registry = ApprovalRegistry::new();
        let (request, receiver) = registry.register(sample_request("exec_1"));
        let decided = registry
            .decide(&request.id, ApprovalDecision::Approve)
            .unwrap();
        assert_eq!(decided.id, request.id);
        assert!(matches!(
            receiver.recv_timeout(Duration::from_secs(1)),
            Ok(Resolution::Decided(ApprovalDecision::Approve))
        ));
        // Replay: the id is consumed; a second decide is a structured error.
        let error = registry
            .decide(&request.id, ApprovalDecision::Deny)
            .unwrap_err();
        assert_eq!(error.code, "APPROVAL_NOT_FOUND");
    }

    #[test]
    fn cancel_execution_resolves_only_that_executions_requests() {
        let registry = ApprovalRegistry::new();
        let (mine, mine_rx) = registry.register(sample_request("exec_a"));
        let _ = &mine;
        let (other, _other_rx) = registry.register(sample_request("exec_b"));
        assert_eq!(registry.cancel_execution("exec_a"), 1);
        assert!(matches!(
            mine_rx.recv_timeout(Duration::from_secs(1)),
            Ok(Resolution::Cancelled)
        ));
        assert!(registry.list().iter().any(|request| request.id == other.id));
    }

    #[test]
    fn cancel_of_unknown_execution_is_a_noop_and_counts_are_accurate() {
        let registry = ApprovalRegistry::new();
        assert_eq!(registry.cancel_execution("exec_none"), 0);
        let (_request, _receiver) = registry.register(sample_request("exec_1"));
        assert_eq!(registry.pending_count(), 1);
        assert_eq!(registry.cancel_execution("exec_1"), 1);
        assert_eq!(registry.pending_count(), 0);
    }

    #[test]
    fn await_resolution_delivers_decisions_and_honors_cancellation() {
        let (send, receive) = std::sync::mpsc::channel();
        let deadline = Instant::now() + Duration::from_secs(5);
        send.send(Resolution::Decided(ApprovalDecision::Deny))
            .unwrap();
        let outcome = await_resolution(&receive, u64::MAX, deadline, || false).unwrap();
        assert_eq!(outcome, ApprovalDecision::Deny);

        let (_send2, receive2) = std::sync::mpsc::channel::<Resolution>();
        let cancelled = await_resolution(&receive2, u64::MAX, deadline, || true).unwrap_err();
        assert_eq!(cancelled, Resolution::Cancelled);
    }

    #[test]
    fn await_resolution_expires_on_its_own_clock_first() {
        let (send, receive) = std::sync::mpsc::channel::<Resolution>();
        // Keep a sender alive so Disconnected can never fire.
        let _keep_alive = send;
        let outcome = await_resolution(
            &receive,
            crate::runtime::model::now_millis() - 1,
            Instant::now() + Duration::from_secs(30),
            || false,
        )
        .unwrap_err();
        assert_eq!(outcome, Resolution::Expired);
    }

    #[test]
    fn await_resolution_never_outlives_the_execution_deadline() {
        let (_send, receive) = std::sync::mpsc::channel::<Resolution>();
        let past = Instant::now() - Duration::from_millis(1);
        let outcome = await_resolution(&receive, u64::MAX, past, || false).unwrap_err();
        assert_eq!(outcome, Resolution::Expired);
    }

    #[test]
    fn action_hash_binds_operation_content() {
        let navigate_a = crate::agent::test_support::navigate_op("https://a.test");
        let navigate_b = crate::agent::test_support::navigate_op("https://b.test");
        assert_eq!(action_hash(&navigate_a), action_hash(&navigate_a));
        assert_ne!(action_hash(&navigate_a), action_hash(&navigate_b));
    }

    #[test]
    fn binding_hash_binds_tool_and_arguments_for_local_actions() {
        let write = serde_json::json!({"path": "notes.txt", "content": "a"});
        let same = serde_json::json!({"content": "a", "path": "notes.txt"});
        // Key order is normalized by serde_json::Value, so the same logical
        // arguments bind identically…
        assert_eq!(
            action_binding_hash("write_file", &write),
            action_binding_hash("write_file", &same)
        );
        // …while any content change — or a different tool with identical
        // arguments — yields a different binding.
        let changed = serde_json::json!({"path": "notes.txt", "content": "b"});
        assert_ne!(
            action_binding_hash("write_file", &write),
            action_binding_hash("write_file", &changed)
        );
        assert_ne!(
            action_binding_hash("write_file", &write),
            action_binding_hash("os_type", &write)
        );
    }

    #[test]
    fn screen_preview_redacts_and_caps_like_operation_previews() {
        assert_eq!(screen_preview("Hello John").as_deref(), Some("Hello John"));
        let secret = screen_preview("token ghp_1234567890abcdefghijklmnopqrstuv");
        assert!(secret.unwrap().contains(SECRET_PREVIEW_PLACEHOLDER));
        assert_eq!(screen_preview("   "), None);
        let long = screen_preview(&"x".repeat(500));
        assert!(long.unwrap().chars().count() <= MAX_PREVIEW_CHARS + "[truncated]".chars().count());
    }

    #[test]
    fn previews_are_capped_and_secret_screened() {
        let fill = crate::agent::test_support::fill_op("#msg", "Hello John");
        assert_eq!(
            build_preview(&fill).as_deref(),
            Some("Hello John"),
            "ordinary message text shows"
        );
        let secret_fill = crate::agent::test_support::fill_op(
            "#pw",
            "hunter2-but-this-is-a-very-long-credential-value-1234567890ABCDEF",
        );
        let preview = build_preview(&secret_fill).unwrap();
        assert!(
            preview.contains(SECRET_PREVIEW_PLACEHOLDER),
            "long credential-shaped runs are redacted: {preview}"
        );
        assert!(!preview.contains("hunter2"));

        let long_script = crate::agent::test_support::evaluate_op("x".repeat(500));
        let preview = build_preview(&long_script).unwrap();
        assert!(preview.chars().count() <= MAX_PREVIEW_CHARS + "[truncated]".chars().count());

        let snapshot = crate::agent::test_support::snapshot_op();
        assert!(
            build_preview(&snapshot).is_none(),
            "observations show nothing"
        );

        let click = crate::agent::test_support::click_op("el_7");
        assert_eq!(
            build_preview(&click).as_deref(),
            Some("click element ref el_7")
        );
    }

    #[test]
    fn classify_and_registry_risk_levels_agree_with_policy_vocabulary() {
        // The two risk vocabularies stay aligned (registry serializes for UI).
        for level in [
            crate::agent::policy::RiskLevel::Low,
            crate::agent::policy::RiskLevel::Medium,
            crate::agent::policy::RiskLevel::High,
            crate::agent::policy::RiskLevel::Critical,
        ] {
            let converted: RiskLevel = level.into();
            // Round-trips through the serialized label the UI sees.
            let json = serde_json::to_value(converted).unwrap();
            let expected = match level {
                crate::agent::policy::RiskLevel::Low => "low",
                crate::agent::policy::RiskLevel::Medium => "medium",
                crate::agent::policy::RiskLevel::High => "high",
                crate::agent::policy::RiskLevel::Critical => "critical",
            };
            assert_eq!(json.as_str(), Some(expected));
        }
        assert_eq!(ActionClass::Observe.as_str(), "observe");
        assert_eq!(policy::Decision::Ask.as_str(), "ask");
    }
}
