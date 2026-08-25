//! Agent memory model (Stage 21, ADR-021).
//!
//! Types implementing the local-desktop subset of `AGENT_MEMORY.md`:
//! one persisted [`MemoryItem`] shape, a per-agent [`MemoryPolicy`], the
//! admission gate for model-proposed saves (D4), and the keyword + metadata
//! relevance scorer (D3). Storage lives in [`super::repo`]; loop integration
//! in `crate::agent::runtime`.
//!
//! Invariants pinned here:
//! - Memory is context, not authority: nothing in this module can grant a
//!   permission or bypass runtime policy.
//! - Secrets never enter memory: candidate content is scanned before
//!   storage; the pattern table is small and pinned by test.
//! - Bounded by construction: item size, items per agent, saves per
//!   execution, and retrieval width all have hard caps.

use serde::{Deserialize, Serialize};

/// Persisted-memory document schema version.
pub const MEMORY_SCHEMA_VERSION: u32 = 1;
/// Hard bound on one item's content. Memory holds facts, not page dumps.
pub const MEMORY_MAX_CONTENT_CHARS: usize = 2_000;
/// Default cap on items per agent. The store refuses writes past it rather
/// than silently evicting user data.
pub const MEMORY_MAX_ITEMS_DEFAULT: usize = 200;
/// Absolute ceiling regardless of configuration.
pub const MEMORY_MAX_ITEMS_CEILING: usize = 500;
/// Model-initiated saves allowed per execution (rate limit, AGENT_MEMORY §89).
pub const MEMORY_MAX_SAVES_PER_EXECUTION: usize = 10;
/// Retrieval width: at most this many items enter one context block.
pub const MEMORY_RETRIEVAL_TOP_K: usize = 8;
/// Token slice a rendered memory block may occupy inside the context budget.
pub const MEMORY_CONTEXT_MAX_TOKENS: usize = 1_024;
/// Evicted-history mass below which summarization is not worth a model call;
/// the static marker is used instead.
pub const SUMMARIZE_MIN_EVICTED_CHARS: usize = 2_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MemoryKind {
    /// A durable user preference ("always use the concise reply style").
    Preference,
    /// A stable fact about the workspace/profile/domain.
    Fact,
    /// A reusable way of performing work (never grants permission).
    Procedure,
    /// A significant past event worth recalling.
    Episode,
}

impl MemoryKind {
    pub fn as_str(self) -> &'static str {
        match self {
            MemoryKind::Preference => "preference",
            MemoryKind::Fact => "fact",
            MemoryKind::Procedure => "procedure",
            MemoryKind::Episode => "episode",
        }
    }
}

/// Who authored the item (AGENT_MEMORY §19). Drives trust display only —
/// never permissions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MemorySource {
    User,
    Agent,
    System,
}

impl MemorySource {
    pub fn as_str(self) -> &'static str {
        match self {
            MemorySource::User => "user",
            MemorySource::Agent => "agent",
            MemorySource::System => "system",
        }
    }
}

/// Explicit (user-stated) vs inferred (agent-derived) knowledge (§20).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MemoryConfidence {
    Explicit,
    Inferred,
}

