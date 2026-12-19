//! Headless cloud runner (Stage 31B, ADR-060).
//!
//! The runner is PID 1 inside the pre-baked image. It claims one job at a
//! time, installs the encrypted profile bundle, executes the task through the
//! same Core the Desktop and CLI use, reports the result, and exits. Exiting
//! is the sleep signal: the provider stops billing.
//!
//! It does not implement a second browser lifecycle, a second task system,
//! or a provider API. All execution goes through `CliCore` and `TaskManager`.

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use sha2::{Digest, Sha256};
use zeroize::Zeroizing;

use crate::cli::core::CliCore;
#[cfg(target_os = "linux")]
use crate::display::interactive_screen_size;
use crate::errors::{ErrorCategory, KeresError};
use crate::network::credential_store::{
    CredentialStore, InMemoryCredentialStore, KeyringCredentialStore, LayeredCredentialStore,
};
use crate::storage::StoragePaths;
use crate::tasks::model::{AttemptStatus, TaskStatus};

use super::client::{CloudClient, CloudClientConfig};
use super::control_server::{start_control_server, FocusProbe};
use super::model::{ClaimedJob, JobResult};
use super::sync;
use crate::session::model::SessionOwner;

pub const RUNNER_VERSION: &str = env!("CARGO_PKG_VERSION");
const DEFAULT_MAX_JOB_MINUTES: u64 = 15;

/// Entry point used by the `keres-runner` binary.
pub fn run_from_env() -> i32 {
    match run() {
        Ok(()) => 0,
        Err(error) => {
            log::error!("keres-runner failed: {} ({})", error.code, error.message);
            eprintln!("keres-runner: {} ({})", error.message, error.code);
            1
        }
    }
}

fn run() -> Result<(), KeresError> {
    let control_url = env_required("KERES_CONTROL_URL")?;
    let enroll_token = std::env::var("KERES_ENROLL_TOKEN")
        .ok()
        .filter(|value| !value.trim().is_empty());
    let machine_token = match enroll_token.clone() {
        Some(token) => token,
        None => env_required("KERES_MACHINE_TOKEN")?,
    };
    let machine_id = std::env::var("KERES_MACHINE_ID").unwrap_or_else(|_| "byo".to_string());
    let mode = std::env::var("KERES_MODE").unwrap_or_else(|_| {
        if enroll_token.is_some() {
            "byo".to_string()
        } else {
            "scheduled".to_string()
        }
    });
    let image_version =
        std::env::var("KERES_IMAGE_VERSION").unwrap_or_else(|_| RUNNER_VERSION.into());
    let max_job_minutes = std::env::var("KERES_MAX_JOB_MINUTES")
        .ok()
        .and_then(|value| value.parse::<u64>().ok())
        .unwrap_or(DEFAULT_MAX_JOB_MINUTES)
        .clamp(1, 120);

    let client = Arc::new(CloudClient::new(CloudClientConfig {
        control_url,
        machine_token,
        machine_id: machine_id.clone(),
    })?);

    let mut display = start_virtual_display(&mode);
    let result = match mode.as_str() {
        "sync" => {
            client.ready(RUNNER_VERSION, &image_version)?;
            Ok(())
        }
        "interactive" => interactive_mode(&client, &image_version, &machine_id, display.vnc_ready),
        "scheduled" => scheduled_loop(&client, &image_version, max_job_minutes),
        "byo" => byo_loop(&client, &image_version, max_job_minutes),
        "always_on" => always_on_loop(&client, &image_version),
        other => Err(cloud_error(
            "CLOUD_MODE_UNSUPPORTED",
            &format!("unknown runner mode `{other}`"),
        )),
    };
    display.stop();
    result
}

fn interactive_mode(
    client: &Arc<CloudClient>,
    image_version: &str,
    machine_id: &str,
    vnc_ready: bool,
) -> Result<(), KeresError> {
    let session_id = std::env::var("KERES_SESSION_ID").unwrap_or_default();
    let result = interactive_mode_inner(client, image_version, machine_id, vnc_ready);
    if let Err(error) = &result {
        if !session_id.is_empty() {
            report_session_phase_error(client, &session_id, "failed", &error.code, &error.message);
        }
        log::error!(
            "cloud interactive failed code={} message={}",
            error.code,
            error.message
        );
        eprintln!(
            "cloud_runner_interactive_failed code={} message={}",
            error.code, error.message
        );
    }
    result
}

