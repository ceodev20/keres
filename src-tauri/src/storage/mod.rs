use std::fs;
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::errors::KeresError;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PathInfoDto {
    pub name: String,
    pub path: String,
    pub exists: bool,
}

/// Atomically writes bytes to a file by writing a temporary sibling and
/// renaming it into place. A failed write never leaves a partially-written
/// target file behind. Used by the config manager and profile repository.
pub fn atomic_write(path: &Path, contents: &[u8]) -> Result<(), KeresError> {
    let parent = path.parent().ok_or_else(|| {
        KeresError::configuration("path has no parent directory")
            .with_context(path.display().to_string())
    })?;
    fs::create_dir_all(parent).map_err(|error| {
        KeresError::storage("unable to create directory").with_context(error.to_string())
    })?;

    let file_name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("data.json");
    let tmp_path = parent.join(format!(".{file_name}.tmp"));

    fs::write(&tmp_path, contents).map_err(|error| {
        KeresError::storage("unable to write temporary file").with_context(error.to_string())
    })?;

    if path.exists() {
        fs::remove_file(path).map_err(|error| {
            KeresError::storage("unable to replace existing file").with_context(error.to_string())
        })?;
    }

    fs::rename(&tmp_path, path).map_err(|error| {
        KeresError::storage("unable to finalize file").with_context(error.to_string())
    })
}

/// Resolved application storage locations.
///
/// The foundation is engine-agnostic: it never assumes Chromium or Gecko.
/// Directory layouts can be extended in later stages without changing callers.
#[derive(Debug, Clone)]
pub struct StoragePaths {
    pub data_dir: PathBuf,
    pub cache_dir: PathBuf,
    pub log_dir: PathBuf,
    pub temp_dir: PathBuf,
    pub runtime_dir: PathBuf,
    pub profiles_dir: PathBuf,
    pub agents_dir: PathBuf,
    pub tasks_dir: PathBuf,
    pub recordings_dir: PathBuf,
    pub human_recordings_dir: PathBuf,
    /// The ONE saved-files sandbox: the tree the Files page browses, the
    /// recorder stages uploads into, the agent reads, and Script steps write
    /// into. One root, one resolver — a script that saves a file must land
    /// where the user can actually find it.
    pub ai_files_dir: PathBuf,
    pub config_dir: PathBuf,
    pub config_file: PathBuf,
}

impl StoragePaths {
    /// Resolves the standard platform locations using Tauri's path resolver.
    pub fn resolve(resolver: &tauri::path::PathResolver<tauri::Wry>) -> Result<Self, KeresError> {
        let data_dir = resolver.app_data_dir().map_err(|error| {
            KeresError::io("unable to resolve application data directory", error)
        })?;
        let cache_dir = resolver.app_cache_dir().map_err(|error| {
            KeresError::io("unable to resolve application cache directory", error)
        })?;
        let log_dir = resolver.app_log_dir().map_err(|error| {
            KeresError::io("unable to resolve application log directory", error)
        })?;
        let temp_dir = resolver
            .temp_dir()
            .map_err(|error| KeresError::io("unable to resolve temporary directory", error))?;

        Ok(Self::from_base(data_dir, cache_dir, log_dir, temp_dir))
    }

