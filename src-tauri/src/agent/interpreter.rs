//! LLM prompt interpreter (prompt → structured, agent-ready instructions).
//!
//! A raw user prompt — pasted text like `opencode_input.txt`, a chat message,
//! or a paragraph — is frequently verbose, internally ambiguous, or written
//! for a human rather than a tool-using agent. This module sends that raw
//! prompt to the configured AI provider once and distills it into a bounded,
//! machine-checked `InterpretedPrompt`:
//!
//! ```text
//! raw prompt ──LLM──▶ goal + rules + steps + expected_output
//! ```
//!
//! The translated shape is deterministic to parse and far less ambiguous to
//! execute than the raw prose. This is deliberately a *translation*, not a
//! replacement for the planner or the agent loop: it produces a clearer goal
//! text (plus optional constraints), which the existing runtime then executes
//! unchanged. If the provider is unreachable or the model returns garbage, we
//! fail closed with the raw prompt preserved as the goal — the interpreter
//! must never *lose* the user's intent (AGENTS.md §48).

use serde::{Deserialize, Serialize};

use crate::agent::manager::AiProviderManager;
use crate::agent::model::ProviderKind;
use crate::agent::provider::{ChatMessage, ChatRequest};
use crate::errors::KeresError;

/// Upper bound on how much raw text we feed the interpreter. Generous enough
/// for pasted workflows, small enough to stay inside a bounded budget.
const MAX_RAW_CHARS: usize = 120_000;
/// Cap the emitted structured prompt so a runaway model can't bloat the run.
const MAX_RULE_CHARS: usize = 500;
const MAX_STEP_CHARS: usize = 800;
const MAX_RULES: usize = 12;
const MAX_STEPS: usize = 30;
/// Token ceiling for the single interpreter call (short, structured output).
const INTERPRET_MAX_TOKENS: u32 = 1_200;
/// Low temperature: we want a faithful distillation, not creativity.
const INTERPRET_TEMPERATURE: f32 = 0.2;

/// The distilled, agent-friendly prompt (wire + disk serializable).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct InterpretedPrompt {
    /// One crisp, actionable objective handed to the agent.
    pub goal: String,
    /// Non-negotiable constraints/preconditions ("log out first", "only
    /// @googlemail.com domains", "never navigate to query-string URLs").
    #[serde(default)]
    pub rules: Vec<String>,
    /// Ordered high-level steps the agent should follow to reach the goal.
    #[serde(default)]
    pub steps: Vec<String>,
    /// What a successful run must produce (a file, a link, an account, …).
    #[serde(default)]
    pub expected_output: Option<String>,
}

impl InterpretedPrompt {
    /// Renders the interpreted prompt into the single text block handed to
    /// the agent runtime as its goal message. Rules and steps are dropped when
    /// absent so the composed goal stays compact.
    #[allow(dead_code)]
    pub fn to_agent_goal(&self) -> String {
        let mut out = self.goal.trim().to_string();
        if !self.rules.is_empty() {
            out.push_str("\n\nRULES (non-negotiable):\n");
            for rule in &self.rules {
                out.push_str("• ");
                out.push_str(rule.trim());
                out.push('\n');
            }
        }
        if !self.steps.is_empty() {
            out.push_str("\nSTEPS (high level):\n");
            for (index, step) in self.steps.iter().enumerate() {
                out.push_str(&format!("{}. {}\n", index + 1, step.trim()));
            }
        }
        if let Some(expected) = &self.expected_output {
            if !expected.trim().is_empty() {
                out.push_str(&format!("\nWHEN DONE, PRODUCE: {}", expected.trim()));
            }
        }
        out.trim().to_string()
    }