fn interactive_mode_inner(
    client: &Arc<CloudClient>,
    image_version: &str,
    _machine_id: &str,
    vnc_ready: bool,
) -> Result<(), KeresError> {
    client.ready(RUNNER_VERSION, image_version)?;
    let session_id = std::env::var("KERES_SESSION_ID").unwrap_or_default();
    report_session_phase(client, &session_id, "booting");
    let bundle_key = std::env::var("KERES_BUNDLE_KEY")
        .ok()
        .filter(|value| !value.is_empty())
        .map(Zeroizing::new);

    let mut provider_keys: Vec<(String, String)> = Vec::new();
    if let Some(path) = std::env::var("KERES_BUNDLE_DOWNLOAD_PATH")
        .ok()
        .filter(|value| !value.is_empty())
    {
        let bundle_path = std::env::temp_dir().join("interactive.kbundle");
        client.download_bundle(&path, &bundle_path)?;
        let report = sync::install_bundle(&bundle_path, bundle_key.as_ref())?;
        provider_keys = report.provider_keys;
        let _ = std::fs::remove_file(&bundle_path);
    }
    report_session_phase(client, &session_id, "bundle_installed");

    // The control plane stops interactive machines with SIGTERM/SIGINT. Treat
    // that as "close the browser gracefully" rather than letting the container
    // kill Chromium mid-write. The interactive loop notices this flag within
    // two seconds, stops the profile (SIGTERM + bounded wait), then exits.
    let shutdown = Arc::new(AtomicBool::new(false));
    #[cfg(unix)]
    {
        for signal in [signal_hook::consts::SIGINT, signal_hook::consts::SIGTERM] {
            let _ = signal_hook::flag::register(signal, Arc::clone(&shutdown));
        }
    }

    let profile_id = std::env::var("KERES_PROFILE_ID").unwrap_or_else(|_| "default".to_string());
    #[cfg(target_os = "linux")]
    let login_url = std::env::var("KERES_LOGIN_URL").unwrap_or_else(|_| "about:blank".to_string());
    // Launch the selected profile through the same Core the scheduled runs
    // use. This is what makes the choice real: Chromium profiles launch
    // Chromium, Camoufox profiles launch Camoufox with their environment and
    // proxy, and every profile keeps its own persistent browser-data.
    std::env::set_var("KERES_INTERACTIVE_SESSION", "1");
    let core = core_with_provider_keys(&provider_keys)?;
    let descriptor = core.profiles.get(&profile_id)?;
    if descriptor.engine == crate::profile::model::ProfileEngine::Camoufox {
        if let Some(entry) = core.engines.get(crate::runtime::model::Engine::Camoufox) {
            if entry.manager.status().source == "none" {
                entry.manager.install()?;
            }
        }
    }
    let mut children: Vec<Child> = Vec::new();
    // Interactive cloud sessions always need a visible browser window.
    // Headless processes connect to noVNC as an empty black screen.
    // Camoufox/Gecko first cold starts can be slower than a warm desktop, so
    // give every interactive launch a larger readiness window.
    std::env::set_var("KERES_INTERACTIVE_STARTUP_TIMEOUT_MS", "90000");
    std::env::set_var("KERES_CAMOUFOX_STARTUP_TIMEOUT_MS", "90000");
    if matches!(
        descriptor.engine,
        crate::profile::model::ProfileEngine::Gecko
            | crate::profile::model::ProfileEngine::Camoufox
    ) {
        // The managed container has no usable user-namespace sandbox, same
        // reason Chromium launches with --no-sandbox there. Keep the browser
        // process alive in a headed X11 session and never inherit headless mode.
        std::env::set_var("MOZ_DISABLE_CONTENT_SANDBOX", "1");
        std::env::set_var("MOZ_DISABLE_GMP_SANDBOX", "1");
        std::env::set_var("MOZ_DISABLE_RDD_SANDBOX", "1");
        // IMPORTANT: Firefox treats even MOZ_HEADLESS=0 as "headless enabled"
        // because it checks whether the variable is present. Remove it fully
        // so Gecko always creates a real X11 window in Cloud sessions.
        std::env::remove_var("MOZ_HEADLESS");
        // The virtual display has no GPU/DRI and no Wayland compositor.
        std::env::set_var("GDK_BACKEND", "x11");
        std::env::set_var("MOZ_ENABLE_WAYLAND", "0");
        std::env::set_var("LIBGL_ALWAYS_SOFTWARE", "1");
    }
    #[cfg(target_os = "linux")]
    {
        // Bare Xtigervnc/Xvfb has no window manager: Gecko-family windows can
        // stay unmapped or unfocused, which noVNC renders as a black screen.
        // A decoration-free openbox maps/focuses them and makes sizing reliable.
        set_root_background();
        children.push(spawn_tool(
            "openbox",
            &["--sm-disable", "--config-file", "/etc/keres-openbox.xml"],
        )?);
        std::thread::sleep(Duration::from_millis(500));
        if children[0].try_wait().ok().flatten().is_some()
            || !wait_for_window_manager(Duration::from_secs(5))
        {
            return Err(cloud_error(
                "CLOUD_BROWSER_WM_UNAVAILABLE",
                "the virtual display window manager did not start",
            ));
        }
    }
    report_session_phase(client, &session_id, "browser_starting");
    core.profiles.launch_headed(&profile_id)?;
    report_session_phase(client, &session_id, "browser_ready");
    if let Ok(paths) = StoragePaths::resolve_headless() {
        match super::portable_state::load(&paths, &profile_id) {
            Ok(Some(state)) => {
                if let Err(error) = super::portable_state::apply_to_core(&core, &profile_id, &state)
                {
                    log::warn!("cloud_portable_state_apply_failed {}", error.message);
                } else {
                    log::info!(
                        "cloud_portable_state_applied cookies={} origins={}",
                        state.cookies.len(),
                        state.origins.len()
                    );
                }
            }
            Ok(None) => {}
            Err(error) => log::warn!("cloud_portable_state_unreadable {}", error.message),
        }
    }

    report_session_phase(client, &session_id, "vnc_starting");
    if !vnc_ready {
        children.push(spawn_tool(
            "x11vnc",
            &[
                "-display",
                ":99",
                "-nopw",
                "-forever",
                "-shared",
                "-localhost",
                "-rfbport",
                "5900",
            ],
        )?);
    }
    children.push(spawn_tool(
        "websockify",
        &["--web", "/usr/share/novnc", "6081", "127.0.0.1:5900"],
    )?);
    children.push(spawn_tool(
        "nginx",
        &["-c", "/etc/nginx/keres.conf", "-g", "daemon off;"],
    )?);
    for port in [5900u16, 6081, 6080] {
        if !wait_for_local_port(port, std::time::Duration::from_secs(20)) {
            return Err(cloud_error(
                "CLOUD_INTERACTIVE_VNC_UNAVAILABLE",
                &format!("the remote screen service did not open port {port}"),
            ));
        }
    }
    #[cfg(target_os = "linux")]
    {
        fit_visible_browser_window(Duration::from_secs(60))?;
        let login_url = login_url.clone();
        std::thread::spawn(move || open_login_url(&login_url));
    }

    let focus_session = start_focus_probe(&core, &profile_id);
    start_control_server(focus_session.as_ref().map(|(probe, _)| Arc::clone(probe)));
    report_session_phase(client, &session_id, "ready");

    let max_minutes = std::env::var("KERES_MAX_INTERACTIVE_MINUTES")
        .ok()
        .and_then(|value| value.parse::<u64>().ok())
        .unwrap_or(30)
        .clamp(1, 120);
    let deadline = now_ms() + max_minutes * 60_000;
    let mut result = Ok(());
    while now_ms() < deadline {
        if shutdown.load(Ordering::Relaxed) {
            log::info!("interactive cloud browser close requested");
            eprintln!("cloud_runner_interactive_close");
            break;
        }
        for _ in 0..4 {
            if shutdown.load(Ordering::Relaxed) {
                break;
            }
            std::thread::sleep(Duration::from_millis(250));
        }
        if shutdown.load(Ordering::Relaxed) {
            log::info!("interactive cloud browser close requested");
            eprintln!("cloud_runner_interactive_close");
            break;
        }
        for child in &mut children {
            match child.try_wait() {
                Ok(Some(status)) => {
                    result = Err(cloud_error(
                        "CLOUD_INTERACTIVE_TOOL_EXITED",
                        &format!("interactive tool exited with {status}"),
                    ));
                    break;
                }
                Ok(None) => {}
                Err(error) => {
                    result = Err(cloud_error(
                        "CLOUD_INTERACTIVE_TOOL_FAILED",
                        &error.to_string(),
                    ));
                    break;
                }
            }
        }
        if result.is_err() {
            break;
        }
    }
    for child in &mut children {
        let _ = child.kill();
        let _ = child.wait();
    }
    if let Some((_, session_id)) = &focus_session {
        let _ = core.sessions.close_session(session_id);
    }
    // Capture logical login state before stopping the browser. The browser's
    // own automation backend decrypts OS-bound cookies; the resulting model is
    // stored inside the encrypted Cloud profile bundle below.
    if let Ok(paths) = StoragePaths::resolve_headless() {
        match super::portable_state::capture_from_core(&core, &profile_id) {
            Ok(Some(state)) => match super::portable_state::save(&paths, &profile_id, &state) {
                Ok(()) => log::info!(
                    "cloud_portable_state_captured cookies={} origins={}",
                    state.cookies.len(),
                    state.origins.len()
                ),
                Err(error) => log::warn!("cloud_portable_state_save_failed {}", error.message),
            },
            Ok(None) => {}
            Err(error) => log::warn!("cloud_portable_state_capture_failed {}", error.message),
        }
    }
    let _ = core.profiles.stop(&profile_id);
    let workspace_id = std::env::var("KERES_WORKSPACE_ID").unwrap_or_default();
    let base_bundle_id = std::env::var("KERES_BUNDLE_ID").unwrap_or_default();
    let session_id = std::env::var("KERES_SESSION_ID").unwrap_or_default();
    if !workspace_id.is_empty() && !session_id.is_empty() {
        match upload_profile_state(
            client,
            &profile_id,
            &workspace_id,
            &base_bundle_id,
            &provider_keys,
            bundle_key.as_ref(),
            &session_id,
        ) {
            Ok(Some(bundle_id)) => {
                if let Err(error) = client.mark_session_state(&session_id, &bundle_id, "saved", "")
                {
                    eprintln!("cloud_profile_state_ack_failed {}", error.message);
                }
            }
            Ok(None) => {
                eprintln!("cloud_profile_state_upload_failed reason=device_key");
                let _ = client.mark_session_state(
                    &session_id,
                    "",
                    "failed",
                    "This session could not save its profile because escrow encryption was unavailable.",
                );
            }
            Err(error) => {
                eprintln!("cloud_profile_state_upload_failed {}", error.message);
                let _ = client.mark_session_state(&session_id, "", "failed", &error.message);
            }
        }
    }
    core.shutdown();
    let _ = client.sleep();
    result
}

