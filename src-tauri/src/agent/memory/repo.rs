//! Agent memory persistence (Stage 21, ADR-021 D2).
//!
//! ```text
//! <data>/agents/<id>/memory/items.json     MemoryDocument (schema v1)
//! ```
//!
//! Conventions match the rest of the project: atomic writes, loud
//! corruption errors, strict schema-version rejection, per-agent mutex so
//! execution workers and IPC mutations serialize. Expiration is
//! deterministic: reads drop expired items and rewrite the file when any
//! were removed (lazy sweep), so a deleted/expired memory never lingers in
//! derived state.
//!
//! Ownership is structural: every path is derived from the agent id, and the
//! item's `agent_id` must match — there is no API through which one agent's
//! store can reach another's data.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use crate::agent::memory::model::{
    admit, rank_items, Admission, MemoryDocument, MemoryImportance, MemoryItem, MemoryKind,
    MemoryPolicy, MemorySource, MEMORY_MAX_ITEMS_CEILING, MEMORY_MAX_ITEMS_DEFAULT,
    MEMORY_SCHEMA_VERSION,
};
use crate::errors::KeresError;
use crate::storage::atomic_write;

fn validate_id(id: &str) -> Result<(), KeresError> {
    // Same traversal-proof charset as agent ids.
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

fn validate_memory_id(id: &str) -> Result<(), KeresError> {
    let valid = !id.is_empty()
        && id.len() <= 80
        && id.starts_with("mem_")
        && id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_');
    if valid {
        Ok(())
    } else {
        Err(KeresError::invalid_argument("memory id is not valid"))
    }
}

/// Per-agent persistent memory repository.
pub struct MemoryStore {
    agents_dir: PathBuf,
    /// One write lock per agent; created lazily. Execution workers and IPC
    /// threads both go through here, so mutation order is serialized.
    locks: Mutex<HashMap<String, Arc<Mutex<()>>>>,
}

impl MemoryStore {
    pub fn new(agents_dir: PathBuf) -> Self {
        Self {
            agents_dir,
            locks: Mutex::new(HashMap::new()),
        }
    }

    fn items_path(&self, agent_id: &str) -> Result<PathBuf, KeresError> {
        validate_id(agent_id)?;
        Ok(self
            .agents_dir
            .join(agent_id)
            .join("memory")
            .join("items.json"))
    }

    fn lock_for(&self, agent_id: &str) -> Arc<Mutex<()>> {
        self.locks
            .lock()
            .expect("memory lock registry")
            .entry(agent_id.to_string())
            .or_default()
            .clone()
    }

    /// Reads + validates the document without touching expiry state.
    fn read_document(&self, path: &Path) -> Result<MemoryDocument, KeresError> {
        let bytes = match std::fs::read(path) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Ok(MemoryDocument::default())
            }
            Err(error) => {
                return Err(KeresError::storage("unable to read agent memory")
                    .with_context(error.to_string()))
            }
        };
        let document: MemoryDocument = serde_json::from_slice(&bytes).map_err(|error| {
            KeresError::new(
                "AGENT_MEMORY_DATA_CORRUPTED",
                crate::errors::ErrorCategory::Agent,
                "agent memory could not be read",
            )
            .with_context(error.to_string())
        })?;
        if document.schema_version != MEMORY_SCHEMA_VERSION {
            return Err(KeresError::new(
                "AGENT_MEMORY_DATA_CORRUPTED",
                crate::errors::ErrorCategory::Agent,
                format!(
                    "memory schema version {} is not supported (expected {MEMORY_SCHEMA_VERSION})",
                    document.schema_version
                ),
            ));
        }
        Ok(document)
    }

    fn write_document(&self, path: &Path, document: &MemoryDocument) -> Result<(), KeresError> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|error| {
                KeresError::storage("unable to create agent memory directory")
                    .with_context(error.to_string())
            })?;
        }
        let bytes = serde_json::to_vec_pretty(document).map_err(|error| {
            KeresError::storage("unable to serialize agent memory").with_context(error.to_string())
        })?;
        atomic_write(path, &bytes)
    }

    /// Drops expired items, rewriting the file when anything was removed.
    /// Returns the live items plus how many expired during this call.
    fn expire_at(
        &self,
        path: &Path,
        mut document: MemoryDocument,
        now_ms: u64,
    ) -> Result<(Vec<MemoryItem>, usize), KeresError> {
        let before = document.items.len();
        document.items.retain(|item| !item.is_expired(now_ms));
        let expired = before - document.items.len();
        if expired > 0 {
            self.write_document(path, &document)?;
        }
        Ok((document.items, expired))
    }

    // --- reads --------------------------------------------------------------

    /// Live items for one agent, newest first. Expired items are removed as
    /// a side effect (deterministic lazy expiration).
    pub fn list_at(&self, agent_id: &str, now_ms: u64) -> Result<Vec<MemoryItem>, KeresError> {
        let agent_lock = self.lock_for(agent_id);
        let _guard = agent_lock.lock().expect("agent memory lock");
        let path = self.items_path(agent_id)?;
        let (items, _) = self.expire_at(&path, self.read_document(&path)?, now_ms)?;
        let mut items = items;
        items.sort_by_key(|item| std::cmp::Reverse(item.created_at_ms));
        Ok(items)
    }

    /// Wall-clock convenience wrapper used by production paths.
    pub fn list(&self, agent_id: &str) -> Result<Vec<MemoryItem>, KeresError> {
        self.list_at(agent_id, crate::runtime::model::now_millis())
    }

    /// Ranked retrieval against a free-text query. Bumps `last_accessed`
    /// on returned items (AGENT_MEMORY §3 "when was it last used"); the
    /// returned copies carry the bumped stamp.
    pub fn search_at(
        &self,
        agent_id: &str,
        query: &str,
        now_ms: u64,
    ) -> Result<Vec<MemoryItem>, KeresError> {
        let agent_lock = self.lock_for(agent_id);
        let _guard = agent_lock.lock().expect("agent memory lock");
        let path = self.items_path(agent_id)?;
        let (items, _) = self.expire_at(&path, self.read_document(&path)?, now_ms)?;
        let ranked_ids: Vec<String> = rank_items(&items, query, now_ms)
            .into_iter()
            .map(|item| item.id.clone())
            .collect();
        if ranked_ids.is_empty() {
            return Ok(Vec::new());
        }
        let mut updated = items;
        for item in updated.iter_mut() {
            if ranked_ids.contains(&item.id) {
                item.last_accessed_at_ms = now_ms;
            }
        }
        let by_id: std::collections::HashMap<String, MemoryItem> = updated
            .iter()
            .cloned()
            .map(|item| (item.id.clone(), item))
            .collect();
        self.write_document(
            &path,
            &MemoryDocument {
                schema_version: MEMORY_SCHEMA_VERSION,
                items: updated,
            },
        )?;
        // Return the bumped versions in ranked order.
        Ok(ranked_ids
            .iter()
            .filter_map(|id| by_id.get(id).cloned())
            .collect())
    }

    // --- writes ---------------------------------------------------------------

    /// Runs the admission gate and stores the outcome. Returns the stored
    /// item (new or reinforced version) plus whether it was newly created.
    #[allow(clippy::too_many_arguments)]
    pub fn save_at(
        &self,
        agent_id: &str,
        policy: &MemoryPolicy,
        content: &str,
        kind: Option<MemoryKind>,
        importance: Option<MemoryImportance>,
        source: MemorySource,
        confidence: crate::agent::memory::model::MemoryConfidence,
        saves_used: usize,
        max_items: usize,
        now_ms: u64,
    ) -> Result<(MemoryItem, bool), KeresError> {
        validate_id(agent_id)?;
        let agent_lock = self.lock_for(agent_id);
        let _guard = agent_lock.lock().expect("agent memory lock");
        let path = self.items_path(agent_id)?;
        let (existing, _) = self.expire_at(&path, self.read_document(&path)?, now_ms)?;
        match admit(
            policy, &existing, content, kind, importance, source, confidence, saves_used,
            max_items, now_ms,
        )? {
            Admission::Create(mut item) => {
                item.agent_id = agent_id.to_string();
                let mut document = MemoryDocument {
                    schema_version: MEMORY_SCHEMA_VERSION,
                    items: existing,
                };
                document.items.push(item.clone());
                self.write_document(&path, &document)?;
                Ok((item, true))
            }
            Admission::Update {
                id,
                kind,
                importance,
                expires_at_ms,
            } => {
                let mut document = MemoryDocument {
                    schema_version: MEMORY_SCHEMA_VERSION,
                    items: existing,
                };
                let item = document
                    .items
                    .iter_mut()
                    .find(|item| item.id == id)
                    .expect("duplicate resolved from this list");
                item.content = content.trim().to_string();
                item.kind = kind;
                item.importance = importance;
                item.expires_at_ms = expires_at_ms;
                item.updated_at_ms = now_ms;
                item.last_accessed_at_ms = now_ms;
                item.version += 1;
                let stored = item.clone();
                self.write_document(&path, &document)?;
                Ok((stored, false))
            }
        }
    }

    /// Stores an explicitly user-authored note (`source=user`, explicit
    /// confidence). Bypasses nothing else: policy must still be enabled.
    #[allow(clippy::too_many_arguments)]
    pub fn add_user_note_at(
        &self,
        agent_id: &str,
        policy: &MemoryPolicy,
        content: &str,
        kind: Option<MemoryKind>,
        importance: Option<MemoryImportance>,
        now_ms: u64,
    ) -> Result<MemoryItem, KeresError> {
        let max_items = max_items_for(policy);
        let (item, _) = self.save_at(
            agent_id,
            policy,
            content,
            kind,
            importance,
            MemorySource::User,
            crate::agent::memory::model::MemoryConfidence::Explicit,
            0,
            max_items,
            now_ms,
        )?;
        Ok(item)
    }

    /// Deletes one item; `false` when the id is unknown (already gone).
    pub fn delete_at(
        &self,
        agent_id: &str,
        memory_id: &str,
        now_ms: u64,
    ) -> Result<bool, KeresError> {
        validate_id(agent_id)?;
        validate_memory_id(memory_id)?;
        let agent_lock = self.lock_for(agent_id);
        let _guard = agent_lock.lock().expect("agent memory lock");
        let path = self.items_path(agent_id)?;
        let (items, _) = self.expire_at(&path, self.read_document(&path)?, now_ms)?;
        let before = items.len();
        let remaining: Vec<MemoryItem> = items
            .into_iter()
            .filter(|item| item.id != memory_id)
            .collect();
        if remaining.len() == before {
            return Ok(false);
        }
        self.write_document(
            &path,
            &MemoryDocument {
                schema_version: MEMORY_SCHEMA_VERSION,
                items: remaining,
            },
        )?;
        Ok(true)
    }

    /// Removes every item for one agent ("forget everything" / clear all).
    pub fn clear_at(&self, agent_id: &str, now_ms: u64) -> Result<usize, KeresError> {
        validate_id(agent_id)?;
        let agent_lock = self.lock_for(agent_id);
        let _guard = agent_lock.lock().expect("agent memory lock");
        let path = self.items_path(agent_id)?;
        let (items, _) = self.expire_at(&path, self.read_document(&path)?, now_ms)?;
        if !items.is_empty() {
            self.write_document(
                &path,
                &MemoryDocument {
                    schema_version: MEMORY_SCHEMA_VERSION,
                    items: Vec::new(),
                },
            )?;
        }
        Ok(items.len())
    }

    /// Best-effort startup housekeeping: triggers the deterministic lazy
    /// expiry pass across every known agent store. Returns how many stores
    /// were swept; failures are logged and skipped, never fatal.
    pub fn sweep_expired(&self, agent_ids: &[String]) -> usize {
        agent_ids
            .iter()
            .filter(|agent_id| {
                self.list_at(agent_id, crate::runtime::model::now_millis())
                    .is_ok()
            })
            .count()
    }
}

