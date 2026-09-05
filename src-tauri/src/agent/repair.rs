//! Tier-2 blueprint repair policy (ADR-027, opencode_input.txt §Tier 2).
//!
//! When Tier-1 deterministic replay (recorded selector → value-flow →
//! semantic re-derivation) fails for one step, the runtime may ask the
//! agent's own LLM for a scoped repair: locate ONE element by semantic
//! description and retry that step once. This module is the pure policy
//! around that call — budgets, sanitization, escalation — so the runtime
//! stays a thin orchestrator and the rules stay unit-testable.
//!
//! SECURITY: the repair prompt carries only the failed step's semantic
//! identity + a bounded page excerpt. It never carries credentials, cookies,
//! or full page contents (AGENTS.md §22). A suggested selector is untrusted
//! input: it is sanitized, length-capped, and re-executed through the normal
//! permission engine. `Ask` decisions still fail closed in replay.

/// Max LLM repair attempts per failed replay step (Tier 2 is scoped, not a
/// second agent loop).
pub const MAX_REPAIR_ATTEMPTS_PER_STEP: u32 = 2;
/// Max chars of page text sent to the repair model.
pub const REPAIR_EXCERPT_CHARS: usize = 4_000;
/// Max accepted selector length (generous for attribute selectors).
pub const MAX_SELECTOR_CHARS: usize = 400;
/// Tokens/time budget for one repair call (small, deterministic).
pub const REPAIR_MAX_TOKENS: u32 = 200;
pub const REPAIR_TIMEOUT_SECS: u64 = 15;

/// Outcome of the Tier-2 policy for one failed step.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RepairVerdict {
    /// Retry the step with this sanitized selector (up to budget).
    Retry,
    /// Stop repairing this step; escalate to Tier-3 full re-explore.
    EscalateToFullAgent,
    /// Give up the replay honestly (no selector, budget spent, or denied).
    AbortReplay,
}

/// Decides what to do after a repair attempt.
pub fn next_verdict(attempts_used: u32, got_selector: bool) -> RepairVerdict {
    if got_selector {
        return RepairVerdict::Retry;
    }
    if attempts_used >= MAX_REPAIR_ATTEMPTS_PER_STEP {
        RepairVerdict::EscalateToFullAgent
    } else {
        RepairVerdict::AbortReplay
    }
}

/// Sanitizes a model-suggested selector: first non-fence line only, no
/// markdown fences/quotes, bounded length, and must look like a selector (not
/// a sentence). Returns `None` when the model did not produce a usable value.
pub fn sanitize_selector(raw: &str) -> Option<String> {
    let first = raw
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .find(|line| !line.starts_with("```"))?;
    let mut line = first.to_string();
    line = line
        .trim()
        .trim_matches('"')
        .trim_matches('\'')
        .trim()
        .to_string();
    if line.is_empty() || line.len() > MAX_SELECTOR_CHARS {
        return None;
    }
    // Reject prose: a selector has no spaces-only words soup; require at
    // least one selector-ish anchor character or a short single token.
    let looks_like_selector = line.contains('#')
        || line.contains('.')
        || line.contains('[')
        || line.contains('>')
        || line.contains(':')
        || !line.contains(' ');
    if !looks_like_selector {
        return None;
    }
    Some(line)
}

/// Builds the scoped repair prompt (semantic identity + bounded excerpt).
pub fn repair_prompt(
    goal: &str,
    tag: Option<&str>,
    role: Option<&str>,
    name: Option<&str>,
    text: Option<&str>,
    original_selector: &str,
    page_excerpt: &str,
) -> String {
    let excerpt: String = page_excerpt.chars().take(REPAIR_EXCERPT_CHARS).collect();
    format!(
        "Task goal: {goal}\nTarget to locate: tag={tag:?} role={role:?} name={name:?} text={text:?} original_selector={original_selector}\nPage excerpt (first {REPAIR_EXCERPT_CHARS} chars):\n{excerpt}\n\nReturn ONLY a CSS selector string that would locate this element — no markdown, no explanation."
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_accepts_semantic_selectors() {
        assert_eq!(
            sanitize_selector("button[data-testid=\"join\"]"),
            Some("button[data-testid=\"join\"]".to_string())
        );
        assert_eq!(
            sanitize_selector("#signup-form"),
            Some("#signup-form".to_string())
        );
    }

    #[test]
    fn sanitize_rejects_prose_and_fences() {
        assert_eq!(sanitize_selector("click the join button please"), None);
        assert_eq!(
            sanitize_selector("```css\n#join\n```"),
            Some("#join".to_string())
        );
        assert_eq!(sanitize_selector(""), None);
        assert_eq!(sanitize_selector(&"a".repeat(MAX_SELECTOR_CHARS + 1)), None);
    }

    #[test]
    fn verdict_escalates_after_budget() {
        assert_eq!(next_verdict(0, true), RepairVerdict::Retry);
        assert_eq!(next_verdict(0, false), RepairVerdict::AbortReplay);
        assert_eq!(
            next_verdict(MAX_REPAIR_ATTEMPTS_PER_STEP, false),
            RepairVerdict::EscalateToFullAgent
        );
    }

    #[test]
    fn prompt_bounds_the_excerpt() {
        let long = "x".repeat(REPAIR_EXCERPT_CHARS + 500);
        let prompt = repair_prompt("goal", None, None, None, None, "body", &long);
        assert!(prompt.len() < long.len() + 500);
        assert!(prompt.contains("Return ONLY a CSS selector"));
    }
}
