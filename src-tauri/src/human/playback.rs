//! Human playback — interprets a `HumanRecording` through the same
//! `AutomationManager` seam as agent replay. Variables (`{{Name}}`) are live
//! extracts; conditions are polled waits (not a workflow engine).

use std::collections::HashMap;
use std::time::{Duration, Instant};

use calamine::Reader;

use crate::automation::manager::AutomationManager;
use crate::automation::model::{AutomationOperation, ElementTarget, Locator, WaitForSelectorState};
use crate::errors::KeresError;
use crate::session::manager::SessionManager;

/// How long an interaction step waits for its target element to appear before
/// giving up. Human-recorded flows navigate to SPAs whose DOM mounts after the
/// `load` event, so a click that fires immediately after `tab_open`/`navigate`
/// would otherwise fail with `ELEMENT_NOT_FOUND`. The wait mirrors Playwright's
/// auto-wait: bounded, engine-neutral, and non-fatal when the element truly is
/// absent (the underlying action then reports its own error). A generous bound
/// also lets anti-bot challenge pages (e.g. Cloudflare "Just a moment") auto-
/// resolve in a real browser before the interaction runs.
const AUTO_WAIT_TIMEOUT_MS: u64 = 30_000;
/// Short wait for the alternate locator form, only used when the primary
/// form never attached. Bounded so a doubly-stale step cannot stall a run.
const ALT_WAIT_TIMEOUT_MS: u64 = 5_000;

use super::recording::{
    ConditionOperator, ConditionSource, HumanRecording, HumanStep, HumanStepKind, OnStuck,
    StepResilience, DEFAULT_AI_FIX_BUDGET,
};

/// One place AI (or a resilience option) intervened during a replay. Surfaced
/// in run history so users see exactly where the run deviated from the script.
/// `kind` is `"repaired"` (AI found a new selector) or `"skipped"` (an
/// optional step whose target wasn't on the page).
#[derive(Debug, Clone)]
pub struct AiFixRecord {
    pub step_seq: u32,
    pub kind: String,
    pub detail: String,
}

#[derive(Debug, Clone)]
pub struct HumanPlaybackResult {
    pub completed: usize,
    pub failed_step: Option<u32>,
    pub error: Option<String>,
    pub variables: HashMap<String, String>,
    /// Interventions applied during this replay (AI repairs + optional skips).
    pub ai_fixes: Vec<AiFixRecord>,
    /// How many times the run restarted from step 1 (top-level restart
    /// steps and If then-do restarts). Surfaced so a restart-heavy run is
    /// visible instead of looking like a single clean pass.
    pub restarts: usize,
}

/// Shown when an AI step or AI repair cannot run — no provider connected, the
/// call failed, or the run's repair budget is spent. Replay pauses with this
/// message instead of inventing data: a loud stop is always better than a
/// silent fabricated value.
pub const AI_PROVIDER_REQUIRED_MSG: &str = "This step needs an AI decision, but no AI provider is connected. Connect one under Workflows → AI providers, then replay.";

/// Normalizes a provider/model hint from the UI. The recorder's "Auto" option
/// arrives as an empty or `"auto"` string — not as a missing key — and must
/// resolve to "no preference" (first configured provider / its first model).
/// Without this, `Some("")` skips the `unwrap_or_else` fallback and the
/// literal `""`/`"auto"` is sent to the provider API, which rejects it while
/// a concrete choice works fine.
pub fn normalize_provider_hint(hint: Option<String>) -> Option<String> {
    hint.map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty() && !v.eq_ignore_ascii_case("auto"))
}

/// Effective per-run cap on scoped AI fixes. `None` (recordings saved before
/// budgets existed, including every draft) gets the default; `Some(0)`
/// disables AI repairs for the whole run.
pub fn effective_ai_fix_budget(recording: &HumanRecording) -> u32 {
    recording.ai_fix_budget.unwrap_or(DEFAULT_AI_FIX_BUDGET)
}

/// True when the failure means "the target isn't on the page" (as opposed to
/// a broken session, bad arguments, etc.). Only these qualify for
/// skip-if-missing and AI repair — anything else fails honestly.
fn is_missing_target_error(code: &str, message: &str) -> bool {
    matches!(code, "ELEMENT_NOT_FOUND" | "ELEMENT_STALE")
        || message.contains("no target element")
        || message.contains("ELEMENT_NOT_FOUND")
        || message.contains("ELEMENT_STALE")
}

/// Split model output across the step's declared output names. Pure (no I/O)
/// so it is unit-testable: JSON objects unwrap by key, CSV splits by
/// position, anything else fills the single declared name.
fn distribute_ai_output(var_names: &str, text: &str, vars: &mut HashMap<String, String>) {
    let trimmed = text.trim();
    if var_names.contains(',') {
        // Expect JSON object
        if let Ok(val) = serde_json::from_str::<serde_json::Value>(trimmed) {
            if let Some(obj) = val.as_object() {
                for name in var_names
                    .split(',')
                    .map(|s| s.trim())
                    .filter(|s| !s.is_empty())
                {
                    if let Some(v) = obj.get(name).and_then(|x| x.as_str()) {
                        vars.insert(name.to_string(), v.to_string());
                    } else if let Some(v) = obj.get(name) {
                        vars.insert(
                            name.to_string(),
                            v.to_string().trim_matches('"').to_string(),
                        );
                    }
                }
            } else if let Some(first) = var_names.split(',').next() {
                vars.insert(first.trim().to_string(), trimmed.to_string());
            }
        } else {
            // Try comma-separated values by position
            let parts: Vec<&str> = trimmed.split(',').collect();
            let names: Vec<&str> = var_names.split(',').map(|s| s.trim()).collect();
            for (i, name) in names.iter().enumerate() {
                if let Some(p) = parts.get(i) {
                    vars.insert(name.to_string(), p.trim().trim_matches('"').to_string());
                }
            }
            if vars.is_empty() {
                vars.insert(
                    var_names.split(',').next().unwrap().trim().to_string(),
                    trimmed.to_string(),
                );
            }
        }
    } else {
        // Single var — if AI returned JSON object with that key, unwrap
        let value = if let Ok(val) = serde_json::from_str::<serde_json::Value>(trimmed) {
            if let Some(obj) = val.as_object() {
                if let Some(v) = obj.get(var_names.trim()).and_then(|x| x.as_str()) {
                    v.to_string()
                } else if obj.len() == 1 {
                    obj.values()
                        .next()
                        .and_then(|x| x.as_str())
                        .unwrap_or(trimmed)
                        .to_string()
                } else {
                    trimmed.to_string()
                }
            } else {
                trimmed.to_string()
            }
        } else {
            trimmed.to_string()
        };
        vars.insert(var_names.trim().to_string(), value);
    }
}

fn substitute_vars(raw: &str, vars: &HashMap<String, String>, clipboard: Option<&str>) -> String {
    // Token-based substitution that supports combined placeholders like
    // {{username, password}} — AI steps output several variables as one token
    // (e.g. `output as {{username, password}}`). We resolve each name inside
    // the braces and join the values with a space so a single dropdown option
    // can feed multiple variables. Kept dependency-free (no regex crate).
    fn lookup<'a>(
        name: &'a str,
        vars: &'a HashMap<String, String>,
        clipboard: Option<&str>,
    ) -> Option<String> {
        if name.eq_ignore_ascii_case("clipboard") {
            return clipboard.map(|s| s.to_string());
        }
        vars.get(name).cloned()
    }

    let mut out = raw.to_string();
    let bytes = raw.as_bytes();
    let mut i = 0;
    while i + 1 < bytes.len() {
        if bytes[i] == b'{' && bytes[i + 1] == b'{' {
            // find closing }}
            if let Some(rel) = out[i + 2..].find("}}") {
                let inner = out[i + 2..i + 2 + rel].trim().to_string();
                let names: Vec<&str> = inner
                    .split(',')
                    .map(|s| s.trim())
                    .filter(|s| !s.is_empty())
                    .collect();
                if !names.is_empty() {
                    if names.len() > 1 {
                        let mut resolved = Vec::new();
                        let mut all_found = true;
                        for name in &names {
                            match lookup(name, vars, clipboard) {
                                Some(v) => resolved.push(v),
                                None => all_found = false,
                            }
                        }
                        if all_found {
                            out = out.replacen(&format!("{{{{{inner}}}}}"), &resolved.join(" "), 1);
                        }
                    } else {
                        let name = names[0];
                        if let Some(v) = lookup(name, vars, clipboard) {
                            out = out.replacen(&format!("{{{{{inner}}}}}"), &v, 1);
                        }
                    }
                }
                i = i + 2 + rel + 2;
                continue;
            }
        }
        i += 1;
    }
    // Last-chance literal clipboard replacement (case variations)
    if let Some(cb) = clipboard {
        for pat in ["{{clipboard}}", "{{Clipboard}}", "{{ clipboard }}"] {
            out = out.replace(pat, cb);
        }
    }
    out
}

fn locator_for(step: &HumanStep) -> Option<Locator> {
    if let Some(loc) = &step.locator {
        return Some(loc.clone());
    }
    if let Some(sel) = &step.selector {
        if !sel.is_empty() {
            return Some(Locator::Css {
                selector: sel.clone(),
            });
        }
    }
    None
}

fn target_for(step: &HumanStep) -> Option<ElementTarget> {
    locator_for(step).map(|locator| ElementTarget::Locator { locator })
}

/// The locator form replay did NOT try first: when a step carries both a
/// structured (semantic) locator and the recorded CSS selector, a miss on
/// one retries the other before snapshot regeneration / AI repair. Either
/// form can go stale independently (redesigned classes break CSS; changed
/// labels break semantic), so a single-shot choice silently fails flows
/// that the other form would have saved.
fn alternate_target_for(step: &HumanStep) -> Option<ElementTarget> {
    let semantic = step.locator.clone();
    let css = step
        .selector
        .clone()
        .filter(|s| !s.is_empty())
        .map(|selector| Locator::Css { selector });
    match locator_for(step) {
        // Primary came from the semantic locator → alternate is CSS.
        Some(Locator::Css { .. }) => semantic.map(|locator| ElementTarget::Locator { locator }),
        // Primary came from CSS (or is some other non-CSS form) → alternate
        // is CSS when the primary was semantic, else the semantic form.
        Some(_) => css.map(|locator| ElementTarget::Locator { locator }),
        None => None,
    }
}

/// Rebuilds an automation operation with a different element target,
/// preserving every other field. Used for the alternate-locator retry so
/// all element kinds (not just click/fill/type/press) benefit.
fn retarget_op(op: AutomationOperation, target: ElementTarget) -> AutomationOperation {
    use AutomationOperation::*;
    match op {
        Click {
            page_id,
            target: _,
            click_count,
        } => Click {
            page_id,
            target,
            click_count,
        },
        DoubleClick { page_id, target: _ } => DoubleClick { page_id, target },
        Fill {
            page_id,
            target: _,
            value,
        } => Fill {
            page_id,
            target,
            value,
        },
        TypeText {
            page_id,
            target: _,
            text,
        } => TypeText {
            page_id,
            target,
            text,
        },
        Press {
            page_id,
            target: _,
            key,
        } => Press {
            page_id,
            target,
            key,
        },
        SelectOption {
            page_id,
            target: _,
            values,
        } => SelectOption {
            page_id,
            target,
            values,
        },
        Check { page_id, target: _ } => Check { page_id, target },
        Uncheck { page_id, target: _ } => Uncheck { page_id, target },
        Hover { page_id, target: _ } => Hover { page_id, target },
        Focus { page_id, target: _ } => Focus { page_id, target },
        Blur { page_id, target: _ } => Blur { page_id, target },
        ScrollIntoView { page_id, target: _ } => ScrollIntoView { page_id, target },
        ScreenshotElement {
            page_id,
            target: _,
            format,
            quality,
        } => ScreenshotElement {
            page_id,
            target,
            format,
            quality,
        },
        GetText { page_id, target: _ } => GetText { page_id, target },
        GetAttribute {
            page_id,
            target: _,
            name,
        } => GetAttribute {
            page_id,
            target,
            name,
        },
        GetProperty {
            page_id,
            target: _,
            name,
        } => GetProperty {
            page_id,
            target,
            name,
        },
        GetHtml { page_id, target: _ } => GetHtml { page_id, target },
        IsVisible { page_id, target: _ } => IsVisible { page_id, target },
        IsEnabled { page_id, target: _ } => IsEnabled { page_id, target },
        IsChecked { page_id, target: _ } => IsChecked { page_id, target },
        IsEditable { page_id, target: _ } => IsEditable { page_id, target },
        SetInputFiles {
            page_id,
            target: _,
            files,
        } => SetInputFiles {
            page_id,
            target,
            files,
        },
        other => other,
    }
}