/// Effective per-agent capacity: the policy cannot exceed the hard ceiling.
fn max_items_for(_policy: &MemoryPolicy) -> usize {
    MEMORY_MAX_ITEMS_CEILING.min(MEMORY_MAX_ITEMS_DEFAULT)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent::memory::model::{
        MemoryConfidence, RetentionPreset, MEMORY_MAX_ITEMS_DEFAULT,
    };

    fn temp_store() -> (tempfile::TempDir, MemoryStore) {
        let dir = tempfile::tempdir().unwrap();
        let store = MemoryStore::new(dir.path().join("agents"));
        (dir, store)
    }

    fn enabled(retention: RetentionPreset) -> MemoryPolicy {
        MemoryPolicy {
            enabled: true,
            retention,
        }
    }

    const NOW: u64 = 1_000_000;

    #[test]
    fn list_defaults_to_empty_and_round_trips_items() {
        let (_dir, store) = temp_store();
        assert!(store.list_at("agent_a", NOW).unwrap().is_empty());
        store
            .add_user_note_at(
                "agent_a",
                &enabled(RetentionPreset::Permanent),
                "booking link is https://example.com/book",
                Some(MemoryKind::Preference),
                None,
                NOW,
            )
            .unwrap();
        let items = store.list_at("agent_a", NOW).unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].source, MemorySource::User);
        assert_eq!(items[0].confidence, MemoryConfidence::Explicit);
        assert!(items[0].expires_at_ms.is_none());
    }

    #[test]
    fn ownership_is_structural_between_agents() {
        let (_dir, store) = temp_store();
        store
            .add_user_note_at(
                "agent_a",
                &enabled(RetentionPreset::Permanent),
                "a secret fact about alpha",
                None,
                None,
                NOW,
            )
            .unwrap();
        // Agent B's store has its own directory and sees nothing of A's.
        assert!(store.search_at("agent_b", "alpha", NOW).unwrap().is_empty());
        let items = store.list_at("agent_b", NOW).unwrap();
        assert!(items.is_empty());
        // Deleting B-scoped ids cannot touch A's items.
        let a_item = store.list_at("agent_a", NOW).unwrap()[0].clone();
        assert!(!store
            .delete_at("agent_b", &a_item.id, NOW + 1)
            .unwrap_or(false));
        assert_eq!(store.list_at("agent_a", NOW + 1).unwrap().len(), 1);
    }

    #[test]
    fn ids_are_traversal_proof() {
        let (_dir, store) = temp_store();
        assert!(store.list_at("../escape", NOW).is_err());
        assert!(store.delete_at("agent_x", "../../etc", NOW).is_err());
        assert!(store.delete_at("agent_x", "not_mem_prefixed", NOW).is_err());
    }

    #[test]
    fn corrupted_document_is_loud_not_rewritten() {
        let (_dir, store) = temp_store();
        let path = store.items_path("agent_c").unwrap();
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, b"{not json").unwrap();
        let error = store.list_at("agent_c", NOW).unwrap_err();
        assert_eq!(error.code, "AGENT_MEMORY_DATA_CORRUPTED");
        // Left in place for diagnosis, never silently repaired.
        assert!(path.exists());
    }

    #[test]
    fn wrong_schema_version_is_rejected() {
        let (_dir, store) = temp_store();
        let path = store.items_path("agent_d").unwrap();
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, br#"{"schemaVersion": 99, "items": []}"#).unwrap();
        assert_eq!(
            store.list_at("agent_d", NOW).unwrap_err().code,
            "AGENT_MEMORY_DATA_CORRUPTED"
        );
    }

    #[test]
    fn retention_expiry_is_lazy_and_deterministic() {
        let (_dir, store) = temp_store();
        store
            .add_user_note_at(
                "agent_e",
                &enabled(RetentionPreset::Days30),
                "temporary note",
                None,
                None,
                NOW,
            )
            .unwrap();
        let expiry = store.list_at("agent_e", NOW).unwrap()[0]
            .expires_at_ms
            .unwrap();
        assert_eq!(expiry, NOW + 30 * 86_400_000);
        // Just before expiry: present. At/after: gone, file rewritten.
        assert_eq!(store.list_at("agent_e", expiry - 1).unwrap().len(), 1);
        assert!(store.list_at("agent_e", expiry).unwrap().is_empty());
    }

    #[test]
    fn duplicate_saves_reinforce_instead_of_accumulating() {
        let (_dir, store) = temp_store();
        let policy = enabled(RetentionPreset::Permanent);
        let first = store
            .save_at(
                "agent_f",
                &policy,
                "prefers concise replies",
                None,
                None,
                MemorySource::Agent,
                MemoryConfidence::Inferred,
                0,
                MEMORY_MAX_ITEMS_DEFAULT,
                NOW,
            )
            .unwrap();
        assert!(first.1, "first save creates");
        let second = store
            .save_at(
                "agent_f",
                &policy,
                "PREFERS CONCISE REPLIES",
                Some(MemoryKind::Preference),
                Some(MemoryImportance::High),
                MemorySource::Agent,
                MemoryConfidence::Inferred,
                1,
                MEMORY_MAX_ITEMS_DEFAULT,
                NOW + 10,
            )
            .unwrap();
        assert!(!second.1, "duplicate reinforces");
        assert_eq!(second.0.id, first.0.id);
        assert_eq!(second.0.version, 2);
        assert_eq!(second.0.importance, MemoryImportance::High);
        assert_eq!(store.list_at("agent_f", NOW).unwrap().len(), 1);
    }

    #[test]
    fn search_ranks_touches_last_accessed_only_for_matches() {
        let (_dir, store) = temp_store();
        let policy = enabled(RetentionPreset::Permanent);
        store
            .add_user_note_at(
                "agent_g",
                &policy,
                "quarterly pricing review happens in june",
                None,
                None,
                NOW,
            )
            .unwrap();
        store
            .add_user_note_at(
                "agent_g",
                &policy,
                "the office plants need watering",
                None,
                None,
                NOW,
            )
            .unwrap();
        let hits = store
            .search_at("agent_g", "pricing review schedule", NOW + 5)
            .unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].last_accessed_at_ms, NOW + 5);
        // The untouched item kept its original stamp.
        let items = store.list_at("agent_g", NOW + 6).unwrap();
        assert!(items.iter().any(|item| item.last_accessed_at_ms == NOW));
    }

    #[test]
    fn delete_and_clear_remove_exactly_their_scope() {
        let (_dir, store) = temp_store();
        let policy = enabled(RetentionPreset::Permanent);
        let one = store
            .add_user_note_at("agent_h", &policy, "fact one", None, None, NOW)
            .unwrap();
        store
            .add_user_note_at("agent_h", &policy, "fact two", None, None, NOW)
            .unwrap();
        assert!(store.delete_at("agent_h", &one.id, NOW + 1).unwrap());
        assert_eq!(store.list_at("agent_h", NOW + 1).unwrap().len(), 1);
        // Unknown ids report honestly instead of erroring.
        assert!(!store.delete_at("agent_h", &one.id, NOW + 2).unwrap());
        assert_eq!(store.clear_at("agent_h", NOW + 3).unwrap(), 1);
        assert!(store.list_at("agent_h", NOW + 3).unwrap().is_empty());
        assert_eq!(store.clear_at("agent_h", NOW + 4).unwrap(), 0);
    }

    #[test]
    fn disabled_policy_blocks_even_user_notes() {
        let (_dir, store) = temp_store();
        let error = store
            .add_user_note_at("agent_i", &MemoryPolicy::default(), "note", None, None, NOW)
            .unwrap_err();
        assert_eq!(error.code, "AGENT_MEMORY_DISABLED");
    }

    #[test]
    fn concurrent_writers_serialize_through_the_per_agent_lock() {
        let dir = tempfile::tempdir().unwrap();
        let store = std::sync::Arc::new(MemoryStore::new(dir.path().join("agents")));
        let policy = enabled(RetentionPreset::Permanent);
        let handles: Vec<_> = (0..8)
            .map(|index| {
                let store = std::sync::Arc::clone(&store);
                std::thread::spawn(move || {
                    store
                        .add_user_note_at(
                            "agent_j",
                            &policy,
                            &format!("distinct fact number {index} about topic {index}"),
                            None,
                            None,
                            NOW,
                        )
                        .unwrap();
                })
            })
            .collect();
        for handle in handles {
            handle.join().unwrap();
        }
        assert_eq!(store.list_at("agent_j", NOW).unwrap().len(), 8);
    }
}