    /// Headless resolution for the Stage 28 CLI (`keres-cli`), which runs
    /// without a Tauri app handle. Mirrors Tauri v2's `dirs`-based layout for
    /// the `com.keres.browser` bundle identifier exactly, so the CLI and the
    /// Desktop operate on the same directories:
    ///
    /// - Windows: data `%APPDATA%/<id>`, cache `%LOCALAPPDATA%/<id>`,
    ///   logs `%LOCALAPPDATA%/<id>/logs`
    /// - macOS: data `~/Library/Application Support/<id>`,
    ///   cache `~/Library/Caches/<id>`, logs `~/Library/Logs/<id>`
    /// - Linux/other: data `$XDG_DATA_HOME/<id>` (or `~/.local/share/<id>`),
    ///   cache `$XDG_CACHE_HOME/<id>` (or `~/.cache/<id>`),
    ///   logs `<data>/<id>/logs`
    pub fn resolve_headless() -> Result<Self, KeresError> {
        const BUNDLE_ID: &str = "com.keres.browser";

        fn env_dir(name: &str) -> Option<PathBuf> {
            std::env::var_os(name).map(PathBuf::from)
        }

        #[allow(dead_code)]
        fn home_dir() -> Option<PathBuf> {
            // Windows primary home; POSIX fallback. Mirrors `dirs::home_dir`
            // closely enough for the documented layouts below.
            env_dir("USERPROFILE")
                .or_else(|| env_dir("HOME"))
                .filter(|path| path.is_absolute() || !path.as_os_str().is_empty())
        }

        fn require(path: Option<PathBuf>, what: &str) -> Result<PathBuf, KeresError> {
            path.filter(|p| !p.as_os_str().is_empty()).ok_or_else(|| {
                KeresError::storage("unable to resolve application directory")
                    .with_context(format!("{what} is not set"))
            })
        }

        #[cfg(target_os = "windows")]
        let (data_dir, cache_dir, log_dir) = {
            let data = require(env_dir("APPDATA"), "%APPDATA%")?.join(BUNDLE_ID);
            let local = require(env_dir("LOCALAPPDATA"), "%LOCALAPPDATA%")?.join(BUNDLE_ID);
            let logs = local.join("logs");
            (data, local, logs)
        };

        #[cfg(target_os = "macos")]
        let (data_dir, cache_dir, log_dir) = {
            let home = require(home_dir(), "$HOME")?;
            (
                home.join("Library/Application Support").join(BUNDLE_ID),
                home.join("Library/Caches").join(BUNDLE_ID),
                home.join("Library/Logs").join(BUNDLE_ID),
            )
        };

        #[cfg(not(any(target_os = "windows", target_os = "macos")))]
        let (data_dir, cache_dir, log_dir) = {
            let home = require(home_dir(), "$HOME")?;
            let data = env_dir("XDG_DATA_HOME")
                .unwrap_or_else(|| home.join(".local/share"))
                .join(BUNDLE_ID);
            let cache = env_dir("XDG_CACHE_HOME")
                .unwrap_or_else(|| home.join(".cache"))
                .join(BUNDLE_ID);
            let logs = data.join("logs");
            (data, cache, logs)
        };

        Ok(Self::from_base(
            data_dir,
            cache_dir,
            log_dir,
            std::env::temp_dir(),
        ))
    }

    /// Builds paths from explicit base directories (used by tests).
    pub fn from_base(
        data_dir: PathBuf,
        cache_dir: PathBuf,
        log_dir: PathBuf,
        temp_dir: PathBuf,
    ) -> Self {
        let runtime_dir = data_dir.join("runtimes");
        let profiles_dir = data_dir.join("profiles");
        let agents_dir = data_dir.join("agents");
        let tasks_dir = data_dir.join("tasks");
        let recordings_dir = data_dir.join("recordings");
        let human_recordings_dir = data_dir.join("human_recordings");
        let ai_files_dir = data_dir.join("ai_files");
        let config_dir = data_dir.join("config");
        let config_file = config_dir.join("config.json");
        Self {
            data_dir,
            cache_dir,
            log_dir,
            temp_dir,
            runtime_dir,
            profiles_dir,
            agents_dir,
            tasks_dir,
            recordings_dir,
            human_recordings_dir,
            ai_files_dir,
            config_dir,
            config_file,
        }
    }

    pub fn ensure_dirs(&self) -> Result<(), KeresError> {
        for dir in [
            &self.data_dir,
            &self.cache_dir,
            &self.log_dir,
            &self.runtime_dir,
            &self.profiles_dir,
            &self.agents_dir,
            &self.tasks_dir,
            &self.recordings_dir,
            &self.human_recordings_dir,
            &self.ai_files_dir,
            &self.config_dir,
        ] {
            fs::create_dir_all(dir).map_err(|error| {
                KeresError::storage("unable to create application directory")
                    .with_context(format!("{}: {error}", dir.display()))
            })?;
        }
        Ok(())
    }

