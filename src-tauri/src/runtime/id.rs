use std::sync::atomic::{AtomicU64, Ordering};

static RUNTIME_COUNTER: AtomicU64 = AtomicU64::new(0);
#[allow(dead_code)]
static SESSION_COUNTER: AtomicU64 = AtomicU64::new(0);
static PAGE_COUNTER: AtomicU64 = AtomicU64::new(0);
static PROFILE_COUNTER: AtomicU64 = AtomicU64::new(0);
static ENVIRONMENT_COUNTER: AtomicU64 = AtomicU64::new(0);
static CREDENTIAL_COUNTER: AtomicU64 = AtomicU64::new(0);
#[allow(dead_code)]
static ACTION_COUNTER: AtomicU64 = AtomicU64::new(0);
static AGENT_COUNTER: AtomicU64 = AtomicU64::new(0);
static EXECUTION_COUNTER: AtomicU64 = AtomicU64::new(0);
static MEMORY_COUNTER: AtomicU64 = AtomicU64::new(0);
static TASK_COUNTER: AtomicU64 = AtomicU64::new(0);
static ATTEMPT_COUNTER: AtomicU64 = AtomicU64::new(0);
static RECORDING_COUNTER: AtomicU64 = AtomicU64::new(0);
static HUMAN_RECORDING_COUNTER: AtomicU64 = AtomicU64::new(0);
static WORKFLOW_COUNTER: AtomicU64 = AtomicU64::new(0);
static DELIVERY_COUNTER: AtomicU64 = AtomicU64::new(0);

fn timestamp_millis() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::SystemTime::UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or(0)
}

/// Generates a unique runtime id. Independent of OS process ids and stable for
/// the runtime lifetime.
pub fn next_runtime_id() -> String {
    let counter = RUNTIME_COUNTER.fetch_add(1, Ordering::Relaxed);
    format!("runtime_{}_{counter}", timestamp_millis())
}

/// Generates a unique session id (Stage 2 foundation; sessions grow in Stage 9).
#[allow(dead_code)]
pub fn next_session_id() -> String {
    let counter = SESSION_COUNTER.fetch_add(1, Ordering::Relaxed);
    format!("session_{}_{counter}", timestamp_millis())
}

/// Generates a unique, session-scoped page id (Stage 9). Independent of native
/// protocol identifiers (CDP target ids / BiDi context ids).
pub fn next_page_id() -> String {
    let counter = PAGE_COUNTER.fetch_add(1, Ordering::Relaxed);
    format!("page_{}_{counter}", timestamp_millis())
}

/// Generates a unique, filesystem-safe profile id. Stable for the profile
/// lifetime and independent of OS state (Stage 3).
pub fn next_profile_id() -> String {
    let counter = PROFILE_COUNTER.fetch_add(1, Ordering::Relaxed);
    format!("profile_{}_{counter}", timestamp_millis())
}

/// Generates a unique, filesystem-safe browser environment id. Stable for the
/// environment lifetime (Stage 7).
pub fn next_environment_id() -> String {
    let counter = ENVIRONMENT_COUNTER.fetch_add(1, Ordering::Relaxed);
    format!("environment_{}_{counter}", timestamp_millis())
}

/// Generates a unique id for a proxy credential stored in the OS keyring
/// (Stage 8). Stable for the credential lifetime; profiles reference it.
pub fn next_credential_id() -> String {
    let counter = CREDENTIAL_COUNTER.fetch_add(1, Ordering::Relaxed);
    format!("credential_{}_{counter}", timestamp_millis())
}

/// Generates a unique automation action id (Stage 10). Independent of session
/// and page ids so actions can be correlated across logs and cancellation.
pub fn next_action_id() -> String {
    let counter = ACTION_COUNTER.fetch_add(1, Ordering::Relaxed);
    format!("action_{}_{counter}", timestamp_millis())
}

/// Generates a unique, filesystem-safe agent id (Stage 19). Stable for the
/// agent lifetime and independent of OS state.
pub fn next_agent_id() -> String {
    let counter = AGENT_COUNTER.fetch_add(1, Ordering::Relaxed);
    format!("agent_{}_{counter}", timestamp_millis())
}

/// Generates a unique execution id (Stage 19). One execution is one bounded
/// attempt to perform a goal; ids are independent of agent ids.
pub fn next_execution_id() -> String {
    let counter = EXECUTION_COUNTER.fetch_add(1, Ordering::Relaxed);
    format!("exec_{}_{counter}", timestamp_millis())
}

