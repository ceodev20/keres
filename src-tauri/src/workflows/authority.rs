//! Workflow authority (ADR-100): the capability envelope an authored workflow
//! carries into verification, replay, tasks, schedules and watches.
//!
//! UI-authored workflows have no envelope (the local user owns full authority).
//! MCP-authored workflows start capped to the connection's MCP preset plus the
//! explicit workflow-authoring grant; the user can widen the envelope in Task
//! Studio. Kept in `HumanStep.meta` proof records and persisted on workflows and
//! tasks without changing the step/replay model.

use serde::{Deserialize, Serialize};

use crate::config::McpAccessPreset;
use crate::human::recording::{HumanStep, HumanStepKind};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkflowAuthority {
    /// "ui" | "mcp" | "import" | "legacy"
    #[serde(default)]
    pub source: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub connection_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub client_label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preset: Option<String>,
    /// Empty + `all_profiles = false` means "only the bound profile".
    #[serde(default)]
    pub all_profiles: bool,
    #[serde(default)]
    pub allowed_profiles: Vec<String>,
    #[serde(default)]
    pub allow_generative_ai: bool,
    #[serde(default)]
    pub allow_external_effects: bool,
    #[serde(default)]
    pub allow_script: bool,
    #[serde(default)]
    pub allow_privileged_script: bool,
    #[serde(default)]
    pub allow_upload: bool,
    #[serde(default)]
    pub allow_evaluate: bool,
    /// OS clipboard access is outside the workspace; MCP-derived workflows
    /// never get it, local UI authority does.
    #[serde(default)]
    pub allow_clipboard: bool,
    #[serde(default)]
    pub max_steps: Option<usize>,
    #[serde(default)]
    pub max_runtime_ms: Option<u64>,
    #[serde(default)]
    pub ai_budget_micro_usd: Option<u64>,
    #[serde(default)]
    pub requires_review: bool,
}

impl Default for WorkflowAuthority {
    fn default() -> Self {
        Self {
            source: "legacy".to_string(),
            connection_id: None,
            client_label: None,
            preset: None,
            all_profiles: false,
            allowed_profiles: Vec::new(),
            allow_generative_ai: false,
            allow_external_effects: false,
            allow_script: false,
            allow_privileged_script: false,
            allow_upload: false,
            allow_evaluate: false,
            allow_clipboard: false,
            max_steps: None,
            max_runtime_ms: None,
            ai_budget_micro_usd: None,
            requires_review: false,
        }
    }
}

impl WorkflowAuthority {
    /// Full local-user authority (UI-authored workflows, imports by the user).
    pub fn ui() -> Self {
        Self {
            source: "ui".to_string(),
            all_profiles: true,
            allow_generative_ai: true,
            allow_external_effects: true,
            allow_script: true,
            allow_privileged_script: true,
            allow_upload: true,
            allow_evaluate: true,
            allow_clipboard: true,
            ..Default::default()
        }
    }

    /// Authority derived from an MCP connection at authoring time.
    pub fn mcp(
        connection_id: &str,
        client_label: Option<&str>,
        preset: McpAccessPreset,
        profile_id: Option<&str>,
        _allow_generative_ai: bool,
    ) -> Self {
        let full = preset == McpAccessPreset::FullyAutomate;
        let mut allowed_profiles = Vec::new();
        if let Some(profile) = profile_id.filter(|p| !p.trim().is_empty()) {
            allowed_profiles.push(profile.to_string());
        }
        Self {
            source: "mcp".to_string(),
            connection_id: Some(connection_id.to_string()),
            client_label: client_label.map(str::to_string),
            preset: Some(preset.as_str().to_string()),
            all_profiles: false,
            allowed_profiles,
            // The envelope grants AI only on Fully automate; every actual AI
            // call/replay must still pass allowKeresAi explicitly. Clipboard
            // stays OS-global and outside the workspace: never granted to an
            // MCP-authored workflow.
            allow_generative_ai: full,
            allow_external_effects: full,
            allow_script: full || preset == McpAccessPreset::BrowseAndInteract,
            allow_privileged_script: full,
            allow_upload: full,
            allow_evaluate: full,
            allow_clipboard: false,
            max_steps: Some(200),
            max_runtime_ms: Some(30 * 60 * 1000),
            ai_budget_micro_usd: None,
            requires_review: !full,
        }
    }

    pub fn is_restricted(&self) -> bool {
        self.source == "mcp"
    }

    pub fn allows_profile(&self, profile_id: &str) -> bool {
        if !self.is_restricted() || self.all_profiles {
            return true;
        }
        self.allowed_profiles.is_empty()
            || self
                .allowed_profiles
                .iter()
                .any(|allowed| allowed == profile_id)
    }

    pub fn check_profile(&self, profile_id: &str) -> Result<(), String> {
        if self.allows_profile(profile_id) {
            Ok(())
        } else {
            Err(format!(
                "workflow authority does not allow profile '{profile_id}' (bound profiles: {})",
                self.allowed_profiles.join(", ")
            ))
        }
    }

