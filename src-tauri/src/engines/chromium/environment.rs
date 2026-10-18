//! Chromium environment translation (Stage 7).
//!
//! Translates a profile's `EnvironmentManifest` into Chromium launch arguments
//! and environment variables. This is the honest boundary: only what a stock
//! Chromium can represent through launch flags is applied. Everything else
//! (canvas, fonts, graphics) stays untouched and is reported `Unsupported` in
//! the capability matrix and audit.
//!
//! The list of applied arguments is deliberately small and allowlisted.

use std::process::Command;

use crate::fingerprint::manifest::EnvironmentManifest;

/// Applies the manifest to a launch command. A `None` manifest changes nothing;
/// a manifest only ever applies the values Chromium can honestly represent.
pub fn apply_environment(command: &mut Command, environment: &EnvironmentManifest) {
    // Locale: `--lang` sets both the UI and Accept-Language to the primary
    // language, which keeps `navigator.language` coherent with the identity.
    if !environment.locale.language.is_empty() {
        command.arg(format!("--lang={}", environment.locale.language));
        if !environment.locale.preferences.is_empty() {
            command.arg(format!(
                "--accept-lang={}",
                environment.locale.preferences.join(",")
            ));
        }
    }

    // A declared user agent is honored only when it is set explicitly; stock
    // environments keep it `None` so Chromium presents its real UA.
    if let Some(user_agent) = &environment.browser.user_agent {
        command.arg(format!("--user-agent={user_agent}"));
    }

    // Screen: `--window-size` drives the initial viewport (and inner
    // dimensions). `screen.width/height` cannot be claimed on stock Chromium.
    if environment.display.width > 0 && environment.display.height > 0 {
        command.arg(format!(
            "--window-size={},{}",
            environment.display.width, environment.display.height
        ));
    }

    // Timezone: the `TZ` variable is honored by Chromium's Intl on POSIX
    // platforms; on Windows the OS timezone wins. Harmless to set everywhere.
    if !environment.timezone.is_empty() {
        command.env("TZ", &environment.timezone);
    }

    // WebDriver behavior is deliberately NOT translated (Stage 30, ADR-007
    // amendment). Stock Chromium couples `navigator.webdriver = true` to the
    // `--enable-automation` switch, and that switch summons a permanent
    // "Chrome is being controlled by automated test software" infobar — the
    // testing text that confuses users. Keres ships a clean, user-facing
    // browser, so the switch is never passed: stock Chromium presents
    // `navigator.webdriver = false`, the same posture Camoufox always had.
    // A stored `true` declaration (legacy Automation environments, explicit
    // Custom overrides) is ignored at launch and reported `Unsupported` by
    // the capability matrix and audit — never silently claimed, never
    // half-applied. `--disable-blink-features=AutomationControlled` stays out
    // for the same reason: it triggers Chrome's "unsupported command-line
    // flag" warning bar.
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fingerprint::model::sample_model;

    fn manifest() -> EnvironmentManifest {
        EnvironmentManifest::from(&sample_model())
    }

    fn command() -> Command {
        Command::new("chrome")
    }

    fn args(command: &Command) -> Vec<String> {
        command
            .get_args()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect()
    }

    #[test]
    fn applies_language_and_accept_language() {
        let mut command = command();
        apply_environment(&mut command, &manifest());
        let args = args(&command);
        assert!(args.contains(&"--lang=en-US".to_string()));
        assert!(args.contains(&"--accept-lang=en-US,en".to_string()));
    }

    #[test]
    fn applies_window_size() {
        let mut command = command();
        apply_environment(&mut command, &manifest());
        let args = args(&command);
        assert!(args.contains(&"--window-size=1920,1080".to_string()));
    }

    #[test]
    fn applies_timezone_environment_variable() {
        let mut command = command();
        apply_environment(&mut command, &manifest());
        let envs: Vec<_> = command
            .get_envs()
            .filter_map(|(key, value)| {
                value.map(|value| {
                    (
                        key.to_string_lossy().into_owned(),
                        value.to_string_lossy().into_owned(),
                    )
                })
            })
            .collect();
        assert!(envs.contains(&("TZ".to_string(), "America/New_York".to_string())));
    }

    #[test]
    fn does_not_override_user_agent_by_default() {
        let mut command = command();
        apply_environment(&mut command, &manifest());
        let args = args(&command);
        assert!(!args.iter().any(|arg| arg.starts_with("--user-agent=")));
    }

    #[test]
    fn honors_explicit_user_agent() {
        let mut manifest = manifest();
        manifest.browser.user_agent = Some("KeresTest/1.0".to_string());
        let mut command = command();
        apply_environment(&mut command, &manifest);
        let args = args(&command);
        assert!(args.contains(&"--user-agent=KeresTest/1.0".to_string()));
    }

    #[test]
    fn masks_webdriver_by_default() {
        // Stock Chromium reports `navigator.webdriver = false` without any
        // automation switch, so a masked environment must add nothing.
        let mut command = command();
        apply_environment(&mut command, &manifest());
        let args = args(&command);
        assert!(!args.contains(&"--enable-automation".to_string()));
        assert!(!args.iter().any(|arg| arg.contains("AutomationControlled")));
    }

    #[test]
    fn automation_preset_stays_clean() {
        // Stage 30: even a stored disclosure declaration must not summon the
        // testing infobar. The declaration is reported Unsupported by the
        // matrix and audit; the launch stays a clean browser.
        let mut manifest = manifest();
        manifest.behavior.navigator_webdriver = true;
        let mut command = command();
        apply_environment(&mut command, &manifest);
        let args = args(&command);
        assert!(!args.contains(&"--enable-automation".to_string()));
        assert!(!args.iter().any(|arg| arg.contains("AutomationControlled")));
    }

    #[test]
    fn full_launch_never_carries_testing_ui_flags() {
        // Regression guard for the visible browser: no flag Keres passes may
        // summon the "controlled by automated test software" infobar (from
        // `--enable-automation`) or the "unsupported command-line flag"
        // warning bar (from `--disable-blink-features=AutomationControlled`
        // and friends). This holds for every preset, including automation.
        use crate::engines::chromium::launcher::build_launch_command;
        use crate::engines::chromium::launcher::LaunchSpec;
        use std::path::PathBuf;
        for webdriver in [false, true] {
            let mut manifest = manifest();
            manifest.behavior.navigator_webdriver = webdriver;
            let spec = LaunchSpec {
                executable: PathBuf::from("chrome"),
                user_data_dir: PathBuf::from(r"C:\profiles\profile_1\browser-data"),
                port: 9222,
                headless: false,
                proxy: None,
                startup_url: None,
                environment: Some(manifest),
                // The suppression flag is orthogonal to the testing-UI ban:
                // it hides CfT's own branding banner, never automation state.
                chrome_for_testing: true,
            };
            let command = build_launch_command(&spec);
            let args = args(&command);
            assert!(
                !args.contains(&"--enable-automation".to_string()),
                "testing infobar flag present: {args:?}"
            );
            assert!(
                !args.iter().any(|arg| arg.contains("AutomationControlled")),
                "warning-bar flag present: {args:?}"
            );
        }
    }

    #[test]
    fn pinned_windows_presents_windows_ua_on_any_host() {
        use crate::fingerprint::generator::EnvironmentGenerator;
        use crate::fingerprint::model::{client_hints_platform_for, navigator_platform_for};
        use crate::profile::model::ProfileEngine;
        let model = EnvironmentGenerator::new()
            .generate_with_os(
                "environment_pin",
                "pin-seed-1",
                crate::profile::model::ProfileEnvironment::Standard,
                ProfileEngine::Chromium,
                Some("windows"),
            )
            .unwrap();
        let manifest = EnvironmentManifest::from(&model);
        assert_eq!(manifest.os.effective_platform(), "windows");
        let mut command = command();
        apply_environment(&mut command, &manifest);
        let args = args(&command);
        let ua = args
            .iter()
            .find(|arg| arg.starts_with("--user-agent="))
            .expect("pinned OS must emit a coherent user agent");
        assert!(ua.contains("Windows NT"), "unexpected UA: {ua}");
        assert_eq!(
            client_hints_platform_for(manifest.os.effective_platform()),
            "Windows"
        );
        assert_eq!(
            navigator_platform_for(manifest.os.effective_platform()),
            "Win32"
        );
    }

    #[test]
    fn pinned_linux_hints_are_linux() {
        use crate::fingerprint::generator::EnvironmentGenerator;
        use crate::fingerprint::model::{client_hints_platform_for, navigator_platform_for};
        use crate::profile::model::ProfileEngine;
        let model = EnvironmentGenerator::new()
            .generate_with_os(
                "environment_pin",
                "pin-seed-2",
                crate::profile::model::ProfileEnvironment::Standard,
                ProfileEngine::Chromium,
                Some("linux"),
            )
            .unwrap();
        let manifest = EnvironmentManifest::from(&model);
        assert_eq!(
            client_hints_platform_for(manifest.os.effective_platform()),
            "Linux"
        );
        assert_eq!(
            navigator_platform_for(manifest.os.effective_platform()),
            "Linux x86_64"
        );
    }
}
