//! App-level workspace catalog and legacy layout migration.
//!
//! Workspace data is physically nested under `app_data/workspaces/<id>`.
//! The catalog, auth, runtimes, and endpoint files stay at the app root so
//! switching a workspace never loses the account or the installed engines.

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::errors::KeresError;

pub const DEFAULT_WORKSPACE_ID: &str = "ws_default";
pub const WORKSPACE_LAYOUT_VERSION: u32 = 1;
const CATALOG_FILE: &str = "workspaces.json";
const LAYOUT_MARKER: &str = ".layout-v1";

const LEGACY_WORKSPACE_ENTRIES: &[&str] = &[
    "profiles",
    "agents",
    "tasks",
    "recordings",
    "human_recordings",
    "workflows",
    "ai_files",
    "config",
    "enterprise",
    "backups",
    "extracts",
    "backup_ledger.json",
];

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceCatalogEntry {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub created_at_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceCatalog {
    pub schema_version: u32,
    pub active_workspace_id: String,
    #[serde(default)]
    pub workspaces: Vec<WorkspaceCatalogEntry>,
}

impl Default for WorkspaceCatalog {
    fn default() -> Self {
        Self {
            schema_version: WORKSPACE_LAYOUT_VERSION,
            active_workspace_id: DEFAULT_WORKSPACE_ID.to_string(),
            workspaces: vec![WorkspaceCatalogEntry {
                id: DEFAULT_WORKSPACE_ID.to_string(),
                name: "Default".to_string(),
                created_at_ms: 0,
            }],
        }
    }
}

pub fn catalog_path(app_data_dir: &Path) -> PathBuf {
    app_data_dir.join(CATALOG_FILE)
}

pub fn workspaces_dir(app_data_dir: &Path) -> PathBuf {
    app_data_dir.join("workspaces")
}

pub fn is_valid_workspace_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 128
        && !id.contains("..")
        && id
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || ch == '_' || ch == '-')
}

pub fn load_catalog(app_data_dir: &Path) -> WorkspaceCatalog {
    let path = catalog_path(app_data_dir);
    let Ok(bytes) = fs::read(&path) else {
        return WorkspaceCatalog::default();
    };
    let mut catalog = serde_json::from_slice::<WorkspaceCatalog>(&bytes).unwrap_or_default();
    if !is_valid_workspace_id(&catalog.active_workspace_id) {
        catalog.active_workspace_id = DEFAULT_WORKSPACE_ID.to_string();
    }
    if catalog.workspaces.is_empty() {
        catalog.workspaces.push(WorkspaceCatalogEntry {
            id: DEFAULT_WORKSPACE_ID.to_string(),
            name: "Default".to_string(),
            created_at_ms: 0,
        });
    }
    if !catalog
        .workspaces
        .iter()
        .any(|workspace| workspace.id == catalog.active_workspace_id)
    {
        catalog.workspaces.push(WorkspaceCatalogEntry {
            id: catalog.active_workspace_id.clone(),
            name: catalog.active_workspace_id.clone(),
            created_at_ms: 0,
        });
    }
    catalog
}

pub fn save_catalog(app_data_dir: &Path, catalog: &WorkspaceCatalog) -> Result<(), KeresError> {
    let bytes = serde_json::to_vec_pretty(catalog)
        .map_err(|error| KeresError::storage(error.to_string()))?;
    super::atomic_write(&catalog_path(app_data_dir), &bytes)
}

pub fn active_workspace_id(app_data_dir: &Path) -> String {
    let requested = std::env::var("KERES_WORKSPACE_ID")
        .ok()
        .filter(|id| is_valid_workspace_id(id));
    requested.unwrap_or_else(|| load_catalog(app_data_dir).active_workspace_id)
}

