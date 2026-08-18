//! Filesystem-backed environment storage (Stage 7).
//!
//! Layout (per `architecture/STORAGE_ARCHITECTURE.md`):
//!
//! ```text
//! profiles/
//! └── <profile-id>/
//!     └── environment.json
//! ```
//!
//! The environment file lives inside the profile directory so profile deletion
//! removes it, and profile isolation automatically extends to identity data.
//! Writes are atomic; corruption is reported, never silently overwritten.

use std::fs;
use std::path::{Path, PathBuf};

use crate::errors::KeresError;
use crate::fingerprint::model::{migrate, EnvironmentModel};
use crate::profile::repository::is_valid_id_component;
use crate::storage::atomic_write;

/// A repository scoped to the profiles root directory.
pub struct EnvironmentRepository {
    profiles_root: PathBuf,
}

impl EnvironmentRepository {
    pub fn new(profiles_root: PathBuf) -> Self {
        Self { profiles_root }
    }

    /// Resolves `profiles/<id>/environment.json`, validating the id component.
    fn environment_path(&self, id: &str) -> Result<PathBuf, KeresError> {
        if !is_valid_id_component(id) {
            return Err(KeresError::environment_invalid("invalid profile id"));
        }
        Ok(self.profiles_root.join(id).join("environment.json"))
    }

    /// Atomically persists an environment model under `profiles/<profile_id>/`.
    pub fn save(&self, profile_id: &str, model: &EnvironmentModel) -> Result<(), KeresError> {
        let path = self.environment_path(profile_id)?;
        let json = serde_json::to_string_pretty(model).map_err(|error| {
            KeresError::internal(format!("failed to serialize environment: {error}"))
        })?;
        atomic_write(&path, json.as_bytes())
    }

    /// Loads and migrates a profile's environment.
    pub fn load(&self, profile_id: &str) -> Result<EnvironmentModel, KeresError> {
        let path = self.environment_path(profile_id)?;
        let contents = fs::read_to_string(&path).map_err(|error| {
            if error.kind() == std::io::ErrorKind::NotFound {
                KeresError::environment_not_found(profile_id)
            } else {
                KeresError::environment_data_corrupted(profile_id).with_context(error.to_string())
            }
        })?;
        let parsed: EnvironmentModel = serde_json::from_str(&contents).map_err(|error| {
            KeresError::environment_data_corrupted(profile_id).with_context(error.to_string())
        })?;
        migrate(parsed)
    }

    /// Whether a stored environment exists. Repository accessor; exercised by
    /// tests until a caller needs it (the manager detects absence through the
    /// `ENVIRONMENT_NOT_FOUND` path).
    #[allow(dead_code)]
    pub fn exists(&self, profile_id: &str) -> bool {
        self.environment_path(profile_id)
            .map(|path| path.exists())
            .unwrap_or(false)
    }

    /// Removes the environment file. Profile deletion removes the whole profile
    /// directory, so callers only need this when removing a profile by hand.
    #[allow(dead_code)]
    pub fn delete(&self, profile_id: &str) -> Result<(), KeresError> {
        let path = self.environment_path(profile_id)?;
        if path.exists() {
            fs::remove_file(&path).map_err(|error| {
                KeresError::storage("unable to remove environment data")
                    .with_context(format!("{}: {error}", path.display()))
            })?;
        }
        Ok(())
    }

    /// Exposed for diagnostics/tests.
    #[allow(dead_code)]
    pub fn root(&self) -> &Path {
        &self.profiles_root
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fingerprint::model::sample_model;

    fn test_repository() -> (EnvironmentRepository, tempfile::TempDir) {
        let temp = tempfile::tempdir().unwrap();
        let repo = EnvironmentRepository::new(temp.path().join("profiles"));
        (repo, temp)
    }

    #[test]
    fn save_and_load_round_trip() {
        let (repo, _temp) = test_repository();
        let model = sample_model();
        repo.save("profile_1", &model).unwrap();
        assert_eq!(repo.load("profile_1").unwrap(), model);
    }

    #[test]
    fn save_uses_profile_id_not_environment_id() {
        let (repo, _temp) = test_repository();
        let model = sample_model();
        repo.save("profile_1", &model).unwrap();
        assert!(repo
            .root()
            .join("profile_1")
            .join("environment.json")
            .is_file());
        assert!(!repo.root().join("environment_1").exists());
    }

    #[test]
    fn load_missing_environment_is_not_found() {
        let (repo, _temp) = test_repository();
        assert_eq!(
            repo.load("profile_nope").unwrap_err().code,
            "ENVIRONMENT_NOT_FOUND"
        );
    }

    #[test]
    fn corrupt_environment_is_reported() {
        let (repo, _temp) = test_repository();
        let model = sample_model();
        repo.save("profile_1", &model).unwrap();
        let path = repo.environment_path("profile_1").unwrap();
        fs::write(&path, "garbage{").unwrap();
        let error = repo.load("profile_1").unwrap_err();
        assert_eq!(error.code, "ENVIRONMENT_DATA_CORRUPTED");
        assert_eq!(fs::read_to_string(&path).unwrap(), "garbage{");
    }

    #[test]
    fn unknown_schema_version_is_rejected() {
        let (repo, _temp) = test_repository();
        let mut model = sample_model();
        model.schema_version = 999;
        repo.save("profile_1", &model).unwrap();
        let error = repo.load("profile_1").unwrap_err();
        assert_eq!(error.code, "ENVIRONMENT_DATA_CORRUPTED");
    }

    #[test]
    fn invalid_profile_id_is_rejected() {
        let (repo, _temp) = test_repository();
        assert!(repo.load("../../evil").is_err());
        assert!(repo.load("profile 1").is_err());
    }

    #[test]
    fn delete_removes_environment_file() {
        let (repo, _temp) = test_repository();
        let model = sample_model();
        repo.save("profile_1", &model).unwrap();
        assert!(repo.exists("profile_1"));
        repo.delete("profile_1").unwrap();
        assert!(!repo.exists("profile_1"));
    }

    #[test]
    fn exists_reflects_file_presence() {
        let (repo, _temp) = test_repository();
        assert!(!repo.exists("profile_1"));
        repo.save("profile_1", &sample_model()).unwrap();
        assert!(repo.exists("profile_1"));
    }
}
