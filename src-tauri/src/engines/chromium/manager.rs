//! Chromium runtime discovery and status.
//!
//! The manager owns the chromium runtime directory layout:
//!
//! ```text
//! <runtime_dir>/chromium/
//! ├── manifest.json        (written by the installer; Stage 4 acquisition)
//! ├── downloads/           (verified archives, transient)
//! ├── versions/<version>/  (installed runtime trees)
//! └── scratch/<runtime_id>/ (throwaway user-data dirs for profile-less runtimes)
//! ```
//!
//! Resolution order is explicit and never guesses:
//!
//! 1. `KERES_CHROMIUM_PATH` environment override (for development/testing),
//! 2. a managed installation under `versions/` (Stage 4 acquisition),
//! 3. a discovered system Chromium-family browser (Chrome/Chromium/Edge).

use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::engines::chromium::acquisition;
use crate::engines::{EngineStatus, ResolvedExecutable, RuntimeSource};
use crate::errors::KeresError;
use crate::runtime::model::Engine;

pub use crate::engines::EngineInstallResult;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChromiumCandidate {
    pub id: String,
    pub label: String,
    pub version: String,
    pub executable: String,
    pub source: String,
    pub recommended: bool,
}

#[derive(Clone)]
pub struct ChromiumRuntimeManager {
    runtime_dir: PathBuf,
}

impl ChromiumRuntimeManager {
    pub fn new(runtime_dir: PathBuf) -> Self {
        Self { runtime_dir }
    }

    /// The root directory under which the chromium runtime layout lives.
    pub fn runtime_dir(&self) -> &Path {
        &self.runtime_dir
    }

    /// Root of the managed chromium installation tree.
    pub fn chromium_root(&self) -> PathBuf {
        self.runtime_dir().join("chromium")
    }

    /// Directory holding installed runtime versions.
    pub fn versions_dir(&self) -> PathBuf {
        self.chromium_root().join("versions")
    }

    /// Throwaway user-data directory for a profile-less runtime. Cleaned up by
    /// the provider once the runtime stops.
    pub fn scratch_dir(&self, runtime_id: &str) -> PathBuf {
        self.chromium_root().join("scratch").join(runtime_id)
    }

    /// Directory holding the PID records of spawned runtimes (Stage 15 orphan
    /// sweep). Lives beside the per-runtime scratch directories.
    pub fn pid_file_dir(&self) -> PathBuf {
        self.chromium_root().join("scratch")
    }

    /// Best-effort IPC-safe status for the frontend.
    pub fn status(&self) -> EngineStatus {
        match self.resolve_executable() {
            Ok(resolved) => EngineStatus {
                engine: Engine::Chromium,
                provider: "chromium".to_string(),
                source: resolved.source.to_string(),
                version: Some(resolved.version),
                executable: Some(resolved.path.display().to_string()),
            },
            Err(_) => EngineStatus {
                engine: Engine::Chromium,
                provider: "chromium".to_string(),
                source: "none".to_string(),
                version: None,
                executable: None,
            },
        }
    }

    /// Resolves an executable following the documented order: environment
    /// override, managed installation, then a discovered system browser.
    pub fn resolve_executable(&self) -> Result<ResolvedExecutable, KeresError> {
        if let Some(path) = std::env::var_os("KERES_CHROMIUM_PATH") {
            let path = PathBuf::from(path);
            if !path.is_file() {
                return Err(KeresError::engine_runtime_unavailable(format!(
                    "KERES_CHROMIUM_PATH points to {} which is not a file",
                    path.display()
                )));
            }
            // The cloud image knows its packaged Chromium version even when
            // the wrapper cannot answer `--version` in this sandbox. Prefer
            // that pin instead of failing discovery.
            let version = std::env::var("KERES_CHROMIUM_VERSION")
                .ok()
                .map(|value| value.trim().to_string())
                .filter(|value| !value.is_empty())
                .map(Ok)
                .unwrap_or_else(|| crate::engines::chromium::version::detect_version(&path))?;
            return Ok(ResolvedExecutable {
                path,
                version,
                source: RuntimeSource::EnvOverride,
            });
        }

        if let Some(resolved) = self.discover_managed() {
            return Ok(resolved);
        }

        if let Some(resolved) = self.discover_system() {
            return Ok(resolved);
        }

        Err(KeresError::engine_runtime_unavailable(
            "no Chromium runtime is installed and none was found on this system; \
             run engine_install or set KERES_CHROMIUM_PATH",
        ))
    }

