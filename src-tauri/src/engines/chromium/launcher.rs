//! Chromium launch command construction.
//!
//! Every argument Keres passes to Chromium is listed here explicitly. Nothing
//! is guessed and nothing is inherited from a default profile. Arguments not on
//! the allowlist are a mistake.

use std::path::PathBuf;
use std::process::Command;

use crate::engines::chromium::environment;
use crate::fingerprint::manifest::EnvironmentManifest;

pub(crate) use crate::engines::common::ports::pick_free_port;

/// Arguments always passed. They keep a fresh Chromium quiet, stable, and
/// automation-friendly without touching user preferences.
pub const CHROMIUM_LAUNCH_ARGS: &[&str] = &[
    "--no-first-run",
    "--no-default-browser-check",
    "--disable-background-networking",
    "--disable-component-update",
    "--no-service-autorun",
    "--no-pings",
    "--disable-default-apps",
    // Never offer session restore after an unclean shutdown (crash, taskkill,
    // orphan cleanup). The restore bubble can resurrect stale windows on top
    // of the fresh launch — a visible flash-then-close before the real window
    // settles. Keres owns crash recovery through explicit relaunch instead.
    "--disable-session-crashed-bubble",
    // `--disable-gpu` forces software rendering. On machines with no usable GPU
    // (VMs, remote/headless hosts, basic display adapters) the GPU process
    // crashes at startup or when a heavy page loads, which takes down the whole
    // browser mid-automation. Software compositing (SwiftShader) is reliable
    // everywhere and is what mature automation runners pass by default.
    "--disable-gpu",
    // `--disable-gpu-compositing` is the second half of the same fix. With
    // only `--disable-gpu`, Chromium still runs a GPU process for the viz
    // compositor; on a host where that process cannot start (no adapter,
    // sandboxed service) it dies with "GPU process exited unexpectedly" and
    // `Page.captureScreenshot` then HANGS FOREVER — the page is alive, but
    // every screenshot times out. Found live: a Keres-driven Chromium on a
    // GPU-less host answered Runtime.evaluate instantly and never answered a
    // screenshot. Disabling GPU compositing removes the dependency entirely,
    // so screenshots always come back.
    "--disable-gpu-compositing",
    // Ad-heavy pages load many iframes, each defaulting to its own renderer
    // process; on memory-constrained hosts that exhausts RAM and the browser's
    // services start crashing mid-run. Capping renderer processes keeps memory
    // bounded. Site isolation stays enabled (the cap bounds process COUNT, it
    // does not disable isolation), so this is a documented memory tradeoff,
    // not a security downgrade.
    "--renderer-process-limit=2",
];

pub struct LaunchSpec {
    pub executable: PathBuf,
    pub user_data_dir: PathBuf,
    pub port: u16,
    pub headless: bool,
    pub proxy: Option<String>,
    pub startup_url: Option<String>,
    /// The profile's browser environment (Stage 7). `None` for profile-less
    /// runtimes and legacy launches.
    pub environment: Option<EnvironmentManifest>,
    /// True when the binary is the Keres-managed Chrome-for-Testing runtime.
    /// CfT shows a non-removable "Chrome for Testing … only for automation
    /// testing" branding banner; CfT ≥ v121 honors `--disable-infobars`
    /// (a flag regular Chrome does not implement) to suppress it along with
    /// any other non-interactive infobar. Gated to managed CfT only so a
    /// user-supplied system Chrome never receives a flag it doesn't know.
    pub chrome_for_testing: bool,
}

