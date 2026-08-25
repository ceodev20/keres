//! Enterprise persistence (Stage 18).
//!
//! Layout under the Keres data directory:
//!
//! ```text
//! enterprise/
//! ├── org.json         organizations, users, teams, memberships, workspaces
//! ├── resources.json   centralized ownership registry
//! ├── policies.json    organization/workspace policy documents
//! └── audit/           append-only JSONL audit events (audit.rs)
//! ```
//!
//! Documents are written atomically (temp + rename, shared `storage`
//! helper) and are never silently rewritten when corrupt or from an unknown
//! schema — user-visible data loss is worse than a loud error.

use std::path::{Path, PathBuf};

use serde::{de::DeserializeOwned, Serialize};

use crate::enterprise::model::{
    migrate_registry, migrate_state, EnterpriseState, ResourceRegistry,
};
use crate::enterprise::policy::{PolicyDocument, POLICY_SCHEMA_VERSION};
use crate::errors::KeresError;
use crate::storage::atomic_write;

const ORG_FILE: &str = "org.json";
const RESOURCES_FILE: &str = "resources.json";
const POLICIES_FILE: &str = "policies.json";

pub const AUDIT_DIR_NAME: &str = "audit";

/// Loads or creates the enterprise documents under `<data_dir>/enterprise`.
pub struct EnterpriseStore {
    dir: PathBuf,
}

impl EnterpriseStore {
    pub fn new(data_dir: &Path) -> Self {
        Self {
            dir: data_dir.join("enterprise"),
        }
    }

    #[allow(dead_code)]
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// Reads a JSON document; `Ok(None)` when it does not exist yet (fresh
    /// install). Corrupt content is an error, never a silent reset.
    fn read_json<T: DeserializeOwned>(&self, file: &str) -> Result<Option<T>, KeresError> {
        let path = self.dir.join(file);
        match std::fs::read_to_string(&path) {
            Ok(contents) => serde_json::from_str(&contents).map(Some).map_err(|error| {
                KeresError::enterprise_data_corrupted(format!("{file} is not valid"))
                    .with_context(error.to_string())
            }),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(KeresError::io(format!("unable to read {file}"), error)),
        }
    }

    fn write_json<T: Serialize>(&self, file: &str, value: &T) -> Result<(), KeresError> {
        let json = serde_json::to_string_pretty(value).map_err(|error| {
            KeresError::internal(format!("failed to serialize {file}: {error}"))
        })?;
        atomic_write(&self.dir.join(file), json.as_bytes())
    }

    pub fn load_state(&self) -> Result<EnterpriseState, KeresError> {
        let state = match self.read_json::<EnterpriseState>(ORG_FILE)? {
            Some(state) => migrate_state(state)?,
            None => EnterpriseState::default(),
        };
        Ok(state)
    }

    pub fn save_state(&self, state: &EnterpriseState) -> Result<(), KeresError> {
        self.write_json(ORG_FILE, state)
    }

    pub fn load_registry(&self) -> Result<ResourceRegistry, KeresError> {
        let registry = match self.read_json::<ResourceRegistry>(RESOURCES_FILE)? {
            Some(registry) => migrate_registry(registry)?,
            None => ResourceRegistry::default(),
        };
        Ok(registry)
    }

    pub fn save_registry(&self, registry: &ResourceRegistry) -> Result<(), KeresError> {
        self.write_json(RESOURCES_FILE, registry)
    }

    /// A missing or schema-less policy document defaults to v1. Any *other*
    /// version is rejected.
    pub fn load_policies(&self) -> Result<PolicyDocument, KeresError> {
        let mut document = self
            .read_json::<PolicyDocument>(POLICIES_FILE)?
            .unwrap_or_default();
        // A hand-written file without `schemaVersion` deserializes to v1 via
        // the container-level serde default; anything else must be explicit.
        if document.schema_version == 0 {
            document.schema_version = POLICY_SCHEMA_VERSION;
        }
        if document.schema_version != POLICY_SCHEMA_VERSION {
            return Err(KeresError::enterprise_data_corrupted(format!(
                "policy schema version {} is not supported (expected {POLICY_SCHEMA_VERSION})",
                document.schema_version
            )));
        }
        Ok(document)
    }

