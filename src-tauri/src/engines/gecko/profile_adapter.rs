//! Gecko profile preparation.
//!
//! Firefox writes its per-profile state into the profile directory. Before a
//! managed launch Keres writes a small, allowlisted `user.js` that keeps the
//! instance deterministic and silent:
//!
//! - disables auto-update and first-run/onboarding flows,
//! - disables telemetry and data reporting,
//! - avoids restoring a crashed session on a managed (headless) instance.
//!
//! The pref list is deliberately small and safe. It is written with an atomic
//! replace so a crash mid-write cannot corrupt an existing profile.

use std::fs;
use std::path::Path;

use crate::engines::gecko::environment::environment_prefs;
use crate::errors::KeresError;
use crate::fingerprint::manifest::EnvironmentManifest;

/// (pref name, raw JavaScript literal value). Quoted strings are written with
/// their quotes included so values render as `user_pref("name", "value");`.
pub const GECKO_PROFILE_PREFS: &[(&str, &str)] = &[
    ("app.update.auto", "false"),
    ("app.update.enabled", "false"),
    ("browser.aboutwelcome.enabled", "false"),
    ("browser.shell.checkDefaultBrowser", "false"),
    ("browser.startup.homepage_override.mstone", "\"ignore\""),
    ("startup.homepage_welcome_url", "\"about:blank\""),
    ("startup.homepage_welcome_url.additional", "\"\""),
    ("toolkit.telemetry.enabled", "false"),
    ("datareporting.policy.dataSubmissionEnabled", "false"),
    ("browser.sessionstore.resume_from_crash", "false"),
];

/// Writes the managed `user.js` into `profile_dir`, creating it if needed.
/// An optional environment manifest adds its translateable prefs (Stage 7).
pub fn write_profile_prefs(
    profile_dir: &Path,
    environment: Option<&EnvironmentManifest>,
) -> Result<(), KeresError> {
    fs::create_dir_all(profile_dir).map_err(|error| {
        KeresError::engine_startup_failed(format!(
            "unable to create profile directory {}: {error}",
            profile_dir.display()
        ))
    })?;
    let mut contents = String::from("// Keres-managed preferences (Gecko runtime).\n");
    for (name, value) in GECKO_PROFILE_PREFS {
        contents.push_str(&format!("user_pref(\"{name}\", {value});\n"));
    }
    if let Some(environment) = environment {
        for (name, value) in environment_prefs(environment) {
            contents.push_str(&format!("user_pref(\"{name}\", {value});\n"));
        }
    }
    crate::storage::atomic_write(&profile_dir.join("user.js"), contents.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_allowlisted_user_js() {
        let temp = tempfile::tempdir().unwrap();
        let profile_dir = temp.path().join("profiles").join("p1");
        write_profile_prefs(&profile_dir, None).unwrap();

        let user_js = std::fs::read_to_string(profile_dir.join("user.js")).unwrap();
        assert!(user_js.contains("user_pref(\"app.update.enabled\", false);"));
        assert!(user_js.contains("user_pref(\"browser.sessionstore.resume_from_crash\", false);"));
        assert!(user_js.contains("user_pref(\"startup.homepage_welcome_url\", \"about:blank\");"));
        for (name, _) in GECKO_PROFILE_PREFS {
            assert!(user_js.contains(name), "missing pref {name}");
        }
    }

    #[test]
    fn writes_environment_prefs_when_present() {
        use crate::fingerprint::model::sample_model;
        let temp = tempfile::tempdir().unwrap();
        let profile_dir = temp.path().join("profiles").join("p1");
        let manifest = EnvironmentManifest::from(&sample_model());
        write_profile_prefs(&profile_dir, Some(&manifest)).unwrap();

        let user_js = std::fs::read_to_string(profile_dir.join("user.js")).unwrap();
        assert!(user_js.contains("user_pref(\"intl.locale.requested\""));
        assert!(user_js.contains("\\\"en-US\\\""));
    }

    #[test]
    fn pref_list_has_no_duplicate_names() {
        let mut names: Vec<&str> = GECKO_PROFILE_PREFS.iter().map(|(name, _)| *name).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), GECKO_PROFILE_PREFS.len());
    }
}