/// Cap on run restarts (top-level or from an If then-do): prevents an
/// accidental infinite loop when a condition stays met forever.
const MAX_REPLAY_RESTARTS: usize = 50;

/// Closes every tab the run opened (except the initial page), clears tab
/// names, and resets run state so replay restarts from step 1. Shared by the
/// top-level restart step and If then-do restarts — previously then-do
/// restarts silently did nothing because `execute_step` has no restart arm.
#[allow(clippy::too_many_arguments)]
fn perform_restart(
    sessions: &SessionManager,
    session_id: &str,
    initial_page_id: &str,
    page_id: &mut String,
    tab_names: &mut HashMap<String, String>,
    completed: &mut usize,
    restart_count: &mut usize,
) -> Result<(), String> {
    if let Ok(pages) = sessions.list_pages(session_id) {
        for p in pages {
            if p.page_id != initial_page_id {
                let _ = sessions.close_page(session_id, &p.page_id);
            }
        }
    }
    tab_names.clear();
    *page_id = initial_page_id.to_string();
    *completed = 0;
    *restart_count += 1;
    if *restart_count > MAX_REPLAY_RESTARTS {
        return Err("restart step exceeded the replay restart limit".to_string());
    }
    Ok(())
}

/// True when an operation resolves a page element and so benefits from an
/// auto-wait before execution. Read-only probes (extract, clipboard copy) are
/// excluded — the subsequent step handles their own result.
fn op_needs_target(op: &AutomationOperation) -> bool {
    matches!(
        op,
        AutomationOperation::Click { .. }
            | AutomationOperation::DoubleClick { .. }
            | AutomationOperation::Fill { .. }
            | AutomationOperation::TypeText { .. }
            | AutomationOperation::Press { .. }
            | AutomationOperation::SelectOption { .. }
            | AutomationOperation::Check { .. }
            | AutomationOperation::Uncheck { .. }
            | AutomationOperation::Hover { .. }
            | AutomationOperation::Focus { .. }
            | AutomationOperation::Blur { .. }
            | AutomationOperation::ScrollIntoView { .. }
            | AutomationOperation::SetInputFiles { .. }
            | AutomationOperation::GetText { .. }
            | AutomationOperation::GetAttribute { .. }
            | AutomationOperation::GetProperty { .. }
            | AutomationOperation::GetHtml { .. }
            | AutomationOperation::IsVisible { .. }
            | AutomationOperation::IsEnabled { .. }
            | AutomationOperation::IsChecked { .. }
            | AutomationOperation::IsEditable { .. }
    )
}

/// Resolve which page a TabSwitch / TabClose targets. Priority:
/// 1. exact tab name → the page registered by a TabOpen step;
/// 2. exact URL recorded when the tab was picked (ignoring query strings);
/// 3. substring match on URL/title/pageId.
/// Never returns an arbitrary page — callers decide the fallback.
fn resolve_tab_page(
    tab_names: &HashMap<String, String>,
    meta: &std::collections::BTreeMap<String, String>,
    hint: &str,
    vars: &HashMap<String, String>,
    pages: &[crate::session::model::PageModel],
) -> Option<String> {
    let hint = substitute_vars(hint, vars, None);
    let hint_low = hint.to_lowercase();
    if let Some(pid) = tab_names.get(hint.as_str()) {
        if pages.iter().any(|p| p.page_id == *pid) {
            return Some(pid.clone());
        }
    }
    if let Some(turl) = meta.get("targetUrl") {
        let turl = substitute_vars(turl, vars, None);
        let turl_base = turl.split('?').next().unwrap_or(&turl);
        if let Some(p) = pages
            .iter()
            .find(|p| p.url == turl || p.url.split('?').next().unwrap_or(&p.url) == turl_base)
        {
            return Some(p.page_id.clone());
        }
    }
    pages
        .iter()
        .find(|p| {
            p.url.to_lowercase().contains(&hint_low)
                || p.title.to_lowercase().contains(&hint_low)
                || p.page_id.to_lowercase().contains(&hint_low)
        })
        .map(|p| p.page_id.clone())
}

fn eval_condition(
    automation: &AutomationManager,
    sessions: &SessionManager,
    session_id: &str,
    page_id: &str,
    cond: &super::recording::HumanCondition,
    vars: &HashMap<String, String>,
) -> Result<bool, KeresError> {
    let expected = substitute_vars(&cond.expected, vars, None);
    let left_value: Option<String> = match cond.source {
        ConditionSource::Constant => Some(cond.expected.clone()),
        ConditionSource::Variable => {
            let var_name = cond.selector.as_deref().unwrap_or(&cond.expected);
            let var_name = var_name
                .trim_matches(|c| c == '{' || c == '}' || c == ' ')
                .to_string();
            Some(vars.get(&var_name).cloned().unwrap_or_default())
        }
        ConditionSource::Clipboard => Some(read_clipboard().unwrap_or_default()),
        ConditionSource::PageUrl => {
            let pages = sessions.list_pages(session_id)?;
            let url = pages
                .iter()
                .find(|p| p.page_id == page_id)
                .map(|p| p.url.clone())
                .unwrap_or_default();
            Some(url)
        }
        ConditionSource::PageTitle => {
            let pages = sessions.list_pages(session_id)?;
            let title = pages
                .iter()
                .find(|p| p.page_id == page_id)
                .map(|p| p.title.clone())
                .unwrap_or_default();
            Some(title)
        }
        ConditionSource::Element => {
            let primary = cond.locator.clone().or_else(|| {
                cond.selector.as_ref().map(|s| Locator::Css {
                    selector: s.clone(),
                })
            });
            // Retry the untried locator form before giving up: a condition
            // that can never see its element behaves as "not met" and
            // silently skips the then-do branch.
            let alternate = match &primary {
                Some(Locator::Css { .. }) => cond.locator.clone(),
                Some(_) => cond.selector.as_ref().map(|s| Locator::Css {
                    selector: s.clone(),
                }),
                None => None,
            };
            let attr = cond.attribute.as_deref().unwrap_or("text");
            let mut text_value: Option<String> = None;
            for locator in [primary, alternate].into_iter().flatten() {
                let target = ElementTarget::Locator { locator };
                let op = match attr {
                    "value" => AutomationOperation::GetProperty {
                        page_id: page_id.to_string(),
                        target: target.clone(),
                        name: "value".to_string(),
                    },
                    "text" => AutomationOperation::GetText {
                        page_id: page_id.to_string(),
                        target,
                    },
                    other => AutomationOperation::GetAttribute {
                        page_id: page_id.to_string(),
                        target,
                        name: other.to_string(),
                    },
                };
                match automation.execute(crate::automation::model::AutomationRequest {
                    session_id: session_id.to_string(),
                    action_id: None,
                    operation: op,
                }) {
                    Ok(res) if res.status == crate::automation::model::ActionStatus::Completed => {
                        let data = res.data.unwrap_or(serde_json::Value::Null);
                        let text = data
                            .as_str()
                            .map(|s| s.to_string())
                            .or_else(|| {
                                data.get("value")
                                    .and_then(|v| v.as_str())
                                    .map(|s| s.to_string())
                            })
                            .or_else(|| {
                                data.get("text")
                                    .and_then(|v| v.as_str())
                                    .map(|s| s.to_string())
                            })
                            .unwrap_or_else(|| data.to_string());
                        text_value = Some(text);
                        break;
                    }
                    _ => {}
                }
            }
            text_value
        }
    };

    let left = left_value.unwrap_or_default();
    let ok = match cond.operator {
        ConditionOperator::Contains => left.contains(&expected),
        ConditionOperator::NotContains => !left.contains(&expected),
        ConditionOperator::Equals => left == expected,
        ConditionOperator::NotEquals => left != expected,
        ConditionOperator::Exists => !left.trim().is_empty(),
        ConditionOperator::NotExists => left.trim().is_empty(),
        ConditionOperator::Visible => !left.trim().is_empty(),
        ConditionOperator::Hidden => left.trim().is_empty(),
    };
    Ok(ok)
}

fn read_clipboard() -> Option<String> {
    arboard::Clipboard::new()
        .ok()
        .and_then(|mut cb| cb.get_text().ok())
}

fn write_clipboard(text: &str) -> Result<(), String> {
    arboard::Clipboard::new()
        .map_err(|e| e.to_string())?
        .set_text(text.to_string())
        .map_err(|e| e.to_string())
}

