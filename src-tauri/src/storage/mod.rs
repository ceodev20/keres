use std::fs;
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::errors::KeresError;

pub mod workspace;

pub use workspace::{claim_legacy_default, is_valid_workspace_id, set_active_workspace};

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

/// Splits `name` into `(stem, extension)` without treating a leading dot as
/// an extension separator (`.env` is a stem, `report.tar.gz` keeps `.gz`).
fn split_file_extension(name: &str) -> (&str, &str) {
    match name.rfind('.') {
        Some(index) if index > 0 => (&name[..index], &name[index..]),
        _ => (name, ""),
    }
}

/// If a stem already ends in ` (N)`, continue from N+1 instead of producing
/// `name (1) (1)`. Directories use the same rule without extension handling.
fn split_numeric_suffix(stem: &str) -> (&str, u32) {
    if let Some(close) = stem.rfind(')') {
        if let Some(open) = stem[..close].rfind(" (") {
            let digits = &stem[open + 2..close];
            if !digits.is_empty() && digits.chars().all(|c| c.is_ascii_digit()) {
                if let Ok(value) = digits.parse::<u32>() {
                    return (&stem[..open], value.saturating_add(1));
                }
            }
        }
    }
    (stem, 1)
}

/// Returns a name that does not collide inside `dir`, using
/// `name (1).ext`, `name (2).ext`, ... and preserving the extension.
/// `is_dir` keeps dots in folder names intact. Pure over the filesystem.
pub fn unique_child_name(dir: &Path, name: &str, is_dir: bool) -> String {
    if !dir.join(name).exists() {
        return name.to_string();
    }
    let (stem, ext) = if is_dir {
        (name, "")
    } else {
        split_file_extension(name)
    };
    let (base, start) = split_numeric_suffix(stem);
    for number in start..start.saturating_add(10_000) {
        let candidate = format!("{base} ({number}){ext}");
        if !dir.join(&candidate).exists() {
            return candidate;
        }
    }
    // Extremely unlikely: fall back to a timestamped name rather than
    // overwriting an existing file.
    format!("{base} ({}){ext}", crate::runtime::model::now_millis())
}

/// `unique_child_name` for an already-joined path.
pub fn unique_path(path: &Path, is_dir: bool) -> PathBuf {
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("file");
    parent.join(unique_child_name(parent, name, is_dir))
}
/// Resolved application storage locations.
///
/// The foundation is engine-agnostic: it never assumes Chromium or Gecko.
/// Directory layouts can be extended in later stages without changing callers.
#[derive(Debug, Clone)]
pub struct StoragePaths {
    /// Workspace-scoped data root. Every profile/task/recording/etc. path is
    /// derived from this value.
    pub data_dir: PathBuf,
    /// Global app root that owns the workspace catalog, auth, runtimes, and
    /// endpoint files.
    pub app_data_dir: PathBuf,
    pub workspaces_dir: PathBuf,
    pub workspace_id: String,
    pub workspace_dir: PathBuf,
    pub cache_dir: PathBuf,
    pub log_dir: PathBuf,
    pub temp_dir: PathBuf,
    pub runtime_dir: PathBuf,
    /// Shared machine-level tools directory (lazy-downloaded FFmpeg, ADR-099).
    /// Like browser runtimes it is global, not repeated per workspace.
    pub tools_dir: PathBuf,
    pub profiles_dir: PathBuf,
    pub agents_dir: PathBuf,
    pub tasks_dir: PathBuf,
    pub recordings_dir: PathBuf,
    pub human_recordings_dir: PathBuf,
    /// Canonical workflow definitions (ADR-074). Legacy recording stores stay
    /// readable during the migration window; canonical files live here.
    pub workflows_dir: PathBuf,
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

        let active = workspace::active_workspace_id(&data_dir);
        workspace::migrate_legacy_layout(&data_dir, &active)?;
        Ok(Self::from_workspace(
            data_dir, cache_dir, log_dir, temp_dir, &active,
        ))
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