fn start_focus_probe(core: &CliCore, profile_id: &str) -> Option<(Arc<FocusProbe>, String)> {
    for attempt in 0..12 {
        let Some(runtime) = core.runtime.find_active_runtime_for_profile(profile_id) else {
            std::thread::sleep(Duration::from_millis(500));
            continue;
        };
        match core
            .sessions
            .create_session(&runtime.runtime_id, SessionOwner::System)
        {
            Ok(session) => {
                log::info!(
                    "cloud focus probe attached to runtime {} (attempt {})",
                    runtime.runtime_id,
                    attempt + 1
                );
                return Some((
                    Arc::new(FocusProbe::new(
                        Arc::clone(&core.sessions),
                        session.session_id.clone(),
                    )),
                    session.session_id,
                ));
            }
            Err(error) => {
                log::warn!(
                    "cloud focus probe not ready (attempt {}): {}",
                    attempt + 1,
                    error.message
                );
                std::thread::sleep(Duration::from_millis(500));
            }
        }
    }
    None
}

fn spawn_tool(program: &str, args: &[&str]) -> Result<Child, KeresError> {
    Command::new(program)
        .args(args)
        .env("DISPLAY", ":99")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::inherit())
        .spawn()
        .map_err(|error| {
            cloud_error(
                "CLOUD_INTERACTIVE_TOOL_MISSING",
                &format!("unable to start {program}: {error}"),
            )
        })
}
fn scheduled_loop(
    client: &Arc<CloudClient>,
    image_version: &str,
    max_job_minutes: u64,
) -> Result<(), KeresError> {
    client.ready(RUNNER_VERSION, image_version)?;

    let bundle_key = std::env::var("KERES_BUNDLE_KEY")
        .ok()
        .filter(|value| !value.is_empty())
        .map(Zeroizing::new);

    loop {
        let Some(job) = client.claim()? else {
            client.sleep()?;
            log::info!("cloud_runner_sleep machine has no queued work");
            return Ok(());
        };

        let started_at = now_ms();
        let job_key = job
            .bundle_key
            .clone()
            .map(Zeroizing::new)
            .or_else(|| bundle_key.clone());
        let result = execute_job(client, &job, job_key.as_ref(), max_job_minutes);
        let finished_at = now_ms();
        let (status, summary, error_code) = match result {
            Ok(()) => ("completed".to_string(), String::new(), None),
            Err(error) if error.code == "CLOUD_NEEDS_UNLOCK" => (
                "needs_unlock".to_string(),
                error.message,
                Some(error.code.to_string()),
            ),
            Err(error) if error.code == "CLOUD_NEEDS_LOGIN" => (
                "needs_login".to_string(),
                error.message,
                Some(error.code.to_string()),
            ),
            Err(error) if error.code == "CLOUD_JOB_TIMEOUT" => (
                "failed".to_string(),
                error.message,
                Some(error.code.to_string()),
            ),
            Err(error) => (
                "failed".to_string(),
                error.message,
                Some(error.code.to_string()),
            ),
        };

        client.report(
            &job,
            &JobResult {
                status,
                started_at_ms: started_at,
                finished_at_ms: finished_at,
                summary: summary.chars().take(500).collect(),
                error_code,
            },
        )?;

        // Another occurrence may be queued on this already-running machine.
        // Claim again before sleeping; the loop exits when the queue is empty.
    }
}

