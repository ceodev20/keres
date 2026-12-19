//! One workspace-scoped downloads directory shared by every browser engine.

use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

fn slot() -> &'static Mutex<Option<PathBuf>> {
    static DIR: OnceLock<Mutex<Option<PathBuf>>> = OnceLock::new();
    DIR.get_or_init(|| Mutex::new(None))
}

/// Sets the folder every browser download is written into.
pub fn set_downloads_dir(dir: PathBuf) {
    if let Ok(mut current) = slot().lock() {
        *current = Some(dir);
    }
}

/// Returns the configured Downloads folder, if any.
pub fn downloads_dir() -> Option<PathBuf> {
    slot().lock().ok().and_then(|current| current.clone())
}

/// Creates the configured folder when needed.
pub fn ensure_downloads_dir() -> std::io::Result<Option<PathBuf>> {
    let Some(dir) = downloads_dir() else {
        return Ok(None);
    };
    std::fs::create_dir_all(&dir)?;
    Ok(Some(dir))
}

/// Adds the Gecko download preferences to an existing `user.js`.
pub fn append_gecko_download_prefs(
    profile_dir: &Path,
    downloads_dir: &Path,
) -> std::io::Result<()> {
    let user_js = profile_dir.join("user.js");
    let mut contents = std::fs::read_to_string(&user_js).unwrap_or_default();
    let quoted = serde_json::to_string(&downloads_dir.display().to_string())
        .unwrap_or_else(|_| "\"\"".to_string());
    contents.push_str("user_pref(\"browser.download.folderList\", 2);\n");
    contents.push_str(&format!("user_pref(\"browser.download.dir\", {quoted});\n"));
    contents.push_str("user_pref(\"browser.download.useDownloadDir\", true);\n");
    contents.push_str("user_pref(\"browser.download.manager.showWhenStarting\", false);\n");
    contents.push_str("user_pref(\"browser.download.start_downloads_in_tmp_dir\", false);\n");
    contents
        .push_str("user_pref(\"browser.download.always_ask_before_handling_new_types\", false);\n");
    std::fs::write(user_js, contents)
}

/// Writes the Chromium profile preferences that route every download.
pub fn write_chromium_download_prefs(
    user_data_dir: &Path,
    downloads_dir: &Path,
) -> std::io::Result<()> {
    let default = user_data_dir.join("Default");
    std::fs::create_dir_all(&default)?;
    let path = default.join("Preferences");
    let mut root: serde_json::Value = std::fs::read_to_string(&path)
        .ok()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_else(|| serde_json::json!({}));
    if !root.is_object() {
        root = serde_json::json!({});
    }
    let object = root.as_object_mut().expect("object");
    let download = object
        .entry("download")
        .or_insert_with(|| serde_json::json!({}));
    if !download.is_object() {
        *download = serde_json::json!({});
    }
    let download = download.as_object_mut().expect("object");
    download.insert(
        "default_directory".to_string(),
        serde_json::Value::String(downloads_dir.display().to_string()),
    );
    download.insert(
        "prompt_for_download".to_string(),
        serde_json::Value::Bool(false),
    );
    download.insert(
        "directory_upgrade".to_string(),
        serde_json::Value::Bool(true),
    );
    download.insert(
        "safebrowsing.enabled".to_string(),
        serde_json::Value::Bool(true),
    );
    let bytes = serde_json::to_vec_pretty(&root)
        .map_err(|error| std::io::Error::new(std::io::ErrorKind::Other, error))?;
    std::fs::write(&path, bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gecko_prefs_point_at_the_workspace_folder() {
        let temp = tempfile::tempdir().unwrap();
        let profile = temp.path().join("profile");
        std::fs::create_dir_all(&profile).unwrap();
        let downloads = temp.path().join("Downloads");
        append_gecko_download_prefs(&profile, &downloads).unwrap();
        let text = std::fs::read_to_string(profile.join("user.js")).unwrap();
        assert!(text.contains("browser.download.folderList"));
        assert!(text.contains("browser.download.useDownloadDir"));
        assert!(text.contains("Downloads"));
    }

    #[test]
    fn chromium_prefs_route_downloads() {
        let temp = tempfile::tempdir().unwrap();
        let profile = temp.path().join("browser-data");
        let downloads = temp.path().join("Downloads");
        write_chromium_download_prefs(&profile, &downloads).unwrap();
        let raw = std::fs::read_to_string(profile.join("Default").join("Preferences")).unwrap();
        let parsed: serde_json::Value = serde_json::from_str(&raw).unwrap();
        assert_eq!(
            parsed["download"]["default_directory"],
            serde_json::Value::String(downloads.display().to_string())
        );
        assert_eq!(parsed["download"]["prompt_for_download"], false);
    }
}