pub fn execute_step(
    automation: &AutomationManager,
    _sessions: &SessionManager,
    session_id: &str,
    page_id: &str,
    step: &HumanStep,
    vars: &mut HashMap<String, String>,
) -> Result<(), KeresError> {
    let clipboard_text = read_clipboard();
    let resolve =
        |raw: Option<&String>| raw.map(|s| substitute_vars(s, vars, clipboard_text.as_deref()));

    let op: Option<AutomationOperation> = match step.kind {
        HumanStepKind::Navigate => {
            let url = resolve(step.url.as_ref()).unwrap_or_default();
            if url.is_empty() {
                return Err(KeresError::invalid_argument("navigate step has no url"));
            }
            // Human navigate is a simple goto — don't block on full "complete"
            // (challenge pages / slow assets stall Gecko's wait-for-complete and
            // trigger ENGINE_*_RESPONSE_TIMEOUT). DomContentLoaded is sufficient;
            // subsequent steps auto-wait for their target element anyway.
            Some(AutomationOperation::Navigate {
                page_id: page_id.to_string(),
                url,
                wait_until: Some(crate::automation::model::NavigationWaitUntil::DomContentLoaded),
            })
        }
        HumanStepKind::Click => target_for(step).map(|target| AutomationOperation::Click {
            page_id: page_id.to_string(),
            target,
            click_count: Some(1),
        }),
        HumanStepKind::DoubleClick => {
            target_for(step).map(|target| AutomationOperation::DoubleClick {
                page_id: page_id.to_string(),
                target,
            })
        }
        HumanStepKind::Fill => {
            let value = resolve(step.value.as_ref()).unwrap_or_default();
            target_for(step).map(|target| AutomationOperation::Fill {
                page_id: page_id.to_string(),
                target,
                value,
            })
        }
        HumanStepKind::Type => {
            let text = resolve(step.value.as_ref()).unwrap_or_default();
            target_for(step).map(|target| AutomationOperation::TypeText {
                page_id: page_id.to_string(),
                target,
                text,
            })
        }
        HumanStepKind::Press => {
            let key = resolve(step.key.as_ref())
                .or_else(|| resolve(step.value.as_ref()))
                .unwrap_or_else(|| "Enter".to_string());
            let target = target_for(step).unwrap_or(ElementTarget::Locator {
                locator: Locator::Css {
                    selector: "body".to_string(),
                },
            });
            Some(AutomationOperation::Press {
                page_id: page_id.to_string(),
                target,
                key,
            })
        }
        HumanStepKind::Select => {
            let value = resolve(step.value.as_ref()).unwrap_or_default();
            target_for(step).map(|target| AutomationOperation::SelectOption {
                page_id: page_id.to_string(),
                target,
                values: vec![value],
            })
        }
        HumanStepKind::Scroll => {
            let y: i64 = step
                .value
                .as_deref()
                .and_then(|v| v.parse().ok())
                .unwrap_or(400);
            let x: i64 = step.meta.get("x").and_then(|v| v.parse().ok()).unwrap_or(0);
            Some(AutomationOperation::Scroll {
                page_id: page_id.to_string(),
                x,
                y,
            })
        }
        HumanStepKind::Hover => target_for(step).map(|target| AutomationOperation::Hover {
            page_id: page_id.to_string(),
            target,
        }),
        HumanStepKind::Extract => {
            let var_name = step.variable.clone().unwrap_or_else(|| "value".to_string());
            // Whole-page extract (meta scope == "page") — no selector, read page innerText
            if step.meta.get("scope").map(|s| s.as_str()) == Some("page")
                && target_for(step).is_none()
            {
                // Same-origin frame documents contribute the text a reader
                // actually sees (e.g. a mail body in an embedded viewer);
                // cross-origin frames are skipped, never fabricated.
                let script = r#"(() => { let text = (document.body.innerText || document.documentElement.innerText || ""); try { for (const f of Array.from(document.querySelectorAll("iframe,frame"))) { try { const d = f.contentDocument; if (d && d.body) { const t = (d.body.innerText || d.body.textContent || "").trim(); if (t) text += "\n" + t; } } catch (_) {} } } catch (_) {} return text.slice(0,15000); })()"#.to_string();
                let res = automation.execute(crate::automation::model::AutomationRequest {
                    session_id: session_id.to_string(),
                    action_id: None,
                    operation: AutomationOperation::Evaluate {
                        page_id: page_id.to_string(),
                        script,
                    },
                });
                if let Ok(r) = res {
                    if r.status == crate::automation::model::ActionStatus::Completed {
                        let txt = r
                            .data
                            .as_ref()
                            .and_then(|v| v.as_str())
                            .unwrap_or("")
                            .to_string();
                        vars.insert(var_name, txt);
                    }
                }
                return Ok(());
            }
            let target = target_for(step);
            let attr = step.attribute.as_deref().unwrap_or("text");
            if let Some(target) = target {
                // Textareas (and inputs/selects) keep their live content in the
                // `value` property — innerText only holds the *default* value.
                // Reading "text" on those must return the live value instead.
                let tag = step.tag.as_deref().unwrap_or("").to_ascii_uppercase();
                let reads_value = attr == "value"
                    || (attr == "text" && matches!(tag.as_str(), "TEXTAREA" | "INPUT" | "SELECT"));
                let op = if reads_value {
                    AutomationOperation::GetProperty {
                        page_id: page_id.to_string(),
                        target,
                        name: "value".to_string(),
                    }
                } else {
                    match attr {
                        "text" => AutomationOperation::GetText {
                            page_id: page_id.to_string(),
                            target,
                        },
                        other => AutomationOperation::GetAttribute {
                            page_id: page_id.to_string(),
                            target,
                            name: other.to_string(),
                        },
                    }
                };
                let res = automation.execute(crate::automation::model::AutomationRequest {
                    session_id: session_id.to_string(),
                    action_id: None,
                    operation: op,
                })?;
                if res.status != crate::automation::model::ActionStatus::Completed {
                    return Err(KeresError::internal(format!(
                        "extract failed for '{{{var_name}}}': {}",
                        res.error
                            .map(|e| e.message)
                            .unwrap_or_else(|| "unknown".to_string())
                    )));
                }
                let data = res.data.unwrap_or(serde_json::Value::Null);
                let text = data
                    .as_str()
                    .map(|s| s.to_string())
                    .or_else(|| {
                        data.get("value")
                            .and_then(|v| v.as_str())
                            .map(|s| s.to_string())
                    })
                    .or_else(|| {
                        data.get("text")
                            .and_then(|v| v.as_str())
                            .map(|s| s.to_string())
                    })
                    .unwrap_or_else(|| data.to_string().trim_matches('"').to_string());
                vars.insert(var_name, text);
            } else if step.value.is_some() {
                let v = resolve(step.value.as_ref()).unwrap_or_default();
                vars.insert(var_name, v);
            }
            return Ok(());
        }
        HumanStepKind::Wait => {
            let ms: u64 = step
                .value
                .as_deref()
                .and_then(|v| v.parse().ok())
                .or_else(|| step.meta.get("ms").and_then(|v| v.parse().ok()))
                .unwrap_or(1500);
            std::thread::sleep(Duration::from_millis(ms.min(30_000)));
            return Ok(());
        }
        HumanStepKind::If => return Ok(()),
        HumanStepKind::TabOpen => return Ok(()),
        HumanStepKind::TabSwitch | HumanStepKind::TabClose => return Ok(()),
        HumanStepKind::SetVariable => {
            // Set variable to a resolved value (may reference other variables)
            let var_name = step
                .variable
                .clone()
                .or_else(|| step.meta.get("variable").cloned())
                .unwrap_or_else(|| "value".to_string());
            let value = resolve(step.value.as_ref()).unwrap_or_default();
            vars.insert(var_name, value);
            return Ok(());
        }
        HumanStepKind::Ai => {
            // AI steps need a provider manager, which only the main playback
            // loop has. This arm runs for If/then-do sub-steps: fail honestly
            // so replay pauses instead of silently inventing variable values.
            return Err(KeresError::invalid_argument(AI_PROVIDER_REQUIRED_MSG));
        }
        HumanStepKind::Read => {
            // File-source read takes priority — maps file content/columns/keys to variables
            if step.meta.get("source").map(|s| s.as_str()) == Some("file") {
                let file_path = step
                    .meta
                    .get("filePath")
                    .or_else(|| step.meta.get("path"))
                    .or_else(|| step.meta.get("fileName"))
                    .cloned()
                    .unwrap_or_default();
                let format = step
                    .meta
                    .get("format")
                    .map(|s| s.to_lowercase())
                    .unwrap_or_else(|| "txt".to_string());
                let mode = step.meta.get("mode").map(|s| s.as_str()).unwrap_or("whole");
                let line_no: usize = step
                    .meta
                    .get("line")
                    .and_then(|s| s.parse().ok())
                    .unwrap_or(1);
                // Resolve path — if relative, try temp/extracts and data dir fallbacks, else as-is
                let resolved_path = if std::path::Path::new(&file_path).is_absolute() {
                    file_path.clone()
                } else {
                    // For HTML-input fallback where only file name is known, try temp dir first
                    let tmp = std::env::temp_dir().join("keres-extracts").join(&file_path);
                    if tmp.exists() {
                        tmp.to_string_lossy().to_string()
                    } else {
                        file_path.clone()
                    }
                };
                // Read file bytes (ignore errors as empty)
                let content = std::fs::read_to_string(&resolved_path).unwrap_or_else(|_| {
                    // Try alternative locations: data/extracts
                    let alt = std::path::PathBuf::from(&resolved_path);
                    if let Ok(s) = std::fs::read_to_string(&alt) {
                        s
                    } else {
                        String::new()
                    }
                });
                if format == "txt" {
                    let lines: Vec<&str> = content.lines().collect();
                    let value = match mode {
                        "first" => lines.first().map(|s| s.to_string()).unwrap_or_default(),
                        "last" => lines
                            .iter()
                            .rev()
                            .find(|s| !s.trim().is_empty())
                            .map(|s| s.to_string())
                            .unwrap_or_default(),
                        "nth" => lines
                            .get(line_no.saturating_sub(1))
                            .map(|s| s.to_string())
                            .unwrap_or_default(),
                        "incremental" => {
                            let safe_key = file_path
                                .chars()
                                .map(|c| {
                                    if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                                        c
                                    } else {
                                        '_'
                                    }
                                })
                                .collect::<String>();
                            let cursor_dir = std::env::temp_dir().join("keres-human-cursors");
                            let _ = std::fs::create_dir_all(&cursor_dir);
                            let cursor_path = cursor_dir.join(format!("{safe_key}.cursor"));
                            let idx: usize = std::fs::read_to_string(&cursor_path)
                                .ok()
                                .and_then(|s| s.trim().parse().ok())
                                .unwrap_or(0);
                            let val = lines.get(idx).map(|s| s.to_string()).unwrap_or_default();
                            let next = (idx + 1) % lines.len().max(1);
                            let _ = std::fs::write(&cursor_path, next.to_string());
                            val
                        }
                        _ => content.clone(),
                    };
                    let var_name = step
                        .variable
                        .clone()
                        .or_else(|| step.meta.get("variable").cloned())
                        .unwrap_or_else(|| "content".to_string());
                    vars.insert(var_name, value);
                    return Ok(());
                } else if format == "csv" || format == "xlsx" {
                    // Parse CSV (xlsx via calamine fallback to csv text if bytes not xlsx)
                    let column_map: std::collections::HashMap<String, String> = step
                        .meta
                        .get("columnMap")
                        .and_then(|s| serde_json::from_str(s).ok())
                        .unwrap_or_default();
                    let mut rows: Vec<Vec<String>> = Vec::new();
                    let mut headers: Vec<String> = Vec::new();
                    if format == "xlsx"
                        && (resolved_path.ends_with(".xlsx") || resolved_path.ends_with(".xls"))
                    {
                        // Try calamine
                        if let Ok(mut workbook) =
                            calamine::open_workbook_auto(std::path::Path::new(&resolved_path))
                        {
                            if let Some(Ok(range)) = workbook.worksheet_range_at(0) {
                                for row in range.rows() {
                                    let vals: Vec<String> =
                                        row.iter().map(|c| c.to_string()).collect();
                                    rows.push(vals);
                                }
                                if !rows.is_empty() {
                                    headers = rows[0].clone();
                                    rows.remove(0);
                                }
                            }
                        }
                    }
                    if rows.is_empty() {
                        let mut rdr = csv::ReaderBuilder::new()
                            .has_headers(false)
                            .flexible(true)
                            .from_reader(content.as_bytes());
                        for rec in rdr.records().flatten() {
                            rows.push(rec.iter().map(|s| s.to_string()).collect());
                        }
                        if !rows.is_empty() {
                            headers = rows[0].clone();
                            rows.remove(0);
                        }
                        if headers.is_empty() {
                            headers = column_map.keys().cloned().collect();
                        }
                    }
                    if headers.is_empty() && !column_map.is_empty() {
                        headers = column_map.keys().cloned().collect();
                    }
                    let target_row: Option<Vec<String>> = match mode {
                        "first" => rows.first().cloned(),
                        "last" => rows.last().cloned(),
                        "nth" => rows.get(line_no.saturating_sub(1)).cloned(),
                        "incremental" => {
                            let safe_key = file_path
                                .chars()
                                .map(|c| {
                                    if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                                        c
                                    } else {
                                        '_'
                                    }
                                })
                                .collect::<String>();
                            let cursor_dir = std::env::temp_dir().join("keres-human-cursors");
                            let _ = std::fs::create_dir_all(&cursor_dir);
                            let cursor_path = cursor_dir.join(format!("{safe_key}.csv.cursor"));
                            let idx: usize = std::fs::read_to_string(&cursor_path)
                                .ok()
                                .and_then(|s| s.trim().parse().ok())
                                .unwrap_or(0);
                            let val = rows.get(idx).cloned();
                            if !rows.is_empty() {
                                let next = (idx + 1) % rows.len();
                                let _ = std::fs::write(&cursor_path, next.to_string());
                            }
                            val
                        }
                        _ => rows.first().cloned(),
                    };
                    if let Some(row) = target_row {
                        for (idx, header) in headers.iter().enumerate() {
                            if let Some(var) = column_map.get(header) {
                                if !var.is_empty() {
                                    let val = row.get(idx).cloned().unwrap_or_default();
                                    vars.insert(var.clone(), val);
                                }
                            }
                        }
                        // also set primary var if mapped
                        if let Some(primary) = step.variable.clone() {
                            if !vars.contains_key(&primary) {
                                if let Some(first) = row.first() {
                                    vars.insert(primary, first.clone());
                                }
                            }
                        }
                    } else {
                        // whole as JSON dump for fallback
                        let dump = serde_json::to_string(&rows).unwrap_or(content.clone());
                        let var_name = step
                            .variable
                            .clone()
                            .unwrap_or_else(|| "content".to_string());
                        vars.insert(var_name, dump);
                    }
                    return Ok(());
                } else if format == "json" {
                    let json_map: std::collections::HashMap<String, String> = step
                        .meta
                        .get("jsonMap")
                        .and_then(|s| serde_json::from_str(s).ok())
                        .unwrap_or_default();
                    if let Ok(val) = serde_json::from_str::<serde_json::Value>(&content) {
                        let target_val: serde_json::Value = match mode {
                            "first" => {
                                if let Some(arr) = val.as_array() {
                                    arr.first().cloned().unwrap_or(serde_json::Value::Null)
                                } else {
                                    val.clone()
                                }
                            }
                            "last" => {
                                if let Some(arr) = val.as_array() {
                                    arr.last().cloned().unwrap_or(serde_json::Value::Null)
                                } else {
                                    val.clone()
                                }
                            }
                            "nth" => {
                                if let Some(arr) = val.as_array() {
                                    arr.get(line_no.saturating_sub(1))
                                        .cloned()
                                        .unwrap_or(serde_json::Value::Null)
                                } else {
                                    val.clone()
                                }
                            }
                            "incremental" => {
                                if let Some(arr) = val.as_array() {
                                    let safe_key = file_path
                                        .chars()
                                        .map(|c| {
                                            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                                                c
                                            } else {
                                                '_'
                                            }
                                        })
                                        .collect::<String>();
                                    let cursor_dir =
                                        std::env::temp_dir().join("keres-human-cursors");
                                    let _ = std::fs::create_dir_all(&cursor_dir);
                                    let cursor_path =
                                        cursor_dir.join(format!("{safe_key}.json.cursor"));
                                    let idx: usize = std::fs::read_to_string(&cursor_path)
                                        .ok()
                                        .and_then(|s| s.trim().parse().ok())
                                        .unwrap_or(0);
                                    let v =
                                        arr.get(idx).cloned().unwrap_or(serde_json::Value::Null);
                                    if !arr.is_empty() {
                                        let next = (idx + 1) % arr.len();
                                        let _ = std::fs::write(&cursor_path, next.to_string());
                                    }
                                    v
                                } else {
                                    val.clone()
                                }
                            }
                            _ => val.clone(),
                        };
                        for (json_path, var) in &json_map {
                            if var.is_empty() {
                                continue;
                            }
                            let mut found: Option<&serde_json::Value> = None;
                            // dot-notation walk
                            let parts: Vec<&str> = json_path.split('.').collect();
                            let mut tmp_cur: &serde_json::Value = &target_val;
                            for (i, part) in parts.iter().enumerate() {
                                if let Some(idx) = part.parse::<usize>().ok() {
                                    if let Some(arr) = tmp_cur.as_array() {
                                        tmp_cur = arr.get(idx).unwrap_or(&serde_json::Value::Null);
                                        if i == parts.len() - 1 {
                                            found = Some(tmp_cur);
                                        }
                                    } else {
                                        found = None;
                                        break;
                                    }
                                } else if let Some(obj) = tmp_cur.as_object() {
                                    if let Some(v) = obj.get(*part) {
                                        tmp_cur = v;
                                        if i == parts.len() - 1 {
                                            found = Some(tmp_cur);
                                        }
                                    } else {
                                        found = None;
                                        break;
                                    }
                                } else {
                                    found = None;
                                    break;
                                }
                            }
                            if found.is_none() {
                                // fallback direct key
                                if let Some(obj) = target_val.as_object() {
                                    found = obj.get(json_path);
                                }
                            }
                            let str_val = found
                                .map(|v| {
                                    if v.is_string() {
                                        v.as_str().unwrap_or("").to_string()
                                    } else {
                                        v.to_string().trim_matches('"').to_string()
                                    }
                                })
                                .unwrap_or_default();
                            vars.insert(var.clone(), str_val);
                        }
                        // if single var whole target
                        if json_map.is_empty() {
                            if let Some(var) = &step.variable {
                                vars.insert(var.clone(), target_val.to_string());
                            }
                        }
                    }
                    return Ok(());
                }
                // fallback txt
                let var_name = step
                    .variable
                    .clone()
                    .unwrap_or_else(|| "content".to_string());
                vars.insert(var_name, content);
                return Ok(());
            }
            // Fallthrough to page-source read
            let var_name = step
                .variable
                .clone()
                .unwrap_or_else(|| "content".to_string());
            let scope = step.meta.get("scope").map(|s| s.as_str()).unwrap_or("auto");
            let selector = step.selector.as_deref().unwrap_or("");
            let value = if scope == "selection" || selector == "__selection__" {
                let script = crate::human::capture::selection_text_script();
                let res = automation.execute(crate::automation::model::AutomationRequest {
                    session_id: session_id.to_string(),
                    action_id: None,
                    operation: AutomationOperation::Evaluate {
                        page_id: page_id.to_string(),
                        script,
                    },
                });
                if let Ok(r) = res {
                    if r.status == crate::automation::model::ActionStatus::Completed {
                        let data = r.data.unwrap_or(serde_json::Value::Null);
                        let s = data.as_str().unwrap_or("").to_string();
                        if let Ok(parsed) = serde_json::from_str::<serde_json::Value>(&s) {
                            if let Some(t) = parsed.get("text").and_then(|v| v.as_str()) {
                                t.to_string()
                            } else if parsed.get("ok").and_then(|v| v.as_bool()) == Some(true) {
                                parsed
                                    .get("text")
                                    .and_then(|v| v.as_str())
                                    .unwrap_or("")
                                    .to_string()
                            } else {
                                String::new()
                            }
                        } else {
                            s
                        }
                    } else {
                        String::new()
                    }
                } else {
                    String::new()
                }
            } else if selector.is_empty() {
                let script = r#"(() => (document.body.innerText || document.documentElement.innerText || "").slice(0,15000))()"#.to_string();
                let res = automation.execute(crate::automation::model::AutomationRequest {
                    session_id: session_id.to_string(),
                    action_id: None,
                    operation: AutomationOperation::Evaluate {
                        page_id: page_id.to_string(),
                        script,
                    },
                });
                if let Ok(r) = res {
                    if r.status == crate::automation::model::ActionStatus::Completed {
                        r.data
                            .as_ref()
                            .and_then(|v| v.as_str())
                            .unwrap_or("")
                            .to_string()
                    } else {
                        String::new()
                    }
                } else {
                    String::new()
                }
            } else {
                let target = target_for(step);
                let attr = step.attribute.as_deref().unwrap_or("text");
                if let Some(target) = target {
                    let op = match attr {
                        "value" => AutomationOperation::GetProperty {
                            page_id: page_id.to_string(),
                            target,
                            name: "value".to_string(),
                        },
                        "text" => AutomationOperation::GetText {
                            page_id: page_id.to_string(),
                            target,
                        },
                        "html" => AutomationOperation::GetHtml {
                            page_id: page_id.to_string(),
                            target,
                        },
                        other => AutomationOperation::GetAttribute {
                            page_id: page_id.to_string(),
                            target,
                            name: other.to_string(),
                        },
                    };
                    let res = automation.execute(crate::automation::model::AutomationRequest {
                        session_id: session_id.to_string(),
                        action_id: None,
                        operation: op,
                    });
                    if let Ok(r) = res {
                        if r.status == crate::automation::model::ActionStatus::Completed {
                            let data = r.data.unwrap_or(serde_json::Value::Null);
                            data.as_str()
                                .map(|s| s.to_string())
                                .or_else(|| {
                                    data.get("value")
                                        .and_then(|v| v.as_str())
                                        .map(|s| s.to_string())
                                })
                                .or_else(|| {
                                    data.get("text")
                                        .and_then(|v| v.as_str())
                                        .map(|s| s.to_string())
                                })
                                .or_else(|| {
                                    data.get("html")
                                        .and_then(|v| v.as_str())
                                        .map(|s| s.to_string())
                                })
                                .unwrap_or_else(|| data.to_string().trim_matches('"').to_string())
                        } else {
                            String::new()
                        }
                    } else {
                        String::new()
                    }
                } else {
                    String::new()
                }
            };
            vars.insert(var_name, value);
            return Ok(());
        }
        HumanStepKind::Write => {
            // Enhanced write: supports txt/csv/xlsx/json with columnMap / json template / writeMode append
            let path_raw = step
                .meta
                .get("path")
                .cloned()
                .or_else(|| step.meta.get("fileName").cloned())
                .or_else(|| step.value.clone())
                .unwrap_or_default();
            // Prefer explicit dir + fileName if provided (write sheet)
            let dir_hint = step
                .meta
                .get("dir")
                .or_else(|| step.meta.get("directory"))
                .cloned()
                .unwrap_or_default();
            let file_name_hint = step.meta.get("fileName").cloned().unwrap_or_default();
            let path_resolved = if !dir_hint.is_empty() && !file_name_hint.is_empty() {
                let fmt = step
                    .meta
                    .get("format")
                    .map(|s| s.to_lowercase())
                    .unwrap_or_else(|| "txt".to_string());
                let ext = match fmt.as_str() {
                    "json" => "json",
                    "csv" => "csv",
                    "xlsx" | "excel" => "xlsx",
                    _ => "txt",
                };
                let base = file_name_hint.trim_end_matches(&format!(".{ext}"));
                let dir_clean = dir_hint.trim_end_matches(['/', '\\']);
                format!("{}/{}", dir_clean, format!("{base}.{ext}"))
            } else {
                substitute_vars(&path_raw, vars, clipboard_text.as_deref())
            };
            let path_resolved = substitute_vars(&path_resolved, vars, clipboard_text.as_deref());
            let format = step
                .meta
                .get("format")
                .map(|s| s.to_lowercase())
                .unwrap_or_else(|| "txt".to_string());
            let write_mode = step
                .meta
                .get("writeMode")
                .map(|s| s.as_str())
                .unwrap_or("write");
            if path_resolved.trim().is_empty() {
                return Err(KeresError::invalid_argument("write step has no path"));
            }
            // Determine out_path: if absolute use as-is (ensure parent exists), else temp dir with safe base
            let out_path = if std::path::Path::new(&path_resolved).is_absolute() {
                let p = std::path::PathBuf::from(&path_resolved);
                if let Some(parent) = p.parent() {
                    let _ = std::fs::create_dir_all(parent);
                }
                p
            } else {
                let ext = match format.as_str() {
                    "json" => "json",
                    "csv" => "csv",
                    "xlsx" | "excel" => "xlsx",
                    _ => "txt",
                };
                let safe_base = path_resolved
                    .chars()
                    .map(|c| {
                        if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                            c
                        } else {
                            '_'
                        }
                    })
                    .collect::<String>();
                let safe_base = safe_base.chars().take(48).collect::<String>();
                let stamp = if write_mode == "append" {
                    String::new()
                } else {
                    format!("_{}", crate::runtime::model::now_millis())
                };
                let filename = if safe_base.is_empty() {
                    format!("keres-write{stamp}.{ext}")
                } else {
                    format!("{safe_base}{stamp}.{ext}")
                };
                let dir = std::env::temp_dir().join("keres-extracts");
                let _ = std::fs::create_dir_all(&dir);
                dir.join(filename)
            };
            // Build content based on format
            if format == "csv" || format == "xlsx" {
                let column_map: std::collections::HashMap<String, String> = step
                    .meta
                    .get("columnMap")
                    .and_then(|s| serde_json::from_str(s).ok())
                    .unwrap_or_default();
                let headers: Vec<String> = if !column_map.is_empty() {
                    column_map.keys().cloned().collect()
                } else {
                    vec!["value".to_string()]
                };
                let row_vals: Vec<String> = headers
                    .iter()
                    .map(|h| {
                        let var = column_map.get(h).map(|s| s.as_str()).unwrap_or("");
                        if !var.is_empty() {
                            vars.get(var).cloned().unwrap_or_default()
                        } else {
                            String::new()
                        }
                    })
                    .collect();
                if format == "csv" {
                    let exists = out_path.exists();
                    let needs_header = !exists || write_mode != "append";
                    let file = if write_mode == "append" && exists {
                        std::fs::OpenOptions::new()
                            .append(true)
                            .open(&out_path)
                            .or_else(|_| std::fs::File::create(&out_path))
                    } else {
                        std::fs::File::create(&out_path)
                    };
                    if let Ok(f) = file {
                        let mut wtr = csv::WriterBuilder::new().has_headers(false).from_writer(f);
                        if needs_header {
                            let _ = wtr.write_record(&headers);
                        }
                        let _ = wtr.write_record(&row_vals);
                        let _ = wtr.flush();
                    }
                } else {
                    // xlsx — simple: if append and file exists, read previous rows via calamine and rewrite
                    let mut rows: Vec<Vec<String>> = Vec::new();
                    if write_mode == "append" && out_path.exists() {
                        if let Ok(mut wb) =
                            calamine::open_workbook_auto(std::path::Path::new(&out_path))
                        {
                            if let Some(Ok(range)) = wb.worksheet_range_at(0) {
                                for r in range.rows() {
                                    rows.push(r.iter().map(|c| c.to_string()).collect());
                                }
                            }
                        }
                    }
                    if rows.is_empty() {
                        rows.push(headers.clone());
                    }
                    rows.push(row_vals.clone());
                    let mut workbook = rust_xlsxwriter::Workbook::new();
                    let sheet = workbook.add_worksheet();
                    for (r_idx, row) in rows.iter().enumerate().take(5000) {
                        for (c_idx, val) in row.iter().enumerate() {
                            let _ = sheet.write_string(r_idx as u32, c_idx as u16, val);
                        }
                    }
                    let _ = workbook.save(&out_path);
                }
                if let Some(var) = &step.variable {
                    vars.insert(
                        format!("{var}_path"),
                        out_path.to_string_lossy().to_string(),
                    );
                }
                return Ok(());
            } else if format == "json" {
                let template = step.meta.get("template").cloned().unwrap_or_default();
                let json_map: std::collections::HashMap<String, String> = step
                    .meta
                    .get("jsonMap")
                    .and_then(|s| serde_json::from_str(s).ok())
                    .unwrap_or_default();
                let content = if !template.trim().is_empty() {
                    substitute_vars(&template, vars, clipboard_text.as_deref())
                } else if !json_map.is_empty() {
                    let mut obj = serde_json::Map::new();
                    for (k, var) in &json_map {
                        if var.is_empty() {
                            continue;
                        }
                        let val = vars.get(var).cloned().unwrap_or_default();
                        // try parse as json value else string
                        let v: serde_json::Value =
                            serde_json::from_str(&val).unwrap_or(serde_json::Value::String(val));
                        // support dot-notation nested
                        if k.contains('.') {
                            // simple shallow: keep flat
                            obj.insert(k.clone(), v);
                        } else {
                            obj.insert(k.clone(), v);
                        }
                    }
                    serde_json::to_string_pretty(&serde_json::Value::Object(obj))
                        .unwrap_or_else(|_| "{}".to_string())
                } else if let Some(var) = &step.variable {
                    vars.get(var).cloned().unwrap_or_default()
                } else if let Some(v) = step.value.as_ref() {
                    substitute_vars(v, vars, clipboard_text.as_deref())
                } else {
                    String::new()
                };

                // Validate preview is valid JSON — if not, wrap
                let final_content = if serde_json::from_str::<serde_json::Value>(&content).is_ok() {
                    content
                } else {
                    serde_json::to_string_pretty(&serde_json::Value::String(content.clone()))
                        .unwrap_or(content)
                };
                if write_mode == "append" && out_path.exists() {
                    // Append to JSON array if file already contains array or object
                    let existing = std::fs::read_to_string(&out_path).unwrap_or_default();
                    if let Ok(existing_val) = serde_json::from_str::<serde_json::Value>(&existing) {
                        let new_val: serde_json::Value = serde_json::from_str(&final_content)
                            .unwrap_or(serde_json::Value::String(final_content.clone()));
                        let merged = match existing_val {
                            serde_json::Value::Array(mut arr) => {
                                arr.push(new_val);
                                serde_json::Value::Array(arr)
                            }
                            other => serde_json::Value::Array(vec![other, new_val]),
                        };
                        if let Ok(pretty) = serde_json::to_string_pretty(&merged) {
                            let _ = std::fs::write(&out_path, pretty);
                        } else {
                            let _ = std::fs::write(&out_path, final_content);
                        }
                    } else {
                        let _ = std::fs::write(&out_path, final_content);
                    }
                } else {
                    let _ = std::fs::write(&out_path, final_content);
                }
                if let Some(var) = &step.variable {
                    vars.insert(
                        format!("{var}_path"),
                        out_path.to_string_lossy().to_string(),
                    );
                }
                return Ok(());
            }
            // txt fallback (original logic but with dir handling)
            let content_raw = if let Some(var) = &step.variable {
                vars.get(var).cloned().unwrap_or_default()
            } else if let Some(v) = step.value.as_ref() {
                substitute_vars(v, vars, clipboard_text.as_deref())
            } else {
                vars.values().next().cloned().unwrap_or_default()
            };
            let content = content_raw;
            if write_mode == "append" && out_path.exists() {
                let mut existing = std::fs::read_to_string(&out_path).unwrap_or_default();
                if !existing.is_empty() && !existing.ends_with('\n') {
                    existing.push('\n');
                }
                existing.push_str(&content);
                let _ = std::fs::write(&out_path, existing);
            } else {
                let _ = std::fs::write(&out_path, content.as_bytes());
            }
            if let Some(var) = &step.variable {
                vars.insert(
                    format!("{var}_path"),
                    out_path.to_string_lossy().to_string(),
                );
            }
            return Ok(());
        }
        HumanStepKind::ClipboardCopy => {
            if let Some(target) = target_for(step) {
                let op = AutomationOperation::GetText {
                    page_id: page_id.to_string(),
                    target,
                };
                let res = automation.execute(crate::automation::model::AutomationRequest {
                    session_id: session_id.to_string(),
                    action_id: None,
                    operation: op,
                })?;
                if let Some(data) = res.data {
                    let text = data.as_str().unwrap_or(&data.to_string()).to_string();
                    let _ = write_clipboard(&text);
                    vars.insert("_clipboard".to_string(), text);
                }
            }
            return Ok(());
        }
        HumanStepKind::ClipboardPaste => {
            let text = read_clipboard().unwrap_or_default();
            let target = target_for(step).unwrap_or(ElementTarget::Locator {
                locator: Locator::Css {
                    selector: "body".to_string(),
                },
            });
            if !text.is_empty() {
                let op = AutomationOperation::InsertText {
                    page_id: page_id.to_string(),
                    text: text.clone(),
                };
                let res = automation.execute(crate::automation::model::AutomationRequest {
                    session_id: session_id.to_string(),
                    action_id: None,
                    operation: op,
                });
                if res.is_err() {
                    let op2 = AutomationOperation::Fill {
                        page_id: page_id.to_string(),
                        target,
                        value: text,
                    };
                    automation.execute(crate::automation::model::AutomationRequest {
                        session_id: session_id.to_string(),
                        action_id: None,
                        operation: op2,
                    })?;
                }
            }
            return Ok(());
        }
        HumanStepKind::Upload => {
            let path = resolve(step.value.as_ref()).unwrap_or_default();
            if let Some(target) = target_for(step) {
                let op = AutomationOperation::SetInputFiles {
                    page_id: page_id.to_string(),
                    target,
                    files: vec![path],
                };
                let res = automation.execute(crate::automation::model::AutomationRequest {
                    session_id: session_id.to_string(),
                    action_id: None,
                    operation: op,
                })?;
                if res.status != crate::automation::model::ActionStatus::Completed {
                    return Err(KeresError::internal(
                        res.error
                            .map(|e| e.message)
                            .unwrap_or_else(|| "upload failed".to_string()),
                    ));
                }
            }
            return Ok(());
        }
        HumanStepKind::Screenshot => return Ok(()),
        // Handled by the replay loop itself (close tabs + restart from step 1).
        HumanStepKind::Restart => return Ok(()),
    };

    let op = match op {
        Some(op) => op,
        None => {
            return Err(KeresError::invalid_argument(format!(
                "step {} ({:?}) has no target element — a selector or locator is required",
                step.seq, step.kind,
            )));
        }
    };

    // Optional settle pause ("let the page settle first"). Covers pages that
    // mount content late at replay time. Bounded so a misconfigured recording
    // cannot stall a run for long.
    let settle_ms = StepResilience::effective(step).settle_before_ms.min(10_000);
    if settle_ms > 0 {
        std::thread::sleep(Duration::from_millis(settle_ms));
    }

    // Auto-wait for the target element before acting. A human flow is
    // recorded on a rendered page; at replay the same page may still be
    // mounting (SPA after navigate/tab_open). Waiting here makes replay
    // reliable without adding explicit wait steps to recordings.
    if op_needs_target(&op) {
        let mut primary_wait_ok = true;
        if let Some(ElementTarget::Locator { locator }) = target_for(step) {
            let wait = AutomationOperation::WaitForSelector {
                page_id: page_id.to_string(),
                locator,
                state: WaitForSelectorState::Attached,
                timeout_ms: Some(AUTO_WAIT_TIMEOUT_MS),
            };
            if let Err(e) = automation.execute(crate::automation::model::AutomationRequest {
                session_id: session_id.to_string(),
                action_id: None,
                operation: wait,
            }) {
                primary_wait_ok = false;
                log::info!(
                    "human playback auto-wait failed for step {}: {}",
                    step.seq,
                    e.message
                );
            }
        }
        // The primary form never attached (stale after a redesign, late
        // mount under the other identity): give the alternate form a brief
        // chance before the action tries primary first and retries below.
        // Skipped when the primary attached so a healthy step waits once.
        if !primary_wait_ok {
            if let Some(ElementTarget::Locator { locator }) = alternate_target_for(step) {
                let wait = AutomationOperation::WaitForSelector {
                    page_id: page_id.to_string(),
                    locator,
                    state: WaitForSelectorState::Attached,
                    timeout_ms: Some(ALT_WAIT_TIMEOUT_MS),
                };
                if let Err(e) = automation.execute(crate::automation::model::AutomationRequest {
                    session_id: session_id.to_string(),
                    action_id: None,
                    operation: wait,
                }) {
                    log::info!(
                        "human playback alternate auto-wait failed for step {}: {}",
                        step.seq,
                        e.message
                    );
                }
            }
        }
    }
    // Helper: a response-timeout on a navigation is a soft success — the url was
    // dispatched but the engine's wait-for-complete never fired (common on Gecko
    // challenge pages). Treat as done so the rest of the flow can auto-wait for
    // its real target element. For other ops a timeout is still a hard failure.
    let is_navigate = matches!(op, AutomationOperation::Navigate { .. });
    loop {
        let res = match automation.execute(crate::automation::model::AutomationRequest {
            session_id: session_id.to_string(),
            action_id: None,
            operation: op.clone(),
        }) {
            Ok(r) => r,
            Err(e)
                if is_navigate
                    && (e.code == "ENGINE_BIDI_RESPONSE_TIMEOUT"
                        || e.code == "ENGINE_CDP_RESPONSE_TIMEOUT") =>
            {
                log::info!(
                    "human playback navigate soft-timeout at step {} — continuing",
                    step.seq
                );
                break;
            }
            Err(e) => return Err(e),
        };
        if res.status == crate::automation::model::ActionStatus::Completed {
            break;
        }
        let code = res.error.as_ref().map(|e| e.code.as_str()).unwrap_or("");
        // Navigate soft-timeout via result payload (some adapters surface it this way).
        if is_navigate
            && (code == "ENGINE_BIDI_RESPONSE_TIMEOUT" || code == "ENGINE_CDP_RESPONSE_TIMEOUT")
        {
            log::info!(
                "human playback navigate result timeout at step {} — continuing",
                step.seq
            );
            break;
        }
        if code == "ELEMENT_NOT_FOUND" || code == "ELEMENT_STALE" {
            // Ladder rung 1: retry with the other locator form (semantic ↔
            // CSS). Either form can go stale while the other still resolves.
            if let Some(alt) = alternate_target_for(step) {
                let op_alt = retarget_op(op.clone(), alt);
                match automation.execute(crate::automation::model::AutomationRequest {
                    session_id: session_id.to_string(),
                    action_id: None,
                    operation: op_alt,
                }) {
                    Ok(res_alt)
                        if res_alt.status == crate::automation::model::ActionStatus::Completed =>
                    {
                        log::info!(
                            "human playback step {} recovered via alternate locator",
                            step.seq
                        );
                        break;
                    }
                    Ok(_) | Err(_) => {}
                }
            }
            if let Some(regen) = try_regenerate(automation, session_id, page_id, step) {
                let op2 = match op.clone() {
                    AutomationOperation::Click {
                        page_id,
                        target: _,
                        click_count,
                    } => AutomationOperation::Click {
                        page_id,
                        target: regen,
                        click_count,
                    },
                    AutomationOperation::Fill {
                        page_id,
                        target: _,
                        value,
                    } => AutomationOperation::Fill {
                        page_id,
                        target: regen,
                        value,
                    },
                    AutomationOperation::TypeText {
                        page_id,
                        target: _,
                        text,
                    } => AutomationOperation::TypeText {
                        page_id,
                        target: regen,
                        text,
                    },
                    AutomationOperation::Press {
                        page_id,
                        target: _,
                        key,
                    } => AutomationOperation::Press {
                        page_id,
                        target: regen,
                        key,
                    },
                    _ => op.clone(),
                };
                let res2 = automation.execute(crate::automation::model::AutomationRequest {
                    session_id: session_id.to_string(),
                    action_id: None,
                    operation: op2,
                })?;
                if res2.status == crate::automation::model::ActionStatus::Completed {
                    break;
                }
                return Err(KeresError::internal(
                    res2.error
                        .map(|e| e.message)
                        .unwrap_or_else(|| "action failed after regeneration".to_string()),
                ));
            }
        }
        return Err(KeresError::internal(
            res.error
                .map(|e| format!("{}: {}", e.code, e.message))
                .unwrap_or_else(|| "action failed".to_string()),
        ));
    }
    Ok(())
}

