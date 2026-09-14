//! Layered planner: observe -> plan -> execute -> verify.
//!
//! The LLM is asked to produce a bounded structured `Plan` (JSON) instead of
//! raw tool_calls. The planner prompt is token-saved: lite mode strips
//! descriptions, caps history, and forces short plans (max 3 steps).

use serde::{Deserialize, Serialize};

use crate::agent::model::AgentDefinition;
use crate::errors::KeresError;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[allow(dead_code)]
pub struct PlanStep {
    pub tool: String,
    pub arguments: serde_json::Value,
    /// What the executor should see after this step to consider it verified.
    #[serde(default)]
    pub verify_hint: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[allow(dead_code)]
pub struct Plan {
    pub steps: Vec<PlanStep>,
    #[serde(default)]
    pub rationale: Option<String>,
}

impl Plan {
    #[allow(dead_code)]
    pub fn validate(&self) -> Result<(), KeresError> {
        if self.steps.is_empty() || self.steps.len() > 3 {
            return Err(KeresError::invalid_argument(format!(
                "plan must have 1-3 steps, got {}",
                self.steps.len()
            )));
        }
        for step in &self.steps {
            if step.tool.trim().is_empty() {
                return Err(KeresError::invalid_argument("plan step missing tool"));
            }
            if !step.arguments.is_object() {
                return Err(KeresError::invalid_argument(format!(
                    "plan step {} arguments must be object",
                    step.tool
                )));
            }
            // Reject hallucinated URLs like "tab.com" / "tab" / "newtab.com" —
            // tiny models extract the word "tab" from goal hints and hallucinate
            // a fake host. Use `open_tab` for tab operations, not `navigate`.
            if matches!(step.tool.as_str(), "navigate" | "open_tab") {
                if let Some(url) = step.arguments.get("url").and_then(|v| v.as_str()) {
                    let lower = url.trim().to_lowercase();
                    if matches!(
                        lower.as_str(),
                        "tab" | "tab.com" | "newtab" | "newtab.com" | "tabs.com"
                    ) || lower.ends_with(".tab")
                        || lower.starts_with("tab.")
                        || lower.contains("tab.com")
                    {
                        return Err(KeresError::invalid_argument(format!(
                            "plan step {} rejected: '{url}' is a hallucinated tab URL — use open_tab() for tab operations or provide a real https URL",
                            step.tool
                        )));
                    }
                }
            }
        }
        Ok(())
    }
}

/// Builds the planner system prompt (token-saving, layered).
#[allow(dead_code)]
pub fn planner_prompt(preset_line: &str, lite: bool) -> String {
    if lite {
        format!(
             "Planner. One task. {preset_line}\n\
               Output JSON only (a steps array of tool/arguments objects), 1-3 steps. Tools: snapshot,navigate,click,fill,press_key,scroll,wait,open_tab,switch_tab,list_tabs,close_tab,finish,memory_* ,write_file,composio_list_tools,composio_execute etc. No prose."
        )
    } else {
        format!(
            "You are the Keres planner. {preset_line}\n\
             Observe the page, then output a JSON plan: {{\"steps\":[{{\"tool\":\"...\",\"arguments\":{{}},\"verify_hint\":\"what success looks like\"}}]}}\n\
             Rules: 1-3 steps per plan, use snapshot refs, verify after each step, finish when goal met. Output JSON only.\n\
             \n\
             MULTI-SITE / MULTI-TAB WORKFLOWS (CRITICAL):\n\
             - When the goal involves TWO sites at once (e.g. register on Site A, verify email on Site B), use OPEN_TAB for the second site.\n\
             - KEEP EACH SITE IN ITS OWN TAB. Never bounce a single tab back and forth with NAVIGATE.\n\
             - Example: 1) open_tab(nairaland.com/register), 2) open_tab(mail.rambler.ru), 3) switch_tab back to nairaland, 4) fill form, 5) click submit.\n\
             - Use LIST_TABS to see open tabs, SWITCH_TAB to move between them.\n\
             - NEVER navigate to 'tab.com' or any fake URL — the planner sometimes hallucinates this from the word 'tab' in the goal. Use open_tab with REAL URLs only.\n\
             \n\
             FORM FILLING:\n\
             - Use FILL with the snapshot ref (e.g. {{\"target\":{{\"ref\":\"el_5\"}},\"value\":\"user@domain.com\"}}).\n\
             - If FILL fails, the runtime will auto-fallback to JavaScript evaluation — but always try FILL first.\n\
             - Use PRESS_KEY with \"Enter\" to submit forms after filling.\n\
             \n\
             VERIFICATION HINTS:\n\
             - After NAVIGATE: \"page loaded, title visible\"\n\
             - After OPEN_TAB: \"new tab opened, URL matches\"\n\
             - After FILL: \"field value set\"\n\
             - After CLICK: \"navigation or dialog appeared\"\n\
             - After PRESS_KEY: \"form submitted or action triggered\""
        )
    }
}

/// Tries to parse a Plan from LLM JSON text. Handles markdown fencing.
#[allow(dead_code)]
pub fn parse_plan(text: &str, _def: Option<&AgentDefinition>) -> Result<Plan, KeresError> {
    let trimmed = text.trim();
    // Strip ```json ... ``` if present
    let json_str = if trimmed.starts_with("```") {
        let start = trimmed.find('{').unwrap_or(0);
        let end = trimmed.rfind('}').map(|i| i + 1).unwrap_or(trimmed.len());
        &trimmed[start..end]
    } else if let Some(s) = trimmed.find('{') {
        let e = trimmed.rfind('}').map(|i| i + 1).unwrap_or(trimmed.len());
        &trimmed[s..e]
    } else {
        trimmed
    };
    let plan: Plan = serde_json::from_str(json_str).map_err(|e| {
        KeresError::invalid_argument(format!(
            "planner JSON invalid: {e} text={}",
            text.chars().take(300).collect::<String>()
        ))
    })?;
    plan.validate()?;
    Ok(plan)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn valid_plan_passes() {
        let p = Plan {
            steps: vec![PlanStep {
                tool: "snapshot".into(),
                arguments: serde_json::json!({}),
                verify_hint: None,
            }],
            rationale: None,
        };
        assert!(p.validate().is_ok());
    }
    #[test]
    fn empty_plan_fails() {
        let p = Plan {
            steps: vec![],
            rationale: None,
        };
        assert!(p.validate().is_err());
    }
    #[test]
    fn parse_json_plan() {
        let txt = r#"{"steps":[{"tool":"navigate","arguments":{"url":"https://example.com"}}]}"#;
        let plan = parse_plan(txt, None).unwrap();
        assert_eq!(plan.steps[0].tool, "navigate");
    }
}
