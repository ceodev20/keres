//! Local bookkeeping for desktop <-> cloud profile state sync.
//!
//! The profile directory itself must never hold sync metadata: installing or
//! updating the metadata file would change the profile mtime and make every
//! launch look like a local edit. This module keeps that state in a separate
//! workspace directory and exposes the small comparison rules used by the
//! launch and close paths.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::errors::KeresError;
use crate::storage::StoragePaths;

const LOCAL_CHANGE_GRACE_MS: u64 = 2_000;
const FIRST_SYNC_CLOUD_GRACE_MS: u64 = 5_000;

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CloudProfileSyncMetadata {
    #[serde(default)]
    pub bundle_id: String,
    #[serde(default)]
    pub cloud_created_at_ms: u64,
    #[serde(default)]
    pub local_updated_at_ms: u64,
    #[serde(default)]
    pub synced_at_ms: u64,
    #[serde(default)]
    pub source: String,
    #[serde(default)]
    pub pending_local_changes: bool,
    #[serde(default)]
    pub pending_since_ms: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProfileSyncState {
    NoCloud,
    UpToDate,
    CloudNewer,
    LocalNewer,
    Conflict,
}

pub fn metadata_path(storage: &StoragePaths, profile_id: &str) -> PathBuf {
    storage
        .data_dir
        .join("cloud-sync")
        .join(format!("{profile_id}.json"))
}

pub fn read_metadata(
    storage: &StoragePaths,
    profile_id: &str,
) -> Result<Option<CloudProfileSyncMetadata>, KeresError> {
    let path = metadata_path(storage, profile_id);
    let bytes = match std::fs::read(&path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => {
            return Err(KeresError::io(
                "unable to read cloud profile sync metadata",
                error,
            ))
        }
    };
    serde_json::from_slice(&bytes).map(Some).map_err(|error| {
        KeresError::storage("cloud profile sync metadata is invalid")
            .with_context(error.to_string())
    })
}

pub fn write_metadata(
    storage: &StoragePaths,
    profile_id: &str,
    metadata: &CloudProfileSyncMetadata,
) -> Result<(), KeresError> {
    let path = metadata_path(storage, profile_id);
    let bytes = serde_json::to_vec_pretty(metadata).map_err(|error| {
        KeresError::storage("unable to encode cloud profile sync metadata")
            .with_context(error.to_string())
    })?;
    crate::storage::atomic_write(&path, &bytes)
}

pub fn clear_pending(metadata: &mut CloudProfileSyncMetadata) {
    metadata.pending_local_changes = false;
    metadata.pending_since_ms = 0;
}

pub fn mark_pending(metadata: &mut CloudProfileSyncMetadata, now_ms: u64) {
    metadata.pending_local_changes = true;
    if metadata.pending_since_ms == 0 {
        metadata.pending_since_ms = now_ms;
    }
}

/// Volatile browser files excluded from Cloud bundles. Their writes must
/// never make a profile look locally changed and force a full upload.
fn is_volatile_name(name: &str) -> bool {
    matches!(
        name,
        "Cache"
            | "Code Cache"
            | "GPUCache"
            | "DawnCache"
            | "DawnGraphiteCache"
            | "DawnWebGPUCache"
            | "ShaderCache"
            | "GrShaderCache"
            | "GraphiteDawnCache"
            | "Service Worker"
            | "BrowserMetrics"
            | "Crash Reports"
            | "Crashpad"
            | "component_crx_cache"
            | "extensions_crx_cache"
            | "GPUPersistentCache"
            | "hyphen-data"
            | "MEIPreload"
            | "PKIMetadata"
            | "Subresource Filter"
            | "TrustTokenKeyCommitments"
            | "OptimizationHints"
            | "Safe Browsing"
            | "Dictionaries"
            | "Media Cache"
            | "logs"
            | "tmp"
            | ".tmp"
            | "crashes"
            | "minidumps"
            | "lock"
            | "LOCK"
            | ".parentlock"
            | "parent.lock"
            | "SingletonLock"
            | "SingletonSocket"
            | "SingletonCookie"
    )
}

pub fn latest_modified_ms(root: &Path) -> u64 {
    let Ok(entries) = std::fs::read_dir(root) else {
        return 0;
    };
    let mut latest = 0;
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if is_volatile_name(&name) {
            continue;
        }
        let path = entry.path();
        let Ok(metadata) = entry.metadata() else {
            continue;
        };
        if metadata.is_dir() {
            latest = latest.max(latest_modified_ms(&path));
        } else if metadata.is_file() {
            if let Ok(modified) = metadata.modified() {
                if let Ok(duration) = modified.duration_since(std::time::UNIX_EPOCH) {
                    latest = latest.max(duration.as_millis() as u64);
                }
            }
        }
    }
    latest
}

