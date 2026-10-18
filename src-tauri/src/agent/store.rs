//! Agent persistence (Stage 19).
//!
//! Layout (mirrors the profile repository conventions — atomic writes, loud
//! corruption errors, strict schema rejection):
//!
//! ```text
//! <data>/agents/
//! ├── providers.json                     non-secret provider settings
//! └── <agent_id>/
//!     ├── agent.json                     AgentDefinition (schema v1)
//!     └── executions/exec_<id>.json      finished ExecutionRecords
//!         executions/exec_<id>.trace.jsonl   sanitized Stage 20 traces
//! ```
//!
//! A corrupt or unknown-schema file is an error, never a silent rewrite:
//! agent definitions authorize browser access and must not be quietly
//! "repaired" behind the user's back.

use std::path::{Path, PathBuf};

use crate::agent::model::{
    AgentDefinition, ExecutionRecord, ProviderSettingsDocument, AGENT_SCHEMA_VERSION,
};
use crate::errors::KeresError;
use crate::storage::atomic_write;

/// Strips a UTF-8 BOM so files written by PowerShell/editors that prepend one
/// still parse. serde_json rejects a leading BOM with "expected value at
/// line 1 column 1", which otherwise bricks the whole agent list.
fn strip_bom(bytes: &[u8]) -> &[u8] {
    if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
        &bytes[3..]
    } else {
        bytes
    }
}

pub struct AgentStore {
    agents_dir: PathBuf,
}

fn agent_dir(agents_dir: &Path, id: &str) -> PathBuf {
    agents_dir.join(id)
}

fn validate_id(id: &str) -> Result<(), KeresError> {
    // Traversal-proof charset identical to profile ids.
    let valid = !id.is_empty()
        && id.len() <= 64
        && id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_');
    if valid {
        Ok(())
    } else {
        Err(KeresError::invalid_argument("agent id is not valid"))
    }
}

impl AgentStore {
    pub fn new(agents_dir: PathBuf) -> Self {
        Self { agents_dir }
    }

    /// The agents root (workspace/memory dirs derive per agent id).
    pub fn agents_dir(&self) -> &Path {
        &self.agents_dir
    }

    fn definition_path(&self, id: &str) -> Result<PathBuf, KeresError> {
        validate_id(id)?;
        Ok(agent_dir(&self.agents_dir, id).join("agent.json"))
    }

    pub fn create(&self, definition: AgentDefinition) -> Result<AgentDefinition, KeresError> {
        validate_id(&definition.id)?;
        definition.validate()?;
        std::fs::create_dir_all(agent_dir(&self.agents_dir, &definition.id)).map_err(|error| {
            KeresError::storage("unable to create agent directory").with_context(error.to_string())
        })?;
        self.save(definition)
    }

    pub fn save(&self, mut definition: AgentDefinition) -> Result<AgentDefinition, KeresError> {
        definition.validate()?;
        definition.schema_version = AGENT_SCHEMA_VERSION;
        let path = self.definition_path(&definition.id)?;
        let bytes = serde_json::to_vec_pretty(&definition).map_err(|error| {
            KeresError::storage("unable to serialize agent").with_context(error.to_string())
        })?;
        atomic_write(&path, &bytes)?;
        Ok(definition)
    }

    pub fn load(&self, id: &str) -> Result<AgentDefinition, KeresError> {
        let path = self.definition_path(id)?;
        let bytes = std::fs::read(&path).map_err(|error| {
            if error.kind() == std::io::ErrorKind::NotFound {
                KeresError::agent_not_found(id)
            } else {
                KeresError::storage("unable to read agent").with_context(error.to_string())
            }
        })?;
        let definition: AgentDefinition =
            serde_json::from_slice(strip_bom(&bytes)).map_err(|error| {
                KeresError::new(
                    "AGENT_INVALID",
                    crate::errors::ErrorCategory::Agent,
                    "agent data could not be read",
                )
                .with_context(error.to_string())
            })?;
        if definition.schema_version != AGENT_SCHEMA_VERSION {
            return Err(KeresError::agent_invalid(format!(
                "agent schema version {} is not supported (expected {AGENT_SCHEMA_VERSION})",
                definition.schema_version
            )));
        }
        Ok(definition)
    }