/// On the first explicit switch away from the legacy Default workspace, carry
/// the pre-isolation data into the newly selected workspace if that workspace
/// is still empty. Later workspace switches never move data implicitly.
pub fn claim_legacy_default(app_data_dir: &Path, target: &str) -> Result<bool, KeresError> {
    if target == DEFAULT_WORKSPACE_ID || !is_valid_workspace_id(target) {
        return Ok(false);
    }
    let root = workspaces_dir(app_data_dir);
    let marker = root.join(".legacy-default-claimed");
    if marker.exists() {
        return Ok(false);
    }
    let source = root.join(DEFAULT_WORKSPACE_ID);
    let destination = root.join(target);
    if !source.exists() {
        return Ok(false);
    }
    if destination.exists() {
        let non_empty = fs::read_dir(&destination)
            .map(|mut entries| entries.next().is_some())
            .unwrap_or(false);
        if non_empty {
            return Ok(false);
        }
    }
    fs::create_dir_all(&destination).map_err(|error| {
        KeresError::io("unable to create workspace directory", error)
            .with_context(destination.display().to_string())
    })?;
    let mut moved = 0usize;
    for entry in fs::read_dir(&source)
        .map_err(|error| KeresError::io("unable to read legacy workspace", error))?
    {
        let entry =
            entry.map_err(|error| KeresError::io("unable to read workspace entry", error))?;
        let name = entry.file_name();
        if name.to_string_lossy() == LAYOUT_MARKER {
            continue;
        }
        let target_path = destination.join(&name);
        if target_path.exists() {
            continue;
        }
        move_path(&entry.path(), &target_path)?;
        moved += 1;
    }
    super::atomic_write(&marker, br#"{"schemaVersion":1}"#)?;
    log::info!("legacy default workspace claimed entries={moved} workspace={target}");
    Ok(true)
}

pub fn set_active_workspace(app_data_dir: &Path, workspace_id: &str) -> Result<(), KeresError> {
    if !is_valid_workspace_id(workspace_id) {
        return Err(KeresError::configuration("invalid workspace id"));
    }
    let mut catalog = load_catalog(app_data_dir);
    catalog.active_workspace_id = workspace_id.to_string();
    if !catalog
        .workspaces
        .iter()
        .any(|workspace| workspace.id == workspace_id)
    {
        catalog.workspaces.push(WorkspaceCatalogEntry {
            id: workspace_id.to_string(),
            name: workspace_id.to_string(),
            created_at_ms: now_ms(),
        });
    }
    save_catalog(app_data_dir, &catalog)
}

/// Move legacy top-level workspace data into the active workspace once.
/// Global state (auth, runtimes, cache, logs, MCP/gateway endpoints) stays put.
pub fn migrate_legacy_layout(app_data_dir: &Path, active: &str) -> Result<bool, KeresError> {
    if !is_valid_workspace_id(active) {
        return Err(KeresError::configuration("invalid workspace id"));
    }
    let root = workspaces_dir(app_data_dir);
    let marker = root.join(LAYOUT_MARKER);
    let workspace = root.join(active);
    fs::create_dir_all(&workspace).map_err(|error| {
        KeresError::io("unable to create workspace directory", error)
            .with_context(workspace.display().to_string())
    })?;
    if marker.exists() {
        let mut catalog = load_catalog(app_data_dir);
        if !catalog.workspaces.iter().any(|entry| entry.id == active) {
            catalog.workspaces.push(WorkspaceCatalogEntry {
                id: active.to_string(),
                name: active.to_string(),
                created_at_ms: now_ms(),
            });
            save_catalog(app_data_dir, &catalog)?;
        }
        return Ok(false);
    }

    let mut moved = 0usize;
    for name in LEGACY_WORKSPACE_ENTRIES {
        let source = app_data_dir.join(name);
        if !source.exists() {
            continue;
        }
        let destination = workspace.join(name);
        if destination.exists() {
            // Never overwrite data. Leave the legacy copy in place; a later
            // manual import can recover it without risking the live workspace.
            log::warn!("workspace migration skipped conflicting entry {name}");
            continue;
        }
        move_path(&source, &destination)?;
        moved += 1;
    }

    let mut catalog = load_catalog(app_data_dir);
    catalog.active_workspace_id = active.to_string();
    if !catalog.workspaces.iter().any(|entry| entry.id == active) {
        catalog.workspaces.push(WorkspaceCatalogEntry {
            id: active.to_string(),
            name: active.to_string(),
            created_at_ms: now_ms(),
        });
    }
    save_catalog(app_data_dir, &catalog)?;
    super::atomic_write(&marker, br#"{"schemaVersion":1}"#)?;
    log::info!("workspace layout migrated entries={moved} workspace={active}");
    Ok(true)
}

fn move_path(source: &Path, destination: &Path) -> Result<(), KeresError> {
    if let Some(parent) = destination.parent() {
        fs::create_dir_all(parent).map_err(|error| {
            KeresError::io("unable to create workspace parent", error)
                .with_context(parent.display().to_string())
        })?;
    }
    match fs::rename(source, destination) {
        Ok(()) => Ok(()),
        Err(rename_error) => {
            // Cross-device moves and locked files fall back to copy + remove.
            // If the copy fails, report the original move error without
            // overwriting the destination.
            if destination.exists() {
                return Err(
                    KeresError::io("unable to move workspace data", rename_error)
                        .with_context(source.display().to_string()),
                );
            }
            copy_recursive(source, destination)?;
            remove_path(source)
        }
    }
}

fn copy_recursive(source: &Path, destination: &Path) -> Result<(), KeresError> {
    if source.is_dir() {
        fs::create_dir_all(destination).map_err(|error| {
            KeresError::io("unable to create workspace directory", error)
                .with_context(destination.display().to_string())
        })?;
        for entry in fs::read_dir(source)
            .map_err(|error| KeresError::io("unable to read workspace directory", error))?
        {
            let entry =
                entry.map_err(|error| KeresError::io("unable to read workspace entry", error))?;
            copy_recursive(&entry.path(), &destination.join(entry.file_name()))?;
        }
        return Ok(());
    }
    fs::copy(source, destination).map_err(|error| {
        KeresError::io("unable to copy workspace file", error)
            .with_context(source.display().to_string())
    })?;
    Ok(())
}

fn remove_path(path: &Path) -> Result<(), KeresError> {
    if path.is_dir() {
        fs::remove_dir_all(path)
            .map_err(|error| KeresError::io("unable to remove migrated directory", error))
    } else {
        fs::remove_file(path)
            .map_err(|error| KeresError::io("unable to remove migrated file", error))
    }
}

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_workspace_ids() {
        assert!(is_valid_workspace_id("ws_personal_123"));
        assert!(is_valid_workspace_id("ws-123"));
        assert!(!is_valid_workspace_id("../escape"));
        assert!(!is_valid_workspace_id(""));
        assert!(!is_valid_workspace_id("ws/child"));
    }

    #[test]
    fn migrates_legacy_directories_once() {
        let temp = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(temp.path().join("profiles").join("p1")).unwrap();
        std::fs::write(
            temp.path().join("profiles").join("p1").join("profile.json"),
            b"{}",
        )
        .unwrap();
        std::fs::create_dir_all(temp.path().join("config")).unwrap();
        std::fs::write(temp.path().join("config").join("config.json"), b"{}").unwrap();
        std::fs::create_dir_all(temp.path().join("auth")).unwrap();
        std::fs::write(temp.path().join("auth").join("device.json"), b"{}").unwrap();

        assert!(migrate_legacy_layout(temp.path(), "ws_personal").unwrap());
        assert!(temp
            .path()
            .join("workspaces/ws_personal/profiles/p1/profile.json")
            .exists());
        assert!(temp
            .path()
            .join("workspaces/ws_personal/config/config.json")
            .exists());
        assert!(temp.path().join("auth/device.json").exists());
        assert!(!migrate_legacy_layout(temp.path(), "ws_personal").unwrap());
    }

    #[test]
    fn first_switch_claims_legacy_default_data() {
        let temp = tempfile::tempdir().unwrap();
        let default = temp.path().join("workspaces").join(DEFAULT_WORKSPACE_ID);
        std::fs::create_dir_all(default.join("profiles")).unwrap();
        std::fs::write(default.join("profiles").join("p.json"), b"{}").unwrap();
        assert!(claim_legacy_default(temp.path(), "ws_personal_1").unwrap());
        assert!(temp
            .path()
            .join("workspaces/ws_personal_1/profiles/p.json")
            .exists());
        assert!(!claim_legacy_default(temp.path(), "ws_other").unwrap());
    }

    #[test]
    fn set_active_workspace_updates_catalog() {
        let temp = tempfile::tempdir().unwrap();
        set_active_workspace(temp.path(), "ws_client").unwrap();
        assert_eq!(active_workspace_id(temp.path()), "ws_client");
        assert!(load_catalog(temp.path())
            .workspaces
            .iter()
            .any(|workspace| workspace.id == "ws_client"));
    }
}
