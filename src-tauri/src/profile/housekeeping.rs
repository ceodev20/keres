//! Browser-data cache housekeeping.
//!
//! Keres launches browsers constantly, and Chromium/Gecko write gigabytes of
//! regenerable junk while running: HTTP caches, GPU/code caches, metrics
//! logs, crash reports. Nothing reclaimed it, so a busy machine eventually
//! fails builds and runs with "no space on device" (observed live: 2 GiB of
//! `.pma` metrics logs from automation launches).
//!
//! The sweep deletes ALLOWLISTED regenerable names only, and only under
//! Keres-managed profile `browser-data` directories (a directory counts as a
//! profile when it holds `metadata/profile.json` — anything else in the
//! profiles root is left alone). Cookies, local storage, sessions,
//! preferences, extensions, and every unlisted name are never touched.
//! Best-effort throughout: locked or unreadable files are skipped and
//! counted, never fatal. Runs at startup (see `lib.rs` setup) and on demand
//! through the `profiles_housekeeping_sweep` IPC command.

use std::path::Path;

/// Regenerable directory names removed wholesale under each Chromium data
/// dir (`Default`, `Profile N`, …). All are pure caches/metrics/reports or
/// auto re-downloaded component data — never user data.
const CHROMIUM_CACHE_DIRS: &[&str] = &[
    "Cache",
    "Code Cache",
    "GPUCache",
    "DawnGraphiteCache",
    "DawnWebGPUCache",
    "Download Service",
    "ShaderCache",
    "GrShaderCache",
    "GPUPersistentCache",
    "BrowserMetrics",
    "Crashpad",
    "Safe Browsing",
    "component_crx_cache",
    "extensions_crx_cache",
    "segmentation_platform",
    "OptimizationGuideModelsManifest",
    "optimization_guide_model_store",
];

/// Nested cache paths (relative to a Chromium data dir) removed wholesale.
const CHROMIUM_NESTED_CACHE_DIRS: &[&str] =
    &["Service Worker/CacheStorage", "Service Worker/ScriptCache"];

/// Regenerable directory names removed wholesale under a Gecko data dir.
/// Same contract as above: caches/metrics/auto-fetched data only.
const GECKO_CACHE_DIRS: &[&str] = &[
    "cache2",
    "shader-cache",
    "ShaderCache",
    "GrShaderCache",
    "GPUPersistentCache",
    "crashes",
    "minidumps",
    "datareporting",
    "saved-telemetry-pings",
    "thumbnails",
    "startupCache",
    "safebrowsing",
    "jumpListCache",
    "BrowserMetrics",
    "Crashpad",
    "component_crx_cache",
    "extensions_crx_cache",
];

/// Loose-file patterns removed at a data dir's top level (metrics logs,
/// debug logs, crash dumps — never databases or preferences).
const LOOSE_FILE_SUFFIXES: &[&str] = &[".dmp", ".log", ".pma"];

/// What one sweep did. Serializable for the IPC surface.
#[derive(Debug, Clone, Default, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HousekeepingReport {
    pub profiles_scanned: usize,
    pub entries_removed: usize,
    pub bytes_reclaimed: u64,
    pub skipped: usize,
}

impl HousekeepingReport {
    pub fn is_empty(&self) -> bool {
        self.entries_removed == 0
    }
}

/// Human-sized byte counts for logs and UI ("2.1 GiB", "340 KiB").
pub fn format_bytes(bytes: u64) -> String {
    const UNITS: &[&str] = &["B", "KiB", "MiB", "GiB", "TiB"];
    let mut value = bytes as f64;
    let mut unit = UNITS[0];
    for next in &UNITS[1..] {
        if value < 1024.0 {
            break;
        }
        value /= 1024.0;
        unit = next;
    }
    if unit == "B" {
        format!("{bytes} B")
    } else {
        format!("{value:.1} {unit}")
    }
}