    pub fn save_policies(&self, policies: &PolicyDocument) -> Result<(), KeresError> {
        self.write_json(POLICIES_FILE, policies)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::enterprise::model::{
        OwnershipEntry, ResourceKind, Visibility, ENTERPRISE_SCHEMA_VERSION, LOCAL_USER_ID,
        PERSONAL_ORG_ID, PERSONAL_WORKSPACE_ID,
    };

    fn temp_store() -> (tempfile::TempDir, EnterpriseStore) {
        let dir = tempfile::tempdir().unwrap();
        let store = EnterpriseStore::new(dir.path());
        (dir, store)
    }

    fn entry(id: &str) -> OwnershipEntry {
        OwnershipEntry {
            resource_type: ResourceKind::Profile,
            resource_id: id.to_string(),
            organization_id: PERSONAL_ORG_ID.to_string(),
            workspace_id: PERSONAL_WORKSPACE_ID.to_string(),
            owner_id: LOCAL_USER_ID.to_string(),
            visibility: Visibility::Private,
            created_at_ms: 1,
        }
    }

    #[test]
    fn missing_documents_load_as_fresh_defaults() {
        let (_dir, store) = temp_store();
        let state = store.load_state().unwrap();
        assert!(state.organizations.is_empty());
        assert!(store.load_registry().unwrap().resources.is_empty());
        assert_eq!(
            store.load_policies().unwrap().schema_version,
            POLICY_SCHEMA_VERSION
        );
    }

    #[test]
    fn save_and_load_round_trips_all_documents() {
        let (_dir, store) = temp_store();
        let mut state = EnterpriseState::default();
        state.ensure_personal_bootstrap(7);
        store.save_state(&state).unwrap();

        let mut registry = ResourceRegistry::default();
        registry.upsert(entry("profile_1"));
        store.save_registry(&registry).unwrap();

        let mut policies = PolicyDocument::current();
        policies.organizations.insert(
            PERSONAL_ORG_ID.to_string(),
            crate::enterprise::policy::ScopePolicy {
                max_concurrent_runtimes: Some(2),
                ..Default::default()
            },
        );
        store.save_policies(&policies).unwrap();

        assert_eq!(store.load_state().unwrap(), state);
        assert_eq!(store.load_registry().unwrap(), registry);
        assert_eq!(store.load_policies().unwrap(), policies);
    }

    #[test]
    fn corrupt_state_is_an_error_not_a_reset() {
        let (_dir, store) = temp_store();
        std::fs::create_dir_all(store.dir()).unwrap();
        std::fs::write(store.dir().join(ORG_FILE), "{ not json").unwrap();
        let error = store.load_state().unwrap_err();
        assert_eq!(error.code, "ENTERPRISE_DATA_CORRUPTED");
    }

    #[test]
    fn unsupported_schema_versions_are_rejected() {
        let (_dir, store) = temp_store();
        let mut state = EnterpriseState::default();
        state.ensure_personal_bootstrap(1);
        state.schema_version = ENTERPRISE_SCHEMA_VERSION + 1;
        store.save_state(&state).unwrap();
        assert_eq!(
            store.load_state().unwrap_err().code,
            "ENTERPRISE_DATA_CORRUPTED"
        );

        let registry = ResourceRegistry {
            schema_version: 99,
            ..ResourceRegistry::default()
        };
        store.save_registry(&registry).unwrap();
        assert_eq!(
            store.load_registry().unwrap_err().code,
            "ENTERPRISE_DATA_CORRUPTED"
        );
    }

    #[test]
    fn policy_document_without_schema_version_defaults_to_v1() {
        let (_dir, store) = temp_store();
        std::fs::create_dir_all(store.dir()).unwrap();
        std::fs::write(
            store.dir().join(POLICIES_FILE),
            r#"{ "organizations": {}, "workspaces": {} }"#,
        )
        .unwrap();
        assert_eq!(
            store.load_policies().unwrap().schema_version,
            POLICY_SCHEMA_VERSION
        );
    }
}
