//! Read-only page reconnaissance for workflow planning.
//!
//! This never submits forms or changes external state. It opens the requested
//! pages in the selected profile, reads a bounded accessibility/DOM snapshot,
//! and optionally screenshots the viewport. Results are ephemeral: they are
//! returned in the plan response but never written to disk.

use serde::{Deserialize, Serialize};

use crate::automation::model::{
    ActionStatus, AutomationOperation, AutomationRequest, NavigationWaitUntil, PageSnapshot,
    ScreenshotData, ScreenshotFormat, ScreenshotMode, ScreenshotOptions, SnapshotElement,
    SnapshotLimits,
};
use crate::errors::KeresError;

const MAX_RECON_PAGES: usize = 4;
const MAX_EVIDENCE_CHARS: usize = 12_000;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReconPage {
    pub url: String,
    pub title: String,
    pub evidence: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub screenshot: Option<ScreenshotData>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

pub fn render_for_prompt(pages: &[ReconPage]) -> String {
    if pages.is_empty() {
        return "(none - no browser page was read; do not invent selectors or page structure)"
            .to_string();
    }
    let mut out = String::new();
    for (index, page) in pages.iter().take(MAX_RECON_PAGES).enumerate() {
        out.push_str(&format!(
            "PAGE {}: {}\nURL: {}\n",
            index + 1,
            page.title,
            page.url
        ));
        if let Some(error) = &page.error {
            out.push_str(&format!("READ ERROR: {error}\n"));
        }
        out.push_str(&page.evidence);
        out.push_str("\n\n");
        if out.len() >= MAX_EVIDENCE_CHARS {
            out.truncate(MAX_EVIDENCE_CHARS);
            out.push_str("\n[evidence truncated]");
            break;
        }
    }
    out
}

fn attr(element: &SnapshotElement, name: &str) -> String {
    element
        .attributes
        .get(name)
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
        .unwrap_or_default()
}

fn compact_element(element: &SnapshotElement, depth: usize) -> Option<String> {
    if depth > 4 {
        return None;
    }
    let text = element
        .text
        .as_deref()
        .unwrap_or("")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    let name = element.name.as_deref().unwrap_or("").trim();
    let value = element.value.as_deref().unwrap_or("").trim();
    let mut attrs = Vec::new();
    for key in [
        "id",
        "type",
        "name",
        "href",
        "placeholder",
        "aria-label",
        "data-testid",
    ] {
        let value = attr(element, key);
        if !value.is_empty() {
            attrs.push(format!(
                "{key}={}",
                value.chars().take(120).collect::<String>()
            ));
        }
    }
    let is_interesting = element.states.visible
        && (element.role.is_some()
            || !name.is_empty()
            || !text.is_empty()
            || !value.is_empty()
            || !attrs.is_empty()
            || matches!(
                element.tag.as_str(),
                "input" | "button" | "select" | "textarea" | "form" | "a"
            ));
    if !is_interesting && element.children.is_empty() {
        return None;
    }
    let mut line = format!("{}<{}>", "  ".repeat(depth), element.tag);
    if let Some(role) = &element.role {
        line.push_str(&format!(" role={role}"));
    }
    if !name.is_empty() {
        line.push_str(&format!(
            " name={}",
            name.chars().take(120).collect::<String>()
        ));
    }
    if !text.is_empty() {
        line.push_str(&format!(
            " text={}",
            text.chars().take(160).collect::<String>()
        ));
    }
    if !value.is_empty() {
        line.push_str(&format!(
            " value={}",
            value.chars().take(120).collect::<String>()
        ));
    }
    if !attrs.is_empty() {
        line.push_str(&format!(" {}", attrs.join(" ")));
    }
    if element.states.editable {
        line.push_str(" editable=true");
    }
    line.push('\n');
    for child in &element.children {
        if let Some(child_line) = compact_element(child, depth + 1) {
            line.push_str(&child_line);
        }
    }
    Some(line)
}

fn evidence_for(snapshot: &PageSnapshot) -> String {
    let mut out = format!("Title: {}\nElements (visible, bounded):\n", snapshot.title);
    let mut count = 0usize;
    for element in &snapshot.elements {
        if let Some(line) = compact_element(element, 0) {
            out.push_str(&line);
            count += 1;
        }
        if count >= 180 || out.len() >= MAX_EVIDENCE_CHARS {
            break;
        }
    }
    if snapshot.truncated {
        out.push_str("[page snapshot truncated by Keres]\n");
    }
    out
}

fn screenshot_options() -> ScreenshotOptions {
    ScreenshotOptions {
        mode: ScreenshotMode::Viewport,
        format: ScreenshotFormat::Png,
        quality: None,
        full_page: false,
    }
}

fn cleanup(
    sessions: &crate::session::manager::SessionManager,
    profiles: &crate::profile::manager::ProfileManager,
    profile_id: &str,
    session_id: &str,
    owns_runtime: bool,
) {
    let _ = sessions.close_session(session_id);
    if owns_runtime {
        let _ = profiles.stop(profile_id);
    }
}

fn looks_like_challenge(text: &str) -> bool {
    let lower = text.to_lowercase();
    [
        "just a moment",
        "checking your browser",
        "verify you are human",
        "verifying you are human",
        "attention required",
        "enable javascript and cookies",
    ]
    .iter()
    .any(|marker| lower.contains(marker))
}

fn challenge_check_script() -> &'static str {
    "(() => { try { const body = document.body || document.documentElement; const text = String(document.title || '') + ' ' + String(body ? (body.innerText || body.textContent || '') : ''); return text; } catch (_) { return ''; } })()"
}

