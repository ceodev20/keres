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

    // WebDriver behavior is native Chromium state: `--enable-automation` sets
    // `navigator.webdriver = true` (the honest disclosure the automation preset
    // wants). On a stock launch without that switch `navigator.webdriver` is
    // already `false`, so nothing extra is passed for masked environments —
    // `--disable-blink-features=AutomationControlled` would be redundant AND
    // triggers Chrome's "unsupported command-line flag" warning bar.
    if environment.behavior.navigator_webdriver {
        command.arg("--enable-automation");
    }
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
    fn automation_preset_discloses_webdriver() {
        let mut manifest = manifest();
        manifest.behavior.navigator_webdriver = true;
        let mut command = command();
        apply_environment(&mut command, &manifest);
        let args = args(&command);
        assert!(args.contains(&"--enable-automation".to_string()));
        assert!(!args.iter().any(|arg| arg.contains("AutomationControlled")));
    }
}