/// Compact "what is on the page right now" excerpt for the repair model:
/// one `tag | role | name | text` line per element, capped so the prompt stays
/// small. Pure formatting over a snapshot value (testable without a browser).
fn format_snapshot_excerpt(data: &serde_json::Value, max_chars: usize) -> String {
    let mut out = String::new();
    let elements = data
        .get("elements")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    for el in elements.iter().take(300) {
        let tag = el.get("tag").and_then(|v| v.as_str()).unwrap_or("");
        let role = el.get("role").and_then(|v| v.as_str()).unwrap_or("");
        let name = el
            .get("name")
            .and_then(|v| v.as_str())
            .or_else(|| el.get("accessibleName").and_then(|v| v.as_str()))
            .unwrap_or("");
        let text = el.get("text").and_then(|v| v.as_str()).unwrap_or("");
        if tag.is_empty() && role.is_empty() && name.is_empty() && text.is_empty() {
            continue;
        }
        let line = format!(
            "{} | {} | {} | {}\n",
            tag.chars().take(24).collect::<String>(),
            role.chars().take(24).collect::<String>(),
            name.chars().take(60).collect::<String>(),
            text.chars().take(80).collect::<String>()
        );
        if out.len() + line.len() > max_chars {
            break;
        }
        out.push_str(&line);
    }
    out
}