fn challenge_cleared_script() -> &'static str {
    "(() => { try { const body = document.body || document.documentElement; const text = (String(document.title || '') + ' ' + String(body ? (body.innerText || body.textContent || '') : '')).toLowerCase(); return !['just a moment','checking your browser','verify you are human','verifying you are human','attention required','enable javascript and cookies'].some((marker) => text.includes(marker)); } catch (_) { return false; } })()"
}

fn evaluate_text(
    automation: &crate::automation::manager::AutomationManager,
    session_id: &str,
    page_id: &str,
    script: &str,
) -> Option<String> {
    let result = automation
        .execute(AutomationRequest {
            session_id: session_id.to_string(),
            action_id: None,
            operation: AutomationOperation::Evaluate {
                page_id: page_id.to_string(),
                script: script.to_string(),
            },
        })
        .ok()?;
    let data = result.data?;
    data.as_str().map(|text| text.to_string()).or_else(|| {
        data.get("result")
            .and_then(|value| value.as_str())
            .map(str::to_string)
    })
}

fn wait_out_challenge(
    automation: &crate::automation::manager::AutomationManager,
    session_id: &str,
    page_id: &str,
    host: &str,
    progress: &dyn Fn(String),
) -> Result<(), String> {
    let text = evaluate_text(automation, session_id, page_id, challenge_check_script())
        .unwrap_or_default();
    if !looks_like_challenge(&text) {
        return Ok(());
    }
    progress(format!("Waiting for a verification check on {host}..."));
    let result = automation.execute(AutomationRequest {
        session_id: session_id.to_string(),
        action_id: None,
        operation: AutomationOperation::WaitForFunction {
            page_id: page_id.to_string(),
            script: challenge_cleared_script().to_string(),
            timeout_ms: Some(60_000),
        },
    });
    match result {
        Ok(result) if result.status == ActionStatus::Completed => {
            progress(format!("Verification cleared on {host}."));
            Ok(())
        }
        _ => Err(
            "The page is showing a verification challenge. Open it in this profile, complete the verification, then plan again."
                .to_string(),
        ),
    }
}

