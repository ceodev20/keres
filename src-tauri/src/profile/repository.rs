use std::fs;
use std::path::{Path, PathBuf};

use crate::errors::KeresError;
use crate::profile::model::{migrate, ProfileMetadata};
use crate::storage::atomic_write;

/// Charset a profile ID may contain. Profile directories are derived only from
/// generated IDs, so this check makes path traversal impossible.
pub fn is_valid_id_component(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}

/// Filesystem-backed profile metadata storage.
///
/// Layout (per `architecture/STORAGE_ARCHITECTURE.md`):
///
/// ```text
/// profiles/
/// └── <profile-id>/
///     ├── metadata/profile.json
///     ├── browser-data/   (created empty; engines own this in Stage 4+)
///     ├── extensions/
///     └── state/
/// ```
pub struct ProfileRepository {
    root: PathBuf,
}

impl ProfileRepository {
    pub fn new(root: PathBuf) -> Self {
        Self { root }
    }

    /// Exposed for diagnostics/tests.
    #[allow(dead_code)]
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Resolves a profile directory from a generated profile ID. User input
    /// never reaches this path unvalidated.
    pub fn profile_dir(&self, id: &str) -> Result<PathBuf, KeresError> {
        if !is_valid_id_component(id) {
            return Err(KeresError::invalid_profile("invalid profile id"));
        }
        Ok(self.root.join(id))
    }

    fn metadata_path(&self, id: &str) -> Result<PathBuf, KeresError> {
        Ok(self.profile_dir(id)?.join("metadata").join("profile.json"))
    }

    /// Creates the documented profile directory layout and writes the initial
    /// metadata atomically. Fails if the profile directory already exists.
    pub fn create(&self, metadata: &ProfileMetadata) -> Result<(), KeresError> {
        let dir = self.profile_dir(&metadata.id)?;
        if dir.exists() {
            return Err(KeresError::invalid_profile(format!(
                "profile directory {} already exists",
                dir.display()
            )));
        }
        for sub in ["metadata", "browser-data", "extensions", "state"] {
            let sub = dir.join(sub);
            fs::create_dir_all(&sub).map_err(|error| {
                KeresError::storage("unable to create profile directory")
                    .with_context(format!("{}: {error}", sub.display()))
            })?;
        }
        self.save(metadata)
    }

    /// Atomically writes profile metadata. A failed write never leaves a
    /// partially-written metadata file behind.
    pub fn save(&self, metadata: &ProfileMetadata) -> Result<(), KeresError> {
        let path = self.metadata_path(&metadata.id)?;
        let json = serde_json::to_string_pretty(metadata).map_err(|error| {
            KeresError::internal(format!("failed to serialize profile metadata: {error}"))
        })?;
        atomic_write(&path, json.as_bytes())
    }

    pub fn load(&self, id: &str) -> Result<ProfileMetadata, KeresError> {
        let path = self.metadata_path(id)?;
        let contents = fs::read_to_string(&path).map_err(|error| {
            if error.kind() == std::io::ErrorKind::NotFound {
                KeresError::profile_not_found(id)
            } else {
                KeresError::profile_data_corrupted(id).with_context(error.to_string())
            }
        })?;
        let parsed: ProfileMetadata = serde_json::from_str(&contents).map_err(|error| {
            KeresError::profile_data_corrupted(id).with_context(error.to_string())
        })?;
        migrate(parsed)
    }