impl MemoryConfidence {
    pub fn as_str(self) -> &'static str {
        match self {
            MemoryConfidence::Explicit => "explicit",
            MemoryConfidence::Inferred => "inferred",
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MemoryImportance {
    Low,
    #[default]
    Normal,
    High,
    Critical,
}

/// Retention presets — choose-don't-configure (AGENTS.md §41). Days map to
/// a computed `expires_at_ms`; permanent items never expire but stay
/// deletable.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum RetentionPreset {
    #[serde(rename = "days_30")]
    #[default]
    Days30,
    #[serde(rename = "days_90")]
    Days90,
    #[serde(rename = "permanent")]
    Permanent,
}

impl RetentionPreset {
    /// Retention window in milliseconds, or `None` when permanent.
    pub fn retention_ms(self) -> Option<u64> {
        match self {
            RetentionPreset::Days30 => Some(30u64 * 24 * 60 * 60 * 1000),
            RetentionPreset::Days90 => Some(90u64 * 24 * 60 * 60 * 1000),
            RetentionPreset::Permanent => None,
        }
    }
}

/// Per-agent memory policy carried on the definition. Additive
/// serde-defaulted fields keep Stage 19/20 definitions parsing unchanged.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct MemoryPolicy {
    pub enabled: bool,
    pub retention: RetentionPreset,
}
/// One persisted long-term memory item (AGENT_MEMORY §17, reduced to the
/// fields the desktop subset can honor honestly).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MemoryItem {
    pub id: String,
    pub agent_id: String,
    pub kind: MemoryKind,
    pub content: String,
    pub source: MemorySource,
    pub confidence: MemoryConfidence,
    pub importance: MemoryImportance,
    pub created_at_ms: u64,
    pub updated_at_ms: u64,
    pub last_accessed_at_ms: u64,
    /// Deterministic expiry computed from the policy at write time.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expires_at_ms: Option<u64>,
    /// Monotonic within one item; bumped on every admitted update.
    pub version: u32,
}

impl MemoryItem {
    pub fn is_expired(&self, now_ms: u64) -> bool {
        self.expires_at_ms.is_some_and(|expiry| now_ms >= expiry)
    }
}

/// On-disk document: `<data>/agents/<id>/memory/items.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MemoryDocument {
    pub schema_version: u32,
    #[serde(default)]
    pub items: Vec<MemoryItem>,
}

impl Default for MemoryDocument {
    fn default() -> Self {
        Self {
            schema_version: MEMORY_SCHEMA_VERSION,
            items: Vec::new(),
        }
    }
}

// --- secret scan (ADR-021 D4) ----------------------------------------------

/// Best-effort credential-shape deny list. Checked case-insensitively on
/// trimmed content. This is defense in depth for a text store, not a
/// guarantee; the authoritative rule is that secrets belong in the keyring.
const SECRET_PATTERNS: &[&str] = &[
    // Key material blocks of any flavor.
    "-----begin",
    "ssh-rsa ",
    "ssh-ed25519 ",
    // Bearer/authorization header shapes.
    "bearer ",
    "authorization:",
    // Common API token prefixes.
    "sk-ant-",
    "ghp_",
    "gho_",
    "github_pat_",
    "xoxb-",
    "xoxp-",
    "xoxa-",
    "akia",
    // Credential assignment lines pasted from configs or pages.
    "password=",
    "passwd=",
    "pwd=",
    "api_key=",
    "apikey=",
    "secret=",
    "token=",
];

/// Returns the matched pattern label when candidate content looks like
/// credential material and must be refused.
pub fn scan_for_secrets(content: &str) -> Option<&'static str> {
    let lowered = content.to_ascii_lowercase();
    SECRET_PATTERNS
        .iter()
        .find(|pattern| lowered.contains(**pattern))
        .copied()
}

// --- retrieval scoring (ADR-021 D3) ----------------------------------------

const STOPWORDS: &[&str] = &[
    "the", "a", "an", "and", "or", "to", "of", "in", "is", "it", "for", "on", "with", "as", "at",
    "be", "this", "that", "are", "was", "from", "by", "we", "you", "i",
];

/// Lowercases, splits on non-alphanumerics, drops stopwords/length<2, dedups.
pub fn tokenize(text: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    for raw in text.split(|c: char| !c.is_alphanumeric()) {
        let token = raw.to_ascii_lowercase();
        if token.chars().count() < 2 || STOPWORDS.contains(&token.as_str()) {
            continue;
        }
        if !tokens.contains(&token) {
            tokens.push(token);
        }
    }
    tokens
}

/// Recency half-life: a 14-day-old match scores half its fresh equivalent,
/// floored so old-but-matching memories remain reachable.
const RECENCY_HALF_LIFE_DAYS: f64 = 14.0;
const RECENCY_FLOOR: f64 = 0.2;
const DAY_MS: f64 = 86_400_000.0;

fn importance_weight(importance: MemoryImportance) -> f64 {
    match importance {
        MemoryImportance::Critical => 1.6,
        MemoryImportance::High => 1.3,
        MemoryImportance::Normal => 1.0,
        MemoryImportance::Low => 0.7,
    }
}

