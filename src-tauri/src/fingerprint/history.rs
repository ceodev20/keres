//! In-memory environment change history (Stage 7).
//!
//! Identity changes are meaningful events (a regenerated environment looks
//! different to websites), so the manager keeps a short, bounded, per-process
//! history. It is intentionally not persisted: identity *history* is not part
//! of the stored profile and persisting it would only make offline forensics
//! easier.

use std::collections::VecDeque;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EnvironmentEventKind {
    Created,
    Regenerated,
    Updated,
    // Migration/restore are schema-level operations not yet emitted by the
    // manager; they exist so the history vocabulary is complete.
    #[allow(dead_code)]
    Migrated,
    #[allow(dead_code)]
    Restored,
}

impl EnvironmentEventKind {
    #[allow(dead_code)]
    pub fn as_str(&self) -> &'static str {
        match self {
            EnvironmentEventKind::Created => "created",
            EnvironmentEventKind::Regenerated => "regenerated",
            EnvironmentEventKind::Updated => "updated",
            EnvironmentEventKind::Migrated => "migrated",
            EnvironmentEventKind::Restored => "restored",
        }
    }
}

/// A single recorded environment change. Fields are written by `record` and
/// read through `for_profile` (exercised by tests); the read surface is the
/// reserved diagnostics API.
#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct HistoryEntry {
    pub profile_id: String,
    pub kind: EnvironmentEventKind,
    pub at_ms: u64,
    pub detail: Option<String>,
}

const MAX_HISTORY_ENTRIES: usize = 50;

#[derive(Debug, Default)]
pub struct EnvironmentHistory {
    entries: VecDeque<HistoryEntry>,
}

impl EnvironmentHistory {
    pub fn record(
        &mut self,
        profile_id: &str,
        kind: EnvironmentEventKind,
        at_ms: u64,
        detail: Option<String>,
    ) {
        if self.entries.len() >= MAX_HISTORY_ENTRIES {
            self.entries.pop_front();
        }
        self.entries.push_back(HistoryEntry {
            profile_id: profile_id.to_string(),
            kind,
            at_ms,
            detail,
        });
    }

    pub fn clear_profile(&mut self, profile_id: &str) {
        self.entries.retain(|entry| entry.profile_id != profile_id);
    }

    /// Read surface for diagnostics; exercised by tests until wired to IPC.
    #[allow(dead_code)]
    pub fn for_profile(&self, profile_id: &str) -> Vec<HistoryEntry> {
        self.entries
            .iter()
            .filter(|entry| entry.profile_id == profile_id)
            .cloned()
            .collect()
    }

    #[allow(dead_code)]
    pub fn len(&self) -> usize {
        self.entries.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn history() -> EnvironmentHistory {
        let mut history = EnvironmentHistory::default();
        history.record("profile_1", EnvironmentEventKind::Created, 100, None);
        history.record("profile_1", EnvironmentEventKind::Regenerated, 200, None);
        history.record("profile_2", EnvironmentEventKind::Created, 300, None);
        history
    }

    #[test]
    fn records_are_scoped_by_profile() {
        let history = history();
        assert_eq!(history.for_profile("profile_1").len(), 2);
        assert_eq!(history.for_profile("profile_2").len(), 1);
    }

    #[test]
    fn entries_are_ordered_oldest_first() {
        let history = history();
        let entries = history.for_profile("profile_1");
        assert_eq!(entries[0].kind, EnvironmentEventKind::Created);
        assert_eq!(entries[1].kind, EnvironmentEventKind::Regenerated);
    }

    #[test]
    fn clear_profile_removes_only_that_profile() {
        let mut history = history();
        history.clear_profile("profile_1");
        assert!(history.for_profile("profile_1").is_empty());
        assert_eq!(history.for_profile("profile_2").len(), 1);
    }

    #[test]
    fn history_is_bounded() {
        let mut history = EnvironmentHistory::default();
        for i in 0..(MAX_HISTORY_ENTRIES + 20) {
            history.record("profile_1", EnvironmentEventKind::Updated, i as u64, None);
        }
        assert!(history.len() <= MAX_HISTORY_ENTRIES);
    }
}