/// Generates a unique memory item id (Stage 21). Scoped to one agent's store;
/// ids are independent of agent ids.
pub fn next_memory_id() -> String {
    let counter = MEMORY_COUNTER.fetch_add(1, Ordering::Relaxed);
    format!("mem_{}_{counter}", timestamp_millis())
}

/// Generates a unique, filesystem-safe task id (Stage 23). Stable for the
/// task lifetime across retries, restarts, and future execution migration.
pub fn next_task_id() -> String {
    let counter = TASK_COUNTER.fetch_add(1, Ordering::Relaxed);
    format!("task_{}_{counter}", timestamp_millis())
}

/// Generates a unique attempt id (Stage 23). One attempt is one execution
/// attempt of a task; ids are independent of task and agent-execution ids.
pub fn next_attempt_id() -> String {
    let counter = ATTEMPT_COUNTER.fetch_add(1, Ordering::Relaxed);
    format!("att_{}_{counter}", timestamp_millis())
}

/// Generates a unique task-recording id (recording/playback stage). One
/// recording is one captured agent execution that can be replayed LLM-free.
pub fn next_recording_id() -> String {
    let counter = RECORDING_COUNTER.fetch_add(1, Ordering::Relaxed);
    format!("rec_{}_{counter}", timestamp_millis())
}

/// Generates a unique human-recording id (human interactive recorder).
#[allow(dead_code)]
pub fn next_human_recording_id() -> String {
    let counter = HUMAN_RECORDING_COUNTER.fetch_add(1, Ordering::Relaxed);
    format!("hrec_{}_{counter}", timestamp_millis())
}

/// Generates a unique canonical workflow id (ADR-074). Migrated workflows
/// keep their legacy recording id; new workflows use this prefix.
pub fn next_workflow_id() -> String {
    let counter = WORKFLOW_COUNTER.fetch_add(1, Ordering::Relaxed);
    format!("wf_{}_{counter}", timestamp_millis())
}

/// Generates a unique delivery id (Stage 25). One delivery is one channel's
/// handoff for one attempt; ids are independent of task/attempt ids, and the
/// idempotency key (`attempt:channel`) — not this id — guards duplicates.
pub fn next_delivery_id() -> String {
    let counter = DELIVERY_COUNTER.fetch_add(1, Ordering::Relaxed);
    format!("del_{}_{counter}", timestamp_millis())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn runtime_ids_are_unique() {
        let a = next_runtime_id();
        let b = next_runtime_id();
        assert_ne!(a, b);
    }

    #[test]
    fn runtime_ids_have_expected_prefix() {
        assert!(next_runtime_id().starts_with("runtime_"));
    }

    #[test]
    fn session_ids_have_expected_prefix() {
        assert!(next_session_id().starts_with("session_"));
    }

    #[test]
    fn profile_ids_are_unique() {
        let a = next_profile_id();
        let b = next_profile_id();
        assert_ne!(a, b);
    }

    #[test]
    fn profile_ids_have_expected_prefix() {
        let id = next_profile_id();
        assert!(id.starts_with("profile_"));
        assert!(id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_'));
    }

    #[test]
    fn environment_ids_are_unique() {
        let a = next_environment_id();
        let b = next_environment_id();
        assert_ne!(a, b);
    }

    #[test]
    fn environment_ids_have_expected_prefix() {
        let id = next_environment_id();
        assert!(id.starts_with("environment_"));
        assert!(id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_'));
    }

    #[test]
    fn credential_ids_are_unique() {
        let a = next_credential_id();
        let b = next_credential_id();
        assert_ne!(a, b);
    }

    #[test]
    fn credential_ids_have_expected_prefix() {
        let id = next_credential_id();
        assert!(id.starts_with("credential_"));
        assert!(id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_'));
    }

    #[test]
    fn action_ids_are_unique_and_prefixed() {
        let a = next_action_id();
        let b = next_action_id();
        assert_ne!(a, b);
        assert!(a.starts_with("action_"));
        assert!(b.starts_with("action_"));
    }

    #[test]
    fn recording_ids_are_unique_and_prefixed() {
        let a = next_recording_id();
        let b = next_recording_id();
        assert_ne!(a, b);
        assert!(a.starts_with("rec_"));
    }
}