    /// Loads every profile, sorted by id. Entries that cannot be read are
    /// returned with their error so the caller can surface them individually
    /// instead of failing the whole listing.
    pub fn load_all(&self) -> Vec<(String, Result<ProfileMetadata, KeresError>)> {
        let read_dir = match fs::read_dir(&self.root) {
            Ok(entries) => entries,
            Err(error) => {
                log::warn!(
                    "unable to read profiles directory {}: {error}",
                    self.root.display()
                );
                return Vec::new();
            }
        };

        let mut entries: Vec<(String, Result<ProfileMetadata, KeresError>)> = Vec::new();
        for entry in read_dir.flatten() {
            let path = entry.path();
            if !path.is_dir() {
                continue;
            }
            let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
                continue;
            };
            if !is_valid_id_component(name) {
                continue;
            }
            if self
                .metadata_path(name)
                .map(|path| path.exists())
                .unwrap_or(false)
            {
                entries.push((name.to_string(), self.load(name)));
            }
        }
        entries.sort_by(|a, b| a.0.cmp(&b.0));
        entries
    }

    /// Removes the entire profile directory. Deleting one profile never touches
    /// another.
    pub fn delete(&self, id: &str) -> Result<(), KeresError> {
        let dir = self.profile_dir(id)?;
        if !dir.exists() {
            return Err(KeresError::profile_not_found(id));
        }
        fs::remove_dir_all(&dir).map_err(|error| {
            KeresError::storage("unable to remove profile data")
                .with_context(format!("{}: {error}", dir.display()))
        })
    }

    pub fn exists(&self, id: &str) -> bool {
        self.profile_dir(id)
            .map(|dir| dir.exists())
            .unwrap_or(false)
    }

    /// True when the profile directory exists but its browser-data directory is
    /// missing (metadata present, data absent).
    pub fn browser_data_missing(&self, id: &str) -> bool {
        match self.profile_dir(id) {
            Ok(dir) if dir.exists() => !dir.join("browser-data").is_dir(),
            _ => false,
        }
    }

    pub fn ensure_root(&self) -> Result<(), KeresError> {
        fs::create_dir_all(&self.root).map_err(|error| {
            KeresError::storage("unable to create profiles directory")
                .with_context(format!("{}: {error}", self.root.display()))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::profile::model::{
        ProfileEngine, ProfileEnvironment, ProfileMetadata, ProfileNetwork,
    };

    fn test_repository() -> (ProfileRepository, tempfile::TempDir) {
        let temp = tempfile::tempdir().unwrap();
        let repo = ProfileRepository::new(temp.path().join("profiles"));
        repo.ensure_root().unwrap();
        (repo, temp)
    }

    fn metadata(id: &str, name: &str) -> ProfileMetadata {
        ProfileMetadata::new(
            id.to_string(),
            name.to_string(),
            ProfileEngine::Automatic,
            ProfileEnvironment::Standard,
            ProfileNetwork::default(),
            None,
            false,
            1000,
        )
    }

    #[test]
    fn create_builds_documented_layout() {
        let (repo, _temp) = test_repository();
        repo.create(&metadata("profile_1", "Marketing")).unwrap();
        let dir = repo.profile_dir("profile_1").unwrap();
        for sub in ["metadata", "browser-data", "extensions", "state"] {
            assert!(dir.join(sub).is_dir(), "expected {sub}/ to exist");
        }
        assert!(dir.join("metadata").join("profile.json").is_file());
    }

    #[test]
    fn create_rejects_existing_directory() {
        let (repo, _temp) = test_repository();
        repo.create(&metadata("profile_1", "A")).unwrap();
        assert!(repo.create(&metadata("profile_1", "B")).is_err());
    }

    #[test]
    fn save_and_load_round_trip() {
        let (repo, _temp) = test_repository();
        let created = metadata("profile_1", "Marketing");
        repo.create(&created).unwrap();
        let loaded = repo.load("profile_1").unwrap();
        assert_eq!(loaded, created);
    }

    #[test]
    fn load_missing_profile_is_not_found() {
        let (repo, _temp) = test_repository();
        assert_eq!(
            repo.load("profile_nope").unwrap_err().code,
            "PROFILE_NOT_FOUND"
        );
    }

    #[test]
    fn corrupt_metadata_is_reported() {
        let (repo, _temp) = test_repository();
        repo.create(&metadata("profile_1", "A")).unwrap();
        let path = repo
            .profile_dir("profile_1")
            .unwrap()
            .join("metadata")
            .join("profile.json");
        fs::write(&path, "not json").unwrap();
        let error = repo.load("profile_1").unwrap_err();
        assert_eq!(error.code, "PROFILE_DATA_CORRUPTED");
    }

    #[test]
    fn corrupt_metadata_is_not_silently_overwritten() {
        let (repo, _temp) = test_repository();
        repo.create(&metadata("profile_1", "A")).unwrap();
        let path = repo
            .profile_dir("profile_1")
            .unwrap()
            .join("metadata")
            .join("profile.json");
        fs::write(&path, "garbage{").unwrap();
        assert!(repo.load("profile_1").is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), "garbage{");
    }

    #[test]
    fn load_all_returns_sorted_profiles() {
        let (repo, _temp) = test_repository();
        repo.create(&metadata("profile_b", "B")).unwrap();
        repo.create(&metadata("profile_a", "A")).unwrap();
        let entries = repo.load_all();
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].0, "profile_a");
        assert_eq!(entries[1].0, "profile_b");
        assert!(entries[0].1.is_ok());
        assert!(entries[1].1.is_ok());
    }

    #[test]
    fn load_all_reports_corrupt_entries_individually() {
        let (repo, _temp) = test_repository();
        repo.create(&metadata("profile_good", "Good")).unwrap();
        repo.create(&metadata("profile_bad", "Bad")).unwrap();
        let path = repo
            .profile_dir("profile_bad")
            .unwrap()
            .join("metadata")
            .join("profile.json");
        fs::write(&path, "not json").unwrap();
        let entries = repo.load_all();
        assert_eq!(entries.len(), 2);
        let bad = entries.iter().find(|(id, _)| id == "profile_bad").unwrap();
        assert_eq!(bad.1.as_ref().unwrap_err().code, "PROFILE_DATA_CORRUPTED");
    }

    #[test]
    fn load_all_ignores_non_directories() {
        let (repo, _temp) = test_repository();
        fs::write(repo.root().join("loose_file.txt"), "hi").unwrap();
        assert!(repo.load_all().is_empty());
    }

    #[test]
    fn delete_removes_only_the_profile() {
        let (repo, _temp) = test_repository();
        repo.create(&metadata("profile_a", "A")).unwrap();
        repo.create(&metadata("profile_b", "B")).unwrap();
        repo.delete("profile_a").unwrap();
        assert!(!repo.profile_dir("profile_a").unwrap().exists());
        assert!(repo.profile_dir("profile_b").unwrap().exists());
        assert!(repo.load("profile_b").is_ok());
    }

    #[test]
    fn delete_missing_profile_is_not_found() {
        let (repo, _temp) = test_repository();
        assert_eq!(
            repo.delete("profile_nope").unwrap_err().code,
            "PROFILE_NOT_FOUND"
        );
    }

    #[test]
    fn invalid_id_is_rejected() {
        let (repo, _temp) = test_repository();
        assert!(repo.profile_dir("../../evil").is_err());
        assert!(repo.profile_dir("profile 1").is_err());
        assert!(repo.load("../../evil").is_err());
    }

    /// Stage 16 hostile-input sweep: every identifier-shaped IPC string must
    /// survive the charset guard. Traversal, separators, unicode, control
    /// characters, and overlong ids all end in a structured error — never a
    /// filesystem path outside the profiles root.
    #[test]
    fn hostile_ids_are_all_rejected() {
        let (repo, _temp) = test_repository();
        let hostile: Vec<String> = [
            "../evil",
            "..\\..\\evil",
            "a/../b",
            "sub/dir",
            "sub\\dir",
            "C:\\Users\\victim",
            "\\\\server\\share",
            "/absolute/path",
            "profile_1/../../other",
            "%2e%2e%2f",
            "profile\u{00e9}", // non-ascii
            "профиль",         // non-ascii script
            "profile_1\n",     // trailing newline
            "profile_1\0",     // NUL byte
            "\u{0007}bell",    // control char prefix
            "",                // empty
        ]
        .iter()
        .map(|value| value.to_string())
        .chain(std::iter::once("a".repeat(65)))
        .collect();
        for id in &hostile {
            assert!(
                repo.profile_dir(id).is_err(),
                "hostile id {id:?} must be rejected"
            );
            assert!(
                repo.load(id).is_err(),
                "hostile id {id:?} must not resolve to a profile"
            );
        }
    }

    #[test]
    fn browser_data_missing_is_detected() {
        let (repo, _temp) = test_repository();
        repo.create(&metadata("profile_1", "A")).unwrap();
        assert!(!repo.browser_data_missing("profile_1"));
        fs::remove_dir_all(repo.profile_dir("profile_1").unwrap().join("browser-data")).unwrap();
        assert!(repo.browser_data_missing("profile_1"));
    }

    #[test]
    fn exists_reflects_directory_presence() {
        let (repo, _temp) = test_repository();
        assert!(!repo.exists("profile_1"));
        repo.create(&metadata("profile_1", "A")).unwrap();
        assert!(repo.exists("profile_1"));
    }
}