fn always_on_loop(client: &Arc<CloudClient>, image_version: &str) -> Result<(), KeresError> {
    client.ready(RUNNER_VERSION, image_version)?;
    let bundle_key = std::env::var("KERES_BUNDLE_KEY")
        .ok()
        .filter(|value| !value.is_empty())
        .map(Zeroizing::new);
    let mut provider_keys: Vec<(String, String)> = Vec::new();
    let mut bundle_key = bundle_key;
    let download_path = match std::env::var("KERES_BUNDLE_DOWNLOAD_PATH")
        .ok()
        .filter(|value| !value.is_empty())
    {
        Some(path) => Some(path),
        None => match client.latest_bundle()? {
            Some(bundle) => {
                if bundle_key.is_none() {
                    bundle_key = bundle
                        .get("bundleKey")
                        .and_then(|value| value.as_str())
                        .filter(|value| !value.is_empty())
                        .map(|value| Zeroizing::new(value.to_string()));
                }
                bundle
                    .get("downloadPath")
                    .and_then(|value| value.as_str())
                    .map(str::to_string)
            }
            None => None,
        },
    };
    if let Some(path) = download_path {
        let bundle_path = std::env::temp_dir().join("always-on.kbundle");
        client.download_bundle(&path, &bundle_path)?;
        let report = sync::install_bundle(&bundle_path, bundle_key.as_ref())?;
        provider_keys = report.provider_keys;
        let _ = std::fs::remove_file(&bundle_path);
    }
    let core = core_with_provider_keys(&provider_keys)?;
    // Managed integrations need a job token; watch-triggered runs that call
    // Composio report honestly when the machine has no managed transport.
    if provider_keys
        .iter()
        .any(|(provider, key)| provider == "composio" && !key.trim().is_empty())
    {
        core.composio.set_mode(crate::config::IntegrationMode::Byo);
    } else {
        core.composio
            .set_mode(crate::config::IntegrationMode::Managed);
    }
    let armed = core.start_watches()?;
    log::info!("always-on runner armed {armed} watch task(s)");
    eprintln!("cloud_runner_always_on armed={armed}");
    let mut last_beat = 0u64;
    let mut last_bundle_check = now_ms();
    let mut installed_bundle = std::env::var("KERES_BUNDLE_ID").unwrap_or_default();
    loop {
        if shutdown_requested() {
            log::info!("always-on runner shutdown requested");
            break;
        }
        let now = now_ms();
        if now.saturating_sub(last_beat) >= 30_000 {
            client.ready(RUNNER_VERSION, image_version)?;
            last_beat = now;
        }
        if now.saturating_sub(last_bundle_check) >= 60_000 {
            last_bundle_check = now;
            if let Some(bundle) = client.latest_bundle()? {
                let bundle_id = bundle
                    .get("bundleId")
                    .and_then(|value| value.as_str())
                    .unwrap_or_default()
                    .to_string();
                if !bundle_id.is_empty() && bundle_id != installed_bundle {
                    if let Some(path) = bundle.get("downloadPath").and_then(|value| value.as_str())
                    {
                        let key = bundle
                            .get("bundleKey")
                            .and_then(|value| value.as_str())
                            .filter(|value| !value.is_empty())
                            .map(|value| Zeroizing::new(value.to_string()));
                        let bundle_path = std::env::temp_dir().join("always-on-refresh.kbundle");
                        if client.download_bundle(path, &bundle_path).is_ok() {
                            if sync::install_bundle(&bundle_path, key.as_ref()).is_ok() {
                                installed_bundle = bundle_id;
                                if let Ok(armed) = core.start_watches() {
                                    log::info!(
                                        "always-on bundle refreshed; armed {armed} watch task(s)"
                                    );
                                }
                            }
                            let _ = std::fs::remove_file(&bundle_path);
                        }
                    }
                }
            }
        }
        std::thread::sleep(Duration::from_secs(5));
    }
    core.shutdown();
    Ok(())
}

fn shutdown_requested() -> bool {
    static FLAG: std::sync::OnceLock<Arc<AtomicBool>> = std::sync::OnceLock::new();
    let flag = FLAG.get_or_init(|| {
        let flag = Arc::new(AtomicBool::new(false));
        #[cfg(unix)]
        for signal in [signal_hook::consts::SIGINT, signal_hook::consts::SIGTERM] {
            let _ = signal_hook::flag::register(signal, Arc::clone(&flag));
        }
        flag
    });
    flag.load(Ordering::Relaxed)
}

fn byo_loop(
    client: &Arc<CloudClient>,
    image_version: &str,
    max_job_minutes: u64,
) -> Result<(), KeresError> {
    client.ready(RUNNER_VERSION, image_version)?;
    let bundle_key = std::env::var("KERES_BUNDLE_KEY")
        .ok()
        .filter(|value| !value.is_empty())
        .map(Zeroizing::new);
    loop {
        let Some(job) = client.claim()? else {
            // BYO nodes stay online; poll the queue without waking a provider.
            std::thread::sleep(Duration::from_secs(5));
            continue;
        };
        let started_at = now_ms();
        let job_key = job
            .bundle_key
            .clone()
            .map(Zeroizing::new)
            .or_else(|| bundle_key.clone());
        let result = execute_job(client, &job, job_key.as_ref(), max_job_minutes);
        let finished_at = now_ms();
        let (status, summary, error_code) = match result {
            Ok(()) => ("completed".to_string(), String::new(), None),
            Err(error) if error.code == "CLOUD_NEEDS_UNLOCK" => (
                "needs_unlock".to_string(),
                error.message,
                Some(error.code.to_string()),
            ),
            Err(error) if error.code == "CLOUD_NEEDS_LOGIN" => (
                "needs_login".to_string(),
                error.message,
                Some(error.code.to_string()),
            ),
            Err(error) => (
                "failed".to_string(),
                error.message,
                Some(error.code.to_string()),
            ),
        };
        client.report(
            &job,
            &JobResult {
                status,
                started_at_ms: started_at,
                finished_at_ms: finished_at,
                summary: summary.chars().take(500).collect(),
                error_code,
            },
        )?;
    }
}
fn execute_job(
    client: &Arc<CloudClient>,
    job: &ClaimedJob,
    bundle_key: Option<&Zeroizing<String>>,
    max_job_minutes: u64,
) -> Result<(), KeresError> {
    let stop = Arc::new(AtomicBool::new(false));
    let heartbeat = spawn_heartbeat(Arc::clone(client), job.clone(), Arc::clone(&stop));

    let result = execute_job_inner(client, job, bundle_key, max_job_minutes);
    stop.store(true, Ordering::Relaxed);
    let _ = heartbeat.join();
    result
}