    pub fn candidates(&self) -> Vec<ChromiumCandidate> {
        let mut out = Vec::new();
        if let Some(managed) = self.discover_managed() {
            out.push(ChromiumCandidate {
                id: "managed".to_string(),
                label: "Keres Chromium".to_string(),
                version: managed.version,
                executable: managed.path.display().to_string(),
                source: "managed".to_string(),
                recommended: true,
            });
        }
        if let Some(path) = std::env::var_os("KERES_CHROMIUM_PATH").map(PathBuf::from) {
            if path.is_file() {
                let version = std::env::var("KERES_CHROMIUM_VERSION")
                    .ok()
                    .filter(|value| !value.trim().is_empty())
                    .or_else(|| system_version(&path))
                    .unwrap_or_else(|| "unknown".to_string());
                let executable = std::fs::canonicalize(&path).unwrap_or(path);
                if !out
                    .iter()
                    .any(|item| Path::new(&item.executable) == executable.as_path())
                {
                    out.push(ChromiumCandidate {
                        id: "env".to_string(),
                        label: "Configured Chromium".to_string(),
                        version,
                        executable: executable.display().to_string(),
                        source: "env".to_string(),
                        recommended: false,
                    });
                }
            }
        }
        for (id, label, candidate) in system_chromium_entries() {
            if !candidate.is_file() {
                continue;
            }
            let canonical = std::fs::canonicalize(&candidate).unwrap_or(candidate);
            if out
                .iter()
                .any(|item| Path::new(&item.executable) == canonical.as_path())
            {
                continue;
            }
            let Some(version) = system_version(&canonical) else {
                continue;
            };
            out.push(ChromiumCandidate {
                id: id.to_string(),
                label: label.to_string(),
                version,
                executable: canonical.display().to_string(),
                source: "system".to_string(),
                recommended: false,
            });
        }
        out
    }

    pub fn resolve_candidate(&self, id: &str) -> Result<ResolvedExecutable, KeresError> {
        let normalized = id.trim().to_ascii_lowercase();
        if normalized.is_empty() || normalized == "automatic" || normalized == "recommended" {
            let candidates = self.candidates();
            let chosen = candidates
                .iter()
                .find(|item| item.recommended)
                .or_else(|| candidates.first())
                .ok_or_else(|| {
                    KeresError::engine_runtime_unavailable(
                        "no Chromium runtime is installed and none was found on this system",
                    )
                })?;
            return self.resolve_candidate(&chosen.id);
        }
        if normalized == "managed" {
            return self.discover_managed().ok_or_else(|| {
                KeresError::engine_runtime_unavailable(
                    "Keres Chromium is not installed; install it or choose a detected browser",
                )
            });
        }
        if normalized == "env" {
            let path = std::env::var_os("KERES_CHROMIUM_PATH")
                .map(PathBuf::from)
                .ok_or_else(|| {
                    KeresError::engine_runtime_unavailable("KERES_CHROMIUM_PATH is not set")
                })?;
            if !path.is_file() {
                return Err(KeresError::engine_runtime_unavailable(
                    "the configured Chromium executable does not exist",
                ));
            }
            let version = system_version(&path).unwrap_or_else(|| "unknown".to_string());
            return Ok(ResolvedExecutable {
                path,
                version,
                source: RuntimeSource::EnvOverride,
            });
        }
        for (candidate_id, label, path) in system_chromium_entries() {
            if candidate_id != normalized || !path.is_file() {
                continue;
            }
            let version = system_version(&path).ok_or_else(|| {
                KeresError::engine_runtime_unavailable(format!(
                    "{label} was found but its version could not be read"
                ))
            })?;
            return Ok(ResolvedExecutable {
                path,
                version,
                source: RuntimeSource::System,
            });
        }
        Err(KeresError::engine_runtime_unavailable(format!(
            "the selected Chromium browser `{id}` is no longer available"
        )))
    }

    /// Finds the newest installed managed runtime whose executable exists.
    fn discover_managed(&self) -> Option<ResolvedExecutable> {
        let versions = acquisition::scan_installed_versions(&self.versions_dir());
        let (reported, executable) = versions.into_iter().next()?;
        let version =
            crate::engines::chromium::version::detect_version(&executable).unwrap_or(reported);
        Some(ResolvedExecutable {
            path: executable,
            version,
            source: RuntimeSource::Managed,
        })
    }

    /// Installs (or upgrades to) the latest stable Chrome for Testing runtime.
    /// Explicit, user-triggered, and off the UI thread.
    pub fn install(&self) -> Result<EngineInstallResult, KeresError> {
        acquisition::install_chromium(&self.chromium_root())
    }

    /// The latest stable Chrome for Testing version (Stage 17 update check).
    pub fn latest_version(&self) -> Result<String, KeresError> {
        acquisition::latest_stable_version()
    }