/// Compares the last successful sync with the current cloud bundle and local
/// profile tree. First-time syncs use the bundle timestamp heuristic so an
/// existing local profile is never treated as a conflict merely because it
/// predates this bookkeeping file.
pub fn assess(
    metadata: Option<&CloudProfileSyncMetadata>,
    latest_bundle_id: Option<&str>,
    latest_cloud_created_at_ms: u64,
    local_updated_at_ms: u64,
) -> ProfileSyncState {
    let Some(latest_bundle_id) = latest_bundle_id else {
        return ProfileSyncState::NoCloud;
    };
    let Some(metadata) = metadata.filter(|item| !item.bundle_id.is_empty()) else {
        return if local_updated_at_ms > latest_cloud_created_at_ms + FIRST_SYNC_CLOUD_GRACE_MS {
            ProfileSyncState::LocalNewer
        } else {
            ProfileSyncState::CloudNewer
        };
    };
    let cloud_changed = metadata.bundle_id != latest_bundle_id;
    let local_changed = local_updated_at_ms > metadata.local_updated_at_ms + LOCAL_CHANGE_GRACE_MS;
    match (cloud_changed, local_changed) {
        (false, false) => ProfileSyncState::UpToDate,
        (true, false) => ProfileSyncState::CloudNewer,
        (false, true) => ProfileSyncState::LocalNewer,
        (true, true) => ProfileSyncState::Conflict,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn metadata(bundle_id: &str, cloud_ms: u64, local_ms: u64) -> CloudProfileSyncMetadata {
        CloudProfileSyncMetadata {
            bundle_id: bundle_id.to_string(),
            cloud_created_at_ms: cloud_ms,
            local_updated_at_ms: local_ms,
            ..Default::default()
        }
    }

    #[test]
    fn first_sync_prefers_a_newer_cloud_bundle() {
        assert_eq!(
            assess(None, Some("cb_cloud"), 10_000, 9_000),
            ProfileSyncState::CloudNewer
        );
    }

    #[test]
    fn first_sync_keeps_a_clearly_newer_local_profile() {
        assert_eq!(
            assess(None, Some("cb_cloud"), 10_000, 30_000),
            ProfileSyncState::LocalNewer
        );
    }

    #[test]
    fn unchanged_local_state_is_up_to_date() {
        assert_eq!(
            assess(
                Some(&metadata("cb_one", 10_000, 20_000)),
                Some("cb_one"),
                10_000,
                20_500
            ),
            ProfileSyncState::UpToDate
        );
    }

    #[test]
    fn changed_cloud_bundle_is_cloud_newer() {
        assert_eq!(
            assess(
                Some(&metadata("cb_one", 10_000, 20_000)),
                Some("cb_two"),
                30_000,
                20_500
            ),
            ProfileSyncState::CloudNewer
        );
    }

    #[test]
    fn changed_local_profile_is_local_newer() {
        assert_eq!(
            assess(
                Some(&metadata("cb_one", 10_000, 20_000)),
                Some("cb_one"),
                10_000,
                30_000
            ),
            ProfileSyncState::LocalNewer
        );
    }

    #[test]
    fn both_sides_changed_is_a_conflict() {
        assert_eq!(
            assess(
                Some(&metadata("cb_one", 10_000, 20_000)),
                Some("cb_two"),
                30_000,
                40_000
            ),
            ProfileSyncState::Conflict
        );
    }

    #[test]
    fn volatile_browser_cache_writes_do_not_count_as_local_changes() {
        let temp = tempfile::tempdir().unwrap();
        let profile = temp.path().join("profile");
        std::fs::create_dir_all(profile.join("Cache").join("nested")).unwrap();
        std::fs::create_dir_all(profile.join("GPUCache")).unwrap();
        std::fs::write(profile.join("Cookies"), b"state").unwrap();
        let baseline = latest_modified_ms(&profile);
        std::thread::sleep(std::time::Duration::from_millis(20));
        std::fs::write(profile.join("Cache").join("nested").join("entry"), b"cache").unwrap();
        std::fs::write(profile.join("GPUCache").join("data_0"), b"cache").unwrap();
        assert_eq!(latest_modified_ms(&profile), baseline);
        std::thread::sleep(std::time::Duration::from_millis(20));
        std::fs::write(profile.join("Cookies"), b"changed").unwrap();
        assert!(latest_modified_ms(&profile) > baseline);
    }

    #[test]
    fn missing_cloud_state_is_reported_explicitly() {
        assert_eq!(
            assess(Some(&metadata("cb_one", 10_000, 20_000)), None, 0, 0),
            ProfileSyncState::NoCloud
        );
    }
}