    /// Lists every stored agent, oldest first by creation time.
    pub fn list(&self) -> Result<Vec<AgentDefinition>, KeresError> {
        let mut agents = Vec::new();
        let entries = match std::fs::read_dir(&self.agents_dir) {
            Ok(entries) => entries,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(agents),
            Err(error) => {
                return Err(KeresError::storage("unable to read agents directory")
                    .with_context(error.to_string()))
            }
        };
        for entry in entries.flatten() {
            let path = entry.path().join("agent.json");
            if !path.is_file() {
                continue;
            }
            let bytes = match std::fs::read(&path) {
                Ok(bytes) => bytes,
                Err(error) => {
                    log::warn!("skipping unreadable agent {}: {error}", path.display());
                    continue;
                }
            };
            // One torn file must not hide every other agent (AGENTS.md §48);
            // the execution store already skips torn records the same way.
            match serde_json::from_slice::<AgentDefinition>(strip_bom(&bytes)) {
                Ok(definition) => agents.push(definition),
                Err(error) => log::warn!("skipping unreadable agent {}: {error}", path.display()),
            }
        }
        agents.sort_by_key(|agent| agent.created_at_ms);
        Ok(agents)
    }

    /// Deletes the agent's entire directory (definitions + execution records).
    /// Authorization is the caller's responsibility (enterprise `guarded`).
    pub fn delete(&self, id: &str) -> Result<(), KeresError> {
        let dir = agent_dir(&self.agents_dir, id);
        validate_id(id)?;
        if !dir.exists() {
            return Err(KeresError::agent_not_found(id));
        }
        std::fs::remove_dir_all(&dir).map_err(|error| {
            KeresError::storage("unable to delete agent").with_context(error.to_string())
        })
    }

    // --- execution records --------------------------------------------------

    fn executions_dir(&self, id: &str) -> Result<PathBuf, KeresError> {
        validate_id(id)?;
        Ok(agent_dir(&self.agents_dir, id).join("executions"))
    }

    pub fn save_execution(&self, record: &ExecutionRecord) -> Result<(), KeresError> {
        let dir = self.executions_dir(&record.agent_id)?;
        std::fs::create_dir_all(&dir).map_err(|error| {
            KeresError::storage("unable to create executions directory")
                .with_context(error.to_string())
        })?;
        let path = dir.join(format!("{}.json", record.execution_id));
        let bytes = serde_json::to_vec_pretty(record).map_err(|error| {
            KeresError::storage("unable to serialize execution").with_context(error.to_string())
        })?;
        atomic_write(&path, &bytes)
    }