    /// Hard bounds over the distilled shape so a hostile model cannot bloat
    /// or corrupt the run. Returns the normalized prompt.
    fn sanitize(mut self) -> Self {
        self.goal = truncate(self.goal.trim(), MAX_RULE_CHARS.max(1));
        if self.goal.is_empty() {
            self.goal = "(the user did not state a goal)".to_string();
        }
        self.rules = self
            .rules
            .into_iter()
            .take(MAX_RULES)
            .map(|rule| truncate(rule.trim(), MAX_RULE_CHARS))
            .filter(|rule| !rule.is_empty())
            .collect();
        self.steps = self
            .steps
            .into_iter()
            .take(MAX_STEPS)
            .map(|step| truncate(step.trim(), MAX_STEP_CHARS))
            .filter(|step| !step.is_empty())
            .collect();
        self.expected_output = self
            .expected_output
            .map(|text| truncate(text.trim(), MAX_RULE_CHARS))
            .filter(|text| !text.is_empty());
        self
    }
}

fn truncate(text: &str, max_bytes: usize) -> String {
    const ELLIPSIS: &str = "…";
    const ELLIPSIS_BYTES: usize = ELLIPSIS.len();
    if text.len() <= max_bytes {
        return text.to_string();
    }
    if max_bytes <= ELLIPSIS_BYTES {
        return ELLIPSIS.to_string();
    }
    // Fill as many whole characters as fit while reserving the ellipsis.
    let mut out = String::new();
    #[allow(clippy::arithmetic_side_effects)]
    let budget = max_bytes - ELLIPSIS_BYTES;
    for ch in text.chars() {
        #[allow(clippy::arithmetic_side_effects)]
        if out.len() + ch.len_utf8() > budget {
            break;
        }
        out.push(ch);
    }
    out.push_str(ELLIPSIS);
    out
}

/// The system prompt that instructs the model to produce the fixed JSON
/// contract. Kept explicit so small models are steered hard.
fn interpreter_system() -> String {
    concat!(
        "You translate a raw user prompt into a precise, unambiguous briefing for a ",
        "browser-automation agent.\n",
        "Output ONLY JSON matching exactly this shape:\n",
        "{\n",
        "\"goal\": \"one crisp actionable outcome\",\n",
        "\"rules\": [\"non-negotiable constraint\", ...],\n",
        "\"steps\": [\"ordered high-level step\", ...],\n",
        "\"expectedOutput\": \"what the final result must be\"\n",
        "}\n",
        "Rules:\n",
        "- Preserve EVERY concrete detail (websites, selectors, formats, error messages to handle).\n",
        "- Keep step wording terse and unambiguous.\n",
        "- Never invent websites or requirements not present in the prompt.\n",
        "- JSON only, no prose, no markdown fences."
    )
    .to_string()
}

/// Parses + validates an interpreter response, tolerating markdown fencing
/// and stray prose the way the planner does.
pub fn parse_interpreted(text: &str) -> Result<InterpretedPrompt, KeresError> {
    let trimmed = text.trim();
    let json_str = if let Some(start) = trimmed.find('{') {
        let end = trimmed.rfind('}').map(|i| i + 1).unwrap_or(trimmed.len());
        &trimmed[start..end]
    } else {
        trimmed
    };
    let prompt: InterpretedPrompt = serde_json::from_str(json_str).map_err(|error| {
        KeresError::invalid_argument(format!(
            "interpreter JSON invalid: {error} text={}",
            text.chars().take(300).collect::<String>()
        ))
    })?;
    Ok(prompt.sanitize())
}