/// Builds the launch command from a spec. The devtools port is bound to
/// loopback only, and `--remote-allow-origins` restricts WebSocket clients to
/// Keres itself.
pub fn build_launch_command(spec: &LaunchSpec) -> Command {
    let mut command = Command::new(&spec.executable);
    command.args(CHROMIUM_LAUNCH_ARGS);
    // Edge de-elevates by relaunching itself when started from an elevated
    // Windows process. The process Keres spawned then exits successfully while
    // the real browser lives under a new PID, which looks like a startup
    // failure before CDP ever appears. Keep the launched process as the
    // browser; Edge also needs its compat-layer relaunch suppressed.
    #[cfg(target_os = "windows")]
    if !spec.chrome_for_testing {
        command.arg("--do-not-de-elevate");
        let is_edge = spec
            .executable
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| name.eq_ignore_ascii_case("msedge.exe"));
        if is_edge {
            command.arg("--edge-skip-compat-layer-relaunch");
        }
    }
    // The managed cloud runner is a container running Chromium as an
    // unprivileged user without user-namespace privileges; the sandbox and
    // /dev/shm defaults make launches fail there. Desktop keeps both.
    if std::env::var_os("KERES_CLOUD_RUNNER").is_some() {
        command.arg("--no-sandbox");
        command.arg("--disable-dev-shm-usage");
        // The container has no usable user-namespace sandbox, so
        // `--no-sandbox` is required and Chromium shows an "unsupported
        // command-line flag" infobar over every page. `--test-type` suppresses
        // that automation infobar; it does not enable the sandbox.
        command.arg("--test-type");
    }
    let interactive = std::env::var_os("KERES_INTERACTIVE_SESSION").is_some();
    let cloud_runner = std::env::var_os("KERES_CLOUD_RUNNER").is_some();
    let mobile = std::env::var("KERES_INTERACTIVE_MOBILE").as_deref() == Ok("1");
    let cloud_interactive = interactive && cloud_runner;
    if interactive {
        command.arg("--restore-last-session");
    }
    command
        .arg(format!("--user-data-dir={}", spec.user_data_dir.display()))
        .arg(format!("--remote-debugging-port={}", spec.port))
        .arg("--remote-debugging-address=127.0.0.1")
        .arg(format!(
            "--remote-allow-origins=http://127.0.0.1:{}",
            spec.port
        ));
    if spec.headless {
        command.arg("--headless=new");
    }
    if spec.chrome_for_testing {
        // Suppresses CfT's branding banner ("Chrome for Testing … only for
        // automation testing") and any other non-interactive infobar. CfT-only
        // flag (regular Chrome doesn't implement it) — see LaunchSpec.
        command.arg("--disable-infobars");
    }
    if let Some(proxy) = &spec.proxy {
        command.arg(format!("--proxy-server={proxy}"));
    }
    if !interactive {
        if let Some(url) = &spec.startup_url {
            command.arg(url);
        }
    }
    if let Some(environment) = &spec.environment {
        environment::apply_environment(&mut command, environment);
    }
    if cloud_interactive {
        let (width, height) = crate::display::interactive_screen_size();
        let scale = crate::display::interactive_device_scale_factor();
        command.arg(format!("--window-size={width},{height}"));
        command.arg(format!("--force-device-scale-factor={scale}"));
        if mobile {
            // Keep the native Chromium toolbar/tabs/omnibox visible so Keres
            // does not need to duplicate a browser menu bar over Selkies.
            // Touch-friendly, always-visible scrollbars for phone sessions.
            // The default Linux overlay scrollbar is too thin to tap/drag.
            command.arg("--disable-features=OverlayScrollbar");
        }
    }
    command
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec(port: u16) -> LaunchSpec {
        LaunchSpec {
            executable: PathBuf::from("chrome"),
            user_data_dir: PathBuf::from(r"C:\profiles\profile_1\browser-data"),
            port,
            headless: false,
            proxy: None,
            startup_url: None,
            environment: None,
            chrome_for_testing: false,
        }
    }

    #[test]
    fn launch_command_contains_allowlisted_arguments() {
        let command = build_launch_command(&spec(9222));
        let args: Vec<String> = command
            .get_args()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect();
        for expected in [
            "--no-first-run",
            "--no-default-browser-check",
            "--disable-background-networking",
            "--disable-component-update",
            "--disable-gpu",
            "--disable-session-crashed-bubble",
            "--renderer-process-limit=2",
            "--remote-debugging-address=127.0.0.1",
            "--remote-debugging-port=9222",
            "--remote-allow-origins=http://127.0.0.1:9222",
            r"--user-data-dir=C:\profiles\profile_1\browser-data",
        ] {
            assert!(args.contains(&expected.to_string()), "missing {expected}");
        }
    }

    #[test]
    fn launch_command_adds_headless_and_proxy() {
        let mut launch = spec(9222);
        launch.headless = true;
        launch.proxy = Some("socks5://127.0.0.1:1080".to_string());
        let command = build_launch_command(&launch);
        let args: Vec<String> = command
            .get_args()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect();
        assert!(args.contains(&"--headless=new".to_string()));
        assert!(args.contains(&"--proxy-server=socks5://127.0.0.1:1080".to_string()));
    }

    #[test]
    fn launch_command_appends_startup_url() {
        let mut launch = spec(9222);
        launch.startup_url = Some("https://example.com".to_string());
        let command = build_launch_command(&launch);
        let args: Vec<String> = command
            .get_args()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect();
        assert_eq!(args.last().map(String::as_str), Some("https://example.com"));
    }

    #[test]
    fn launch_command_applies_environment_when_present() {
        use crate::fingerprint::model::sample_model;
        let mut launch = spec(9222);
        launch.environment = Some(EnvironmentManifest::from(&sample_model()));
        let command = build_launch_command(&launch);
        let args: Vec<String> = command
            .get_args()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect();
        assert!(args.contains(&"--lang=en-US".to_string()));
        assert!(args.contains(&"--window-size=1920,1080".to_string()));
        assert!(!args.iter().any(|arg| arg.starts_with("--user-agent=")));
    }

    #[test]
    fn managed_cft_suppresses_the_branding_banner() {
        // Chrome-for-Testing shows a non-removable "Chrome for Testing …
        // only for automation testing" banner; CfT ≥ v121 honors
        // `--disable-infobars` to suppress it (a flag regular Chrome does
        // not implement — hence gated to the managed runtime).
        let mut launch = spec(9222);
        launch.chrome_for_testing = true;
        let command = build_launch_command(&launch);
        let args: Vec<String> = command
            .get_args()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect();
        assert!(args.contains(&"--disable-infobars".to_string()));
    }

    #[test]
    fn system_chrome_never_receives_cft_only_flags() {
        let command = build_launch_command(&spec(9222));
        let args: Vec<String> = command
            .get_args()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect();
        assert!(!args.iter().any(|arg| arg == "--disable-infobars"));
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn edge_launch_prevents_de_elevation_relaunch() {
        let mut edge = spec(9222);
        edge.executable =
            PathBuf::from(r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe");
        let command = build_launch_command(&edge);
        let args: Vec<String> = command
            .get_args()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect();
        assert!(args.contains(&"--do-not-de-elevate".to_string()));
        assert!(args.contains(&"--edge-skip-compat-layer-relaunch".to_string()));
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn managed_cft_does_not_get_elevation_flags() {
        let mut managed = spec(9222);
        managed.chrome_for_testing = true;
        let command = build_launch_command(&managed);
        let args: Vec<String> = command
            .get_args()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect();
        assert!(!args.iter().any(|arg| arg == "--do-not-de-elevate"));
    }
}