/// Scoped AI repair: one model call asks for a fresh CSS selector for the
/// step's recorded identity, given what is actually on the page now. Returns
/// the sanitized selector or `None` (no provider, call failed, unusable
/// output) — callers treat `None` as "repair unavailable" and fail honestly.
/// At most one call per step; the per-run budget is enforced by the caller.
fn ai_repair_selector(
    ai_manager: &std::sync::Arc<crate::agent::manager::AiProviderManager>,
    step: &HumanStep,
    page_url: &str,
    automation: &AutomationManager,
    session_id: &str,
    page_id: &str,
) -> Option<String> {
    use crate::automation::model::SnapshotLimits;
    // What is on the page now (small snapshot — repair needs candidates, not detail).
    let op = AutomationOperation::Snapshot {
        page_id: page_id.to_string(),
        limits: Some(SnapshotLimits {
            max_elements: 300,
            max_text_length: 120,
            interactive_only: true,
            visible_only: false,
        }),
    };
    let excerpt = automation
        .execute(crate::automation::model::AutomationRequest {
            session_id: session_id.to_string(),
            action_id: None,
            operation: op,
        })
        .ok()
        .and_then(|res| res.data)
        .map(|data| format_snapshot_excerpt(&data, 3000))
        .unwrap_or_default();
    if excerpt.is_empty() {
        return None;
    }
    let status = ai_manager.status();
    let chosen = status.iter().find(|s| s.configured)?.clone();
    let model = chosen
        .models
        .first()
        .map(|m| m.id.clone())
        .unwrap_or_else(|| "gpt-4o-mini".to_string());
    let conn = ai_manager
        .connection_for_run(chosen.provider_id, &model)
        .ok()?;
    let adapter = ai_manager.adapter(chosen.provider_id).ok()?;
    let action = format!("{:?}", step.kind).to_lowercase();
    let user = format!(
        "Page: {page_url}\nA recorded browser step ({action}) can no longer find its element. \
         The element was recorded as: tag={} role={} name={} text={} old selector={}\n\
         Elements on the page now (tag | role | name | text):\n{excerpt}\n\
         Reply with exactly one CSS selector for that element and nothing else.",
        step.tag.as_deref().unwrap_or(""),
        step.role.as_deref().unwrap_or(""),
        step.name.as_deref().unwrap_or(""),
        step.text.as_deref().unwrap_or(""),
        step.selector.as_deref().unwrap_or(""),
    );
    let req = crate::agent::provider::ChatRequest {
        model,
        system: "You repair a broken web-automation locator. Reply with exactly one CSS selector and nothing else. No quotes, no markdown, no explanation.".to_string(),
        messages: vec![crate::agent::provider::ChatMessage::user(user)],
        tools: Vec::new(),
        max_tokens: 200,
        temperature: Some(0.0),
        timeout_secs: Some(30),
    };
    let text = adapter
        .complete(&conn, req)
        .ok()
        .and_then(|resp| resp.text)
        .unwrap_or_default();
    crate::agent::repair::sanitize_selector(&text)
}