    /// Rolls the managed runtime back to the previous installed version by
    /// quarantining the newest (non-destructive).
    pub fn rollback(&self) -> Result<String, KeresError> {
        let installed = acquisition::scan_installed_versions(&self.versions_dir());
        crate::engines::common::updates::quarantine_newest_version(
            &self.versions_dir(),
            &installed,
            Engine::Chromium,
        )
    }

    /// Searches well-known system locations for a Chromium-family browser.
    fn discover_system(&self) -> Option<ResolvedExecutable> {
        for candidate in system_chromium_candidates() {
            if candidate.is_file() {
                if let Some(version) = system_version(&candidate) {
                    return Some(ResolvedExecutable {
                        path: candidate,
                        version,
                        source: RuntimeSource::System,
                    });
                }
            }
        }
        None
    }
}

/// Best version available for a discovered system browser.
///
/// On Windows the installed version is read from the registry, which never
/// spawns the browser. That matters: a browser already running on the system
/// can block `chrome.exe --version` indefinitely, so spawning the binary is
/// only a fallback for browsers without registry metadata (e.g. Chromium
/// builds) and for non-Windows platforms.
fn system_version(candidate: &Path) -> Option<String> {
    #[cfg(target_os = "windows")]
    if let Some(version) = windows_registry_version(candidate) {
        return Some(version);
    }
    crate::engines::chromium::version::detect_version(candidate).ok()
}

/// Reads the installed version of a branded Chromium-family browser from the
/// Windows registry (e.g. `HKCU\Software\Google\Chrome\BLBeacon\version`).
/// Returns `None` for builds without registry metadata or non-Windows.
#[cfg(target_os = "windows")]
fn windows_registry_version(candidate: &Path) -> Option<String> {
    use std::process::Command;

    let file_name = candidate.file_name().and_then(|name| name.to_str())?;
    let has_component = |name: &str| {
        candidate
            .components()
            .any(|component| component.as_os_str() == name)
    };
    let product = match file_name {
        "chrome.exe" if has_component("Google") => "Google\\Chrome",
        "msedge.exe" if has_component("Microsoft") => "Microsoft\\Edge",
        _ => return None,
    };

    for hive in [
        "HKCU\\Software",
        "HKLM\\Software",
        "HKLM\\Software\\WOW6432Node",
    ] {
        let key = format!("{hive}\\{product}\\BLBeacon");
        let Ok(output) = Command::new("reg")
            .args(["query", key.as_str(), "/v", "version"])
            .output()
        else {
            continue;
        };
        if !output.status.success() {
            continue;
        }
        if let Some(version) = extract_registry_version(&String::from_utf8_lossy(&output.stdout)) {
            return Some(version);
        }
    }
    None
}

/// Parses the value out of `reg query` output, e.g.
/// `    version    REG_SZ    151.0.7922.138`.
#[cfg(any(target_os = "windows", test))]
fn extract_registry_version(output: &str) -> Option<String> {
    for line in output.lines() {
        if !line.contains("version") {
            continue;
        }
        if let Some(value) = line.split_whitespace().nth(2) {
            if !value.is_empty() && value.chars().all(|c| c.is_ascii_digit() || c == '.') {
                return Some(value.to_string());
            }
        }
    }
    None
}

/// Well-known Chromium-family browser locations, most likely first.
fn system_chromium_candidates() -> Vec<PathBuf> {
    system_chromium_entries()
        .into_iter()
        .map(|(_, _, path)| path)
        .collect()
}