    /// Enforces the step capability ceiling. `allow_generative_ai` here is the
    /// caller's explicit per-run AI permission, not just the envelope fact.
    pub fn check_step(&self, step: &HumanStep, allow_generative_ai: bool) -> Result<(), String> {
        if !self.is_restricted() {
            return Ok(());
        }
        let forbidden = |what: &str| -> Result<(), String> {
            Err(format!(
                "workflow authority does not allow {what} (MCP preset: {})",
                self.preset.as_deref().unwrap_or("unknown")
            ))
        };
        match step.kind {
            HumanStepKind::Upload if !self.allow_upload => forbidden("file uploads"),
            HumanStepKind::ClipboardCopy | HumanStepKind::ClipboardPaste
                if !self.allow_clipboard || !self.allow_evaluate =>
            {
                forbidden("OS clipboard access (outside the workspace)")
            }
            HumanStepKind::Write | HumanStepKind::Delete | HumanStepKind::App
                if !self.allow_external_effects =>
            {
                forbidden("file mutation / external app actions")
            }
            HumanStepKind::Notify if !self.allow_external_effects => forbidden("external alerts"),
            HumanStepKind::Http if !self.allow_external_effects => forbidden("HTTP requests"),
            HumanStepKind::Ai if !(self.allow_generative_ai && allow_generative_ai) => {
                forbidden("Keres AI steps")
            }
            HumanStepKind::Script => {
                if !self.allow_script {
                    return forbidden("Rhai scripts");
                }
                if !self.allow_privileged_script {
                    let source = step
                        .script
                        .as_ref()
                        .map(|script| script.source.as_str())
                        .unwrap_or("");
                    if script_uses_privileged_primitives(source) {
                        return forbidden(
                            "privileged Rhai primitives (file/HTTP/browser/media/integration)",
                        );
                    }
                }
                Ok(())
            }
            _ => Ok(()),
        }
    }

    pub fn check_steps(
        &self,
        steps: &[HumanStep],
        allow_generative_ai: bool,
    ) -> Result<(), String> {
        if let Some(max) = self.max_steps {
            if steps.len() > max {
                return Err(format!(
                    "workflow authority allows at most {max} steps (got {})",
                    steps.len()
                ));
            }
        }
        for step in steps {
            self.check_step(step, allow_generative_ai)
                .map_err(|error| format!("step {}: {error}", step.seq))?;
        }
        Ok(())
    }
}

/// Conservative classifier for Rhai source: anything beyond pure data/text
/// transforms is privileged. Standard MCP connections may author pure
/// transform/parse scripts but not file, HTTP, browser, media, integration or
/// OS-adjacent primitives.
pub fn script_uses_privileged_primitives(source: &str) -> bool {
    const PRIVILEGED_MARKERS: &[&str] = &[
        "http_",
        "browser_",
        "send_to_composio",
        "write_file",
        "append_file",
        "read_file",
        "read_document",
        "read_spreadsheet",
        "read_json_file",
        "read_json",
        "list_downloads",
        "wait_for_download",
        "verify_download",
        "extract_zip",
        "state_get",
        "state_set",
        "state_delete",
        "state_list",
        "write_json",
        "write_markdown",
        "write_spreadsheet",
        "write_csv",
        "append_csv",
        "write_pdf",
        "update_cell",
        "set_cell",
        "append_row",
        "create_dir",
        "list_files",
        "list_dir",
        "delete_file",
        "delete_dir",
        "rename_file",
        "copy_file",
        "move_file",
        "path_exists",
        "file_size",
        "image_",
        "tts_generate",
        "render_timeline",
        "read_workspace_file",
        "page_source",
        "page_html",
        "current_time",
        "format_date",
    ];
    PRIVILEGED_MARKERS
        .iter()
        .any(|marker| source.contains(marker))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn step(kind: HumanStepKind) -> HumanStep {
        crate::workflows::model::step_map(1, kind)
    }

    #[test]
    fn mcp_authority_caps_standard_steps() {
        let authority = WorkflowAuthority::mcp(
            "conn-1",
            Some("Claude Code"),
            McpAccessPreset::BrowseAndInteract,
            Some("profile_1"),
            true,
        );
        assert!(authority
            .check_step(&step(HumanStepKind::Click), false)
            .is_ok());
        assert!(authority
            .check_step(&step(HumanStepKind::Upload), false)
            .is_err());
        assert!(authority
            .check_step(&step(HumanStepKind::Ai), true)
            .is_err());
        let mut script = step(HumanStepKind::Script);
        script.script = Some(crate::human::script::ScriptSpec {
            source: "let x = text_trim(raw); x".to_string(),
            version: 12,
            verified_output_hash: None,
            batch: None,
        });
        assert!(authority.check_step(&script, false).is_ok());
        script.script.as_mut().unwrap().source = "http_get(\"https://example.test\")".to_string();
        assert!(authority.check_step(&script, false).is_err());
    }

    #[test]
    fn fully_automate_mcp_authority_allows_everything_in_profile() {
        let authority = WorkflowAuthority::mcp(
            "conn-1",
            Some("Claude Code"),
            McpAccessPreset::FullyAutomate,
            Some("profile_1"),
            true,
        );
        assert!(authority
            .check_step(&step(HumanStepKind::Upload), true)
            .is_ok());
        assert!(authority.check_step(&step(HumanStepKind::Ai), true).is_ok());
        assert!(authority
            .check_step(&step(HumanStepKind::App), true)
            .is_ok());
        assert!(authority.allows_profile("profile_1"));
        assert!(!authority.allows_profile("profile_2"));
    }

    #[test]
    fn read_json_alias_is_classified_as_privileged() {
        assert!(script_uses_privileged_primitives(
            r#"read_json("data.json")"#
        ));
        assert!(!script_uses_privileged_primitives(
            r#"let value = text_trim(raw); value"#
        ));
    }
}