fn execute_job_inner(
    client: &Arc<CloudClient>,
    job: &ClaimedJob,
    bundle_key: Option<&Zeroizing<String>>,
    max_job_minutes: u64,
) -> Result<(), KeresError> {
    let mut provider_keys: Vec<(String, String)> = Vec::new();
    if let Some(path) = &job.download_path {
        let bundle_path = std::env::temp_dir().join(format!("{}.kbundle", job.job_id));
        client.download_bundle(path, &bundle_path)?;
        let _ = client.heartbeat(job, "bundle_downloaded", now_ms());
        let report = sync::install_bundle(&bundle_path, bundle_key)?;
        provider_keys = report.provider_keys;
        let _ = std::fs::remove_file(&bundle_path);
        log::info!(
            "cloud_bundle_installed files={} profiles={} tasks={} agents={} provider_keys={}",
            report.files_written,
            report.profiles,
            report.tasks,
            report.agents,
            provider_keys.len()
        );
    }

    let core = core_with_provider_keys(&provider_keys)?;
    let has_composio_key = provider_keys
        .iter()
        .any(|(provider, key)| provider == "composio" && !key.trim().is_empty());
    if has_composio_key {
        core.composio.set_mode(crate::config::IntegrationMode::Byo);
    } else {
        // Managed mode: delivery calls the Keres backend with this job's
        // token. The platform key never reaches the machine.
        core.composio
            .set_mode(crate::config::IntegrationMode::Managed);
        core.composio
            .set_remote_override(Some(client.integration_remote(job)));
    }
    let _ = client.heartbeat(job, "core_ready", now_ms());
    let definition = core.tasks.get(&job.task_id)?;
    // The control plane is the authority for cloud work: it only queues jobs
    // the user explicitly started from Cloud/Remote. Legacy schedules may
    // still carry a recording/desktop target in the bundle, so refusing here
    // closed the machine mid-run with a target-mismatch error. Use the
    // definition for execution and keep the local target purely a UI choice.
    if definition.execution_target != crate::tasks::model::ExecutionTarget::Cloud {
        log::warn!(
            "cloud task target is {:?}; executing the claimed cloud job anyway",
            definition.execution_target
        );
    }

    // The control plane wakes the machine before the scheduled instant so
    // startup is paid for, but the task itself must not start early.
    wait_until_scheduled(client, job)?;

    let paths = StoragePaths::resolve_headless()?;
    let artifacts_before = snapshot_ai_files(&paths.ai_files_dir);

    let result = (|| -> Result<(), KeresError> {
        // Scheduled tasks return to SCHEDULED as soon as an occurrence
        // finishes; the attempt record is the terminal truth for this job.
        // Capture the attempts that already existed so an old failure cannot
        // be mistaken for this run.
        let before: HashSet<String> = core
            .tasks
            .attempts(&job.task_id)?
            .into_iter()
            .map(|attempt| attempt.attempt_id)
            .collect();
        core.tasks.queue(&job.task_id)?;
        let _ = client.heartbeat(job, "task_queued", now_ms());
        let deadline = now_ms() + max_job_minutes * 60_000;
        let failure_detail = || -> Option<String> {
            core.tasks
                .attempts(&job.task_id)
                .ok()?
                .into_iter()
                .filter(|attempt| !before.contains(&attempt.attempt_id))
                .next_back()
                .and_then(|attempt| {
                    attempt.error.map(|failure| {
                        format!(
                            "{}: {}",
                            failure.code.as_deref().unwrap_or("TASK_FAILED"),
                            failure.message
                        )
                    })
                })
        };

        loop {
            let current = core.tasks.get(&job.task_id)?;
            match current.status {
                TaskStatus::Completed => return Ok(()),
                TaskStatus::Failed => {
                    let detail =
                        failure_detail().unwrap_or_else(|| "task reported failure".to_string());
                    return Err(cloud_error("CLOUD_TASK_FAILED", &detail));
                }
                TaskStatus::Cancelled => {
                    let detail =
                        failure_detail().unwrap_or_else(|| "task was cancelled".to_string());
                    return Err(cloud_error("CLOUD_TASK_CANCELLED", &detail));
                }
                _ => {}
            }
            let terminal = core
                .tasks
                .attempts(&job.task_id)?
                .into_iter()
                .filter(|attempt| !before.contains(&attempt.attempt_id))
                .next_back();
            if let Some(attempt) = terminal {
                match attempt.status {
                    AttemptStatus::Completed => return Ok(()),
                    AttemptStatus::Failed | AttemptStatus::Interrupted => {
                        let detail = attempt
                            .error
                            .as_ref()
                            .map(|failure| {
                                format!(
                                    "{}: {}",
                                    failure.code.clone().unwrap_or_else(|| "TASK_FAILED".into()),
                                    failure.message.clone()
                                )
                            })
                            .unwrap_or_else(|| "task reported failure".to_string());
                        return Err(cloud_error("CLOUD_TASK_FAILED", &detail));
                    }
                    AttemptStatus::Cancelled => {
                        return Err(cloud_error("CLOUD_TASK_CANCELLED", "task was cancelled"));
                    }
                    AttemptStatus::Running => {}
                }
            }
            if now_ms() >= deadline {
                return Err(cloud_error(
                    "CLOUD_JOB_TIMEOUT",
                    "task exceeded the cloud job deadline",
                ));
            }
            std::thread::sleep(Duration::from_secs(1));
        }
    })();

    core.tasks.shutdown_all();
    // Task output (for example a CSV written by a Script step) lives in the
    // cloud ai_files workspace. Cloud Files is R2, so upload new/changed
    // artifacts before the machine stops. Upload failure must not turn a
    // completed task into a failed job, but it is visible in the runner log.
    if let Err(error) = upload_changed_artifacts(
        client,
        &job.workspace_id,
        &paths.ai_files_dir,
        &artifacts_before,
    ) {
        eprintln!("cloud_artifact_upload_failed {}", error.message);
    }
    result
}

fn upload_profile_state(
    client: &CloudClient,
    profile_id: &str,
    workspace_id: &str,
    base_bundle_id: &str,
    provider_keys: &[(String, String)],
    bundle_key: Option<&Zeroizing<String>>,
    session_id: &str,
) -> Result<Option<String>, KeresError> {
    let Some(passphrase) = bundle_key else {
        log::info!("cloud_profile_state_skipped reason=device_key");
        return Ok(None);
    };
    let paths = StoragePaths::resolve_headless()?;
    let output = std::env::temp_dir().join(format!(
        "keres-cloud-state-{}-{}.json",
        profile_id,
        now_ms()
    ));
    let created =
        sync::create_profile_bundle(&paths, passphrase, provider_keys, profile_id, &output);
    let result = created.and_then(|created| {
        let bytes = std::fs::read(&output)
            .map_err(|error| KeresError::io("unable to read cloud state bundle", error))?;
        let mut last_error = None;
        for attempt in 0..3 {
            match client.sync_profile_bundle(
                workspace_id,
                profile_id,
                base_bundle_id,
                &created.sha256,
                created.bytes,
                passphrase.as_str(),
                &bytes,
                session_id,
            ) {
                Ok(bundle_id) => return Ok(bundle_id),
                Err(error) => {
                    last_error = Some(error);
                    if attempt < 2 {
                        std::thread::sleep(Duration::from_millis(1_000 * (attempt + 1)));
                    }
                }
            }
        }
        Err(last_error.unwrap_or_else(|| {
            cloud_error("CLOUD_BUNDLE_FAILED", "unable to upload profile state")
        }))
    });
    let _ = std::fs::remove_file(&output);
    result.map(Some)
}