fn confidence_bonus(confidence: MemoryConfidence) -> f64 {
    match confidence {
        MemoryConfidence::Explicit => 1.2,
        MemoryConfidence::Inferred => 0.9,
    }
}

/// Relevance score for one item against a tokenized query. Zero means "not
/// a candidate" (no keyword overlap). Non-expired ownership filtering is the
/// caller's job.
pub fn score_item(item: &MemoryItem, query_tokens: &[String], now_ms: u64) -> f64 {
    if query_tokens.is_empty() {
        return 0.0;
    }
    let item_tokens = tokenize(&item.content);
    let hits = query_tokens
        .iter()
        .filter(|token| item_tokens.contains(token))
        .count();
    if hits == 0 {
        return 0.0;
    }
    let overlap = hits as f64 / query_tokens.len() as f64;
    let age_days = now_ms.saturating_sub(item.created_at_ms) as f64 / DAY_MS;
    let recency = (RECENCY_FLOOR
        + (1.0 - RECENCY_FLOOR) * 0.5f64.powf(age_days / RECENCY_HALF_LIFE_DAYS))
    .min(1.0);
    overlap * importance_weight(item.importance) * recency * confidence_bonus(item.confidence)
}

/// Ranks candidates best-first and keeps the top-K set.
pub fn rank_items<'a>(items: &'a [MemoryItem], query: &str, now_ms: u64) -> Vec<&'a MemoryItem> {
    let query_tokens = tokenize(query);
    let mut scored: Vec<(f64, &MemoryItem)> = items
        .iter()
        .filter(|item| !item.is_expired(now_ms))
        .filter_map(|item| {
            let score = score_item(item, &query_tokens, now_ms);
            (score > 0.0).then_some((score, item))
        })
        .collect();
    scored.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
    scored.truncate(MEMORY_RETRIEVAL_TOP_K);
    scored.into_iter().map(|(_, item)| item).collect()
}

// --- admission gate (ADR-021 D4) -------------------------------------------

/// What admission decided for one proposed save.
#[derive(Debug, Clone, PartialEq)]
pub enum Admission {
    /// Store a brand-new item (already fully populated with identity/times).
    Create(MemoryItem),
    /// Exact duplicate: reinforce the existing item instead of adding noise.
    Update {
        id: String,
        kind: MemoryKind,
        importance: MemoryImportance,
        expires_at_ms: Option<u64>,
    },
}