    /// Newest-first finished executions for one agent.
    pub fn list_executions(&self, agent_id: &str) -> Result<Vec<ExecutionRecord>, KeresError> {
        let dir = self.executions_dir(agent_id)?;
        let mut records = Vec::new();
        let entries = match std::fs::read_dir(&dir) {
            Ok(entries) => entries,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(records),
            Err(error) => {
                return Err(KeresError::storage("unable to read executions directory")
                    .with_context(error.to_string()))
            }
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|ext| ext.to_str()) != Some("json") {
                continue;
            }
            match std::fs::read(&path)
                .map_err(|error| {
                    KeresError::storage("unable to read execution record")
                        .with_context(error.to_string())
                })
                .and_then(|bytes| {
                    serde_json::from_slice::<ExecutionRecord>(&bytes).map_err(|error| {
                        KeresError::storage("execution record is unreadable")
                            .with_context(error.to_string())
                    })
                }) {
                Ok(record) => records.push(record),
                // One torn record must not hide every other run's history.
                Err(error) => log::warn!("skipping unreadable execution record: {error}"),
            }
        }
        records.sort_by_key(|record| std::cmp::Reverse(record.started_at_ms));
        Ok(records)
    }

    /// Loads one specific finished execution record.
    pub fn load_execution(
        &self,
        agent_id: &str,
        execution_id: &str,
    ) -> Result<ExecutionRecord, KeresError> {
        validate_id(execution_id)?;
        let path = self
            .executions_dir(agent_id)?
            .join(format!("{execution_id}.json"));
        let bytes = std::fs::read(&path).map_err(|error| {
            if error.kind() == std::io::ErrorKind::NotFound {
                KeresError::execution_not_found(execution_id)
            } else {
                KeresError::storage("unable to read execution record")
                    .with_context(error.to_string())
            }
        })?;
        serde_json::from_slice(&bytes).map_err(|error| {
            KeresError::storage("execution record is unreadable").with_context(error.to_string())
        })
    }

    /// Deletes one finished execution (record + step trace). Unknown ids
    /// report honestly (`false`), never 404 — mirrors `memory_delete`.
    /// Callers must refuse to delete a still-running execution.
    pub fn delete_execution(&self, agent_id: &str, execution_id: &str) -> Result<bool, KeresError> {
        validate_id(execution_id)?;
        let dir = self.executions_dir(agent_id)?;
        let record = dir.join(format!("{execution_id}.json"));
        if !record.exists() {
            return Ok(false);
        }
        std::fs::remove_file(&record).map_err(|error| {
            KeresError::storage("unable to delete execution record").with_context(error.to_string())
        })?;
        let trace = dir.join(format!("{execution_id}.trace.jsonl"));
        if trace.exists() {
            std::fs::remove_file(&trace).map_err(|error| {
                KeresError::storage("unable to delete execution trace")
                    .with_context(error.to_string())
            })?;
        }
        Ok(true)
    }

    /// Deletes every finished execution (records + traces) for one agent.
    /// Returns the number of execution records removed. Compiled replay
    /// artifacts are owned by the recordings panel and are NOT touched.
    pub fn clear_executions(&self, agent_id: &str) -> Result<usize, KeresError> {
        let dir = self.executions_dir(agent_id)?;
        let entries = match std::fs::read_dir(&dir) {
            Ok(entries) => entries,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(0),
            Err(error) => {
                return Err(KeresError::storage("unable to read executions directory")
                    .with_context(error.to_string()))
            }
        };
        let mut removed = 0;
        for entry in entries.flatten() {
            let path = entry.path();
            let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
            // Trace sidecars (`<id>.trace.jsonl`) are removed with their
            // record; only `<id>.json` files count as executions.
            if !name.ends_with(".json") || name.ends_with(".trace.jsonl") {
                continue;
            }
            let stem = name.trim_end_matches(".json");
            let _ = std::fs::remove_file(dir.join(format!("{stem}.trace.jsonl")));
            match std::fs::remove_file(&path) {
                Ok(()) => removed += 1,
                Err(error) => log::warn!("skipping undeletable execution record {name}: {error}"),
            }
        }
        Ok(removed)
    }

    // --- execution traces (Stage 20, ADR-020 D4) -----------------------------

    /// Append handle target for the trace writer. The writer owns the file
    /// for the run's lifetime; reads go through [`Self::read_trace`].
    pub fn trace_path(&self, agent_id: &str, execution_id: &str) -> Result<PathBuf, KeresError> {
        validate_id(execution_id)?;
        Ok(self
            .executions_dir(agent_id)?
            .join(format!("{execution_id}.trace.jsonl")))
    }

    /// Parses a stored trace. Torn lines are skipped (and reported in the
    /// count via the log) so a crashed run's partial trace stays readable.
    pub fn read_trace(
        &self,
        agent_id: &str,
        execution_id: &str,
    ) -> Result<Vec<crate::agent::trace::TraceEvent>, KeresError> {
        let path = self.trace_path(agent_id, execution_id)?;
        let bytes = match std::fs::read(&path) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Err(KeresError::execution_not_found(execution_id))
            }
            Err(error) => {
                return Err(KeresError::storage("unable to read execution trace")
                    .with_context(error.to_string()))
            }
        };
        let body = String::from_utf8_lossy(&bytes);
        let (events, skipped) = crate::agent::trace::parse_trace_lines(&body);
        if skipped > 0 {
            log::warn!("execution trace {execution_id}: skipped {skipped} unreadable line(s)");
        }
        Ok(events)
    }

    /// Keeps only the newest `keep` trace files per agent (by modified time).
    /// Best-effort housekeeping; failures are logged, never fatal.
    pub fn prune_traces(&self, agent_id: &str, keep: usize) {
        let Ok(dir) = self.executions_dir(agent_id) else {
            return;
        };
        let mut traces: Vec<(std::time::SystemTime, PathBuf)> = match std::fs::read_dir(&dir) {
            Ok(entries) => entries
                .flatten()
                .filter(|entry| {
                    entry.path().extension().and_then(|ext| ext.to_str()) == Some("jsonl")
                })
                .filter_map(|entry| {
                    let modified = entry.metadata().and_then(|meta| meta.modified()).ok()?;
                    Some((modified, entry.path()))
                })
                .collect(),
            Err(_) => return,
        };
        if traces.len() <= keep {
            return;
        }
        traces.sort_by_key(|(modified, _)| *modified);
        let excess = traces.len() - keep;
        for (_, path) in traces.into_iter().take(excess) {
            if let Err(error) = std::fs::remove_file(&path) {
                log::warn!(
                    "unable to prune old agent trace {}: {error}",
                    path.display()
                );
            }
        }
    }

    // --- provider settings ----------------------------------------------------

    fn providers_path(&self) -> PathBuf {
        self.agents_dir.join("providers.json")
    }

    pub fn load_provider_settings(&self) -> Result<ProviderSettingsDocument, KeresError> {
        let path = self.providers_path();
        let bytes = match std::fs::read(&path) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Ok(ProviderSettingsDocument::default())
            }
            Err(error) => {
                return Err(KeresError::storage("unable to read provider settings")
                    .with_context(error.to_string()))
            }
        };
        let document: ProviderSettingsDocument = serde_json::from_slice(strip_bom(&bytes))
            .map_err(|error| {
                KeresError::storage("provider settings are unreadable")
                    .with_context(error.to_string())
            })?;
        if document.schema_version != AGENT_SCHEMA_VERSION {
            return Err(KeresError::agent_invalid(format!(
                "provider settings schema version {} is not supported",
                document.schema_version
            )));
        }
        Ok(document)
    }

    pub fn save_provider_settings(
        &self,
        settings: &ProviderSettingsDocument,
    ) -> Result<(), KeresError> {
        let bytes = serde_json::to_vec_pretty(settings).map_err(|error| {
            KeresError::storage("unable to serialize provider settings")
                .with_context(error.to_string())
        })?;
        atomic_write(&self.providers_path(), &bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent::model::{ExecutionStatus, ProviderKind, StepRecord, StepStatus};
    use crate::config::McpAccessPreset;

    fn temp_store() -> (tempfile::TempDir, AgentStore) {
        let dir = tempfile::tempdir().unwrap();
        let store = AgentStore::new(dir.path().join("agents"));
        (dir, store)
    }

    fn sample(id: &str) -> AgentDefinition {
        AgentDefinition {
            id: id.to_string(),
            name: "Watcher".to_string(),
            description: "watches a page".to_string(),
            profile_id: "profile_abc".to_string(),
            provider_id: ProviderKind::Anthropic,
            model: "claude-sonnet-4-5".to_string(),
            permission_preset: McpAccessPreset::ObserveOnly,
            limits: crate::agent::model::ExecutionLimits::default(),
            observation_level: crate::agent::model::ObservationLevel::Standard,
            memory_policy: crate::agent::memory::MemoryPolicy::default(),
            approval_policy: crate::agent::policy::ApprovalPolicy::default(),
            created_at_ms: 42,
            updated_at_ms: 42,
            schema_version: AGENT_SCHEMA_VERSION,
        }
    }

    #[test]
    fn create_save_load_round_trip() {
        let (_dir, store) = temp_store();
        let def = store.create(sample("agent_a")).unwrap();
        assert_eq!(def.schema_version, AGENT_SCHEMA_VERSION);
        let loaded = store.load("agent_a").unwrap();
        assert_eq!(loaded.name, "Watcher");
        assert_eq!(loaded.provider_id, ProviderKind::Anthropic);
    }

    #[test]
    fn load_missing_is_agent_not_found() {
        let (_dir, store) = temp_store();
        let error = store.load("agent_nope").unwrap_err();
        assert_eq!(error.code, "AGENT_NOT_FOUND");
    }

    #[test]
    fn ids_are_traversal_proof() {
        let (_dir, store) = temp_store();
        assert!(store.load("..\\evil").is_err());
        assert!(store.load("").is_err());
        assert!(store.delete("../escape").is_err());
    }

    #[test]
    fn corrupt_definition_is_loud_not_rewritten() {
        let (_dir, store) = temp_store();
        store.create(sample("agent_b")).unwrap();
        let path = store.definition_path("agent_b").unwrap();
        std::fs::write(&path, b"{not json").unwrap();
        let error = store.load("agent_b").unwrap_err();
        assert_eq!(error.code, "AGENT_INVALID");
        // The corrupt file is left in place for diagnosis.
        assert!(path.exists());
    }

    #[test]
    fn utf8_bom_prefixed_definitions_still_load() {
        // A PowerShell `Set-Content -Encoding UTF8` write prepends a UTF-8 BOM,
        // which serde_json rejects ("expected value at line 1 column 1") and
        // which previously bricked the whole agent list. Both `load` and `list`
        // must tolerate the BOM.
        let (_dir, store) = temp_store();
        store.create(sample("agent_bom")).unwrap();
        let path = store.definition_path("agent_bom").unwrap();
        let mut bytes = vec![0xEF, 0xBB, 0xBF];
        bytes.extend_from_slice(&std::fs::read(&path).unwrap());
        std::fs::write(&path, bytes).unwrap();
        let loaded = store.load("agent_bom").unwrap();
        assert_eq!(loaded.name, "Watcher");
        assert_eq!(store.list().unwrap().len(), 1);
    }

    #[test]
    fn list_skips_unreadable_agents_and_keeps_the_rest() {
        // One torn agent must not hide every other agent (AGENTS.md §48) —
        // mirror the execution store's torn-record tolerance.
        let (_dir, store) = temp_store();
        store.create(sample("agent_ok")).unwrap();
        let bad = store.agents_dir.join("agent_bad");
        std::fs::create_dir_all(&bad).unwrap();
        std::fs::write(bad.join("agent.json"), b"{torn").unwrap();
        let agents = store.list().unwrap();
        assert_eq!(agents.len(), 1);
        assert_eq!(agents[0].id, "agent_ok");
    }

    #[test]
    fn wrong_schema_version_is_rejected() {
        let (_dir, store) = temp_store();
        let mut def = sample("agent_c");
        def.schema_version = 99;
        let raw = serde_json::to_string(&def).unwrap();
        let dir = store.agents_dir.join("agent_c");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("agent.json"), raw).unwrap();
        let error = store.load("agent_c").unwrap_err();
        assert_eq!(error.code, "AGENT_INVALID");
    }

    #[test]
    fn delete_removes_definitions_and_executions() {
        let (_dir, store) = temp_store();
        store.create(sample("agent_d")).unwrap();
        let record = ExecutionRecord {
            execution_id: "exec_1".to_string(),
            agent_id: "agent_d".to_string(),
            agent_name: "Watcher".to_string(),
            goal: "check".to_string(),
            status: ExecutionStatus::Failed,
            started_at_ms: 1,
            finished_at_ms: 2,
            steps: vec![StepRecord {
                seq: 1,
                tool: "navigate".to_string(),
                status: StepStatus::Completed,
                error_code: None,
                duration_ms: 5,
            }],
            result_summary: None,
            run_log: Vec::new(),
            failure: Some(crate::agent::model::FailureInfo {
                category: crate::agent::model::FailureCategory::BrowserError,
                code: Some("NAVIGATION_FAILED".to_string()),
                message: "page did not load".to_string(),
            }),
            limit_hit: None,
            usage: crate::agent::model::ModelUsage::default(),
            model: String::new(),
            provider: String::new(),
            cost_micro_usd: None,
            cost_exact: true,
        };
        store.save_execution(&record).unwrap();
        assert_eq!(store.list_executions("agent_d").unwrap().len(), 1);
        store.delete("agent_d").unwrap();
        assert!(store.load("agent_d").is_err());
        assert!(store.list_executions("agent_d").unwrap().is_empty());
    }

    #[test]
    fn executions_list_newest_first_and_tolerate_torn_files() {
        let (_dir, store) = temp_store();
        for seq in 0..3u64 {
            let mut record =
                ExecutionRecord::running(&format!("exec_{seq}"), &sample("agent_e"), "goal");
            record.started_at_ms = 100 - seq;
            record.status = ExecutionStatus::Completed;
            record.finished_at_ms = record.started_at_ms + 5;
            store.save_execution(&record).unwrap();
        }
        let torn = store
            .executions_dir("agent_e")
            .unwrap()
            .join("exec_torn.json");
        std::fs::write(&torn, b"{oops").unwrap();
        let records = store.list_executions("agent_e").unwrap();
        assert_eq!(records.len(), 3);
        assert!(records[0].started_at_ms >= records[2].started_at_ms);
    }

    #[test]
    fn provider_settings_default_when_absent_and_round_trip() {
        let (_dir, store) = temp_store();
        assert_eq!(
            store.load_provider_settings().unwrap(),
            ProviderSettingsDocument::default()
        );
        let mut settings = ProviderSettingsDocument::default();
        settings.base_urls.insert(
            "openai_compatible".to_string(),
            "http://127.0.0.1:11434/v1".to_string(),
        );
        store.save_provider_settings(&settings).unwrap();
        assert_eq!(
            store.load_provider_settings().unwrap().base_urls["openai_compatible"],
            "http://127.0.0.1:11434/v1"
        );
    }

    #[test]
    fn running_record_helper_fills_identity_fields() {
        let def = sample("agent_f");
        let record = ExecutionRecord::running("exec_x", &def, "watch prices");
        assert_eq!(record.agent_id, "agent_f");
        assert_eq!(record.goal, "watch prices");
        assert!(record.steps.is_empty());
    }

    // --- Stage 20: single-execution lookup + traces --------------------------

    #[test]
    fn delete_execution_removes_record_and_trace_and_reports_missing() {
        let (_dir, store) = temp_store();
        for seq in 0..2u64 {
            let mut record =
                ExecutionRecord::running(&format!("exec_d{seq}"), &sample("agent_del"), "goal");
            record.status = ExecutionStatus::Completed;
            record.finished_at_ms = 9;
            store.save_execution(&record).unwrap();
            let trace = store
                .trace_path("agent_del", &format!("exec_d{seq}"))
                .unwrap();
            std::fs::create_dir_all(trace.parent().unwrap()).unwrap();
            std::fs::write(&trace, b"{}\n").unwrap();
        }
        assert!(store.delete_execution("agent_del", "exec_d0").unwrap());
        assert!(store.load_execution("agent_del", "exec_d0").is_err());
        assert!(!store.trace_path("agent_del", "exec_d0").unwrap().exists());
        // The sibling run is untouched.
        assert!(store.load_execution("agent_del", "exec_d1").is_ok());
        // Unknown ids report false, traversal is rejected.
        assert!(!store.delete_execution("agent_del", "exec_missing").unwrap());
        assert!(store.delete_execution("agent_del", "../escape").is_err());
        // Clearing removes the rest and counts records, not trace sidecars.
        assert_eq!(store.clear_executions("agent_del").unwrap(), 1);
        assert!(store.list_executions("agent_del").unwrap().is_empty());
        assert_eq!(store.clear_executions("agent_del").unwrap(), 0);
        assert_eq!(store.clear_executions("agent_never_created").unwrap(), 0);
    }

    #[test]
    fn load_execution_reads_one_specific_record() {
        let (_dir, store) = temp_store();
        let mut record = ExecutionRecord::running("exec_g1", &sample("agent_g"), "goal one");
        record.status = ExecutionStatus::Completed;
        record.finished_at_ms = 9;
        store.save_execution(&record).unwrap();
        let loaded = store.load_execution("agent_g", "exec_g1").unwrap();
        assert_eq!(loaded.execution_id, "exec_g1");
        assert_eq!(loaded.status, ExecutionStatus::Completed);
        // Missing ids are structured errors, never panics.
        assert_eq!(
            store
                .load_execution("agent_g", "exec_missing")
                .unwrap_err()
                .code,
            "EXECUTION_NOT_FOUND"
        );
        // Traversal-proof charset applies to execution ids too.
        assert!(store.load_execution("agent_g", "../escape").is_err());
    }

    #[test]
    fn traces_round_trip_and_tolerate_torn_lines() {
        use crate::agent::trace::TraceEvent;
        let (_dir, store) = temp_store();
        let path = store.trace_path("agent_h", "exec_h1").unwrap();
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let mut writer = crate::agent::trace::TraceWriter::create(path.clone()).unwrap();
        writer.append(&mut TraceEvent::new(0, "started").with_phase("initializing"));
        writer.append(
            &mut TraceEvent::new(0, "tool_completed")
                .with_tool("navigate")
                .with_duration(120),
        );
        let events = store.read_trace("agent_h", "exec_h1").unwrap();
        assert_eq!(events.len(), 2);
        assert_eq!(events[0].kind, "started");
        assert_eq!(events[1].seq, 1);
        // A torn trailing line is skipped, not fatal.
        {
            let mut file = std::fs::OpenOptions::new()
                .append(true)
                .open(&path)
                .unwrap();
            use std::io::Write;
            let _ = file.write_all(b"{torn\n");
        }
        assert_eq!(store.read_trace("agent_h", "exec_h1").unwrap().len(), 2);
        assert_eq!(
            store.read_trace("agent_h", "exec_none").unwrap_err().code,
            "EXECUTION_NOT_FOUND"
        );
    }

    #[test]
    fn trace_prune_keeps_only_the_newest_files() {
        let (_dir, store) = temp_store();
        for index in 0..4u32 {
            let path = store
                .trace_path("agent_i", &format!("exec_i{index}"))
                .unwrap();
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, b"{}\n").unwrap();
            // Deterministic distinct mtimes: backdate older files by
            // rewriting their timestamps through file times is platform-specific,
            // so instead rely on creation sequence + coarse-timestamp stability:
            // prune keeps *some* 2 and removes exactly 2 either way.
        }
        store.prune_traces("agent_i", 2);
        let dir = store.executions_dir("agent_i").unwrap();
        let remaining = std::fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .filter(|entry| entry.path().extension().and_then(|e| e.to_str()) == Some("jsonl"))
            .count();
        assert_eq!(remaining, 2);
    }
}