fn system_chromium_entries() -> Vec<(&'static str, &'static str, PathBuf)> {
    let mut entries: Vec<(&'static str, &'static str, PathBuf)> = Vec::new();

    #[cfg(target_os = "windows")]
    {
        use std::env;
        let mut push = |id: &'static str, label: &'static str, root: PathBuf, relative: &str| {
            entries.push((id, label, root.join(relative)));
        };
        if let Some(local) = env::var_os("LOCALAPPDATA") {
            let base = PathBuf::from(local);
            push(
                "chrome",
                "Google Chrome",
                base.join("Google").join("Chrome").join("Application"),
                "chrome.exe",
            );
            push(
                "edge",
                "Microsoft Edge",
                base.join("Microsoft").join("Edge").join("Application"),
                "msedge.exe",
            );
            push(
                "chromium",
                "Chromium",
                base.join("Chromium").join("Application"),
                "chrome.exe",
            );
            push(
                "brave",
                "Brave",
                base.join("BraveSoftware")
                    .join("Brave-Browser")
                    .join("Application"),
                "brave.exe",
            );
        }
        for var in ["PROGRAMFILES", "PROGRAMFILES(X86)"] {
            if let Some(program_files) = env::var_os(var) {
                let base = PathBuf::from(program_files);
                push(
                    "chrome",
                    "Google Chrome",
                    base.join("Google").join("Chrome").join("Application"),
                    "chrome.exe",
                );
                push(
                    "edge",
                    "Microsoft Edge",
                    base.join("Microsoft").join("Edge").join("Application"),
                    "msedge.exe",
                );
                push(
                    "brave",
                    "Brave",
                    base.join("BraveSoftware")
                        .join("Brave-Browser")
                        .join("Application"),
                    "brave.exe",
                );
            }
        }
    }

    #[cfg(target_os = "macos")]
    {
        entries.push((
            "chrome",
            "Google Chrome",
            PathBuf::from("/Applications/Google Chrome.app/Contents/MacOS/Google Chrome"),
        ));
        entries.push((
            "edge",
            "Microsoft Edge",
            PathBuf::from("/Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge"),
        ));
        entries.push((
            "chromium",
            "Chromium",
            PathBuf::from("/Applications/Chromium.app/Contents/MacOS/Chromium"),
        ));
        entries.push((
            "brave",
            "Brave",
            PathBuf::from("/Applications/Brave Browser.app/Contents/MacOS/Brave Browser"),
        ));
    }

    #[cfg(target_os = "linux")]
    {
        for (id, label, names) in [
            (
                "chrome",
                "Google Chrome",
                &["google-chrome", "google-chrome-stable"][..],
            ),
            (
                "chromium",
                "Chromium",
                &["chromium", "chromium-browser"][..],
            ),
            (
                "edge",
                "Microsoft Edge",
                &["microsoft-edge", "microsoft-edge-stable"][..],
            ),
            ("brave", "Brave", &["brave-browser", "brave"][..]),
        ] {
            for name in names {
                entries.push((id, label, PathBuf::from("/usr/bin").join(name)));
            }
        }
    }

    entries
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_manager() -> (ChromiumRuntimeManager, tempfile::TempDir) {
        let temp = tempfile::tempdir().unwrap();
        (
            ChromiumRuntimeManager::new(temp.path().join("runtimes")),
            temp,
        )
    }

    #[test]
    fn runtime_dir_is_nested_under_root() {
        let (manager, _temp) = temp_manager();
        assert_eq!(
            manager.versions_dir(),
            manager.runtime_dir().join("chromium").join("versions")
        );
    }

    #[test]
    fn scratch_dir_is_scoped_to_runtime_id() {
        let (manager, _temp) = temp_manager();
        assert_eq!(
            manager.scratch_dir("rt_1"),
            manager
                .runtime_dir()
                .join("chromium")
                .join("scratch")
                .join("rt_1")
        );
    }

    #[test]
    fn status_reports_none_when_nothing_resolvable() {
        // Force resolution to fail deterministically: the env override is
        // consulted before system discovery, so pointing it at a missing
        // binary makes this hermetic regardless of installed browsers.
        let _guard = crate::engines::chromium::test_support::EnvGuard::set(
            "KERES_CHROMIUM_PATH",
            "definitely-not-a-real-chrome-binary",
        );
        let (manager, _temp) = temp_manager();
        let status = manager.status();
        assert_eq!(status.engine, Engine::Chromium);
        assert_eq!(status.provider, "chromium");
        assert_eq!(status.source, "none");
    }

    #[test]
    fn resolve_without_runtime_is_structured_error() {
        let _guard = crate::engines::chromium::test_support::EnvGuard::set(
            "KERES_CHROMIUM_PATH",
            "definitely-not-a-real-chrome-binary",
        );
        let (manager, _temp) = temp_manager();
        let error = manager.resolve_executable().unwrap_err();
        assert_eq!(error.code, "ENGINE_RUNTIME_UNAVAILABLE");
        assert_eq!(error.category, crate::errors::ErrorCategory::Engine);
    }

    #[test]
    fn system_candidates_are_never_empty() {
        assert!(!system_chromium_candidates().is_empty());
    }

    #[test]
    fn parses_registry_version_value() {
        let output = "HKEY_CURRENT_USER\\Software\\Google\\Chrome\\BLBeacon\n    version    REG_SZ    151.0.7922.138\n";
        assert_eq!(
            extract_registry_version(output).as_deref(),
            Some("151.0.7922.138")
        );
    }

    #[test]
    fn registry_parse_ignores_missing_value() {
        assert_eq!(extract_registry_version("ERROR: no such key"), None);
    }
}