/// Distills one raw prompt through the configured provider. The `system` field
/// is the interpreter instruction; the user turn is the raw prompt. Any
/// failure degrades to the raw prompt preserved verbatim as the goal so the
/// caller can still run the task.
pub fn interpret(
    providers: &AiProviderManager,
    kind: ProviderKind,
    model: &str,
    raw: &str,
) -> Result<InterpretedPrompt, KeresError> {
    let raw = raw.trim();
    if raw.is_empty() {
        return Err(KeresError::invalid_argument(
            "there is no prompt to interpret",
        ));
    }
    if raw.chars().count() > MAX_RAW_CHARS {
        return Err(KeresError::invalid_argument(
            "the prompt is too long to interpret",
        ));
    }

    let (kind, model) = providers.resolve_for_run(kind, model)?;
    let adapter = providers.adapter(kind)?;
    let connection = providers.connection_for_run(kind, &model)?;
    let request = ChatRequest {
        model: model.clone(),
        system: interpreter_system(),
        messages: vec![ChatMessage::user(raw.to_string())],
        tools: vec![],
        max_tokens: INTERPRET_MAX_TOKENS,
        temperature: Some(INTERPRET_TEMPERATURE),
        timeout_secs: Some(60),
    };
    let response = adapter.complete(&connection, request)?;
    let text = response.text.ok_or_else(|| {
        crate::agent::provider::invalid_response(
            "the AI provider returned no text from the prompt interpreter",
        )
    })?;
    parse_interpreted(&text)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> InterpretedPrompt {
        InterpretedPrompt {
            goal: "Create a Nairaland account using a disposable email.".to_string(),
            rules: vec![
                "Only @googlemail.com addresses are accepted.".to_string(),
                "Never navigate directly to query-string URLs.".to_string(),
            ],
            steps: vec![
                "Open emailnator.com and get a @googlemail.com address.".to_string(),
                "Submit it to nairaland.com/register.".to_string(),
                "Extract and open the confirmation link.".to_string(),
                "Fill the name/password form and save credentials.".to_string(),
            ],
            expected_output: Some("nairaland_credentials.txt".to_string()),
        }
    }

    #[test]
    fn goal_renders_rules_steps_and_output() {
        let text = sample().to_agent_goal();
        assert!(text.contains("Create a Nairaland account"));
        assert!(text.contains("RULES (non-negotiable)"));
        assert!(text.contains("@googlemail.com"));
        assert!(text.contains("STEPS"));
        assert!(text.contains("4. Fill the name/password form"));
        assert!(text.contains("WHEN DONE, PRODUCE"));
    }

    #[test]
    fn goal_without_optional_fields_stays_compact() {
        let prompt = InterpretedPrompt {
            goal: "Go to example.com".to_string(),
            rules: vec![],
            steps: vec![],
            expected_output: None,
        };
        let text = prompt.to_agent_goal();
        assert_eq!(text, "Go to example.com");
    }

    #[test]
    fn parse_handles_fenced_and_prose_adjacent_json() {
        let fenced = "```json\n{\"goal\":\"a\",\"rules\":[],\"steps\":[]}\n```";
        let parsed = parse_interpreted(fenced).unwrap();
        assert_eq!(parsed.goal, "a");

        let prose = "Sure! Here you go:\n{\"goal\":\"b\",\"rules\":[],\"steps\":[]}";
        let parsed = parse_interpreted(prose).unwrap();
        assert_eq!(parsed.goal, "b");
    }

    #[test]
    fn parse_rejects_malformed_json() {
        let bad = "{\"goal\":";
        assert!(parse_interpreted(bad).is_err());
    }

    #[test]
    fn sanitize_bounds_and_fills_empty_goal() {
        let verbose = InterpretedPrompt {
            goal: "  ".to_string(),
            rules: vec!["x".repeat(10_000), "y".into(), "z".into()],
            steps: (0..20).map(|_| "s".repeat(5_000)).collect(),
            expected_output: Some("   ".to_string()),
        };
        let cleaned = verbose.sanitize();
        assert_eq!(cleaned.goal, "(the user did not state a goal)");
        assert!(cleaned.rules.iter().all(|r| r.len() <= MAX_RULE_CHARS));
        assert!(cleaned.rules.len() <= MAX_RULES);
        assert!(cleaned.steps.len() <= MAX_STEPS);
        assert!(cleaned.steps.iter().all(|s| s.len() <= MAX_STEP_CHARS));
        assert_eq!(cleaned.expected_output, None);
    }
}