const MAX_ARTIFACT_BYTES: u64 = 50 * 1024 * 1024;

fn snapshot_ai_files(root: &Path) -> HashMap<String, String> {
    let mut snapshot = HashMap::new();
    collect_ai_file_hashes(root, root, &mut snapshot);
    snapshot
}

fn collect_ai_file_hashes(root: &Path, dir: &Path, snapshot: &mut HashMap<String, String>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        if file_type.is_symlink() {
            continue;
        }
        if file_type.is_dir() {
            collect_ai_file_hashes(root, &path, snapshot);
            continue;
        }
        if !file_type.is_file() {
            continue;
        }
        let Ok(metadata) = entry.metadata() else {
            continue;
        };
        if metadata.len() > MAX_ARTIFACT_BYTES {
            continue;
        }
        let Ok(relative) = path.strip_prefix(root) else {
            continue;
        };
        let key = relative.to_string_lossy().replace('\\', "/");
        if let Some(hash) = hash_file(&path) {
            snapshot.insert(key, hash);
        }
    }
}

fn hash_file(path: &Path) -> Option<String> {
    let bytes = std::fs::read(path).ok()?;
    let mut hasher = Sha256::new();
    hasher.update(&bytes);
    Some(format!("{:x}", hasher.finalize()))
}

fn upload_changed_artifacts(
    client: &CloudClient,
    workspace_id: &str,
    root: &Path,
    before: &HashMap<String, String>,
) -> Result<usize, KeresError> {
    let after = snapshot_ai_files(root);
    let mut uploaded = 0;
    for (relative, hash) in after {
        if before.get(&relative) == Some(&hash) {
            continue;
        }
        let path = root.join(relative.replace('/', std::path::MAIN_SEPARATOR_STR));
        let bytes = std::fs::read(&path)
            .map_err(|error| KeresError::io("unable to read cloud task artifact", error))?;
        if bytes.len() as u64 > MAX_ARTIFACT_BYTES {
            continue;
        }
        client.upload_artifact(workspace_id, &relative, &bytes)?;
        uploaded += 1;
    }
    Ok(uploaded)
}

fn spawn_heartbeat(
    client: Arc<CloudClient>,
    job: ClaimedJob,
    stop: Arc<AtomicBool>,
) -> std::thread::JoinHandle<()> {
    std::thread::spawn(move || {
        while !stop.load(Ordering::Relaxed) {
            for _ in 0..30 {
                if stop.load(Ordering::Relaxed) {
                    return;
                }
                std::thread::sleep(Duration::from_secs(1));
            }
            let _ = client.heartbeat(&job, "running", now_ms());
        }
    })
}

fn core_with_provider_keys(provider_keys: &[(String, String)]) -> Result<CliCore, KeresError> {
    if provider_keys.is_empty() {
        return CliCore::open();
    }
    let bundle_keys = InMemoryCredentialStore::new();
    for (provider, key) in provider_keys {
        if key.trim().is_empty() {
            continue;
        }
        if provider == "composio" {
            bundle_keys.set(
                crate::integrations::composio::manager::API_KEY_CREDENTIAL_ID,
                "",
                key,
            )?;
            continue;
        }
        bundle_keys.set(&format!("ai::{provider}"), "", key)?;
    }
    let layered = LayeredCredentialStore::new(
        Arc::new(bundle_keys),
        Arc::new(KeyringCredentialStore) as Arc<dyn CredentialStore>,
    );
    CliCore::open_with_credentials(Arc::new(layered))
}

fn wait_until_scheduled(client: &Arc<CloudClient>, job: &ClaimedJob) -> Result<(), KeresError> {
    let target = job.not_before_ms;
    if target == 0 {
        return Ok(());
    }
    let deadline = if job.deadline_ms > 0 {
        job.deadline_ms
    } else {
        now_ms() + DEFAULT_MAX_JOB_MINUTES * 60_000
    };
    if target >= deadline {
        return Err(cloud_error(
            "CLOUD_JOB_TIMEOUT",
            "the scheduled instant is already past the job deadline",
        ));
    }
    let mut announced = false;
    while now_ms() < target {
        if !announced {
            let _ = client.heartbeat(job, "waiting_for_schedule", now_ms());
            log::info!(
                "cloud_job_waiting_for_schedule job={} wait_ms={}",
                job.job_id,
                target.saturating_sub(now_ms())
            );
            announced = true;
        }
        let remaining = target.saturating_sub(now_ms());
        std::thread::sleep(Duration::from_millis(remaining.min(1_000)));
    }
    Ok(())
}

fn env_required(name: &str) -> Result<String, KeresError> {
    std::env::var(name)
        .ok()
        .filter(|value| !value.trim().is_empty())
        .ok_or_else(|| {
            cloud_error(
                "CLOUD_NOT_CONFIGURED",
                &format!("{name} is required for the cloud runner"),
            )
        })
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or(0)
}

/// A virtual display owned by this runner. Interactive sessions try
/// TigerVNC's X server first so clipboard text is UTF-8 (extended clipboard).
/// Scheduled runs keep the lighter Xvfb path, and an interactive machine
/// without TigerVNC falls back to Xvfb + x11vnc.
struct VirtualDisplay {
    child: Option<Child>,
    vnc_ready: bool,
}

impl VirtualDisplay {
    fn stop(&mut self) {
        if let Some(child) = self.child.as_mut() {
            let _ = child.kill();
            let _ = child.wait();
        }
        self.child = None;
    }
}