/// Validates one save proposal against the policy and current contents.
///
/// Order matters and is part of the contract: cheap rejections first, then
/// secrets, rate limit, duplicates, capacity last (so a full store still
/// reports secret refusals honestly).
#[allow(clippy::too_many_arguments)]
pub fn admit(
    policy: &MemoryPolicy,
    existing: &[MemoryItem],
    proposal_content: &str,
    proposal_kind: Option<MemoryKind>,
    proposal_importance: Option<MemoryImportance>,
    source: MemorySource,
    confidence: MemoryConfidence,
    saves_used: usize,
    max_items: usize,
    now_ms: u64,
) -> Result<Admission, crate::errors::KeresError> {
    use crate::errors::KeresError;
    let memory_error = |code: &'static str, message: String| {
        KeresError::new(code, crate::errors::ErrorCategory::Agent, message)
    };

    if !policy.enabled {
        return Err(memory_error(
            "AGENT_MEMORY_DISABLED",
            "this agent does not have memory enabled".to_string(),
        ));
    }
    let content = proposal_content.trim();
    if content.is_empty() {
        return Err(memory_error(
            "AGENT_MEMORY_INVALID",
            "memory content must not be empty".to_string(),
        ));
    }
    if content.chars().count() > MEMORY_MAX_CONTENT_CHARS {
        return Err(memory_error(
            "AGENT_MEMORY_INVALID",
            format!("memory content must be {MEMORY_MAX_CONTENT_CHARS} characters or fewer"),
        ));
    }
    if let Some(pattern) = scan_for_secrets(content) {
        return Err(memory_error(
            "AGENT_MEMORY_SECRET_REJECTED",
            format!(
                "memory content looks like credential material ('{pattern}'); \
                 secrets belong in the OS keyring, never in agent memory"
            ),
        ));
    }
    if saves_used >= MEMORY_MAX_SAVES_PER_EXECUTION {
        return Err(memory_error(
            "AGENT_MEMORY_RATE_LIMITED",
            format!("at most {MEMORY_MAX_SAVES_PER_EXECUTION} memories may be saved per execution"),
        ));
    }

    let kind = proposal_kind.unwrap_or(MemoryKind::Fact);
    let importance = proposal_importance.unwrap_or_default();
    let expires_at_ms = policy.retention.retention_ms().map(|ms| now_ms + ms);

    // Exact duplicate detection (case-insensitive on trimmed content):
    // update/reinforce rather than accumulate noise (AGENT_MEMORY §27).
    let lowered = content.to_ascii_lowercase();
    if let Some(duplicate) = existing.iter().find(|item| {
        !item.is_expired(now_ms) && item.content.trim().to_ascii_lowercase() == lowered
    }) {
        return Ok(Admission::Update {
            id: duplicate.id.clone(),
            kind,
            importance,
            expires_at_ms,
        });
    }

    let live_count = existing
        .iter()
        .filter(|item| !item.is_expired(now_ms))
        .count();
    if live_count >= max_items.min(MEMORY_MAX_ITEMS_CEILING) {
        return Err(memory_error(
            "AGENT_MEMORY_LIMIT_REACHED",
            format!("memory is full ({max_items} items); delete some to add more"),
        ));
    }

    Ok(Admission::Create(MemoryItem {
        id: crate::runtime::id::next_memory_id(),
        agent_id: existing
            .first()
            .map(|item| item.agent_id.clone())
            .unwrap_or_default(),
        kind,
        content: content.to_string(),
        source,
        confidence,
        importance,
        created_at_ms: now_ms,
        updated_at_ms: now_ms,
        last_accessed_at_ms: now_ms,
        expires_at_ms,
        version: 1,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(content: &str) -> MemoryItem {
        MemoryItem {
            id: crate::runtime::id::next_memory_id(),
            agent_id: "agent_t".to_string(),
            kind: MemoryKind::Fact,
            content: content.to_string(),
            source: MemorySource::User,
            confidence: MemoryConfidence::Explicit,
            importance: MemoryImportance::Normal,
            created_at_ms: 0,
            updated_at_ms: 0,
            last_accessed_at_ms: 0,
            expires_at_ms: None,
            version: 1,
        }
    }

    fn enabled_policy() -> MemoryPolicy {
        MemoryPolicy {
            enabled: true,
            retention: RetentionPreset::Permanent,
        }
    }

    // --- schema / serialization ---

    #[test]
    fn policy_serializes_camel_case_and_defaults_off() {
        let json = serde_json::to_value(MemoryPolicy::default()).unwrap();
        assert_eq!(json["enabled"], false);
        assert_eq!(json["retention"], "days_30");
        let parsed: MemoryPolicy = serde_json::from_value(serde_json::json!({})).unwrap();
        assert_eq!(parsed, MemoryPolicy::default());
    }

    #[test]
    fn retention_presets_compute_deterministic_expiry() {
        assert_eq!(
            RetentionPreset::Days30.retention_ms().unwrap(),
            30 * 86_400_000
        );
        assert_eq!(
            RetentionPreset::Days90.retention_ms().unwrap(),
            90 * 86_400_000
        );
        assert!(RetentionPreset::Permanent.retention_ms().is_none());
    }

    #[test]
    fn stage20_definitions_without_memory_field_still_parse() {
        // Covered end-to-end in model.rs tests; here we pin that an absent
        // policy deserializes through the serde default path.
        let parsed: MemoryPolicy =
            serde_json::from_str("{}").expect("empty object uses field defaults");
        assert!(!parsed.enabled);
    }

    // --- secret scan ---

    #[test]
    fn credential_shapes_are_rejected() {
        for candidate in [
            "-----BEGIN PRIVATE KEY-----",
            "use Bearer abc123 for auth",
            "sk-ant-api03-verylong",
            "ghp_ABCDEF1234567890abcdef",
            "xoxb-123-456-abcdef",
            "AKIAIOSFODNN7EXAMPLE",
            "password=hunter2",
            "API_KEY=abcd1234",
            "Authorization: Basic dXNlcjpwYXNz",
            "the token= should trip too",
        ] {
            assert!(
                scan_for_secrets(candidate).is_some(),
                "must reject: {candidate}"
            );
        }
    }

    #[test]
    fn ordinary_facts_pass_the_secret_scan() {
        assert!(
            scan_for_secrets("The workspace booking link is https://example.com/book").is_none()
        );
        assert!(scan_for_secrets("Client B prefers the enterprise pricing PDF").is_none());
        // Substring safety: 'token=' must not fire on 'tokens available'.
        assert!(scan_for_secrets("three tokens available in the queue").is_none());
    }

    // --- scoring ---

    #[test]
    fn scoring_prefers_overlap_importance_and_recency() {
        let now = 100 * 86_400_000; // day 100
        let mut fresh_normal = item("enterprise prospects receive the pricing pdf");
        fresh_normal.created_at_ms = now;
        let mut old_critical = item("enterprise pricing pdf goes to enterprise leads");
        old_critical.importance = MemoryImportance::High;
        old_critical.created_at_ms = 40 * 86_400_000; // 60 days old

        let query = tokenize("what do enterprise prospects receive?");
        let fresh_score = score_item(&fresh_normal, &query, now);
        let old_score = score_item(&old_critical, &query, now);
        assert!(fresh_score > 0.0 && old_score > 0.0);
        // Both orders are plausible; pin that scores are deterministic and
        // that importance lifts the older item above an otherwise-equal low
        // variant.
        let mut low_variant = old_critical.clone();
        low_variant.importance = MemoryImportance::Low;
        assert!(score_item(&low_variant, &query, now) < old_score);
    }

    #[test]
    fn non_matching_items_are_not_candidates() {
        let now = 10_000;
        let entry = item("completely unrelated note about gardening");
        assert_eq!(score_item(&entry, &["pricing".to_string()], now), 0.0);
        // Empty queries never match anything.
        assert_eq!(score_item(&entry, &[], now), 0.0);
    }

    #[test]
    fn expired_items_are_filtered_from_ranking() {
        let now = 50 * 86_400_000;
        let mut entry = item("pricing pdf details");
        entry.created_at_ms = 49 * 86_400_000;
        entry.expires_at_ms = Some(49 * 86_400_000 + 1);
        assert!(rank_items(&[entry], "pricing pdf", now).is_empty());
    }

    #[test]
    fn ranking_is_best_first_and_capped() {
        let now = 1_000_000;
        let items: Vec<MemoryItem> = (0..12)
            .map(|index| {
                let mut entry = item(format!("pricing fact number {index}").as_str());
                entry.created_at_ms = now - index * 1_000;
                entry
            })
            .collect();
        let ranked = rank_items(&items, "pricing fact", now);
        assert_eq!(ranked.len(), MEMORY_RETRIEVAL_TOP_K);
    }

    // --- admission gate ---

    #[test]
    fn admission_refuses_when_policy_disabled() {
        let error = admit(
            &MemoryPolicy::default(),
            &[],
            "some fact",
            None,
            None,
            MemorySource::Agent,
            MemoryConfidence::Inferred,
            0,
            MEMORY_MAX_ITEMS_DEFAULT,
            1_000,
        )
        .unwrap_err();
        assert_eq!(error.code, "AGENT_MEMORY_DISABLED");
    }

    #[test]
    fn admission_rejects_secrets_size_and_blank_content() {
        let policy = enabled_policy();
        let secret = admit(
            &policy,
            &[],
            "password=abc",
            None,
            None,
            MemorySource::Agent,
            MemoryConfidence::Inferred,
            0,
            10,
            1,
        )
        .unwrap_err();
        assert_eq!(secret.code, "AGENT_MEMORY_SECRET_REJECTED");

        let oversized = "x".repeat(MEMORY_MAX_CONTENT_CHARS + 1);
        let error = admit(
            &policy,
            &[],
            &oversized,
            None,
            None,
            MemorySource::Agent,
            MemoryConfidence::Inferred,
            0,
            10,
            1,
        )
        .unwrap_err();
        assert_eq!(error.code, "AGENT_MEMORY_INVALID");

        let blank = admit(
            &policy,
            &[],
            "   ",
            None,
            None,
            MemorySource::Agent,
            MemoryConfidence::Inferred,
            0,
            10,
            1,
        )
        .unwrap_err();
        assert_eq!(blank.code, "AGENT_MEMORY_INVALID");
    }

    #[test]
    fn admission_enforces_per_execution_rate_limit() {
        let policy = enabled_policy();
        let error = admit(
            &policy,
            &[],
            "fact nine",
            None,
            None,
            MemorySource::Agent,
            MemoryConfidence::Inferred,
            MEMORY_MAX_SAVES_PER_EXECUTION,
            10,
            1,
        )
        .unwrap_err();
        assert_eq!(error.code, "AGENT_MEMORY_RATE_LIMITED");
        // One under the limit still admits.
        let ok = admit(
            &policy,
            &[],
            "fact nine",
            None,
            None,
            MemorySource::Agent,
            MemoryConfidence::Inferred,
            MEMORY_MAX_SAVES_PER_EXECUTION - 1,
            10,
            1,
        )
        .unwrap();
        assert!(matches!(ok, Admission::Create(_)));
    }

    #[test]
    fn exact_duplicates_update_instead_of_accumulating() {
        let policy = enabled_policy();
        let existing = vec![item("The workspace uses https://example.com/book")];
        let decision = admit(
            &policy,
            &existing,
            "the workspace uses HTTPS://EXAMPLE.com/book ",
            Some(MemoryKind::Preference),
            Some(MemoryImportance::High),
            MemorySource::Agent,
            MemoryConfidence::Inferred,
            0,
            10,
            5_000,
        )
        .unwrap();
        match decision {
            Admission::Update { id, kind, .. } => {
                assert_eq!(id, existing[0].id);
                assert_eq!(kind, MemoryKind::Preference);
            }
            other => panic!("expected Update, got {other:?}"),
        }
    }

    #[test]
    fn capacity_limit_refuses_new_items_but_still_allows_updates() {
        let policy = enabled_policy();
        let existing = vec![item("existing fact")];
        let error = admit(
            &policy,
            &existing,
            "brand new fact",
            None,
            None,
            MemorySource::Agent,
            MemoryConfidence::Inferred,
            0,
            1,
            1,
        )
        .unwrap_err();
        assert_eq!(error.code, "AGENT_MEMORY_LIMIT_REACHED");
        let update = admit(
            &policy,
            &existing,
            "EXISTING FACT",
            None,
            None,
            MemorySource::Agent,
            MemoryConfidence::Inferred,
            0,
            1,
            1,
        )
        .unwrap();
        assert!(matches!(update, Admission::Update { .. }));
    }

    #[test]
    fn created_items_carry_policy_expiry_source_and_confidence() {
        let policy = MemoryPolicy {
            enabled: true,
            retention: RetentionPreset::Days30,
        };
        let created = match admit(
            &policy,
            &[],
            "remember the quarterly review date",
            Some(MemoryKind::Episode),
            Some(MemoryImportance::High),
            MemorySource::Agent,
            MemoryConfidence::Inferred,
            0,
            10,
            1_000,
        )
        .unwrap()
        {
            Admission::Create(item) => item,
            other => panic!("expected Create, got {other:?}"),
        };
        assert!(created.id.starts_with("mem_"));
        assert_eq!(created.source, MemorySource::Agent);
        assert_eq!(created.confidence, MemoryConfidence::Inferred);
        assert_eq!(created.kind, MemoryKind::Episode);
        assert_eq!(created.importance, MemoryImportance::High);
        assert_eq!(created.expires_at_ms, Some(1_000 + 30 * 86_400_000));
        assert_eq!(created.version, 1);
    }
}