/// Sweep every Keres-managed profile under `profiles_root`. Never fails:
/// unreadable roots scan as zero profiles.
pub fn sweep_profile_caches(profiles_root: &Path) -> HousekeepingReport {
    let mut report = HousekeepingReport::default();
    let entries = match std::fs::read_dir(profiles_root) {
        Ok(entries) => entries,
        Err(_) => return report,
    };
    for entry in entries.flatten() {
        let dir = entry.path();
        if !dir.is_dir() {
            continue;
        }
        // Only Keres-managed profiles: a metadata descriptor must exist.
        // Anything else (stray downloads, foreign checkouts) is untouched.
        if !dir.join("metadata").join("profile.json").is_file() {
            continue;
        }
        let browser_data = dir.join("browser-data");
        if !browser_data.is_dir() {
            continue;
        }
        report.profiles_scanned += 1;
        sweep_browser_data(&browser_data, &mut report);
    }
    report
}

fn sweep_browser_data(browser_data: &Path, report: &mut HousekeepingReport) {
    // Engine layouts differ: Gecko keeps caches at the data root (cache2,
    // startupCache, …) while Chromium keeps them one level down (Default,
    // Profile N, …). Sweep the root AND each child dir so neither layout's
    // caches are missed.
    sweep_data_dir(browser_data, report);
    let entries = match std::fs::read_dir(browser_data) {
        Ok(entries) => entries,
        Err(_) => {
            report.skipped += 1;
            return;
        }
    };
    for entry in entries.flatten() {
        let data_dir = entry.path();
        if data_dir.is_dir() {
            sweep_data_dir(&data_dir, report);
        }
    }
}

/// Remove allowlisted regenerable entries directly inside `dir`: cache dir
/// names, nested cache paths, and loose crash/metric/debug files. Anything
/// else — databases, preferences, storage, sessions, extensions — is
/// untouched.
fn sweep_data_dir(dir: &Path, report: &mut HousekeepingReport) {
    for cache in CHROMIUM_CACHE_DIRS.iter().chain(GECKO_CACHE_DIRS.iter()) {
        remove_dir_all(&dir.join(cache), report);
    }
    for nested in CHROMIUM_NESTED_CACHE_DIRS {
        remove_dir_all(&dir.join(nested), report);
    }
    if let Ok(files) = std::fs::read_dir(dir) {
        for file in files.flatten() {
            let path = file.path();
            if !path.is_file() {
                continue;
            }
            if let Some(name) = file.file_name().to_str() {
                if LOOSE_FILE_SUFFIXES
                    .iter()
                    .any(|suffix| name.ends_with(suffix))
                {
                    remove_file(&path, report);
                }
            }
        }
    }
}

fn dir_size_bytes(dir: &Path) -> u64 {
    let mut total = 0u64;
    let mut stack = vec![dir.to_path_buf()];
    while let Some(current) = stack.pop() {
        let entries = match std::fs::read_dir(&current) {
            Ok(entries) => entries,
            Err(_) => continue,
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else if let Ok(metadata) = entry.metadata() {
                total = total.saturating_add(metadata.len());
            }
        }
    }
    total
}

fn remove_dir_all(dir: &Path, report: &mut HousekeepingReport) {
    if !dir.exists() {
        return;
    }
    // Symlinks/junctions are never followed: a link here is removed as a
    // link only when it is not a directory (dirs go through the size walk,
    // which would otherwise escape the profile).
    if let Ok(metadata) = std::fs::symlink_metadata(dir) {
        if metadata.file_type().is_symlink() {
            report.skipped += 1;
            return;
        }
    }
    let bytes = dir_size_bytes(dir);
    match std::fs::remove_dir_all(dir) {
        Ok(()) => {
            report.entries_removed += 1;
            report.bytes_reclaimed = report.bytes_reclaimed.saturating_add(bytes);
        }
        Err(_) => report.skipped += 1,
    }
}

