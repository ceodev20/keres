//! Human playback — interprets a `HumanRecording` through the same
//! `AutomationManager` seam as agent replay. Variables (`{{Name}}`) are live
//! extracts; conditions are polled waits (not a workflow engine).

use std::collections::HashMap;
use std::time::{Duration, Instant};

use crate::automation::manager::AutomationManager;
use crate::automation::model::{AutomationOperation, ElementTarget, Locator};
use crate::errors::KeresError;
use crate::session::manager::SessionManager;

use super::recording::{ConditionOperator, ConditionSource, HumanRecording, HumanStep, HumanStepKind};

#[derive(Debug, Clone)]
pub struct HumanPlaybackResult {
    pub completed: usize,
    pub failed_step: Option<u32>,
    pub error: Option<String>,
    pub variables: HashMap<String, String>,
}

fn substitute_vars(raw: &str, vars: &HashMap<String, String>, clipboard: Option<&str>) -> String {
    let mut out = raw.to_string();
    for (k, v) in vars {
        out = out.replace(&format!("{{{{{k}}}}}"), v);
    }
    if let Some(cb) = clipboard {
        out = out.replace("{{clipboard}}", cb);
        out = out.replace("{{Clipboard}}", cb);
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
            let loc = cond.locator.clone().or_else(|| {
                cond.selector.as_ref().map(|s| Locator::Css {
                    selector: s.clone(),
                })
            });
            let Some(locator) = loc else {
                return Ok(false);
            };
            let target = ElementTarget::Locator { locator };
            let attr = cond.attribute.as_deref().unwrap_or("text");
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
                    Some(text)
                }
                _ => None,
            }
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
    let resolve = |raw: Option<&String>| raw.map(|s| substitute_vars(s, vars, clipboard_text.as_deref()));

    let op: Option<AutomationOperation> = match step.kind {
        HumanStepKind::Navigate => {
            let url = resolve(step.url.as_ref()).unwrap_or_default();
            if url.is_empty() {
                return Err(KeresError::invalid_argument("navigate step has no url"));
            }
            Some(AutomationOperation::Navigate {
                page_id: page_id.to_string(),
                url,
                wait_until: None,
            })
        }
        HumanStepKind::Click => target_for(step).map(|target| AutomationOperation::Click {
            page_id: page_id.to_string(),
            target,
            click_count: Some(1),
        }),
        HumanStepKind::DoubleClick => target_for(step).map(|target| AutomationOperation::DoubleClick {
            page_id: page_id.to_string(),
            target,
        }),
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
                    .or_else(|| data.get("value").and_then(|v| v.as_str()).map(|s| s.to_string()))
                    .or_else(|| data.get("text").and_then(|v| v.as_str()).map(|s| s.to_string()))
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
        HumanStepKind::Ai => {
            // AI steps are handled in playback_recording (needs provider manager)
            // Fallback: just copy prompt into variable so replay never hard-fails without AI
            if let Some(var) = &step.variable {
                let prompt = resolve(step.value.as_ref()).unwrap_or_default();
                let out = if prompt.trim().is_empty() { String::new() } else { prompt };
                for v in var.split(',') {
                    let name = v.trim();
                    if !name.is_empty() {
                        vars.insert(name.to_string(), out.clone());
                    }
                }
            }
            return Ok(());
        }
        HumanStepKind::Read => {
            // Read whole page (no selector) or specific element / selection highlight?
            // selector == "__selection__" means read current text selection
            // selector == None/empty means whole page innerText
            let var_name = step.variable.clone().unwrap_or_else(|| "content".to_string());
            let scope = step.meta.get("scope").map(|s| s.as_str()).unwrap_or("auto");
            let selector = step.selector.as_deref().unwrap_or("");
            let value = if scope == "selection" || selector == "__selection__" {
                // Try selection script
                let script = crate::human::capture::selection_text_script();
                let res = automation.execute(crate::automation::model::AutomationRequest {
                    session_id: session_id.to_string(),
                    action_id: None,
                    operation: AutomationOperation::Evaluate { page_id: page_id.to_string(), script },
                });
                if let Ok(r) = res {
                    if r.status == crate::automation::model::ActionStatus::Completed {
                        let data = r.data.unwrap_or(serde_json::Value::Null);
                        let s = data.as_str().unwrap_or("").to_string();
                        if let Ok(parsed) = serde_json::from_str::<serde_json::Value>(&s) {
                            if let Some(t) = parsed.get("text").and_then(|v| v.as_str()) { t.to_string() }
                            else if parsed.get("ok").and_then(|v| v.as_bool()) == Some(true) { parsed.get("text").and_then(|v| v.as_str()).unwrap_or("").to_string() }
                            else { String::new() }
                        } else { s }
                    } else { String::new() }
                } else { String::new() }
            } else if selector.is_empty() {
                // Whole page
                let script = r#"(() => (document.body.innerText || document.documentElement.innerText || "").slice(0,15000))()"#.to_string();
                let res = automation.execute(crate::automation::model::AutomationRequest {
                    session_id: session_id.to_string(),
                    action_id: None,
                    operation: AutomationOperation::Evaluate { page_id: page_id.to_string(), script },
                });
                if let Ok(r) = res {
                    if r.status == crate::automation::model::ActionStatus::Completed {
                        r.data.as_ref().and_then(|v| v.as_str()).unwrap_or("").to_string()
                    } else { String::new() }
                } else { String::new() }
            } else {
                let target = target_for(step);
                let attr = step.attribute.as_deref().unwrap_or("text");
                if let Some(target) = target {
                    let op = match attr {
                        "value" => AutomationOperation::GetProperty { page_id: page_id.to_string(), target, name: "value".to_string() },
                        "text" => AutomationOperation::GetText { page_id: page_id.to_string(), target },
                        "html" => AutomationOperation::GetHtml { page_id: page_id.to_string(), target },
                        other => AutomationOperation::GetAttribute { page_id: page_id.to_string(), target, name: other.to_string() },
                    };
                    let res = automation.execute(crate::automation::model::AutomationRequest { session_id: session_id.to_string(), action_id: None, operation: op });
                    if let Ok(r) = res {
                        if r.status == crate::automation::model::ActionStatus::Completed {
                            let data = r.data.unwrap_or(serde_json::Value::Null);
                            data.as_str().map(|s| s.to_string())
                                .or_else(|| data.get("value").and_then(|v| v.as_str()).map(|s| s.to_string()))
                                .or_else(|| data.get("text").and_then(|v| v.as_str()).map(|s| s.to_string()))
                                .or_else(|| data.get("html").and_then(|v| v.as_str()).map(|s| s.to_string()))
                                .unwrap_or_else(|| data.to_string().trim_matches('"').to_string())
                        } else { String::new() }
                    } else { String::new() }
                } else { String::new() }
            };
            // Store (trim but keep content)
            vars.insert(var_name, value);
            return Ok(());
        }
        HumanStepKind::Write => {
            // Write a variable's content to a file with format choice
            // meta: path (may contain {{var}}), format (json/csv/xlsx/txt), variable source via value or variable field
            let path_raw = step.meta.get("path").cloned().or_else(|| step.value.clone()).unwrap_or_default();
            let path_resolved = substitute_vars(&path_raw, vars, clipboard_text.as_deref());
            let format = step.meta.get("format").map(|s| s.to_lowercase()).unwrap_or_else(|| "txt".to_string());
            // Content source: if variable set, use that var's value, else value field, else meta content
            let content_raw = if let Some(var) = &step.variable {
                vars.get(var).cloned().unwrap_or_default()
            } else if let Some(v) = step.value.as_ref() {
                substitute_vars(v, vars, clipboard_text.as_deref())
            } else {
                vars.values().next().cloned().unwrap_or_default()
            };
            let content = content_raw;
            if path_resolved.trim().is_empty() {
                return Err(KeresError::invalid_argument("write step has no path"));
            }
            let ext = match format.as_str() { "json" => "json", "csv" => "csv", "xlsx" | "excel" => "xlsx", _ => "txt" };
            let safe_base = path_resolved.chars().map(|c| if c.is_ascii_alphanumeric() || c=='-'||c=='_' {c} else {'_' }).collect::<String>();
            let safe_base = safe_base.chars().take(48).collect::<String>();
            let stamp = crate::runtime::model::now_millis();
            let filename = if safe_base.is_empty() { format!("keres-write_{stamp}.{ext}") } else { format!("{safe_base}_{stamp}.{ext}") };
            let dir = std::env::temp_dir().join("keres-extracts");
            let out_dir = dir;
            let _ = std::fs::create_dir_all(&out_dir);
            let out_path = out_dir.join(filename);
            let bytes: Vec<u8> = if ext == "xlsx" {
                let mut workbook = rust_xlsxwriter::Workbook::new();
                let sheet = workbook.add_worksheet();
                let mut row: u32 = 0;
                let mut csv_ok = false;
                if content.contains(',') || content.contains('\n') {
                    let mut rdr = csv::ReaderBuilder::new().has_headers(false).flexible(true).from_reader(content.as_bytes());
                    for rec in rdr.records().flatten() {
                        for (col, field) in rec.iter().enumerate() { let _ = sheet.write_string(row, col as u16, field); }
                        row += 1; csv_ok = true; if row>5000 { break; }
                    }
                }
                if !csv_ok {
                    for (i, line) in content.lines().enumerate().take(5000) { let _ = sheet.write_string(i as u32, 0, line); }
                }
                match workbook.save(&out_path) {
                    Ok(_) => { let _ = std::fs::read(&out_path); return Ok(()); }
                    Err(_) => content.into_bytes(),
                }
            } else { content.into_bytes() };
            if !out_path.exists() {
                let _ = std::fs::write(&out_path, &bytes);
            }
            // Also store path for later vars if variable is set as output?
            if let Some(var) = &step.variable {
                vars.insert(format!("{var}_path"), out_path.to_string_lossy().to_string());
            }
            return Ok(());
        },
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
    };

    if let Some(op) = op {
        let mut tried_regen = false;
        loop {
            let res = automation.execute(crate::automation::model::AutomationRequest {
                session_id: session_id.to_string(),
                action_id: None,
                operation: op.clone(),
            })?;
            if res.status == crate::automation::model::ActionStatus::Completed {
                break;
            }
            let code = res.error.as_ref().map(|e| e.code.as_str()).unwrap_or("");
            if (code == "ELEMENT_NOT_FOUND" || code == "ELEMENT_STALE") && !tried_regen {
                tried_regen = true;
                if let Some(regen) = try_regenerate(automation, session_id, page_id, step) {
                    let op2 = match op.clone() {
                        AutomationOperation::Click { page_id, target: _, click_count } => {
                            AutomationOperation::Click { page_id, target: regen, click_count }
                        }
                        AutomationOperation::Fill { page_id, target: _, value } => {
                            AutomationOperation::Fill { page_id, target: regen, value }
                        }
                        AutomationOperation::TypeText { page_id, target: _, text } => {
                            AutomationOperation::TypeText { page_id, target: regen, text }
                        }
                        AutomationOperation::Press { page_id, target: _, key } => {
                            AutomationOperation::Press { page_id, target: regen, key }
                        }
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
    }
    Ok(())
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
    };
    let selector = crate::agent::recording::find_element_by_identity(&snapshot.elements, &identity)?;
    Some(ElementTarget::Locator {
        locator: Locator::Css { selector },
    })
}

pub fn playback_recording(
    recording: &HumanRecording,
    automation: &AutomationManager,
    sessions: &SessionManager,
    session_id: &str,
    initial_page_id: &str,
) -> HumanPlaybackResult {
    playback_recording_with_ai(recording, automation, sessions, session_id, initial_page_id, None)
}

pub fn playback_recording_with_ai(
    recording: &HumanRecording,
    automation: &AutomationManager,
    sessions: &SessionManager,
    session_id: &str,
    initial_page_id: &str,
    ai_manager: Option<std::sync::Arc<crate::agent::manager::AiProviderManager>>,
) -> HumanPlaybackResult {
    let mut vars: HashMap<String, String> = HashMap::new();
    let mut page_id = initial_page_id.to_string();
    let mut completed = 0usize;
    let mut failed_step: Option<u32> = None;
    let mut error: Option<String> = None;

    let refresh_page = |current: &str, sessions: &SessionManager| -> String {
        if let Ok(pages) = sessions.list_pages(session_id) {
            if pages.len() == 1 {
                return pages[0].page_id.clone();
            }
            if pages.iter().any(|p| p.page_id == current) {
                return current.to_string();
            }
            if let Some(p) = pages.first() {
                return p.page_id.clone();
            }
        }
        current.to_string()
    };

    for step in &recording.steps {
        page_id = refresh_page(&page_id, sessions);

        match step.kind {
            HumanStepKind::Ai => {
                let prompt_raw = step.value.as_deref().unwrap_or("");
                let prompt = substitute_vars(prompt_raw, &vars, read_clipboard().as_deref());
                let var_names = step.variable.as_deref().unwrap_or("ai_output").to_string();
                let provider_hint = step.meta.get("provider").cloned();
                let model_hint = step.meta.get("model").cloned();
                let mut ai_result: Option<String> = None;
                if let Some(manager) = ai_manager.as_ref() {
                    // Pick provider/model: explicit meta wins, else first configured
                    let status = manager.status();
                    let chosen = provider_hint
                        .as_ref()
                        .and_then(|id| status.iter().find(|s| s.provider_id.as_str() == id.as_str() && s.configured).cloned())
                        .or_else(|| status.iter().find(|s| s.configured).cloned());
                    if let Some(cfg) = chosen {
                        let model = model_hint.unwrap_or_else(|| cfg.models.first().map(|m| m.id.clone()).unwrap_or_else(|| "gpt-4o-mini".to_string()));
                        if let Ok(conn) = manager.connection_for_run(cfg.provider_id, &model) {
                            if let Ok(adapter) = manager.adapter(cfg.provider_id) {
                                // Build context: include recent vars as JSON for AI awareness
                                let vars_json = serde_json::to_string(&vars).unwrap_or_else(|_| "{}".to_string());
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
                                            if let Some(start) = cleaned.find('\n') { cleaned = cleaned[start+1..].to_string(); }
                                            if let Some(end) = cleaned.rfind("```") { cleaned = cleaned[..end].to_string(); }
                                            cleaned = cleaned.trim().to_string();
                                        }
                                        if !cleaned.is_empty() { ai_result = Some(cleaned); }
                                    }
                                }
                            }
                        }
                    }
                }
                let final_text = ai_result.unwrap_or_else(|| {
                    // Heuristic fallback: if no AI, return prompt substituted or generate randomish
                    // For username/password request, generate deterministic pseudo-random based on step.seq
                    let lower = prompt.to_lowercase();
                    if lower.contains("username") && lower.contains("password") {
                        format!("{{\"username\":\"user_{}\",\"password\":\"P@ss{}\"}}", step.seq, 1000 + (step.seq * 37 % 9000))
                    } else if lower.contains("username") {
                        format!("user_{}", 1000 + (step.seq * 97 % 9000))
                    } else if lower.contains("password") {
                        format!("P@ss{}!", 1000 + (step.seq * 53 % 9000))
                    } else {
                        prompt.clone()
                    }
                });
                // Distribute to variables
                let trimmed = final_text.trim();
                if var_names.contains(',') {
                    // Expect JSON object
                    if let Ok(val) = serde_json::from_str::<serde_json::Value>(trimmed) {
                        if let Some(obj) = val.as_object() {
                            for name in var_names.split(',').map(|s| s.trim()).filter(|s| !s.is_empty()) {
                                if let Some(v) = obj.get(name).and_then(|x| x.as_str()) {
                                    vars.insert(name.to_string(), v.to_string());
                                } else if let Some(v) = obj.get(name) {
                                    vars.insert(name.to_string(), v.to_string().trim_matches('"').to_string());
                                }
                            }
                        } else {
                            // Not object, put whole into first var
                            if let Some(first) = var_names.split(',').next() {
                                vars.insert(first.trim().to_string(), trimmed.to_string());
                            }
                        }
                    } else {
                        // Try to parse as comma-separated values
                        let parts: Vec<&str> = trimmed.split(',').collect();
                        let names: Vec<&str> = var_names.split(',').map(|s| s.trim()).collect();
                        for (i, name) in names.iter().enumerate() {
                            if let Some(p) = parts.get(i) {
                                vars.insert(name.to_string(), p.trim().trim_matches('"').to_string());
                            }
                        }
                        if vars.is_empty() {
                            vars.insert(var_names.split(',').next().unwrap().trim().to_string(), trimmed.to_string());
                        }
                    }
                } else {
                    // Single var — if AI returned JSON object with that key, unwrap
                    let value = if let Ok(val) = serde_json::from_str::<serde_json::Value>(trimmed) {
                        if let Some(obj) = val.as_object() {
                            if let Some(v) = obj.get(var_names.trim()).and_then(|x| x.as_str()) { v.to_string() }
                            else if obj.len()==1 { obj.values().next().and_then(|x| x.as_str()).unwrap_or(trimmed).to_string() }
                            else { trimmed.to_string() }
                        } else { trimmed.to_string() }
                    } else { trimmed.to_string() };
                    vars.insert(var_names.trim().to_string(), value);
                }
                completed += 1;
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
                        if url != "about:blank" && !url.is_empty() {
                            let op = AutomationOperation::Navigate {
                                page_id: page_id.clone(),
                                url,
                                wait_until: None,
                            };
                            let _ = automation.execute(crate::automation::model::AutomationRequest {
                                session_id: session_id.to_string(),
                                action_id: None,
                                operation: op,
                            });
                        }
                        completed += 1;
                    }
                    Err(e) => {
                        failed_step = Some(step.seq);
                        error = Some(e.message);
                        break;
                    }
                }
                continue;
            }
            HumanStepKind::TabSwitch => {
                if let Ok(pages) = sessions.list_pages(session_id) {
                    if let Some(hint) = step.value.as_ref().or(step.url.as_ref()) {
                        let hint = substitute_vars(hint, &vars, None);
                        if let Some(matched) = pages.iter().find(|p| p.url.contains(&hint)) {
                            page_id = matched.page_id.clone();
                        }
                    }
                }
                completed += 1;
                continue;
            }
            HumanStepKind::TabClose => {
                let _ = sessions.close_page(session_id, &page_id);
                if let Ok(pages) = sessions.list_pages(session_id) {
                    if let Some(first) = pages.first() {
                        page_id = first.page_id.clone();
                    }
                }
                completed += 1;
                continue;
            }
            HumanStepKind::If => {
                if let Some(cond) = &step.condition {
                    let timeout = Duration::from_millis(cond.timeout_ms.max(500).min(60_000));
                    let start = Instant::now();
                    let mut satisfied = false;
                    loop {
                        match eval_condition(automation, sessions, session_id, &page_id, cond, &vars) {
                            Ok(true) => {
                                satisfied = true;
                                break;
                            }
                            Ok(false) => {}
                            Err(e) => {
                                log::warn!("human playback condition at step {}: {}", step.seq, e.message);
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
                    }
                    completed += 1;
                } else {
                    completed += 1;
                }
                continue;
            }
            _ => {}
        }

        match execute_step(automation, sessions, session_id, &page_id, step, &mut vars) {
            Ok(()) => completed += 1,
            Err(e) => {
                failed_step = Some(step.seq);
                error = Some(e.message.clone());
                if e.message.contains("ERR_ABORTED") || e.message.contains("NAVIGATION_FAILED") {
                    std::thread::sleep(Duration::from_millis(800));
                    if execute_step(automation, sessions, session_id, &page_id, step, &mut vars).is_ok() {
                        failed_step = None;
                        error = None;
                        completed += 1;
                        continue;
                    }
                }
                break;
            }
        }
    }

    HumanPlaybackResult {
        completed,
        failed_step,
        error,
        variables: vars,
    }
}
