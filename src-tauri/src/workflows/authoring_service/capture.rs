//! MCP / UI shared browser capture (ADR-100).

use serde_json::{json, Value};

use crate::automation::model::{AutomationOperation, AutomationRequest, Locator};
use crate::errors::KeresError;
use crate::human::recording::{HumanStep, HumanStepKind};
use crate::session::events::SessionEvent;
use crate::session::model::{PageModel, SessionOwner, SessionPermissions};

use super::support::*;
use super::WorkflowAuthoring;

impl WorkflowAuthoring {
    pub(crate) fn capture_start(&self, args: Value, ctx: &CallCtx) -> Result<Value, KeresError> {
        let profile_id = required_str(&args, "profileId")?.trim().to_string();
        let profile = self.profiles.get(&profile_id)?;
        let runtime_id = match profile.runtime_id.clone() {
            Some(id) => id,
            None => {
                let launched = self.profiles.launch(&profile_id)?;
                launched.runtime_id.ok_or_else(|| {
                    KeresError::runtime_unavailable("profile did not expose a runtime after launch")
                })?
            }
        };
        let owner = SessionOwner::ApiClient {
            id: ctx
                .connection_id
                .clone()
                .unwrap_or_else(|| "ui".to_string()),
        };
        let existing_session =
            if let Some(session_id) = args.get("sessionId").and_then(Value::as_str) {
                let session = self.verify_session_owner(ctx, session_id)?;
                if session.profile_id.as_deref() != Some(profile_id.as_str()) {
                    return Err(invalid("capture session belongs to a different profile"));
                }
                Some(session)
            } else {
                self.sessions.list_sessions().into_iter().find(|session| {
                    session.runtime_id == runtime_id
                        && matches!(&session.owner, SessionOwner::ApiClient { .. })
                        && session.profile_id.as_deref() == Some(profile_id.as_str())
                })
            };
        let session = match existing_session {
            Some(session) => session,
            None => {
                let permissions = if ctx.is_mcp {
                    crate::mcp::preset::session_permissions(ctx.preset)
                } else {
                    SessionPermissions::full()
                };
                self.sessions
                    .create_session_with_permissions(&runtime_id, owner, permissions)?
            }
        };
        let page_id = if let Some(page_id) = args.get("pageId").and_then(Value::as_str) {
            if self
                .sessions
                .list_pages(&session.session_id)?
                .iter()
                .any(|page| page.page_id == page_id)
            {
                page_id.to_string()
            } else {
                return Err(invalid("pageId was not found in the capture session"));
            }
        } else if let Some(page) = self
            .sessions
            .list_pages(&session.session_id)?
            .into_iter()
            .next()
        {
            page.page_id
        } else {
            self.sessions.create_page(&session.session_id)?.page_id
        };
        let start_url = args
            .get("startUrl")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_string);
        let name = args
            .get("name")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .unwrap_or("Captured workflow")
            .to_string();
        let driver = args
            .get("driver")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|value| ["agent", "human", "both"].contains(&value))
            .unwrap_or("agent")
            .to_string();
        let existing_draft = if let Some(draft_id) = args.get("draftId").and_then(Value::as_str) {
            let draft = self.find_draft(draft_id)?;
            self.check_draft_owner(ctx, &draft)?;
            Some(draft)
        } else {
            None
        };
        let now = crate::runtime::model::now_millis();
        let binding = CaptureBinding {
            driver,
            session_id: session.session_id.clone(),
            page_id: page_id.clone(),
            status: "capturing".to_string(),
            profile_id: profile_id.clone(),
            start_url: start_url.clone(),
            started_at_ms: now,
            updated_at_ms: now,
        };
        let mut nav_steps: Vec<HumanStep> = Vec::new();
        if let Some(url) = start_url.as_deref() {
            let action = self.automation.execute(AutomationRequest {
                session_id: session.session_id.clone(),
                action_id: None,
                operation: AutomationOperation::Navigate {
                    page_id: page_id.clone(),
                    url: url.to_string(),
                    wait_until: None,
                },
            })?;
            if action.status != crate::automation::model::ActionStatus::Completed {
                return Err(invalid(format!(
                    "capture start URL navigation failed: {}",
                    action
                        .error
                        .map(|error| error.message)
                        .unwrap_or_else(|| "unknown navigation error".to_string())
                )));
            }
            let mut step = base_step(HumanStepKind::Navigate);
            step.url = Some(url.to_string());
            step.page_url = Some(url.to_string());
            step.label = Some(format!("Open {url}"));
            let proof = StepProof {
                level: "captured_live".to_string(),
                origin: if ctx.is_mcp { "mcp" } else { "ui" }.to_string(),
                connection_id: ctx.connection_id.clone(),
                client_label: ctx.client_label.clone(),
                content_hash: None,
                output_hash: None,
                output: None,
                warnings: Vec::new(),
                verified_at_ms: now,
            };
            let _ = set_proof(&mut step, &proof);
            nav_steps.push(step);
        }
        let draft = if let Some(draft) = existing_draft {
            let draft_id = draft.draft_id.clone();
            self.update_draft_inner(&draft_id, ctx, None, |draft| {
                draft.profile_id = Some(profile_id.clone());
                draft.capture = Some(binding.clone());
                draft.add_mode("capture");
                if draft.name.trim().is_empty() {
                    draft.name = name.clone();
                }
                for step in nav_steps {
                    draft.steps.push(step);
                }
                normalize_step_seqs(&mut draft.steps);
                Ok(())
            })?
        } else {
            let mut draft = self.empty_draft(
                name,
                String::new(),
                Some(profile_id.clone()),
                ctx,
                "capture",
            );
            draft.capture = Some(binding.clone());
            for step in nav_steps {
                draft.steps.push(step);
            }
            normalize_step_seqs(&mut draft.steps);
            self.store_new_draft(draft)?
        };
        self.emit_capture("capture_started", &draft);
        Ok(json!({
            "draft": draft,
            "capture": draft.capture,
            "sessionId": session.session_id,
            "pageId": page_id,
        }))
    }

    pub(crate) fn capture_set_status(
        &self,
        args: Value,
        ctx: &CallCtx,
        status: &str,
    ) -> Result<Value, KeresError> {
        let draft_id = required_str(&args, "draftId")?.to_string();
        let draft = self.find_draft(&draft_id)?;
        self.check_draft_owner(ctx, &draft)?;
        let saved = self.update_draft_inner(&draft_id, ctx, None, |draft| {
            let capture = draft
                .capture
                .as_mut()
                .ok_or_else(|| invalid(format!("draft '{draft_id}' has no active capture")))?;
            if capture.status == "stopped" && status != "stopped" {
                return Err(invalid("capture was already stopped"));
            }
            capture.status = status.to_string();
            capture.updated_at_ms = crate::runtime::model::now_millis();
            Ok(())
        })?;
        self.emit_capture(
            if status == "stopped" {
                "capture_stopped"
            } else {
                "capture_state"
            },
            &saved,
        );
        Ok(json!({ "draft": saved, "capture": saved.capture }))
    }

    pub(crate) fn capture_status(&self, args: Value, ctx: &CallCtx) -> Result<Value, KeresError> {
        let draft_id = required_str(&args, "draftId")?;
        let draft = self.find_draft(draft_id)?;
        self.check_draft_owner(ctx, &draft)?;
        Ok(json!({ "draft": draft, "capture": draft.capture, "steps": draft.steps.len() }))
    }

    /// Called by the automation pipeline for every operation on an MCP
    /// capture session. Appends successful operations as proven steps.
    pub fn record_capture_op(
        &self,
        session_id: &str,
        op: &AutomationOperation,
        succeeded: bool,
        ref_locator: Option<&Locator>,
    ) {
        if !succeeded {
            return;
        }
        let Some(draft_id) = self.capture_draft_for_session(session_id) else {
            return;
        };
        let Ok(draft) = self.find_draft(&draft_id) else {
            return;
        };
        let page_id = op_page_id(op);
        let page_url = page_id.as_deref().and_then(|page_id| {
            self.sessions
                .list_pages(session_id)
                .ok()
                .and_then(|pages| pages.into_iter().find(|page| page.page_id == page_id))
                .map(|page| page.url)
        });
        let Some(mut step) = crate::human::mcp_capture::translate_op(op, ref_locator, page_url)
        else {
            return;
        };
        let now = crate::runtime::model::now_millis();
        let proof = StepProof {
            level: "captured_live".to_string(),
            origin: "capture".to_string(),
            connection_id: draft.owner.connection_id.clone(),
            client_label: draft.owner.client_label.clone(),
            content_hash: None,
            output_hash: None,
            output: None,
            warnings: Vec::new(),
            verified_at_ms: now,
        };
        if set_proof(&mut step, &proof).is_err() {
            return;
        }
        step.meta
            .insert("origin".to_string(), "mcp_capture".to_string());
        if let Ok(saved) = self.update_draft_inner(&draft_id, &CallCtx::ui(), None, |draft| {
            if draft.steps.len() >= MAX_DRAFT_STEPS {
                return Ok(());
            }
            draft.steps.push(step.clone());
            normalize_step_seqs(&mut draft.steps);
            Ok(())
        }) {
            self.emit_capture("capture_step", &saved);
        }
    }

    /// Session-bus entry point for tab lifecycle steps in capture drafts.
    pub fn on_session_event(&self, event: &SessionEvent) {
        match event {
            SessionEvent::PageCreated { session_id, page } => {
                let Some(draft_id) = self.capture_draft_for_session(session_id) else {
                    return;
                };
                self.append_capture_tab_step(
                    &draft_id,
                    HumanStepKind::TabOpen,
                    Some(page.clone()),
                    page.url.clone(),
                );
            }
            SessionEvent::PageClosed {
                session_id,
                page_id,
            } => {
                let Some(draft_id) = self.capture_draft_for_session(session_id) else {
                    return;
                };
                let hint = self
                    .sessions
                    .list_pages(session_id)
                    .ok()
                    .and_then(|pages| pages.into_iter().find(|page| page.page_id == *page_id))
                    .map(|page| page.url)
                    .unwrap_or_default();
                self.append_capture_tab_step(&draft_id, HumanStepKind::TabClose, None, hint);
            }
            _ => {}
        }
    }

    fn capture_draft_for_session(&self, session_id: &str) -> Option<String> {
        self.state.lock().ok().and_then(|state| {
            state
                .drafts
                .values()
                .find(|draft| {
                    draft.capture.as_ref().is_some_and(|capture| {
                        capture.session_id == session_id && capture.status == "capturing"
                    })
                })
                .map(|draft| draft.draft_id.clone())
        })
    }

    fn append_capture_tab_step(
        &self,
        draft_id: &str,
        kind: HumanStepKind,
        page: Option<PageModel>,
        hint: String,
    ) {
        let mut step = base_step(kind);
        step.value = (!hint.is_empty()).then_some(hint.clone());
        step.page_url = page.as_ref().map(|page| page.url.clone());
        if let Some(page) = page.as_ref() {
            step.meta.insert("pageId".to_string(), page.page_id.clone());
        }
        let now = crate::runtime::model::now_millis();
        let proof = StepProof {
            level: "captured_live".to_string(),
            origin: "capture".to_string(),
            connection_id: None,
            client_label: None,
            content_hash: None,
            output_hash: None,
            output: None,
            warnings: Vec::new(),
            verified_at_ms: now,
        };
        let _ = set_proof(&mut step, &proof);
        if let Ok(saved) = self.update_draft_inner(draft_id, &CallCtx::ui(), None, |draft| {
            if draft.steps.len() >= MAX_DRAFT_STEPS {
                return Ok(());
            }
            draft.steps.push(step.clone());
            normalize_step_seqs(&mut draft.steps);
            Ok(())
        }) {
            self.emit_capture("capture_step", &saved);
        }
    }
}

fn base_step(kind: HumanStepKind) -> HumanStep {
    crate::workflows::model::step_map(0, kind)
}
