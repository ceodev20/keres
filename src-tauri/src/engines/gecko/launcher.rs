//! Gecko launch command construction.
//!
//! Firefox's remote agent is controlled through the flags proven against a real
//! 153.x instance:
//!
//! ```text
//! firefox.exe --profile <dir> -no-remote --remote-debugging-port <port> -headless <startup_url>
//! ```
//!
//! `-no-remote` prevents the new instance from handing off to an already
//! running Firefox (which would leave Keres controlling nothing), and
//! `MOZ_CRASHREPORTER_DISABLE=1` keeps crash reporting from spawning its own
//! UI from headless sessions.

use std::path::PathBuf;
use std::process::Command;

pub(crate) use crate::engines::common::ports::pick_free_port;

/// Everything needed to build a Firefox launch command.
#[derive(Debug, Clone)]
pub struct LaunchSpec {
    pub executable: PathBuf,
    pub profile_dir: PathBuf,
    pub port: u16,
    pub headless: bool,
    pub startup_url: Option<String>,
}

const DEFAULT_STARTUP_URL: &str = "about:blank";

/// Builds the process command for a Gecko launch.
pub fn build_launch_command(spec: &LaunchSpec) -> Command {
    let mut command = Command::new(&spec.executable);
    command.arg("--profile").arg(&spec.profile_dir);
    command.arg("-no-remote");
    command
        .arg("--remote-debugging-port")
        .arg(spec.port.to_string());
    if spec.headless {
        command.arg("-headless");
    }
    // Cloud interactive Gecko profiles restore their previous tab set
    // (`browser.startup.page=3`). Passing a positional URL as well makes
    // Firefox append an extra blank/start tab on every launch. The runner
    // navigates the existing active tab through Ctrl+L instead.
    let cloud_interactive = std::env::var_os("KERES_INTERACTIVE_SESSION").is_some()
        && std::env::var_os("KERES_CLOUD_RUNNER").is_some();
    if !cloud_interactive {
        command.arg(spec.startup_url.as_deref().unwrap_or(DEFAULT_STARTUP_URL));
    }
    command.env("MOZ_CRASHREPORTER_DISABLE", "1");
    command
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec(port: u16) -> LaunchSpec {
        LaunchSpec {
            executable: PathBuf::from("firefox.exe"),
            profile_dir: PathBuf::from("C:\\profiles\\p1"),
            port,
            headless: true,
            startup_url: None,
        }
    }

    fn args(command: &Command) -> Vec<String> {
        command
            .get_args()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect()
    }

    #[test]
    fn launch_command_uses_profile_and_no_remote() {
        let command = build_launch_command(&spec(9222));
        let args = args(&command);
        assert!(args
            .windows(2)
            .any(|pair| { pair[0] == "--profile" && pair[1] == "C:\\profiles\\p1" }));
        assert!(args.contains(&"-no-remote".to_string()));
    }

    #[test]
    fn launch_command_sets_debug_port_and_headless() {
        let command = build_launch_command(&spec(9333));
        let args = args(&command);
        assert!(args
            .windows(2)
            .any(|pair| { pair[0] == "--remote-debugging-port" && pair[1] == "9333" }));
        assert!(args.contains(&"-headless".to_string()));
    }

    #[test]
    fn launch_command_defaults_startup_url() {
        let command = build_launch_command(&spec(9222));
        assert_eq!(
            args(&command).last().map(String::as_str),
            Some("about:blank")
        );
    }

    #[test]
    fn launch_command_appends_startup_url() {
        let mut launch = spec(9222);
        launch.startup_url = Some("https://example.com".to_string());
        let command = build_launch_command(&launch);
        assert_eq!(
            args(&command).last().map(String::as_str),
            Some("https://example.com")
        );
    }

    #[test]
    fn launch_command_disables_crash_reporter() {
        let command = build_launch_command(&spec(9222));
        assert_eq!(
            command
                .get_envs()
                .find(|(key, _)| *key == "MOZ_CRASHREPORTER_DISABLE"),
            Some(("MOZ_CRASHREPORTER_DISABLE".as_ref(), Some("1".as_ref())))
        );
    }
}