fn start_virtual_display(mode: &str) -> VirtualDisplay {
    #[cfg(not(target_os = "linux"))]
    let _ = mode;
    #[cfg(target_os = "linux")]
    {
        // The image sets DISPLAY=:99, but that is only a variable: the X
        // server still has to be started before VNC or a headful browser.
        if std::env::var("DISPLAY").is_err() {
            std::env::set_var("DISPLAY", ":99");
        }
        let display = std::env::var("DISPLAY").unwrap_or_else(|_| ":99".to_string());
        let (width, height) = interactive_screen_size();
        let geometry = format!("{width}x{height}");

        let prefer_xvfb = std::env::var("KERES_INTERACTIVE_X11")
            .map(|value| value.eq_ignore_ascii_case("xvfb"))
            .unwrap_or(false);
        if mode == "interactive" && !prefer_xvfb {
            match std::process::Command::new("Xtigervnc")
                .args([
                    &display,
                    "-geometry",
                    &geometry,
                    "-depth",
                    "24",
                    "-SecurityTypes",
                    "None",
                    "-localhost",
                    "-rfbport",
                    "5900",
                    "-AlwaysShared",
                    "-nolisten",
                    "tcp",
                ])
                .stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::inherit())
                .spawn()
            {
                Ok(mut child) => {
                    if wait_for_display(&display) {
                        log::info!(
                            "cloud_runner_xvnc_started display={display} geometry={geometry} clipboard=utf8"
                        );
                        return VirtualDisplay {
                            child: Some(child),
                            vnc_ready: true,
                        };
                    }
                    let _ = child.kill();
                    let _ = child.wait();
                    log::warn!("cloud_runner_xvnc_not_ready; falling back to Xvfb");
                }
                Err(error) => {
                    log::warn!("cloud_runner_xvnc_unavailable: {error}");
                }
            }
        }

        let screen = format!("{geometry}x24");
        match std::process::Command::new("Xvfb")
            .args([&display, "-screen", "0", &screen, "-nolisten", "tcp", "-ac"])
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::inherit())
            .spawn()
        {
            Ok(child) => {
                if wait_for_display(&display) {
                    log::info!("cloud_runner_xvfb_started display={display} geometry={geometry}");
                } else {
                    log::warn!("cloud_runner_xvfb_not_ready display={display}");
                }
                return VirtualDisplay {
                    child: Some(child),
                    vnc_ready: false,
                };
            }
            Err(error) => log::warn!("cloud_runner_xvfb_unavailable: {error}"),
        }
    }
    VirtualDisplay {
        child: None,
        vnc_ready: false,
    }
}