/// Opens each URL in the selected profile and returns bounded evidence.
/// Navigation is sequential; screenshots are viewport-only and remain in
/// memory for the caller.
pub fn inspect_urls(
    profiles: &crate::profile::manager::ProfileManager,
    sessions: &crate::session::manager::SessionManager,
    automation: &crate::automation::manager::AutomationManager,
    profile_id: &str,
    urls: &[String],
    progress: &dyn Fn(String),
) -> Result<Vec<ReconPage>, KeresError> {
    if urls.is_empty() {
        return Ok(Vec::new());
    }
    let mut profile = profiles.get(profile_id)?;
    let mut owns_runtime = false;
    if profile.runtime_id.is_none() {
        profile = profiles.launch(profile_id)?;
        owns_runtime = true;
    }
    let runtime_id = profile
        .runtime_id
        .clone()
        .ok_or_else(|| KeresError::runtime_unavailable("the selected profile did not start"))?;
    let session = sessions.create_session_with_permissions(
        &runtime_id,
        crate::session::model::SessionOwner::User {
            id: Some("workflow_plan_recon".to_string()),
        },
        crate::session::model::SessionPermissions::full(),
    )?;
    let session_id = session.session_id.clone();
    let mut pages = Vec::new();
    let total = urls.len().min(MAX_RECON_PAGES);
    for (index, raw) in urls.iter().take(MAX_RECON_PAGES).enumerate() {
        let url = crate::automation::waits::normalize_navigation_url(raw);
        let host = url
            .split_once("://")
            .map(|(_, rest)| rest)
            .unwrap_or(url.as_str())
            .split('/')
            .next()
            .unwrap_or("the page")
            .to_string();
        progress(format!("Opening {host} ({}/{total})...", index + 1));
        let page = match sessions.create_page(&session_id) {
            Ok(page) => page,
            Err(error) => {
                cleanup(sessions, profiles, profile_id, &session_id, owns_runtime);
                return Err(error);
            }
        };
        let navigation = automation.execute(AutomationRequest {
            session_id: session_id.clone(),
            action_id: None,
            operation: AutomationOperation::Navigate {
                page_id: page.page_id.clone(),
                url: url.clone(),
                wait_until: Some(NavigationWaitUntil::DomContentLoaded),
            },
        });
        if !matches!(&navigation, Ok(result) if result.status == ActionStatus::Completed) {
            pages.push(ReconPage {
                url,
                title: String::new(),
                evidence: String::new(),
                screenshot: None,
                error: Some(
                    navigation
                        .err()
                        .map(|error| error.message)
                        .unwrap_or_else(|| "navigation failed".to_string()),
                ),
            });
            let _ = sessions.close_page(&session_id, &page.page_id);
            continue;
        }
        if let Err(challenge) =
            wait_out_challenge(automation, &session_id, &page.page_id, &host, progress)
        {
            progress(format!("Could not read {host}: {challenge}"));
            pages.push(ReconPage {
                url,
                title: String::new(),
                evidence: String::new(),
                screenshot: None,
                error: Some(challenge),
            });
            let _ = sessions.close_page(&session_id, &page.page_id);
            continue;
        }
        progress(format!("Reading the page structure for {host}..."));
        // Give single-page apps a brief moment to render after the challenge
        // clears before reading the bounded tree.
        let _ = automation.execute(AutomationRequest {
            session_id: session_id.clone(),
            action_id: None,
            operation: AutomationOperation::WaitForTimeout {
                page_id: page.page_id.clone(),
                ms: 1_000,
            },
        });
        let snapshot = automation
            .execute(AutomationRequest {
                session_id: session_id.clone(),
                action_id: None,
                operation: AutomationOperation::Snapshot {
                    page_id: page.page_id.clone(),
                    limits: Some(SnapshotLimits {
                        max_elements: 300,
                        max_text_length: 200,
                        interactive_only: false,
                        visible_only: true,
                    }),
                },
            })
            .ok()
            .and_then(|result| result.data)
            .and_then(|data| serde_json::from_value::<PageSnapshot>(data).ok());
        let screenshot = automation
            .execute(AutomationRequest {
                session_id: session_id.clone(),
                action_id: None,
                operation: AutomationOperation::Screenshot {
                    page_id: page.page_id.clone(),
                    options: screenshot_options(),
                },
            })
            .ok()
            .and_then(|result| result.data)
            .and_then(|data| serde_json::from_value::<ScreenshotData>(data).ok());
        let title = snapshot
            .as_ref()
            .map(|snapshot| snapshot.title.clone())
            .unwrap_or_default();
        let evidence = snapshot
            .as_ref()
            .map(evidence_for)
            .unwrap_or_else(|| "(page structure unavailable)".to_string());
        pages.push(ReconPage {
            url,
            title,
            evidence,
            screenshot,
            error: None,
        });
        let _ = sessions.close_page(&session_id, &page.page_id);
        progress(format!("Read {host}."));
    }
    cleanup(sessions, profiles, profile_id, &session_id, owns_runtime);
    Ok(pages)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_recon_prompt_is_explicit() {
        assert!(render_for_prompt(&[]).contains("do not invent"));
    }

    #[test]
    fn detects_common_browser_challenges() {
        assert!(looks_like_challenge("Just a moment..."));
        assert!(looks_like_challenge(
            "Checking your browser before accessing"
        ));
        assert!(looks_like_challenge("Verify you are human"));
        assert!(!looks_like_challenge("Nairaland Forum"));
    }
}