fn remove_file(path: &Path, report: &mut HousekeepingReport) {
    let bytes = std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);
    match std::fs::remove_file(path) {
        Ok(()) => {
            report.entries_removed += 1;
            report.bytes_reclaimed = report.bytes_reclaimed.saturating_add(bytes);
        }
        Err(_) => report.skipped += 1,
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    fn make_profile(root: &Path, id: &str) -> PathBuf {
        let dir = root.join(id);
        std::fs::create_dir_all(dir.join("metadata")).unwrap();
        std::fs::write(dir.join("metadata").join("profile.json"), "{}").unwrap();
        let data = dir.join("browser-data").join("Default");
        std::fs::create_dir_all(&data).unwrap();
        data
    }

    fn write_sized(path: &Path, bytes: usize) {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).unwrap();
        }
        std::fs::write(path, vec![7u8; bytes]).unwrap();
    }

    #[test]
    fn sweep_removes_caches_and_keeps_user_data() {
        let root = tempfile::tempdir().unwrap();
        let data = make_profile(root.path(), "profile_1");
        // Regenerable junk.
        write_sized(&data.join("Cache").join("a.bin"), 1024);
        write_sized(&data.join("Code Cache").join("b.bin"), 2048);
        write_sized(&data.join("BrowserMetrics").join("m-1.pma"), 4096);
        write_sized(&data.join("Service Worker/CacheStorage/x.dat"), 512);
        write_sized(&data.join("cache2/entries/c.dat"), 256);
        write_sized(&data.join("crash.dmp"), 128);
        // User data that must survive.
        write_sized(&data.join("Cookies"), 64);
        write_sized(&data.join("Preferences"), 64);
        write_sized(&data.join("Local Storage/leveldb/0001.ldb"), 64);

        let report = sweep_profile_caches(root.path());
        assert_eq!(report.profiles_scanned, 1);
        assert!(report.bytes_reclaimed >= 1024 + 2048 + 4096 + 512 + 256 + 128);
        assert!(!data.join("Cache").exists());
        assert!(!data.join("BrowserMetrics").exists());
        assert!(!data.join("Service Worker/CacheStorage").exists());
        assert!(!data.join("cache2").exists());
        assert!(!data.join("crash.dmp").exists());
        assert!(data.join("Cookies").is_file());
        assert!(data.join("Preferences").is_file());
        assert!(data.join("Local Storage/leveldb/0001.ldb").is_file());
    }

    #[test]
    fn sweep_covers_gecko_caches_at_data_root() {
        // Gecko keeps cache2/startupCache/… directly under browser-data (no
        // Default/ subdir). The sweep must not miss that layout.
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("profile_g");
        std::fs::create_dir_all(dir.join("metadata")).unwrap();
        std::fs::write(dir.join("metadata").join("profile.json"), "{}").unwrap();
        let data = dir.join("browser-data");
        write_sized(&data.join("cache2/entries/c.dat"), 1024);
        write_sized(&data.join("startupCache/s.bin"), 2048);
        write_sized(&data.join("safebrowsing/sb.bin"), 512);
        write_sized(&data.join("CrashpadMetrics-active.pma"), 256);
        write_sized(&data.join("cookies.sqlite"), 64);
        write_sized(&data.join("places.sqlite"), 64);
        write_sized(&data.join("storage/default/x.sqlite"), 64);

        let report = sweep_profile_caches(root.path());
        assert_eq!(report.profiles_scanned, 1);
        assert!(report.bytes_reclaimed >= 1024 + 2048 + 512 + 256);
        assert!(!data.join("cache2").exists());
        assert!(!data.join("startupCache").exists());
        assert!(!data.join("safebrowsing").exists());
        assert!(!data.join("CrashpadMetrics-active.pma").exists());
        assert!(data.join("cookies.sqlite").is_file());
        assert!(data.join("places.sqlite").is_file());
        assert!(data.join("storage/default/x.sqlite").is_file());
    }

    #[test]
    fn foreign_dirs_without_metadata_are_untouched() {
        let root = tempfile::tempdir().unwrap();
        let foreign = root.path().join("not-a-profile");
        write_sized(&foreign.join("browser-data/Default/Cache/a.bin"), 100);
        let report = sweep_profile_caches(root.path());
        assert_eq!(report.profiles_scanned, 0);
        assert!(foreign.join("browser-data/Default/Cache/a.bin").is_file());
    }

    #[test]
    fn missing_root_scans_as_zero() {
        let report = sweep_profile_caches(Path::new("/definitely/not/here"));
        assert_eq!(report.profiles_scanned, 0);
        assert!(report.is_empty());
    }

    #[test]
    fn format_bytes_uses_binary_units() {
        assert_eq!(format_bytes(0), "0 B");
        assert_eq!(format_bytes(512), "512 B");
        assert_eq!(format_bytes(2048), "2.0 KiB");
        assert_eq!(format_bytes(2 * 1024 * 1024 * 1024), "2.0 GiB");
    }
}