#[cfg(target_os = "linux")]
fn wait_for_display(display: &str) -> bool {
    let socket = format!("/tmp/.X11-unix/X{}", display.trim_start_matches(':'));
    for _ in 0..50 {
        if std::path::Path::new(&socket).exists() {
            return true;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    false
}

/// Finds browser windows by class/name. `visible_only` uses xdotool's filter
/// for mapped windows; the general search also sees windows that Gecko has
/// created but not yet mapped on a bare X server.
#[cfg(target_os = "linux")]
fn browser_window_ids(visible_only: bool) -> Option<Vec<String>> {
    const CLASS_PATTERN: &str = "[Cc]hromium|[Ff]irefox|[Ff]irefox-esr|[Cc]amoufox|[Nn]avigator";
    const NAME_PATTERN: &str =
        "Chromium|Firefox|Firefox ESR|Camoufox|Mozilla|Google Chrome|Navigator";
    let search = |kind: &str, pattern: &str| -> Option<Vec<String>> {
        let mut command = Command::new("xdotool");
        command.arg("search");
        if visible_only {
            command.arg("--onlyvisible");
        }
        command
            .args([kind, pattern])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        let output = command.output().ok()?;
        Some(
            String::from_utf8_lossy(&output.stdout)
                .lines()
                .map(str::trim)
                .filter(|line| !line.is_empty())
                .map(str::to_string)
                .collect(),
        )
    };
    if let Some(windows) = search("--class", CLASS_PATTERN) {
        if !windows.is_empty() {
            return Some(windows);
        }
    }
    for kind in ["--classname", "--name"] {
        if let Some(windows) = search(kind, NAME_PATTERN) {
            if !windows.is_empty() {
                return Some(windows);
            }
        }
    }
    Some(Vec::new())
}

#[cfg(target_os = "linux")]
fn xdotool(action: &[&str]) {
    let _ = Command::new("xdotool")
        .args(action)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

#[cfg(target_os = "linux")]
fn set_root_background() {
    let _ = Command::new("xsetroot")
        .args(["-solid", "#2f343f"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

#[cfg(target_os = "linux")]
fn wait_for_window_manager(timeout: Duration) -> bool {
    let deadline = std::time::Instant::now() + timeout;
    loop {
        let output = Command::new("xprop")
            .args(["-root", "_NET_SUPPORTING_WM_CHECK"])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .output();
        if let Ok(output) = output {
            let text = String::from_utf8_lossy(&output.stdout);
            if output.status.success() && text.contains("window id") {
                return true;
            }
        }
        if std::time::Instant::now() >= deadline {
            log::warn!("cloud_runner_window_manager_not_ready");
            return false;
        }
        std::thread::sleep(Duration::from_millis(150));
    }
}

#[cfg(target_os = "linux")]
fn window_geometry(id: &str) -> Option<(i32, i32, u32, u32)> {
    let output = Command::new("xdotool")
        .args(["getwindowgeometry", "--shell", id])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&output.stdout);
    let mut x = 0i32;
    let mut y = 0i32;
    let mut width = 0u32;
    let mut height = 0u32;
    for line in text.lines() {
        if let Some((key, value)) = line.split_once('=') {
            let value = value.trim().parse::<i64>().ok()?;
            match key.trim() {
                "X" => x = value as i32,
                "Y" => y = value as i32,
                "WIDTH" => width = value.max(0) as u32,
                "HEIGHT" => height = value.max(0) as u32,
                _ => {}
            }
        }
    }
    (width > 0 && height > 0).then_some((x, y, width, height))
}

/// Samples the visible browser rectangle. A non-black mean or enough
/// variance means something was actually painted. Returns None only when
/// the capture utility itself is unavailable.
#[cfg(target_os = "linux")]
fn capture_window_stats(id: &str) -> Option<(f64, f64)> {
    let (x, y, width, height) = window_geometry(id)?;
    let (screen_w, screen_h) = interactive_screen_size();
    let left = x.max(0) as u32;
    let top = y.max(0) as u32;
    let right = ((x + width as i32).max(0) as u32).min(screen_w);
    let bottom = ((y + height as i32).max(0) as u32).min(screen_h);
    if right <= left || bottom <= top {
        return Some((0.0, 0.0));
    }
    let crop = format!("{}x{}+{}+{}", right - left, bottom - top, left, top);
    let display = std::env::var("DISPLAY").unwrap_or_else(|_| ":99".to_string());
    let output = Command::new("import")
        .args([
            "-display",
            &display,
            "-window",
            "root",
            "-crop",
            &crop,
            "-resize",
            "64x36",
            "-colorspace",
            "Gray",
            "-format",
            "%[fx:mean] %[fx:standard_deviation]",
            "info:",
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .output();
    let Ok(output) = output else {
        log::warn!("cloud_runner_screenshot_tool_unavailable");
        return None;
    };
    if !output.status.success() {
        log::warn!("cloud_runner_screenshot_failed");
        return None;
    }
    let text = String::from_utf8_lossy(&output.stdout);
    let mut values = text.split_whitespace();
    let mean = values.next()?.parse::<f64>().ok()?;
    let stddev = values.next()?.parse::<f64>().ok()?;
    Some((mean, stddev))
}

#[cfg(target_os = "linux")]
fn fit_visible_browser_window(timeout: Duration) -> Result<(), KeresError> {
    let (width, height) = interactive_screen_size();
    let width = width.to_string();
    let height = height.to_string();
    let deadline = std::time::Instant::now() + timeout;
    let mut last_log_at = std::time::Instant::now();
    let mut saw_visible = false;
    let mut last_stats: Option<(f64, f64)> = None;
    loop {
        if let Some(windows) = browser_window_ids(false) {
            if !windows.is_empty() {
                for id in &windows {
                    // Gecko/Camoufox advertise large desktop minimum sizes;
                    // strip those hints so true phone widths can be applied.
                    let _ = Command::new("xprop")
                        .args(["-id", id, "-remove", "WM_NORMAL_HINTS"])
                        .stdin(Stdio::null())
                        .stdout(Stdio::null())
                        .stderr(Stdio::null())
                        .status();
                    xdotool(&["windowmap", id]);
                    xdotool(&["windowmove", id, "0", "0"]);
                    xdotool(&["windowsize", id, &width, &height]);
                    xdotool(&["windowraise", id]);
                    xdotool(&["windowfocus", id]);
                    xdotool(&["windowactivate", id]);
                }
                std::thread::sleep(Duration::from_millis(160));
                let visible = browser_window_ids(true).unwrap_or_default();
                if let Some(id) = visible.first() {
                    saw_visible = true;
                    match capture_window_stats(id) {
                        Some((mean, stddev)) => {
                            last_stats = Some((mean, stddev));
                            if mean > 0.015 || stddev > 0.01 {
                                log::info!(
                                    "cloud_runner_browser_visible windows={} geometry={width}x{height} mean={mean:.4} stddev={stddev:.4}",
                                    visible.len()
                                );
                                return Ok(());
                            }
                        }
                        None => {
                            // The image ships ImageMagick; if an older image
                            // lacks it, mapped visibility is still safer than
                            // refusing to start. The map is logged explicitly.
                            log::warn!(
                                "cloud_runner_browser_visible_unverified windows={} geometry={width}x{height}",
                                visible.len()
                            );
                            return Ok(());
                        }
                    }
                }
            }
        }
        if std::time::Instant::now() >= deadline {
            log::warn!(
                "cloud_runner_browser_ready_check_failed visible={} stats={:?} after={}ms",
                saw_visible,
                last_stats,
                timeout.as_millis()
            );
            return Err(if saw_visible {
                cloud_error(
                    "CLOUD_BROWSER_BLACK_SCREEN",
                    "the cloud browser window stayed black and did not paint",
                )
            } else {
                cloud_error(
                    "CLOUD_BROWSER_WINDOW_NOT_VISIBLE",
                    "the cloud browser opened but no visible browser window was mapped",
                )
            });
        }
        if last_log_at.elapsed() >= Duration::from_secs(8) {
            log::info!(
                "cloud_runner_waiting_for_browser_paint visible={} stats={:?}",
                saw_visible,
                last_stats
            );
            last_log_at = std::time::Instant::now();
        }
        std::thread::sleep(Duration::from_millis(300));
    }
}

#[cfg(target_os = "linux")]
fn open_login_url(url: &str) {
    let url = url.trim();
    let url = if url.is_empty() || url == "about:blank" {
        "about:newtab"
    } else {
        url
    };
    for _ in 0..120 {
        let Some(windows) = browser_window_ids(false) else {
            log::warn!("cloud_runner_login_url_no_xdotool");
            return;
        };
        let Some(id) = windows.first() else {
            std::thread::sleep(Duration::from_millis(250));
            continue;
        };
        xdotool(&["windowmap", id]);
        xdotool(&["windowfocus", "--sync", id]);
        xdotool(&["windowraise", id]);
        xdotool(&["windowactivate", id]);
        std::thread::sleep(Duration::from_millis(800));
        xdotool(&["key", "--window", id, "--clearmodifiers", "ctrl+l"]);
        xdotool(&[
            "type",
            "--window",
            id,
            "--clearmodifiers",
            "--delay",
            "20",
            url,
        ]);
        xdotool(&["key", "--window", id, "Return"]);
        log::info!("cloud_runner_login_url_opened");
        return;
    }
    log::warn!("cloud_runner_login_url_skipped: no browser window");
}

fn wait_for_local_port(port: u16, timeout: std::time::Duration) -> bool {
    let deadline = std::time::Instant::now() + timeout;
    let address = std::net::SocketAddr::from(([127, 0, 0, 1], port));
    loop {
        if std::net::TcpStream::connect_timeout(&address, std::time::Duration::from_millis(250))
            .is_ok()
        {
            return true;
        }
        if std::time::Instant::now() >= deadline {
            return false;
        }
        std::thread::sleep(std::time::Duration::from_millis(150));
    }
}

fn report_session_phase_error(
    client: &CloudClient,
    session_id: &str,
    phase: &str,
    error_code: &str,
    error_message: &str,
) {
    if session_id.is_empty() {
        return;
    }
    for attempt in 0..12 {
        if client
            .mark_session_phase(session_id, phase, error_code, error_message)
            .is_ok()
        {
            return;
        }
        if attempt < 11 {
            std::thread::sleep(std::time::Duration::from_millis(250));
        }
    }
    log::warn!("cloud runner could not report session phase {phase} after retries");
}

fn report_session_phase(client: &CloudClient, session_id: &str, phase: &str) {
    report_session_phase_error(client, session_id, phase, "", "");
}

fn cloud_error(code: &'static str, message: &str) -> KeresError {
    KeresError::new(code, ErrorCategory::Cloud, message.to_string())
}