fn try_regenerate(
    automation: &AutomationManager,
    session_id: &str,
    page_id: &str,
    step: &HumanStep,
) -> Option<ElementTarget> {
    use crate::automation::model::SnapshotLimits;
    let op = AutomationOperation::Snapshot {
        page_id: page_id.to_string(),
        limits: Some(SnapshotLimits {
            max_elements: 2000,
            max_text_length: 500,
            interactive_only: false,
            visible_only: false,
        }),
    };
    let res = automation
        .execute(crate::automation::model::AutomationRequest {
            session_id: session_id.to_string(),
            action_id: None,
            operation: op,
        })
        .ok()?;
    let data = res.data?;
    let snapshot: crate::automation::model::PageSnapshot = serde_json::from_value(data).ok()?;
    let identity = crate::agent::recording::RefSelector {
        ref_id: "hrec".to_string(),
        selector: step.selector.clone().unwrap_or_default(),
        tag: step.tag.clone(),
        role: step.role.clone(),
        name: step.name.clone(),
        text: step.text.clone(),
        locator_kind: crate::agent::recording::LocatorKind::classify(
            &step.selector.clone().unwrap_or_default(),
        ),
    };
    let selector =
        crate::agent::recording::find_element_by_identity(&snapshot.elements, &identity)?;
    Some(ElementTarget::Locator {
        locator: Locator::Css { selector },
    })
}