    pub fn to_dto(&self) -> Vec<PathInfoDto> {
        let locations: Vec<(&str, &Path)> = vec![
            ("data", &self.data_dir),
            ("cache", &self.cache_dir),
            ("logs", &self.log_dir),
            ("temp", &self.temp_dir),
            ("runtimes", &self.runtime_dir),
            ("profiles", &self.profiles_dir),
            ("agents", &self.agents_dir),
            ("tasks", &self.tasks_dir),
            ("recordings", &self.recordings_dir),
            ("human_recordings", &self.human_recordings_dir),
            ("ai_files", &self.ai_files_dir),
            ("config", &self.config_dir),
            ("config_file", &self.config_file),
        ];
        locations
            .into_iter()
            .map(|(name, path)| PathInfoDto {
                name: name.to_string(),
                path: path.display().to_string(),
                exists: path.exists(),
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_paths() -> StoragePaths {
        let base = tempfile::tempdir().unwrap();
        StoragePaths::from_base(
            base.path().join("data"),
            base.path().join("cache"),
            base.path().join("logs"),
            base.path().join("temp"),
        )
    }

    #[test]
    fn runtime_dir_is_nested_under_data_dir() {
        let paths = temp_paths();
        assert_eq!(paths.runtime_dir, paths.data_dir.join("runtimes"));
    }

    #[test]
    fn profiles_dir_is_nested_under_data_dir() {
        let paths = temp_paths();
        assert_eq!(paths.profiles_dir, paths.data_dir.join("profiles"));
    }

    #[test]
    fn config_file_lives_in_config_dir() {
        let paths = temp_paths();
        assert_eq!(paths.config_file, paths.config_dir.join("config.json"));
    }

    #[test]
    fn ensure_dirs_creates_all_directories() {
        let paths = temp_paths();
        paths.ensure_dirs().unwrap();
        for dir in [
            &paths.data_dir,
            &paths.cache_dir,
            &paths.log_dir,
            &paths.runtime_dir,
            &paths.profiles_dir,
            &paths.config_dir,
            &paths.recordings_dir,
        ] {
            assert!(
                dir.is_dir(),
                "expected directory {} to exist",
                dir.display()
            );
        }
    }

    #[test]
    fn to_dto_reports_existence() {
        let paths = temp_paths();
        paths.ensure_dirs().unwrap();
        let dto = paths.to_dto();
        let data = dto.iter().find(|p| p.name == "data").unwrap();
        assert!(data.exists);
        let profiles = dto.iter().find(|p| p.name == "profiles").unwrap();
        assert!(profiles.exists);
        let config_file = dto.iter().find(|p| p.name == "config_file").unwrap();
        assert!(!config_file.exists);
    }

    #[test]
    fn atomic_write_replaces_content() {
        let paths = temp_paths();
        let target = paths.data_dir.join("nested").join("file.json");
        atomic_write(&target, b"first").unwrap();
        assert_eq!(std::fs::read_to_string(&target).unwrap(), "first");
        atomic_write(&target, b"second").unwrap();
        assert_eq!(std::fs::read_to_string(&target).unwrap(), "second");
    }

    #[test]
    fn atomic_write_creates_parent_directories() {
        let paths = temp_paths();
        let target = paths.data_dir.join("a").join("b").join("file.json");
        atomic_write(&target, b"x").unwrap();
        assert!(target.exists());
    }

    #[test]
    fn atomic_write_leaves_no_temporary_files() {
        let paths = temp_paths();
        let target = paths.data_dir.join("file.json");
        atomic_write(&target, b"x").unwrap();
        let leftovers: Vec<_> =
            std::fs::read_dir(paths.data_dir.join("file.json").parent().unwrap())
                .unwrap()
                .flatten()
                .filter(|entry| entry.file_name().to_string_lossy().ends_with(".tmp"))
                .collect();
        assert!(leftovers.is_empty());
    }
}
