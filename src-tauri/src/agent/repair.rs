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
/// markdown fences/quotes, bounded length, must look like a selector (not
/// a sentence), and must not use jQuery-only pseudo-classes. Returns `None`
/// when the model did not produce a usable value.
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
    // Reject jQuery extensions (observed live: `body:contains("…")` for an
    // AI repair, which died as a SCRIPT_ERROR at replay — `:contains()` was
    // never standardized and `querySelector` throws on it). Standard
    // lookalikes (`:first-child`, `:checked`, `:has()`, `::first-line`)
    // must keep passing — see tests.
    if has_jquery_pseudo(&line) {
        return None;
    }
    Some(line)
}

/// True when the selector uses jQuery-only pseudo-classes, which
/// `querySelector` rejects with a SyntaxError. Matching is
/// case-insensitive and quote-aware: quoted attribute values are skipped so
/// `[data-x="a:hidden"]` stays legal, `::first-line` keeps its double
/// colon, and `:first-child` keeps its dash suffix.
fn has_jquery_pseudo(sel: &str) -> bool {
    // Strip quoted spans first (attribute values may legally contain anything).
    let mut unquoted = String::with_capacity(sel.len());
    let mut quote: Option<char> = None;
    let mut prev_backslash = false;
    for ch in sel.chars() {
        if prev_backslash {
            prev_backslash = false;
            continue;
        }
        if ch == '\\' {
            prev_backslash = true;
            unquoted.push(ch);
            continue;
        }
        match quote {
            Some(q) => {
                if ch == q {
                    quote = None;
                }
            }
            None => {
                if ch == '"' || ch == '\'' {
                    quote = Some(ch);
                } else {
                    unquoted.push(ch);
                }
            }
        }
    }
    let lower = unquoted.to_ascii_lowercase();
    // Functional jQuery pseudos: `:name(` never occurs in standard CSS
    // (`:has(`, `:not(`, `:is(`, `:where(`, `:nth-child(`, `:lang(` are the
    // legal functional forms and are not listed here).
    for name in ["contains", "eq", "gt", "lt"] {
        if lower.contains(&format!(":{name}(")) {
            return true;
        }
    }
    // Bare jQuery pseudos: `:name` not followed by `-`, alphanumerics, or
    // preceded by another `:` (pseudo-elements) / part of a longer name.
    const BARE: &[&str] = &[
        "even", "odd", "first", "last", "parent", "header", "animated", "button", "input", "image",
        "password", "radio", "checkbox", "submit", "reset", "file", "hidden", "visible",
        "selected", "text",
    ];
    let bytes = lower.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b':' {
            // Skip `::pseudo-element`.
            if i > 0 && bytes[i - 1] == b':' {
                i += 1;
                continue;
            }
            for name in BARE {
                let end = i + 1 + name.len();
                if end <= bytes.len() && &lower[i + 1..end] == *name {
                    let next = bytes.get(end).copied().unwrap_or(b' ');
                    // A dash continues a standard pseudo (`:first-child`);
                    // alphanumerics continue a longer name; anything else
                    // (`)`, `,`, whitespace, end, combinators…) ends it.
                    if !(next == b'-' || next.is_ascii_alphanumeric()) {
                        return true;
                    }
                }
            }
        }
        i += 1;
    }
    false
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
    fn sanitize_rejects_jquery_pseudos() {
        // Observed live: a repair reply of `body:contains("…")` died as a
        // SCRIPT_ERROR at replay — jQuery extensions are never valid CSS.
        for bad in [
            "body:contains(\"Please\")",
            "BODY:CONTAINS(\"x\")",
            "div:eq(2)",
            "li:gt(0)",
            "li:lt(3)",
            "tr:even",
            "tr:odd",
            "p:first",
            "div:last",
            "a:hidden",
            "input:visible",
            "div:parent",
            "span:animated",
            "input:button",
            "form:input",
            "img:image",
            "input:password",
            "input:radio",
            "input:checkbox",
            "input:submit",
            "input:file",
            "input:text",
            "option:selected",
            "h1:header",
        ] {
            assert_eq!(sanitize_selector(bad), None, "must reject {bad}");
        }
    }

    #[test]
    fn sanitize_keeps_standard_lookalikes() {
        // Standard pseudos that merely resemble the jQuery set must pass:
        // dash-suffixed structural pseudos, pseudo-elements, functional
        // pseudos, UI states, and colons inside quoted attribute values.
        for good in [
            "li:first-child",
            "li:last-of-type",
            "p::first-line",
            "a::before",
            "div:has(> p)",
            "div:not(.gone)",
            "input:checked",
            "input:disabled",
            "li:nth-child(2n)",
            "a:hover",
            ":root",
            "p:empty",
            "button[data-testid=\"join\"]",
            "[data-x=\"a:hidden\"]",
        ] {
            assert_eq!(
                sanitize_selector(good),
                Some(good.to_string()),
                "must keep {good}"
            );
        }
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