pub fn playback_recording_with_ai(
    recording: &HumanRecording,
    automation: &AutomationManager,
    sessions: &SessionManager,
    session_id: &str,
    initial_page_id: &str,
    ai_manager: Option<std::sync::Arc<crate::agent::manager::AiProviderManager>>,
    seed_vars: &HashMap<String, String>,
) -> HumanPlaybackResult {
    // Pre-seeded variables (e.g. MCP `workflow_replay` overrides) behave as
    // if a SetVariable step ran before step 1: references resolve, extracts
    // overwrite them.
    let mut vars: HashMap<String, String> = seed_vars.clone();
    // Tab name → page_id registry. TabOpen steps register the name they created so
    // later TabSwitch / TabClose resolve by exact name instead of guessing via
    // URL/title substring (which previously could switch to / close the wrong tab).
    let mut tab_names: HashMap<String, String> = HashMap::new();
    let mut page_id = initial_page_id.to_string();
    let mut completed = 0usize;
    let mut failed_step: Option<u32> = None;
    let mut error: Option<String> = None;
    // Interventions applied during this run (AI repairs + optional skips).
    let mut ai_fixes: Vec<AiFixRecord> = Vec::new();
    // Scoped-AI-repair budget: old recordings and drafts get the default.
    let fix_budget = effective_ai_fix_budget(recording);
    let mut fixes_used = 0u32;

    let refresh_page = |current: &str, sessions: &SessionManager| -> String {
        if let Ok(pages) = sessions.list_pages(session_id) {
            if pages.iter().any(|p| p.page_id == current) {
                return current.to_string();
            }
        }
        // Stay on the current page even when it is momentarily absent from
        // the model (census flap, churn-closed strays shrinking the list).
        // Adopting "whatever tab is left" once hijacked a replay onto a
        // stranger blank tab after churn closed its siblings. Acting on the
        // wrong page is worse than an honest miss — and the model re-syncs
        // on the next step.
        current.to_string()
    };

    // The `restart` step closes every tab this run opened (except the initial
    // page), resets to the first step, and replays from the start — the profile
    // and its session stay open. A cap prevents an accidental infinite loop.
    let mut restart_count = 0usize;
    let mut step_idx = 0usize;

    while step_idx < recording.steps.len() {
        let step = &recording.steps[step_idx];
        page_id = refresh_page(&page_id, sessions);
        log::info!(
            "human playback: step {}/{} kind={:?} seq={}",
            step_idx + 1,
            recording.steps.len(),
            step.kind,
            step.seq
        );

        if step.kind == HumanStepKind::Restart {
            match perform_restart(
                sessions,
                session_id,
                initial_page_id,
                &mut page_id,
                &mut tab_names,
                &mut completed,
                &mut restart_count,
            ) {
                Ok(()) => {
                    step_idx = 0;
                    continue;
                }
                Err(message) => {
                    failed_step = Some(step.seq);
                    error = Some(message);
                    break;
                }
            }
        }

        match step.kind {
            HumanStepKind::Ai => {
                let prompt_raw = step.value.as_deref().unwrap_or("");
                let prompt = substitute_vars(prompt_raw, &vars, read_clipboard().as_deref());
                let var_names = step
                    .variable
                    .as_deref()
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| "output".to_string());
                let provider_hint = normalize_provider_hint(step.meta.get("provider").cloned());
                let model_hint = normalize_provider_hint(step.meta.get("model").cloned());
                let mut ai_result: Option<String> = None;
                if let Some(manager) = ai_manager.as_ref() {
                    // Pick provider/model: explicit meta wins, else first configured
                    let status = manager.status();
                    let chosen = provider_hint
                        .as_ref()
                        .and_then(|id| {
                            status
                                .iter()
                                .find(|s| s.provider_id.as_str() == id.as_str() && s.configured)
                                .cloned()
                        })
                        .or_else(|| status.iter().find(|s| s.configured).cloned());
                    if let Some(cfg) = chosen {
                        let model = model_hint.unwrap_or_else(|| {
                            cfg.models
                                .first()
                                .map(|m| m.id.clone())
                                .unwrap_or_else(|| "gpt-4o-mini".to_string())
                        });
                        if let Ok(conn) = manager.connection_for_run(cfg.provider_id, &model) {
                            if let Ok(adapter) = manager.adapter(cfg.provider_id) {
                                // Build context: include recent vars as JSON for AI awareness
                                let vars_json = serde_json::to_string(&vars)
                                    .unwrap_or_else(|_| "{}".to_string());
                                let system = "You are a helper for Keres recorder. Respond ONLY with the requested value(s). If asked for multiple variables, return a JSON object mapping names to values. No markdown.";
                                let user = format!("Variables so far: {vars_json}\nTask: {prompt}\nIf multiple variables requested ({var_names}), return JSON like {{\"var1\":\"value1\"}}. Otherwise return just the value.");
                                let req = crate::agent::provider::ChatRequest {
                                    model: model.clone(),
                                    system: system.to_string(),
                                    messages: vec![crate::agent::provider::ChatMessage::user(user)],
                                    tools: Vec::new(),
                                    max_tokens: 2000,
                                    temperature: Some(0.7),
                                    timeout_secs: Some(45),
                                };
                                if let Ok(resp) = adapter.complete(&conn, req) {
                                    if let Some(text) = resp.text {
                                        let mut cleaned = text.trim().to_string();
                                        if cleaned.starts_with("```") {
                                            if let Some(start) = cleaned.find('\n') {
                                                cleaned = cleaned[start + 1..].to_string();
                                            }
                                            if let Some(end) = cleaned.rfind("```") {
                                                cleaned = cleaned[..end].to_string();
                                            }
                                            cleaned = cleaned.trim().to_string();
                                        }
                                        if !cleaned.is_empty() {
                                            ai_result = Some(cleaned);
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
                let Some(final_text) = ai_result else {
                    // No model output (no provider connected or the call
                    // failed): pause loudly. Never invent values — a stopped
                    // run is always better than fabricated credentials.
                    log::warn!(
                        "human playback: AI step {} produced no model result — pausing",
                        step.seq
                    );
                    failed_step = Some(step.seq);
                    error = Some(AI_PROVIDER_REQUIRED_MSG.to_string());
                    break;
                };
                distribute_ai_output(&var_names, &final_text, &mut vars);
                completed += 1;
                step_idx += 1;
                continue;
            }
            HumanStepKind::TabOpen => {
                let url = step
                    .url
                    .as_ref()
                    .map(|u| substitute_vars(u, &vars, read_clipboard().as_deref()))
                    .unwrap_or_else(|| "about:blank".to_string());
                match sessions.create_page(session_id) {
                    Ok(new_page) => {
                        page_id = new_page.page_id.clone();
                        // Register the tab's name so later TabSwitch/TabClose can resolve exactly.
                        if let Some(tag) = step
                            .meta
                            .get("tag")
                            .or(step.value.as_ref())
                            .map(|s| s.trim())
                            .filter(|s| !s.is_empty())
                        {
                            tab_names.insert(tag.to_string(), page_id.clone());
                        }
                        if url != "about:blank" && !url.is_empty() {
                            // Brief settle so the new BiDi browsing context is ready — Gecko needs it.
                            std::thread::sleep(std::time::Duration::from_millis(350));
                            let op = AutomationOperation::Navigate {
                                page_id: page_id.clone(),
                                url,
                                wait_until: Some(
                                    crate::automation::model::NavigationWaitUntil::DomContentLoaded,
                                ),
                            };
                            match automation.execute(crate::automation::model::AutomationRequest {
                                session_id: session_id.to_string(),
                                action_id: None,
                                operation: op,
                            }) {
                                Ok(res)
                                    if res.status
                                        != crate::automation::model::ActionStatus::Completed =>
                                {
                                    let code = res
                                        .error
                                        .as_ref()
                                        .map(|e| e.code.as_str())
                                        .unwrap_or("")
                                        .to_string();
                                    if code == "ENGINE_BIDI_RESPONSE_TIMEOUT"
                                        || code == "ENGINE_CDP_RESPONSE_TIMEOUT"
                                    {
                                        log::info!("human playback TabOpen navigate soft-timeout — continuing");
                                    } else {
                                        log::warn!(
                                            "human playback TabOpen navigate result {}: {:?}",
                                            code,
                                            res.error
                                                .map(|e| e.message.clone())
                                                .unwrap_or_default()
                                        );
                                    }
                                }
                                Err(e)
                                    if e.code == "ENGINE_BIDI_RESPONSE_TIMEOUT"
                                        || e.code == "ENGINE_CDP_RESPONSE_TIMEOUT" =>
                                {
                                    log::info!(
                                        "human playback TabOpen navigate timeout — continuing: {}",
                                        e.message
                                    );
                                }
                                Err(e) => log::warn!(
                                    "human playback TabOpen navigate failed: {}",
                                    e.message
                                ),
                                _ => {}
                            }
                        }
                        // New tabs open in the background (foreground creation
                        // hangs some Gecko-family builds). Bring the tab the
                        // workflow will now work in to the front so replay is
                        // visible in the browser; best-effort, never fails the step.
                        // Camoufox never answers activate (headed or headless —
                        // proven live), so skip it there instead of burning the
                        // 60 s response timeout on every new tab.
                        let camoufox = sessions
                            .automation_context(session_id)
                            .map(|ctx| {
                                matches!(ctx.engine, crate::runtime::model::Engine::Camoufox)
                            })
                            .unwrap_or(false);
                        if !camoufox {
                            if let Err(e) = sessions.activate_page(session_id, &page_id) {
                                log::info!(
                                    "human playback TabOpen activate best-effort failed: {}",
                                    e.message
                                );
                            }
                        }
                        completed += 1;
                    }
                    Err(e) => {
                        failed_step = Some(step.seq);
                        error = Some(e.message);
                        break;
                    }
                }
                step_idx += 1;
                continue;
            }
            HumanStepKind::TabSwitch => {
                if let Ok(pages) = sessions.list_pages(session_id) {
                    let hint_opt = step
                        .value
                        .as_ref()
                        .or(step.url.as_ref())
                        .or_else(|| step.meta.get("target"))
                        .or_else(|| step.meta.get("tag"));
                    if let Some(hint) = hint_opt {
                        if let Some(pid) =
                            resolve_tab_page(&tab_names, &step.meta, hint, &vars, &pages)
                        {
                            page_id = pid;
                        }
                    }
                }
                completed += 1;
                step_idx += 1;
                continue;
            }
            HumanStepKind::TabClose => {
                let hint_opt = step
                    .value
                    .as_ref()
                    .or(step.url.as_ref())
                    .or_else(|| step.meta.get("target"))
                    .or_else(|| step.meta.get("tag"));
                let close_id =
                    if let (Ok(pages), Some(hint)) = (sessions.list_pages(session_id), hint_opt) {
                        resolve_tab_page(&tab_names, &step.meta, hint, &vars, &pages)
                            .unwrap_or_else(|| page_id.clone())
                    } else {
                        page_id.clone()
                    };
                let _ = sessions.close_page(session_id, &close_id);
                // Forget the name mapping if it pointed at the closed page.
                tab_names.retain(|_, pid| *pid != close_id);
                if let Ok(pages) = sessions.list_pages(session_id) {
                    // if we closed the active page, switch to first remaining
                    if pages.iter().any(|p| p.page_id == page_id) {
                        // still valid
                    } else if let Some(first) = pages.first() {
                        page_id = first.page_id.clone();
                    }
                }
                completed += 1;
                step_idx += 1;
                continue;
            }
            HumanStepKind::If => {
                if let Some(cond) = &step.condition {
                    let timeout = Duration::from_millis(cond.timeout_ms.max(500).min(60_000));
                    let start = Instant::now();
                    let mut satisfied = false;
                    loop {
                        match eval_condition(
                            automation, sessions, session_id, &page_id, cond, &vars,
                        ) {
                            Ok(true) => {
                                satisfied = true;
                                break;
                            }
                            Ok(false) => {}
                            Err(e) => {
                                log::warn!(
                                    "human playback condition at step {}: {}",
                                    step.seq,
                                    e.message
                                );
                            }
                        }
                        if start.elapsed() >= timeout {
                            break;
                        }
                        std::thread::sleep(Duration::from_millis(700));
                    }
                    if !satisfied {
                        let action = cond.else_action.as_deref().unwrap_or("continue");
                        if action == "fail" {
                            failed_step = Some(step.seq);
                            error = Some(format!(
                                "condition not met within {}ms at step {}",
                                cond.timeout_ms, step.seq
                            ));
                            break;
                        }
                    } else {
                        // Condition met — run any then-do action steps (serialized JSON in condition.then_do)
                        let mut restart_requested = false;
                        if let Some(actions_raw) = &cond.then_do {
                            match serde_json::from_str::<Vec<HumanStep>>(actions_raw) {
                                Ok(steps_json) => {
                                    for sub in steps_json {
                                        // skip if-steps to avoid recursion; execute sub-actions
                                        if sub.kind == HumanStepKind::If {
                                            continue;
                                        }
                                        // A then-do restart resets the whole run
                                        // (see perform_restart): it takes over
                                        // immediately — later then-do actions
                                        // belong to the abandoned pass.
                                        if sub.kind == HumanStepKind::Restart {
                                            match perform_restart(
                                                sessions,
                                                session_id,
                                                initial_page_id,
                                                &mut page_id,
                                                &mut tab_names,
                                                &mut completed,
                                                &mut restart_count,
                                            ) {
                                                Ok(()) => {
                                                    log::info!(
                                                        "human playback: then-do restart at step {} — replaying from step 1",
                                                        step.seq
                                                    );
                                                    step_idx = 0;
                                                }
                                                Err(message) => {
                                                    failed_step = Some(step.seq);
                                                    error = Some(message);
                                                }
                                            }
                                            restart_requested = true;
                                            break;
                                        }
                                        if let Err(e) = execute_step(
                                            automation, sessions, session_id, &page_id, &sub,
                                            &mut vars,
                                        ) {
                                            log::warn!(
                                                "human if then-do step {} failed: {}",
                                                sub.seq,
                                                e.message
                                            );
                                        }
                                    }
                                }
                                Err(e) => {
                                    log::warn!(
                                        "human playback: then-do actions at step {} are not valid steps: {}",
                                        step.seq,
                                        e
                                    );
                                }
                            }
                        }
                        if restart_requested {
                            if failed_step.is_some() {
                                break;
                            }
                            continue;
                        }
                    }
                    completed += 1;
                } else {
                    completed += 1;
                }
                step_idx += 1;
                continue;
            }
            _ => {}
        }

        match execute_step(automation, sessions, session_id, &page_id, step, &mut vars) {
            Ok(()) => completed += 1,
            Err(first) => {
                let resilience = StepResilience::effective(step);
                // Transient navigation race: one quick retry — unless the step
                // says to stop immediately.
                let mut err = first;
                if !matches!(resilience.on_stuck, OnStuck::Stop)
                    && (err.message.contains("ERR_ABORTED")
                        || err.message.contains("NAVIGATION_FAILED"))
                {
                    std::thread::sleep(Duration::from_millis(800));
                    match execute_step(automation, sessions, session_id, &page_id, step, &mut vars)
                    {
                        Ok(()) => {
                            completed += 1;
                            step_idx += 1;
                            continue;
                        }
                        Err(e2) => err = e2,
                    }
                }
                let missing = is_missing_target_error(&err.code, &err.message);
                // Rung 1 — optional step: a missing target skips instead of failing.
                if resilience.skip_if_missing && missing {
                    log::info!(
                        "human playback: step {} target missing — skipping optional step",
                        step.seq
                    );
                    ai_fixes.push(AiFixRecord {
                        step_seq: step.seq,
                        kind: "skipped".to_string(),
                        detail: "Its target wasn't on the page, so this optional step was skipped."
                            .to_string(),
                    });
                    completed += 1;
                    step_idx += 1;
                    continue;
                }
                // Rung 2 — scoped AI repair: one model call for a fresh selector,
                // charged against the run's budget. Only for missing targets —
                // anything else (session, auth, bad args) fails honestly.
                if matches!(resilience.on_stuck, OnStuck::Auto) && missing {
                    if fixes_used >= fix_budget {
                        failed_step = Some(step.seq);
                        error = Some(format!(
                            "Step {} failed ({}). The run's AI repair budget ({}) is spent — raise it in the workflow options or fix the step.",
                            step.seq, err.message, fix_budget
                        ));
                        break;
                    }
                    if let Some(manager) = ai_manager.as_ref() {
                        if target_for(step).is_some() {
                            fixes_used += 1;
                            let page_url = step.page_url.as_deref().unwrap_or("");
                            if let Some(selector) = ai_repair_selector(
                                manager, step, page_url, automation, session_id, &page_id,
                            ) {
                                let mut retry = step.clone();
                                retry.selector = Some(selector);
                                retry.locator = None;
                                match execute_step(
                                    automation, sessions, session_id, &page_id, &retry, &mut vars,
                                ) {
                                    Ok(()) => {
                                        log::info!(
                                            "human playback: AI repaired step {} with a new selector",
                                            step.seq
                                        );
                                        ai_fixes.push(AiFixRecord {
                                            step_seq: step.seq,
                                            kind: "repaired".to_string(),
                                            detail: "AI found the target with a new selector after the recorded one broke.".to_string(),
                                        });
                                        completed += 1;
                                        step_idx += 1;
                                        continue;
                                    }
                                    Err(e2) => err = e2,
                                }
                            }
                        }
                    }
                }
                // Honest stop — the error names the step and the cause.
                failed_step = Some(step.seq);
                error = Some(err.message.clone());
                break;
            }
        }
        step_idx += 1;
    }

    HumanPlaybackResult {
        completed,
        failed_step,
        error,
        variables: vars,
        ai_fixes,
        restarts: restart_count,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session::model::{PageModel, PageState};

    fn page(id: &str, url: &str, title: &str) -> PageModel {
        PageModel {
            page_id: id.to_string(),
            session_id: "s".to_string(),
            native_id: "n".to_string(),
            url: url.to_string(),
            title: title.to_string(),
            state: PageState::Ready,
            created_at_ms: 0,
        }
    }

    fn pages() -> Vec<PageModel> {
        vec![
            page("p1", "https://example.com/home", "Example"),
            page("p2", "https://mail.example.com/inbox?id=99", "Inbox"),
            page("p3", "https://shop.example.com/items/abc123", "Product"),
        ]
    }

    fn meta(entries: &[(&str, &str)]) -> std::collections::BTreeMap<String, String> {
        entries
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    #[test]
    fn ai_unavailable_message_names_the_fix() {
        assert!(AI_PROVIDER_REQUIRED_MSG.contains("Workflows"));
        assert!(AI_PROVIDER_REQUIRED_MSG.contains("replay"));
    }

    #[test]
    fn auto_hints_normalize_to_no_preference() {
        assert_eq!(normalize_provider_hint(None), None);
        assert_eq!(normalize_provider_hint(Some("".to_string())), None);
        assert_eq!(normalize_provider_hint(Some("   ".to_string())), None);
        assert_eq!(normalize_provider_hint(Some("auto".to_string())), None);
        assert_eq!(normalize_provider_hint(Some("Auto".to_string())), None);
        assert_eq!(
            normalize_provider_hint(Some(" openai ".to_string())).as_deref(),
            Some("openai")
        );
        assert_eq!(
            normalize_provider_hint(Some("gpt-4o-mini".to_string())).as_deref(),
            Some("gpt-4o-mini")
        );
    }

    #[test]
    fn alternate_target_prefers_the_untried_form() {
        use super::super::recording::HumanStep;
        use super::super::recording::HumanStepKind;
        use crate::automation::model::Locator;
        let mut step = HumanStep {
            seq: 1,
            kind: HumanStepKind::Click,
            label: None,
            selector: Some("button.drifting".to_string()),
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
            meta: Default::default(),
            locator: Some(Locator::Role {
                role: "button".to_string(),
                name: Some("Go".to_string()),
            }),
        };
        // Primary is semantic → alternate is the recorded CSS.
        assert!(matches!(
            target_for(&step),
            Some(ElementTarget::Locator {
                locator: Locator::Role { .. }
            })
        ));
        assert!(matches!(
            alternate_target_for(&step),
            Some(ElementTarget::Locator {
                locator: Locator::Css { .. }
            })
        ));
        // CSS-only step → no alternate (nothing untried).
        step.locator = None;
        assert!(matches!(
            target_for(&step),
            Some(ElementTarget::Locator {
                locator: Locator::Css { .. }
            })
        ));
        assert!(alternate_target_for(&step).is_none());
    }

    #[test]
    fn fix_budget_defaults_and_zero_disables() {
        use super::super::recording::HumanRecording;
        let mut r = HumanRecording::new("t", "p");
        assert_eq!(effective_ai_fix_budget(&r), DEFAULT_AI_FIX_BUDGET);
        r.ai_fix_budget = Some(0);
        assert_eq!(effective_ai_fix_budget(&r), 0);
        r.ai_fix_budget = Some(3);
        assert_eq!(effective_ai_fix_budget(&r), 3);
    }

    #[test]
    fn missing_target_detection_scopes_repair() {
        assert!(is_missing_target_error("ELEMENT_NOT_FOUND", "x"));
        assert!(is_missing_target_error("ELEMENT_STALE", "x"));
        assert!(is_missing_target_error(
            "OTHER",
            "step has no target element"
        ));
        assert!(!is_missing_target_error(
            "SESSION_CLOSED",
            "session is gone"
        ));
        assert!(!is_missing_target_error(
            "INVALID_ARGUMENT",
            "navigate step has no url"
        ));
    }

    #[test]
    fn resilience_defaults_to_automatic() {
        use super::super::recording::{HumanStep, HumanStepKind};
        let step = HumanStep {
            seq: 1,
            kind: HumanStepKind::Click,
            label: None,
            selector: Some("#a".into()),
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
            meta: Default::default(),
        };
        let eff = StepResilience::effective(&step);
        assert_eq!(eff.on_stuck, OnStuck::Auto);
        assert!(!eff.skip_if_missing);
        assert_eq!(eff.settle_before_ms, 0);
    }

    #[test]
    fn old_recordings_deserialize_without_resilience() {
        // Recordings saved before resilience existed must load unchanged.
        let raw = r##"{"schemaVersion":2,"recordingId":"hrec_1","name":"t","profileId":"p","status":"completed","createdAtMs":0,"updatedAtMs":0,"durationMs":0,"steps":[{"seq":1,"kind":"click","selector":"#a","meta":{}}]}"##;
        let r: super::super::recording::HumanRecording = serde_json::from_str(raw).unwrap();
        assert!(r.steps[0].resilience.is_none());
        assert!(r.ai_fix_budget.is_none());
        assert_eq!(effective_ai_fix_budget(&r), DEFAULT_AI_FIX_BUDGET);
    }

    #[test]
    fn ai_output_json_object_splits_by_key() {
        let mut vars = HashMap::new();
        distribute_ai_output(
            "username, password",
            r#"{"username":"ann","password":"s3cret"}"#,
            &mut vars,
        );
        assert_eq!(vars.get("username").map(String::as_str), Some("ann"));
        assert_eq!(vars.get("password").map(String::as_str), Some("s3cret"));
    }

    #[test]
    fn ai_output_csv_splits_by_position() {
        let mut vars = HashMap::new();
        distribute_ai_output("first, second", "a,b", &mut vars);
        assert_eq!(vars.get("first").map(String::as_str), Some("a"));
        assert_eq!(vars.get("second").map(String::as_str), Some("b"));
    }

    #[test]
    fn ai_output_single_value_unwraps_single_key_object() {
        let mut vars = HashMap::new();
        distribute_ai_output("answer", r#"{"answer":"42"}"#, &mut vars);
        assert_eq!(vars.get("answer").map(String::as_str), Some("42"));
    }

    #[test]
    fn ai_output_plain_text_fills_single_name() {
        let mut vars = HashMap::new();
        distribute_ai_output("summary", "hello world", &mut vars);
        assert_eq!(vars.get("summary").map(String::as_str), Some("hello world"));
    }

    #[test]
    fn snapshot_excerpt_skips_empty_and_caps_length() {
        let data = serde_json::json!({
            "elements": [
                {"tag": "", "role": "", "name": "", "text": ""},
                {"tag": "button", "role": "button", "name": "Buy now", "text": "Buy now"},
            ]
        });
        let out = format_snapshot_excerpt(&data, 10_000);
        assert_eq!(out.lines().count(), 1);
        assert!(out.contains("Buy now"));
        let capped = format_snapshot_excerpt(&data, 10);
        assert!(capped.len() <= 10);
    }

    #[test]
    fn tab_resolution_prefers_registered_name() {
        let names = [("tab2".to_string(), "p2".to_string())]
            .into_iter()
            .collect();
        let got = resolve_tab_page(&names, &meta(&[]), "tab2", &HashMap::new(), &pages());
        assert_eq!(got.as_deref(), Some("p2"));
    }

    #[test]
    fn tab_resolution_registered_name_wins_over_substring() {
        // "tab1" substring-matches p1 (page id p1), but the registry must win for tab2.
        let names = [("tab1".to_string(), "p3".to_string())]
            .into_iter()
            .collect();
        let got = resolve_tab_page(&names, &meta(&[]), "tab1", &HashMap::new(), &pages());
        assert_eq!(got.as_deref(), Some("p3"));
    }

    #[test]
    fn tab_resolution_falls_back_to_target_url() {
        let names = HashMap::new();
        let got = resolve_tab_page(
            &names,
            &meta(&[("targetUrl", "https://mail.example.com/inbox?id=99")]),
            "Inbox",
            &HashMap::new(),
            &pages(),
        );
        assert_eq!(got.as_deref(), Some("p2"));
    }

    #[test]
    fn tab_resolution_query_ignoring_url_match() {
        let names = HashMap::new();
        // targetUrl has a query, page url differs only by query — still matches.
        let got = resolve_tab_page(
            &names,
            &meta(&[("targetUrl", "https://shop.example.com/items/abc123?v=1")]),
            "Product",
            &HashMap::new(),
            &pages(),
        );
        assert_eq!(got.as_deref(), Some("p3"));
    }

    #[test]
    fn tab_resolution_substring_fallback() {
        let names = HashMap::new();
        let got = resolve_tab_page(&names, &meta(&[]), "inbox", &HashMap::new(), &pages());
        assert_eq!(got.as_deref(), Some("p2"));
    }

    #[test]
    fn tab_resolution_never_returns_arbitrary_page() {
        let names = HashMap::new();
        let got = resolve_tab_page(&names, &meta(&[]), "nowhere", &HashMap::new(), &pages());
        assert_eq!(got, None);
    }

    #[test]
    fn tab_resolution_drops_registered_but_closed_page() {
        let names = [("tab2".to_string(), "p9".to_string())]
            .into_iter()
            .collect();
        // p9 was registered but no longer exists → falls to substring "tab2" → None.
        let got = resolve_tab_page(&names, &meta(&[]), "tab2", &HashMap::new(), &pages());
        assert_eq!(got, None);
    }
}