        let active = workspace::active_workspace_id(&data_dir);
        workspace::migrate_legacy_layout(&data_dir, &active)?;
        Ok(Self::from_workspace(
            data_dir,
            cache_dir,
            log_dir,
            std::env::temp_dir(),
            &active,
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
        let tools_dir = data_dir.join("tools");
        let profiles_dir = data_dir.join("profiles");
        let agents_dir = data_dir.join("agents");
        let tasks_dir = data_dir.join("tasks");
        let recordings_dir = data_dir.join("recordings");
        let human_recordings_dir = data_dir.join("human_recordings");
        let workflows_dir = data_dir.join("workflows");
        let ai_files_dir = data_dir.join("ai_files");
        let config_dir = data_dir.join("config");
        let config_file = config_dir.join("config.json");
        Self {
            app_data_dir: data_dir.clone(),
            workspaces_dir: data_dir.join("workspaces"),
            workspace_id: workspace::DEFAULT_WORKSPACE_ID.to_string(),
            workspace_dir: data_dir.clone(),
            data_dir,
            cache_dir,
            log_dir,
            temp_dir,
            runtime_dir,
            tools_dir,
            profiles_dir,
            agents_dir,
            tasks_dir,
            recordings_dir,
            human_recordings_dir,
            workflows_dir,
            ai_files_dir,
            config_dir,
            config_file,
        }
    }

    /// Builds paths for one physical workspace. `app_data_dir` is the global
    /// root; all user data lives under `workspaces/<id>`.
    pub fn from_workspace(
        app_data_dir: PathBuf,
        cache_dir: PathBuf,
        log_dir: PathBuf,
        temp_dir: PathBuf,
        workspace_id: &str,
    ) -> Self {
        let workspace_dir = app_data_dir.join("workspaces").join(workspace_id);
        let mut paths = Self::from_base(workspace_dir.clone(), cache_dir, log_dir, temp_dir);
        paths.app_data_dir = app_data_dir.clone();
        paths.workspaces_dir = app_data_dir.join("workspaces");
        paths.workspace_id = workspace_id.to_string();
        paths.workspace_dir = workspace_dir;
        // Engines and sidecars are shared across workspaces; they are not
        // repeated per tenant.
        paths.runtime_dir = app_data_dir.join("runtimes");
        paths.tools_dir = app_data_dir.join("tools");
        paths
    }

    pub fn ensure_dirs(&self) -> Result<(), KeresError> {
        for dir in [
            &self.app_data_dir,
            &self.workspaces_dir,
            &self.workspace_dir,
            &self.data_dir,
            &self.cache_dir,
            &self.log_dir,
            &self.runtime_dir,
            &self.tools_dir,
            &self.profiles_dir,
            &self.agents_dir,
            &self.tasks_dir,
            &self.recordings_dir,
            &self.human_recordings_dir,
            &self.workflows_dir,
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
            ("app_data", &self.app_data_dir),
            ("workspaces", &self.workspaces_dir),
            ("workspace", &self.workspace_dir),
            ("data", &self.data_dir),
            ("cache", &self.cache_dir),
            ("logs", &self.log_dir),
            ("temp", &self.temp_dir),
            ("runtimes", &self.runtime_dir),
            ("tools", &self.tools_dir),
            ("profiles", &self.profiles_dir),
            ("agents", &self.agents_dir),
            ("tasks", &self.tasks_dir),
            ("recordings", &self.recordings_dir),
            ("human_recordings", &self.human_recordings_dir),
            ("workflows", &self.workflows_dir),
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
    fn workspace_paths_stay_under_their_workspace_root() {
        let base = tempfile::tempdir().unwrap();
        let paths = StoragePaths::from_workspace(
            base.path().join("app"),
            base.path().join("cache"),
            base.path().join("logs"),
            base.path().join("temp"),
            "ws_client",
        );
        assert_eq!(paths.workspace_id, "ws_client");
        assert_eq!(
            paths.workspace_dir,
            base.path().join("app").join("workspaces").join("ws_client")
        );
        assert!(paths.profiles_dir.starts_with(&paths.workspace_dir));
        assert!(paths.tasks_dir.starts_with(&paths.workspace_dir));
        assert_eq!(paths.runtime_dir, base.path().join("app").join("runtimes"));
        // Shared machine-level tools (lazy FFmpeg) are global, not per workspace.
        assert_eq!(paths.tools_dir, base.path().join("app").join("tools"));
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
            &paths.tools_dir,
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
    fn unique_names_increment_and_preserve_extension() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(
            unique_child_name(dir.path(), "report.txt", false),
            "report.txt"
        );
        std::fs::write(dir.path().join("report.txt"), b"x").unwrap();
        assert_eq!(
            unique_child_name(dir.path(), "report.txt", false),
            "report (1).txt"
        );
        std::fs::write(dir.path().join("report (1).txt"), b"x").unwrap();
        assert_eq!(
            unique_child_name(dir.path(), "report.txt", false),
            "report (2).txt"
        );
        std::fs::write(dir.path().join("report (2).txt"), b"x").unwrap();
        assert_eq!(
            unique_child_name(dir.path(), "report.txt", false),
            "report (3).txt"
        );
        assert_eq!(unique_child_name(dir.path(), ".env", false), ".env");
        assert_eq!(
            unique_child_name(dir.path(), "archive.tar.gz", false),
            "archive.tar.gz"
        );
    }

    #[test]
    fn unique_names_keep_folder_dots_intact() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("v1.2")).unwrap();
        assert_eq!(unique_child_name(dir.path(), "v1.2", true), "v1.2 (1)");
    }

    #[test]
    fn unique_path_uses_the_same_rules() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("a.txt"), b"x").unwrap();
        let next = unique_path(&dir.path().join("a.txt"), false);
        assert_eq!(next.file_name().unwrap(), "a (1).txt");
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
