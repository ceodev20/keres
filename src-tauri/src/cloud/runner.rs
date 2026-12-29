//! Headless cloud runner (Stage 31B, ADR-060).
//!
//! The runner is PID 1 inside the pre-baked image. It claims one job at a
//! time, installs the encrypted profile bundle, executes the task through the
//! same Core the Desktop and CLI use, reports the result, and exits. Exiting
//! is the sleep signal: the provider stops billing.
//!
//! It does not implement a second browser lifecycle, a second task system,
//! or a provider API. All execution goes through `CliCore` and `TaskManager`.

#![cfg_attr(not(target_os = "linux"), allow(dead_code))]

use std::collections::{HashMap, HashSet};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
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
use super::model::{ClaimedJob, InteractiveSession, JobResult};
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
        "byo" => byo_loop(&client, &image_version, max_job_minutes, &mut display),
        "always_on" => always_on_loop(&client, &image_version, max_job_minutes, &mut display),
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
            report_session_phase_error(client, &session_id, "failed", error.code, &error.message);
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
    let embedded = std::env::var("KERES_EMBEDDED_INTERACTIVE").as_deref() == Ok("1");
    report_session_phase(client, &session_id, "booting");
    let bundle_key = std::env::var("KERES_BUNDLE_KEY")
        .ok()
        .filter(|value| !value.is_empty())
        .map(Zeroizing::new);
    let profile_id = std::env::var("KERES_PROFILE_ID").unwrap_or_else(|_| "default".to_string());

    let mut provider_keys: Vec<(String, String)> = Vec::new();
    if let Some(path) = std::env::var("KERES_BUNDLE_DOWNLOAD_PATH")
        .ok()
        .filter(|value| !value.is_empty())
    {
        let install_started = std::time::Instant::now();
        let bundle_path = std::env::temp_dir().join("interactive.kbundle");
        client.download_bundle(&path, &bundle_path)?;
        let paths = StoragePaths::resolve_headless()?;
        let report =
            sync::install_profile_bundle(&bundle_path, bundle_key.as_ref(), &profile_id, &paths)?;
        provider_keys = report.provider_keys;
        let _ = std::fs::remove_file(&bundle_path);
        log::info!(
            "cloud_runner_bundle_installed profile={} files={} install_ms={}",
            profile_id,
            report.files_written,
            install_started.elapsed().as_millis() as u64
        );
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
    let skip_upload = Arc::new(AtomicBool::new(false));
    if embedded && !session_id.is_empty() {
        let watcher_client = Arc::clone(client);
        let watcher_shutdown = Arc::clone(&shutdown);
        let watcher_skip = Arc::clone(&skip_upload);
        let watcher_session = session_id.clone();
        std::thread::spawn(move || loop {
            for _ in 0..5 {
                if watcher_shutdown.load(Ordering::Relaxed) {
                    return;
                }
                std::thread::sleep(Duration::from_millis(100));
            }
            match watcher_client.session_status(&watcher_session) {
                Ok(status) => {
                    if status.state == "closed" || status.state == "expired" {
                        if status.state_status == "saved" || status.state_status == "failed" {
                            watcher_skip.store(true, Ordering::Relaxed);
                        }
                        watcher_shutdown.store(true, Ordering::Relaxed);
                        return;
                    }
                }
                Err(_) => {
                    // Transient control-plane errors should not end the session.
                }
            }
        });
    }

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
        // The virtual display has no GPU/DRI and no Wayland compositor.
        // Sandboxes are kept enabled: Firefox/Camoufox need them to stay
        // secure and to avoid the persistent "security sandbox is disabled"
        // warning. Only X11/software-rendering switches are applied here.
        std::env::remove_var("MOZ_DISABLE_CONTENT_SANDBOX");
        std::env::remove_var("MOZ_DISABLE_GMP_SANDBOX");
        std::env::remove_var("MOZ_DISABLE_RDD_SANDBOX");
        // IMPORTANT: Firefox treats even MOZ_HEADLESS=0 as "headless enabled"
        // because it checks whether the variable is present. Remove it fully
        // so Gecko always creates a real X11 window in Cloud sessions.
        std::env::remove_var("MOZ_HEADLESS");
        std::env::set_var("GDK_BACKEND", "x11");
        std::env::set_var("MOZ_ENABLE_WAYLAND", "0");
        std::env::set_var("LIBGL_ALWAYS_SOFTWARE", "1");
    }
    #[cfg(target_os = "linux")]
    let gecko_engine = matches!(
        descriptor.engine,
        crate::profile::model::ProfileEngine::Gecko
            | crate::profile::model::ProfileEngine::Camoufox
    );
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
        if children[0].try_wait().ok().flatten().is_some()
            || !wait_for_window_manager(Duration::from_secs(5))
        {
            return Err(cloud_error(
                "CLOUD_BROWSER_WM_UNAVAILABLE",
                "the virtual display window manager did not start",
            ));
        }
        if gecko_engine {
            configure_gecko_scale();
        }
    }
    // Stream services can start while the browser downloads its profile and
    // launches; they only need the virtual display.
    let stream_transport = std::env::var("KERES_CLOUD_TRANSPORT").unwrap_or_default();
    let use_selkies = !stream_transport.eq_ignore_ascii_case("novnc");
    if use_selkies {
        log::info!("cloud_runner_stream_transport=selkies");
        children.push(spawn_selkies(&session_id)?);
        children.push(spawn_tool(
            "nginx",
            &["-c", "/etc/nginx/keres.conf", "-g", "daemon off;"],
        )?);
    } else {
        log::info!("cloud_runner_stream_transport=novnc");
    }
    report_session_phase(client, &session_id, "browser_starting");
    clear_stale_browser_locks(&core, &profile_id);
    let browser_started = std::time::Instant::now();
    core.profiles.launch_headed_deferred(&profile_id)?;
    log::info!(
        "cloud_runner_browser_started browser_ms={}",
        browser_started.elapsed().as_millis() as u64
    );
    report_session_phase(client, &session_id, "browser_ready");
    let bundle_source = std::env::var("KERES_BUNDLE_SOURCE").unwrap_or_default();
    if bundle_source == "cloud" {
        log::info!("cloud_portable_state_skipped source=cloud");
    } else if let Ok(paths) = StoragePaths::resolve_headless() {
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
    if use_selkies {
        for port in [6081u16, 6080] {
            if !wait_for_local_port(port, std::time::Duration::from_secs(25)) {
                return Err(cloud_error(
                    "CLOUD_INTERACTIVE_STREAM_UNAVAILABLE",
                    &format!("the remote browser stream did not open port {port}"),
                ));
            }
        }
        if !wait_for_stream_http(&session_id, std::time::Duration::from_secs(30)) {
            return Err(cloud_error(
                "CLOUD_INTERACTIVE_STREAM_UNAVAILABLE",
                "the remote browser stream did not become ready",
            ));
        }
    } else {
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
    }
    let mut login_handle: Option<std::thread::JoinHandle<()>> = None;
    #[cfg(target_os = "linux")]
    {
        if uses_selkies_transport() {
            let (width, height) = crate::display::interactive_physical_screen_size();
            let _ = resize_display_with_selkies(width, height, Duration::from_secs(8));
        }
        fit_visible_browser_window(Duration::from_secs(60))?;
        let login_url = login_url.clone();
        let browser_data_dir = core.profiles.browser_data_dir(&profile_id).ok();
        let login_thread =
            std::thread::spawn(move || open_login_url(&login_url, browser_data_dir, gecko_engine));
        login_handle = Some(login_thread);
    }

    let focus_session = start_focus_probe(&core, &profile_id);
    start_control_server(
        focus_session.as_ref().map(|(probe, _)| Arc::clone(probe)),
        Arc::clone(client),
        session_id.clone(),
    );
    if let Some(handle) = login_handle.take() {
        let _ = handle.join();
    }
    std::thread::sleep(Duration::from_millis(400));
    let launch_fingerprint = StoragePaths::resolve_headless()
        .ok()
        .and_then(|paths| sync::profile_fingerprint(&paths, &profile_id).ok());
    report_session_phase(client, &session_id, "ready");
    #[cfg(target_os = "linux")]
    let mut last_display = display_geometry();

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
        #[cfg(target_os = "linux")]
        if let Some(display) = display_geometry() {
            if last_display != Some(display) {
                log::info!(
                    "cloud_runner_display_changed width={} height={}",
                    display.0,
                    display.1
                );
                last_display = Some(display);
            }
            refit_browser_windows_to_display(display);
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
    let close_started = std::time::Instant::now();
    // Nginx workers outlive a SIGKILLed master. Ask the master to stop first
    // so a self-hosted runner can bind port 6080 again on the next session.
    let _ = Command::new("nginx")
        .args(["-c", "/etc/nginx/keres.conf", "-s", "quit"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    std::thread::sleep(Duration::from_millis(150));
    for child in &mut children {
        let _ = child.kill();
        let _ = child.wait();
    }
    stop_stream_helpers(false);
    if let Some((_, session_id)) = &focus_session {
        let _ = core.sessions.close_session(session_id);
    }
    let skip_save = skip_upload.load(Ordering::Relaxed);
    let workspace_id = std::env::var("KERES_WORKSPACE_ID").unwrap_or_default();
    let base_bundle_id = std::env::var("KERES_BUNDLE_ID").unwrap_or_default();
    let session_id = std::env::var("KERES_SESSION_ID").unwrap_or_default();
    // Capture logical login state before stopping the browser. The browser's
    // own automation backend decrypts OS-bound cookies; the resulting model is
    // stored inside the encrypted Cloud profile bundle below.
    if !skip_save && !session_id.is_empty() {
        let _ = client.mark_session_state_progress(&session_id, "capturing profile state");
    }
    let capture_started = std::time::Instant::now();
    if !skip_save {
        if let Ok(paths) = StoragePaths::resolve_headless() {
            super::portable_state::clear(&paths, &profile_id);
            match super::portable_state::capture_from_core(&core, &profile_id) {
                Ok(Some(state)) => match super::portable_state::save(&paths, &profile_id, &state) {
                    Ok(()) => log::info!(
                        "cloud_portable_state_captured cookies={} origins={}",
                        state.cookies.len(),
                        state.origins.len()
                    ),
                    Err(error) => log::warn!("cloud_portable_state_save_failed {}", error.message),
                },
                Ok(None) => log::warn!("cloud_portable_state_capture_empty"),
                Err(error) => log::warn!("cloud_portable_state_capture_failed {}", error.message),
            }
        }
    }
    let capture_ms = capture_started.elapsed().as_millis() as u64;
    if !skip_save && !session_id.is_empty() {
        let _ = client.mark_session_state_progress(&session_id, "stopping browser");
    }
    let stop_started = std::time::Instant::now();
    let _ = core.profiles.stop(&profile_id);
    let stop_ms = stop_started.elapsed().as_millis() as u64;
    let mut unchanged = false;
    if !skip_save && !base_bundle_id.is_empty() && !session_id.is_empty() {
        let _ = client.mark_session_state_progress(&session_id, "checking changes");
        if let (Some(launch), Ok(paths)) = (
            launch_fingerprint.as_deref(),
            StoragePaths::resolve_headless(),
        ) {
            if let Ok(close) = sync::profile_fingerprint(&paths, &profile_id) {
                unchanged = launch == close;
            }
        }
        log::info!("cloud_runner_profile_unchanged={unchanged}");
        if unchanged {
            let _ = client.mark_session_state(&session_id, &base_bundle_id, "saved", "");
        }
    }
    let upload_started = std::time::Instant::now();
    let mut upload_ms = 0u64;
    if !skip_save && !unchanged && !workspace_id.is_empty() && !session_id.is_empty() {
        match bundle_key.as_ref() {
            None => {
                eprintln!("cloud_profile_state_upload_failed reason=device_key");
                let _ = client.mark_session_state(
                    &session_id,
                    "",
                    "failed",
                    "This session could not save its profile because escrow encryption was unavailable.",
                );
            }
            Some(passphrase) => match deliver_profile_state(
                client,
                &profile_id,
                &workspace_id,
                &provider_keys,
                passphrase,
                &session_id,
                &base_bundle_id,
            ) {
                Ok(Some(_bundle_id)) => {
                    // upload includes sessionId, so upload-complete atomically
                    // acknowledged `saved`.
                }
                Ok(None) => {
                    // Failed and the retry window elapsed; state already marked failed.
                }
                Err(error) => {
                    eprintln!("cloud_profile_state_upload_failed {}", error.message);
                    let _ = client.mark_session_state(&session_id, "", "failed", &error.message);
                }
            },
        }
        upload_ms = upload_started.elapsed().as_millis() as u64;
    }
    log::info!(
        "cloud_runner_close_timing capture_ms={capture_ms} stop_ms={stop_ms} upload_ms={upload_ms} skipped={} total_ms={}",
        skip_save,
        close_started.elapsed().as_millis() as u64
    );
    core.shutdown();
    if !embedded {
        let _ = client.sleep();
    }
    result
}

fn start_focus_probe(core: &CliCore, profile_id: &str) -> Option<(Arc<FocusProbe>, String)> {
    for attempt in 0..12 {
        let Some(runtime) = core.runtime.find_active_runtime_for_profile(profile_id) else {
            std::thread::sleep(Duration::from_millis(200));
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
                std::thread::sleep(Duration::from_millis(200));
            }
        }
    }
    None
}

fn safe_session_id(session_id: &str) -> String {
    if session_id.is_empty() {
        "local".to_string()
    } else {
        session_id
            .chars()
            .filter(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '_' | '-' | '.'))
            .collect()
    }
}

fn spawn_selkies(session_id: &str) -> Result<Child, KeresError> {
    let safe_session = safe_session_id(session_id);
    let subfolder = format!("/v1/cloud/sessions/{safe_session}/stream/");
    let runtime_dir = std::path::Path::new("/tmp/keres-runtime");
    let _ = std::fs::create_dir_all(runtime_dir);
    Command::new("/usr/local/bin/selkies")
        .args([
            "--addr",
            "127.0.0.1",
            "--port",
            "6081",
            "--enable-basic-auth=false",
            "--file-transfers=none",
            "--printing-enabled=false",
            "--audio-enabled=false",
            "--gamepad-enabled=false",
            "--webcam-enabled=false",
            "--microphone-enabled=false",
            "--enable-clipboard=true",
            "--mode=websockets",
            "--subfolder",
            &subfolder,
            "--framerate=60",
            "--video-bitrate=4000",
            "--rate-control-mode=crf",
            "--video-crf=25",
        ])
        .env(
            "DISPLAY",
            std::env::var("DISPLAY").unwrap_or_else(|_| ":99".to_string()),
        )
        .env("XDG_RUNTIME_DIR", runtime_dir)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::inherit())
        .spawn()
        .map_err(|error| {
            cloud_error(
                "CLOUD_INTERACTIVE_STREAM_MISSING",
                &format!("unable to start selkies stream server: {error}"),
            )
        })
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
        let failed = result.is_err();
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
                failure_context: if failed {
                    latest_failure_context(started_at)
                } else {
                    None
                },
            },
        )?;

        // Another occurrence may be queued on this already-running machine.
        // Claim again before sleeping; the loop exits when the queue is empty.
    }
}

fn setup_always_on_core(client: &Arc<CloudClient>) -> Result<(CliCore, String), KeresError> {
    let mut bundle_key = std::env::var("KERES_BUNDLE_KEY")
        .ok()
        .filter(|value| !value.is_empty())
        .map(Zeroizing::new);
    let mut provider_keys: Vec<(String, String)> = Vec::new();
    let download = match std::env::var("KERES_BUNDLE_DOWNLOAD_PATH")
        .ok()
        .filter(|value| !value.is_empty())
    {
        Some(path) => Some((path, String::new())),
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
                    .map(|path| {
                        (
                            path.to_string(),
                            bundle
                                .get("bundleId")
                                .and_then(|value| value.as_str())
                                .unwrap_or_default()
                                .to_string(),
                        )
                    })
            }
            None => None,
        },
    };
    let mut installed_bundle = std::env::var("KERES_BUNDLE_ID").unwrap_or_default();
    if let Some((path, bundle_id)) = download {
        let bundle_path = std::env::temp_dir().join("always-on.kbundle");
        client.download_bundle(&path, &bundle_path)?;
        let report = sync::install_bundle(&bundle_path, bundle_key.as_ref())?;
        provider_keys = report.provider_keys;
        let _ = std::fs::remove_file(&bundle_path);
        if !bundle_id.is_empty() {
            installed_bundle = bundle_id;
        }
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
    Ok((core, installed_bundle))
}

fn always_on_loop(
    client: &Arc<CloudClient>,
    image_version: &str,
    max_job_minutes: u64,
    display: &mut VirtualDisplay,
) -> Result<(), KeresError> {
    client.ready(RUNNER_VERSION, image_version)?;
    let (mut core, mut installed_bundle) = setup_always_on_core(client)?;
    let mut last_beat = 0u64;
    let mut last_bundle_check = now_ms();
    let mut last_job_poll = 0u64;
    loop {
        if shutdown_requested() {
            log::info!("always-on runner shutdown requested");
            break;
        }
        match client.claim_interactive() {
            Ok(Some(session)) => {
                log::info!(
                    "cloud_runner_byo_interactive_claimed session={} profile={}",
                    session.session_id,
                    session.profile_id
                );
                core.shutdown();
                display.stop();
                stop_stream_helpers(true);
                let child_result = run_interactive_child(client, &session, image_version);
                stop_stream_helpers(true);
                *display = start_virtual_display("always_on");
                let (next_core, next_bundle) = setup_always_on_core(client)?;
                core = next_core;
                installed_bundle = next_bundle;
                if let Err(error) = child_result {
                    log::warn!(
                        "cloud_runner_byo_interactive_failed session={} code={} message={}",
                        session.session_id,
                        error.code,
                        error.message
                    );
                }
                last_bundle_check = now_ms();
                continue;
            }
            Ok(None) => {}
            Err(error) => {
                log::warn!(
                    "cloud_runner_byo_interactive_poll_failed code={} message={}",
                    error.code,
                    error.message
                );
            }
        }
        let now = now_ms();
        if now.saturating_sub(last_job_poll) >= 2_500 {
            last_job_poll = now;
            if let Some(job) = client.claim()? {
                let started_at = now_ms();
                // Pause Always-On watches while a queued cloud job owns the
                // workspace/profile; restore the core afterwards.
                core.shutdown();
                let job_key = job.bundle_key.clone().map(Zeroizing::new).or_else(|| {
                    std::env::var("KERES_BUNDLE_KEY")
                        .ok()
                        .filter(|value| !value.is_empty())
                        .map(Zeroizing::new)
                });
                let result = execute_job(client, &job, job_key.as_ref(), max_job_minutes);
                let finished_at = now_ms();
                let failed = result.is_err();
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
                        failure_context: if failed {
                            latest_failure_context(started_at)
                        } else {
                            None
                        },
                    },
                )?;
                let (next_core, next_bundle) = setup_always_on_core(client)?;
                core = next_core;
                installed_bundle = next_bundle;
                last_bundle_check = now_ms();
                last_beat = now_ms();
                continue;
            }
        }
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
        std::thread::sleep(Duration::from_millis(500));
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

/// Cleans up streaming helpers left behind by an exited interactive child.
/// The cloud runner container is dedicated to Keres, so killing these helpers
/// by name is safe and prevents port 6080/6081 leaks between sessions.
/// Removes stale single-instance locks left by a previous container/browser
/// that was killed before it could shut down cleanly (BYO volumes are reused).
fn clear_stale_browser_locks(core: &CliCore, profile_id: &str) {
    let Ok(dir) = core.profiles.browser_data_dir(profile_id) else {
        return;
    };
    for name in [
        "SingletonLock",
        "SingletonSocket",
        "SingletonCookie",
        "lock",
        "LOCK",
        ".parentlock",
        "parent.lock",
    ] {
        let path = dir.join(name);
        if path.symlink_metadata().is_ok() {
            match std::fs::remove_file(&path) {
                Ok(()) => log::info!("cloud_runner_stale_lock_removed file={name}"),
                Err(error) => {
                    log::warn!("cloud_runner_stale_lock_remove_failed file={name} error={error}")
                }
            }
        }
    }
}

fn stop_stream_helpers(kill_display: bool) {
    let _ = Command::new("nginx")
        .args(["-c", "/etc/nginx/keres.conf", "-s", "quit"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    std::thread::sleep(Duration::from_millis(120));
    let _ = Command::new("pkill")
        .args(["-x", "nginx"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    let _ = Command::new("pkill")
        .args(["-f", "/usr/local/bin/selkies"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    if kill_display {
        let _ = Command::new("pkill")
            .args(["-x", "Xvfb"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
    std::thread::sleep(Duration::from_millis(180));
}

fn run_interactive_child(
    client: &Arc<CloudClient>,
    session: &InteractiveSession,
    image_version: &str,
) -> Result<(), KeresError> {
    let exe =
        std::env::current_exe().unwrap_or_else(|_| PathBuf::from("/usr/local/bin/keres-runner"));
    let transport = if session.transport.is_empty() {
        "selkies"
    } else {
        session.transport.as_str()
    };
    let x11_mode = if session.x11_mode.is_empty() {
        if transport == "novnc" {
            "tigervnc"
        } else {
            "xvfb"
        }
    } else {
        session.x11_mode.as_str()
    };
    let login_url = if session.login_url.is_empty() {
        "about:blank"
    } else {
        session.login_url.as_str()
    };
    let screen = format!(
        "{}x{}",
        session.viewport_width.max(320),
        session.viewport_height.max(360)
    );
    let mut command = Command::new(exe);
    command
        .env_remove("KERES_ENROLL_TOKEN")
        .env("KERES_MODE", "interactive")
        .env("KERES_EMBEDDED_INTERACTIVE", "1")
        .env("KERES_CONTROL_URL", client.control_url())
        .env("KERES_MACHINE_TOKEN", client.machine_token())
        .env("KERES_MACHINE_ID", client.machine_id())
        .env(
            "KERES_IMAGE_VERSION",
            if session.image_version.is_empty() {
                image_version
            } else {
                session.image_version.as_str()
            },
        )
        .env("KERES_SESSION_ID", &session.session_id)
        .env("KERES_PROFILE_ID", &session.profile_id)
        .env("KERES_LOGIN_URL", login_url)
        .env("KERES_WORKSPACE_ID", &session.workspace_id)
        .env("KERES_BUNDLE_ID", &session.bundle_id)
        .env("KERES_BUNDLE_DOWNLOAD_PATH", &session.bundle_download_path)
        .env("KERES_INTERACTIVE_SCREEN", screen)
        .env("KERES_INTERACTIVE_X11", x11_mode)
        .env("KERES_CLOUD_TRANSPORT", transport)
        .env("KERES_INTERACTIVE_STARTUP_TIMEOUT_MS", "90000")
        .env("KERES_CAMOUFOX_STARTUP_TIMEOUT_MS", "90000")
        .stdin(Stdio::null())
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit());
    if session.bundle_key.is_empty() {
        command.env_remove("KERES_BUNDLE_KEY");
    } else {
        command.env("KERES_BUNDLE_KEY", &session.bundle_key);
    }
    if session.bundle_source.is_empty() {
        command.env_remove("KERES_BUNDLE_SOURCE");
    } else {
        command.env("KERES_BUNDLE_SOURCE", &session.bundle_source);
    }
    if session.stream_origin.is_empty() {
        command.env_remove("SELKIES_ALLOWED_ORIGINS");
    } else {
        command.env("SELKIES_ALLOWED_ORIGINS", &session.stream_origin);
    }
    if session.mobile {
        command.env("KERES_INTERACTIVE_MOBILE", "1");
        if session.viewport_dpr > 1.0 {
            command.env("KERES_INTERACTIVE_DPR", session.viewport_dpr.to_string());
        } else {
            command.env_remove("KERES_INTERACTIVE_DPR");
        }
    } else {
        command.env_remove("KERES_INTERACTIVE_MOBILE");
        command.env_remove("KERES_INTERACTIVE_DPR");
    }
    let status = command
        .status()
        .map_err(|error| cloud_error("CLOUD_INTERACTIVE_SPAWN_FAILED", &error.to_string()))?;
    if !status.success() {
        let _ = client.mark_session_phase(
            &session.session_id,
            "failed",
            "CLOUD_BROWSER_PROCESS_FAILED",
            "The cloud browser process exited unexpectedly.",
        );
        return Err(cloud_error(
            "CLOUD_BROWSER_PROCESS_FAILED",
            &format!("interactive child exited with {status}"),
        ));
    }
    Ok(())
}

fn byo_loop(
    client: &Arc<CloudClient>,
    image_version: &str,
    max_job_minutes: u64,
    display: &mut VirtualDisplay,
) -> Result<(), KeresError> {
    client.ready(RUNNER_VERSION, image_version)?;
    let bundle_key = std::env::var("KERES_BUNDLE_KEY")
        .ok()
        .filter(|value| !value.is_empty())
        .map(Zeroizing::new);
    let mut last_job_poll = 0u64;
    loop {
        match client.claim_interactive() {
            Ok(Some(session)) => {
                log::info!(
                    "cloud_runner_byo_interactive_claimed session={} profile={}",
                    session.session_id,
                    session.profile_id
                );
                display.stop();
                stop_stream_helpers(true);
                let child_result = run_interactive_child(client, &session, image_version);
                stop_stream_helpers(true);
                *display = start_virtual_display("byo");
                if let Err(error) = child_result {
                    log::warn!(
                        "cloud_runner_byo_interactive_failed session={} code={} message={}",
                        session.session_id,
                        error.code,
                        error.message
                    );
                }
                last_job_poll = 0;
                continue;
            }
            Ok(None) => {}
            Err(error) => {
                log::warn!(
                    "cloud_runner_byo_interactive_poll_failed code={} message={}",
                    error.code,
                    error.message
                );
            }
        }
        let now = now_ms();
        if now.saturating_sub(last_job_poll) >= 2_500 {
            last_job_poll = now;
            if let Some(job) = client.claim()? {
                let started_at = now_ms();
                let job_key = job
                    .bundle_key
                    .clone()
                    .map(Zeroizing::new)
                    .or_else(|| bundle_key.clone());
                let result = execute_job(client, &job, job_key.as_ref(), max_job_minutes);
                let finished_at = now_ms();
                let failed = result.is_err();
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
                        failure_context: if failed {
                            latest_failure_context(started_at)
                        } else {
                            None
                        },
                    },
                )?;
                continue;
            }
        }
        // BYO nodes stay online; poll the queue without waking a provider.
        std::thread::sleep(Duration::from_millis(350));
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
    if let Some(path) = &job.profile_download_path {
        let overlay_key = job
            .profile_bundle_key
            .as_deref()
            .filter(|value| !value.is_empty())
            .map(|value| Zeroizing::new(value.to_string()))
            .or_else(|| bundle_key.cloned());
        let overlay_path = std::env::temp_dir().join(format!("{}.profile.kbundle", job.job_id));
        client.download_bundle(path, &overlay_path)?;
        let report = sync::install_profile_overlay_bundle(
            &overlay_path,
            overlay_key.as_ref(),
            &StoragePaths::resolve_headless()?,
        )?;
        if provider_keys.is_empty() {
            provider_keys = report.provider_keys;
        }
        let _ = std::fs::remove_file(&overlay_path);
        log::info!(
            "cloud_profile_overlay_installed files={} profiles={} provider_keys={}",
            report.files_written,
            report.profiles,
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
        if !job.trigger_vars.is_empty() {
            let vars: std::collections::HashMap<String, String> = job
                .trigger_vars
                .iter()
                .map(|(key, value)| (key.clone(), value.clone()))
                .collect();
            core.tasks.queue_event(
                &job.task_id,
                &job.occurrence_id,
                &job.trigger_event_id,
                &vars,
            )?;
        } else {
            core.tasks.queue(&job.task_id)?;
        }
        let _ = client.heartbeat(job, "task_queued", now_ms());
        let deadline = now_ms() + max_job_minutes * 60_000;
        let failure_detail = || -> Option<String> {
            core.tasks
                .attempts(&job.task_id)
                .ok()?
                .into_iter()
                .rfind(|attempt| !before.contains(&attempt.attempt_id))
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
                .rfind(|attempt| !before.contains(&attempt.attempt_id));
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

struct BuiltProfileState {
    path: PathBuf,
    sha256: String,
    bytes: u64,
}

const SAVE_UPLOAD_ATTEMPTS: u32 = 4;
const SAVE_RETRY_BACKOFF_MS: [u64; 4] = [2_000, 5_000, 10_000, 20_000];
const SAVE_RETRY_WAIT_MS: u64 = 170_000;
const SAVE_RETRY_PROGRESS_POLL_MS: u64 = 750;

fn upload_profile_state_once(
    client: &CloudClient,
    profile_id: &str,
    workspace_id: &str,
    base_bundle_id: &str,
    passphrase: &Zeroizing<String>,
    built: &BuiltProfileState,
    session_id: &str,
) -> Result<String, KeresError> {
    let bytes = std::fs::read(&built.path)
        .map_err(|error| KeresError::io("unable to read cloud state bundle", error))?;
    client.sync_profile_bundle(
        workspace_id,
        profile_id,
        base_bundle_id,
        &built.sha256,
        built.bytes,
        passphrase.as_str(),
        &bytes,
        session_id,
    )
}

fn is_transient_save_error(code: &str) -> bool {
    matches!(
        code,
        "CLOUD_CONTROL_UNAVAILABLE" | "CLOUD_BUNDLE_FAILED" | "CLOUD_PROTOCOL_ERROR"
    )
}

fn deliver_profile_state(
    client: &Arc<CloudClient>,
    profile_id: &str,
    workspace_id: &str,
    provider_keys: &[(String, String)],
    bundle_key: &Zeroizing<String>,
    session_id: &str,
    initial_base_bundle_id: &str,
) -> Result<Option<String>, KeresError> {
    let paths = StoragePaths::resolve_headless()?;
    let output = std::env::temp_dir().join(format!(
        "keres-cloud-state-{}-{}.kstate",
        profile_id,
        now_ms()
    ));
    let _ = client.mark_session_state_progress(session_id, "packing");
    let build_started = std::time::Instant::now();
    let created =
        sync::create_profile_state_bundle(&paths, bundle_key, provider_keys, profile_id, &output)?;
    log::info!(
        "cloud_profile_state_built build_ms={} bytes={} archive_bytes={}",
        build_started.elapsed().as_millis() as u64,
        created.bytes,
        created.archive_bytes
    );
    let built = BuiltProfileState {
        path: output,
        sha256: created.sha256,
        bytes: created.bytes,
    };

    let mut base_bundle_id = initial_base_bundle_id.to_string();
    if let Ok(status) = client.session_status(session_id) {
        if !status.latest_bundle_id.is_empty() {
            base_bundle_id = status.latest_bundle_id;
        }
    }
    let mut retry_marker = 0u64;
    let mut failure = String::new();
    let mut round = 0u32;
    let mut upload_ms = 0u64;
    let mut succeeded: Option<String> = None;
    let deadline_started = std::time::Instant::now();
    let hard_deadline = now_ms() + 280_000;

    'save: loop {
        round += 1;
        if let Ok(status) = client.session_status(session_id) {
            if status.state_status == "saved" {
                succeeded = Some("saved".to_string());
                break;
            }
            if !status.latest_bundle_id.is_empty() && status.latest_bundle_id != base_bundle_id {
                base_bundle_id = status.latest_bundle_id.clone();
            }
            if status.save_retry_requested_at_ms > retry_marker {
                retry_marker = status.save_retry_requested_at_ms;
            }
        }
        let progress = if round == 1 {
            "uploading"
        } else {
            "retrying upload"
        };
        let _ = client.mark_session_state_progress(session_id, progress);
        let upload_started = std::time::Instant::now();
        let attempt = upload_profile_state_once(
            client,
            profile_id,
            workspace_id,
            &base_bundle_id,
            bundle_key,
            &built,
            session_id,
        );
        upload_ms += upload_started.elapsed().as_millis() as u64;

        match attempt {
            Ok(bundle_id) => {
                log::info!("cloud_profile_state_uploaded bundle_id={bundle_id}");
                succeeded = Some(bundle_id);
                break;
            }
            Err(error) => {
                if error.code == "CLOUD_PROFILE_CONFLICT" {
                    if let Ok(status) = client.session_status(session_id) {
                        if !status.latest_bundle_id.is_empty()
                            && status.latest_bundle_id != base_bundle_id
                        {
                            base_bundle_id = status.latest_bundle_id;
                            let _ =
                                client.mark_session_state_progress(session_id, "rebasing bundle");
                            failure.clear();
                            round = 0;
                            continue 'save;
                        }
                    }
                }
                failure = error.message.clone();
                let transient = is_transient_save_error(error.code);
                if transient && round < SAVE_UPLOAD_ATTEMPTS && now_ms() < hard_deadline {
                    let delay = SAVE_RETRY_BACKOFF_MS
                        [(round.saturating_sub(1) as usize).min(SAVE_RETRY_BACKOFF_MS.len() - 1)];
                    let _ = client.mark_session_state_progress(
                        session_id,
                        &format!("retrying upload ({round}/{SAVE_UPLOAD_ATTEMPTS})"),
                    );
                    let mut slept = 0u64;
                    while slept < delay {
                        std::thread::sleep(Duration::from_millis(250));
                        slept += 250;
                        if let Ok(status) = client.session_status(session_id) {
                            if status.state_status == "saved" {
                                succeeded = Some("saved".to_string());
                                break 'save;
                            }
                            if status.save_retry_requested_at_ms > retry_marker {
                                retry_marker = status.save_retry_requested_at_ms;
                                if !status.latest_bundle_id.is_empty() {
                                    base_bundle_id = status.latest_bundle_id;
                                }
                            } else if !status.latest_bundle_id.is_empty()
                                && status.latest_bundle_id != base_bundle_id
                            {
                                base_bundle_id = status.latest_bundle_id;
                            }
                        }
                    }
                    continue 'save;
                }

                // Terminal for this upload round. Report failed, but keep the
                // runner alive briefly so Save & close -> Try saving again can
                // re-upload the exact saved bundle from disk.
                let _ = client.mark_session_state(session_id, "", "failed", &failure);
                eprintln!("cloud_profile_state_upload_failed {failure}");
                let _ = client.mark_session_state_progress(session_id, "waiting for retry");
                let retry_deadline = now_ms() + SAVE_RETRY_WAIT_MS;
                loop {
                    if now_ms() >= retry_deadline || now_ms() >= hard_deadline {
                        break 'save;
                    }
                    std::thread::sleep(Duration::from_millis(SAVE_RETRY_PROGRESS_POLL_MS));
                    match client.session_status(session_id) {
                        Ok(status) => {
                            if status.state_status == "saved" {
                                succeeded = Some("saved".to_string());
                                break 'save;
                            }
                            if status.save_retry_requested_at_ms > retry_marker {
                                retry_marker = status.save_retry_requested_at_ms;
                                if !status.latest_bundle_id.is_empty() {
                                    base_bundle_id = status.latest_bundle_id;
                                }
                                failure.clear();
                                round = 0;
                                continue 'save;
                            }
                        }
                        Err(_) => {
                            // Transient status read failure; keep waiting until deadline.
                        }
                    }
                }
            }
        }
    }
    let _ = std::fs::remove_file(&built.path);
    log::info!(
        "cloud_profile_state_upload_timing upload_ms={upload_ms} total_ms={} succeeded={}",
        deadline_started.elapsed().as_millis() as u64,
        succeeded.is_some()
    );
    Ok(succeeded)
}

fn latest_failure_context(started_at_ms: u64) -> Option<serde_json::Value> {
    let paths = StoragePaths::resolve_headless().ok()?;
    let dir = paths.ai_files_dir.join("failures");
    let mut best: Option<(u64, serde_json::Value)> = None;
    for entry in std::fs::read_dir(dir).ok()?.flatten() {
        if entry.path().extension().and_then(|ext| ext.to_str()) != Some("json") {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(entry.path()) else {
            continue;
        };
        let Ok(value) = serde_json::from_str::<serde_json::Value>(&text) else {
            continue;
        };
        let captured = value
            .get("capturedAtMs")
            .and_then(serde_json::Value::as_u64)
            .unwrap_or(0);
        if captured + 5_000 < started_at_ms {
            continue;
        }
        if best.as_ref().is_none_or(|(at, _)| captured > *at) {
            best = Some((captured, value));
        }
    }
    best.map(|(_, value)| value)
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

fn uses_selkies_transport() -> bool {
    std::env::var("KERES_CLOUD_TRANSPORT")
        .map(|value| !value.eq_ignore_ascii_case("novnc"))
        .unwrap_or(true)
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
        let (physical_width, physical_height) = crate::display::interactive_physical_screen_size();
        let geometry = format!("{width}x{height}");
        let physical_geometry = format!("{physical_width}x{physical_height}");
        let selkies_interactive = mode == "interactive" && uses_selkies_transport();

        let use_selkies = uses_selkies_transport();
        let prefer_xvfb = use_selkies
            || std::env::var("KERES_INTERACTIVE_X11")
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

        // Selkies can resize the Xvfb screen within the framebuffer's maximum.
        // Starting at the exact client size would make every later grow fail
        // with BadMatch, so Selkies sessions start with a large ceiling and
        // set the initial mode with `selkies resize` below.
        let screen = if selkies_interactive {
            "4096x4096x24".to_string()
        } else {
            format!("{geometry}x24")
        };
        let mut args: Vec<&str> = vec![
            &display,
            "-screen",
            "0",
            &screen,
            "-nolisten",
            "tcp",
            "-noreset",
        ];
        if selkies_interactive {
            args.extend([
                "-ac",
                "-s",
                "0",
                "-dpms",
                "+extension",
                "COMPOSITE",
                "+extension",
                "DAMAGE",
                "+extension",
                "GLX",
                "+extension",
                "RANDR",
                "+extension",
                "RENDER",
                "+extension",
                "MIT-SHM",
                "+extension",
                "XFIXES",
                "+extension",
                "XTEST",
            ]);
        } else {
            args.extend([
                "+extension",
                "RANDR",
                "+extension",
                "GLX",
                "+extension",
                "MIT-SHM",
            ]);
        }
        match std::process::Command::new("Xvfb")
            .args(&args)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::inherit())
            .spawn()
        {
            Ok(child) => {
                if wait_for_display(&display) {
                    let resized = if selkies_interactive {
                        resize_display_with_selkies(
                            physical_width,
                            physical_height,
                            Duration::from_secs(10),
                        )
                    } else {
                        false
                    };
                    log::info!(
                        "cloud_runner_xvfb_started display={display} geometry={geometry} physical={physical_geometry} framebuffer={screen} resized={resized}"
                    );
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

/// Xft/X11 DPI Gecko must see before launch. Gecko follows the system DPI
/// (`layout.css.devPixelsPerPx=-1.0`); Selkies only sends the phone DPR once
/// its client connects, which can be after the browser has already compiled
/// its viewport. Setting the same DPI up front makes startup deterministic
/// and avoids a desktop-width layout that never rescales.
pub fn gecko_xft_dpi(scale: f64) -> u32 {
    let scale = if scale.is_finite() {
        scale.clamp(1.0, 4.0)
    } else {
        1.0
    };
    (96.0 * scale).round() as u32
}

#[cfg(target_os = "linux")]
fn configure_gecko_scale() {
    let display = std::env::var("DISPLAY").unwrap_or_else(|_| ":99".to_string());
    let scale = crate::display::interactive_device_scale_factor();
    let dpi = gecko_xft_dpi(scale);
    if let Ok(mut child) = Command::new("xrdb")
        .arg("-merge")
        .env("DISPLAY", &display)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    {
        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(format!("Xft.dpi: {dpi}\n").as_bytes());
        }
        let _ = child.wait();
    }
    let _ = Command::new("xrandr")
        .args(["--dpi", &dpi.to_string()])
        .env("DISPLAY", &display)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    log::info!("cloud_runner_gecko_scale dpi={dpi} scale={scale:.3}");
}

#[cfg(target_os = "linux")]
fn resize_display_with_selkies(width: u32, height: u32, timeout: Duration) -> bool {
    let size = format!("{width}x{height}");
    let display = std::env::var("DISPLAY").unwrap_or_else(|_| ":99".to_string());
    let deadline = std::time::Instant::now() + timeout;
    loop {
        let status = Command::new("/usr/local/bin/selkies")
            .args(["resize", &size])
            .env("DISPLAY", &display)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        if status.map(|status| status.success()).unwrap_or(false) {
            log::info!("cloud_runner_display_resized width={width} height={height}");
            return true;
        }
        if std::time::Instant::now() >= deadline {
            log::warn!("cloud_runner_display_resize_failed size={size}");
            return false;
        }
        std::thread::sleep(Duration::from_millis(250));
    }
}

#[cfg(target_os = "linux")]
fn parse_display_geometry(text: &str) -> Option<(u32, u32)> {
    let mut width = None;
    let mut height = None;
    for token in text.split_whitespace() {
        if let Some(value) = token.strip_prefix("WIDTH=") {
            width = value.parse::<u32>().ok();
        } else if let Some(value) = token.strip_prefix("HEIGHT=") {
            height = value.parse::<u32>().ok();
        }
    }
    if let (Some(width), Some(height)) = (width, height) {
        if width > 0 && height > 0 {
            return Some((width, height));
        }
    }
    let mut values = text
        .split_whitespace()
        .filter_map(|value| value.parse::<u32>().ok());
    let width = values.next()?;
    let height = values.next()?;
    (width > 0 && height > 0).then_some((width, height))
}

#[cfg(target_os = "linux")]
fn display_geometry() -> Option<(u32, u32)> {
    let output = Command::new("xdotool")
        .args(["getdisplaygeometry", "--shell"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    parse_display_geometry(&String::from_utf8_lossy(&output.stdout))
}

#[cfg(target_os = "linux")]
fn focus_browser_window(id: &str) {
    xdotool(&["windowmap", id]);
    xdotool(&["windowraise", id]);
    xdotool(&["windowfocus", "--sync", id]);
    xdotool(&["windowactivate", id]);
}

#[cfg(target_os = "linux")]
fn primary_browser_window_id() -> Option<String> {
    let visible = browser_window_ids(true).unwrap_or_default();
    let all = browser_window_ids(false).unwrap_or_default();
    let candidates = if visible.is_empty() { all } else { visible };
    let mut best: Option<(String, u64)> = None;
    for id in &candidates {
        let Some((_, _, width, height)) = window_geometry(id) else {
            continue;
        };
        let area = u64::from(width) * u64::from(height);
        if area > 0 && best.as_ref().is_none_or(|(_, best_area)| area > *best_area) {
            best = Some((id.clone(), area));
        }
    }
    best.map(|(id, _)| id)
        .or_else(|| candidates.into_iter().next())
}

#[cfg(target_os = "linux")]
fn interactive_mobile() -> bool {
    std::env::var("KERES_INTERACTIVE_MOBILE").as_deref() == Ok("1")
}

#[cfg(target_os = "linux")]
fn geometry_matches_display(
    geometry: Option<(i32, i32, u32, u32)>,
    width: u32,
    height: u32,
) -> bool {
    let Some((x, y, current_width, current_height)) = geometry else {
        return false;
    };
    x.abs() <= 2
        && y.abs() <= 2
        && current_width.abs_diff(width) <= 2
        && current_height.abs_diff(height) <= 2
}

#[cfg(target_os = "linux")]
fn remove_wm_normal_hints(id: &str) {
    let _ = Command::new("xprop")
        .args(["-id", id, "-remove", "WM_NORMAL_HINTS"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

#[cfg(target_os = "linux")]
fn refit_browser_windows_to_display(size: (u32, u32)) {
    let (width, height) = size;
    let width_text = width.to_string();
    let height_text = height.to_string();
    let Some(id) = primary_browser_window_id() else {
        return;
    };
    // Chromium advertises a 500 CSS-pixel minimum window width (1375
    // physical pixels at phone DPR), and Gecko advertises desktop minimum
    // sizes. Both exceed a phone's root framebuffer. Clear the hints before
    // deciding whether a resize is needed so a later display change can also
    // shrink the window.
    remove_wm_normal_hints(&id);
    let current = window_geometry(&id);
    if geometry_matches_display(current, width, height) {
        return;
    }
    xdotool(&["windowmap", &id]);
    xdotool(&["windowmove", &id, "0", "0"]);
    xdotool(&["windowsize", &id, &width_text, &height_text]);
    focus_browser_window(&id);
    log::info!(
        "cloud_runner_browser_refit id={id} width={width} height={height} previous={current:?}"
    );
}

#[cfg(target_os = "linux")]
fn window_is_fullscreen(id: &str) -> bool {
    let output = Command::new("xprop")
        .args(["-id", id, "_NET_WM_STATE"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .output();
    output.is_ok_and(|output| {
        output.status.success()
            && String::from_utf8_lossy(&output.stdout).contains("_NET_WM_STATE_FULLSCREEN")
    })
}

/// Leaves the browser running in normal chrome long enough for startup
/// navigation (Ctrl+L / typing), then switches mobile sessions to fullscreen
/// so desktop tabs/omnibox UI takes no space on a phone viewport.
#[cfg(target_os = "linux")]
fn enter_mobile_fullscreen(_id: &str) {
    if !interactive_mobile() {
        return;
    }
    // Mobile sessions keep native browser chrome visible; only refit the window.
    let display =
        display_geometry().unwrap_or_else(crate::display::interactive_physical_screen_size);
    refit_browser_windows_to_display(display);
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
    let (screen_w, screen_h) = display_geometry().unwrap_or_else(interactive_screen_size);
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
    let (width, height) =
        display_geometry().unwrap_or_else(crate::display::interactive_physical_screen_size);
    let width = width.to_string();
    let height = height.to_string();
    let deadline = std::time::Instant::now() + timeout;
    let mut last_log_at = std::time::Instant::now();
    let mut saw_visible = false;
    let mut last_stats: Option<(f64, f64)> = None;
    loop {
        if let Some(id) = primary_browser_window_id() {
            // Gecko/Camoufox advertise large desktop minimum sizes and
            // Chromium advertises a 500 CSS-pixel minimum width; strip those
            // hints so true phone widths can be applied.
            remove_wm_normal_hints(&id);
            xdotool(&["windowmap", &id]);
            xdotool(&["windowmove", &id, "0", "0"]);
            xdotool(&["windowsize", &id, &width, &height]);
            focus_browser_window(&id);
            std::thread::sleep(Duration::from_millis(80));
            focus_browser_window(&id);
            let visible = browser_window_ids(true).unwrap_or_default();
            if !visible.is_empty() {
                saw_visible = true;
                match capture_window_stats(&id) {
                    Some((mean, stddev)) => {
                        last_stats = Some((mean, stddev));
                        if mean > 0.015 || stddev > 0.01 {
                            log::info!(
                                "cloud_runner_browser_visible id={id} windows={} geometry={width}x{height} mean={mean:.4} stddev={stddev:.4}",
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
                            "cloud_runner_browser_visible_unverified id={id} windows={} geometry={width}x{height}",
                            visible.len()
                        );
                        return Ok(());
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
        std::thread::sleep(Duration::from_millis(100));
    }
}

const CLOUD_START_URL: &str = "http://127.0.0.1:6080/__keres/start";

#[derive(Debug, Clone, PartialEq, Eq)]
enum StartupTarget {
    Url(String),
    Preserve,
}

fn is_blank_login_url(value: &str) -> bool {
    let normalized = value.trim().to_ascii_lowercase();
    normalized.is_empty()
        || matches!(
            normalized.as_str(),
            "about:blank" | "about:newtab" | "chrome://newtab" | "chrome://newtab/"
        )
}

fn choose_startup_target(requested: &str, has_restored_page: bool) -> StartupTarget {
    let trimmed = requested.trim();
    if !is_blank_login_url(trimmed) {
        return StartupTarget::Url(trimmed.to_string());
    }
    if has_restored_page {
        StartupTarget::Preserve
    } else {
        StartupTarget::Url(CLOUD_START_URL.to_string())
    }
}

#[derive(Debug, Clone)]
struct BrowserPageTarget {
    id: String,
    url: String,
    web_socket_url: String,
}

fn is_real_restored_page(url: &str) -> bool {
    let normalized = url.trim().to_ascii_lowercase();
    normalized.starts_with("http://")
        || normalized.starts_with("https://")
        || normalized.starts_with("file://")
}

fn devtools_http(browser_data_dir: &Path, path: &str) -> Option<String> {
    let content = std::fs::read_to_string(browser_data_dir.join("DevToolsActivePort")).ok()?;
    let port = content.lines().next()?.trim().parse::<u16>().ok()?;
    let agent = ureq::AgentBuilder::new()
        .timeout(Duration::from_millis(1_200))
        .build();
    let response = agent
        .get(&format!("http://127.0.0.1:{port}{path}"))
        .call()
        .ok()?;
    response.into_string().ok()
}

fn chromium_pages(browser_data_dir: &Path) -> Option<Vec<BrowserPageTarget>> {
    let body = devtools_http(browser_data_dir, "/json/list")?;
    let value: serde_json::Value = serde_json::from_str(&body).ok()?;
    Some(
        value
            .as_array()?
            .iter()
            .filter_map(|item| {
                if item.get("type")?.as_str()? != "page" {
                    return None;
                }
                Some(BrowserPageTarget {
                    id: item.get("id")?.as_str()?.to_string(),
                    url: item.get("url")?.as_str()?.to_string(),
                    web_socket_url: item
                        .get("webSocketDebuggerUrl")
                        .and_then(serde_json::Value::as_str)
                        .unwrap_or_default()
                        .to_string(),
                })
            })
            .collect(),
    )
}

fn preserve_cdp_page(browser_data_dir: &Path, page: &BrowserPageTarget) -> bool {
    devtools_http(browser_data_dir, &format!("/json/activate/{}", page.id)).is_some()
}

/// Navigates the active Chromium page through CDP. Kiosk mode has no address
/// bar, so startup navigation cannot use Ctrl+L. This also avoids adding a
/// second tab when a restored session is present.
#[cfg(target_os = "linux")]
fn navigate_chromium_cdp(browser_data_dir: &Path, target_url: &str) -> bool {
    use futures_util::{SinkExt, StreamExt};
    use tokio_tungstenite::tungstenite::Message;

    let Some(pages) = chromium_pages(browser_data_dir) else {
        return false;
    };
    let Some(page) = pages
        .iter()
        .find(|page| !is_real_restored_page(&page.url))
        .or_else(|| pages.first())
    else {
        return false;
    };
    if page.web_socket_url.is_empty() {
        return false;
    }
    let runtime = match tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    {
        Ok(runtime) => runtime,
        Err(error) => {
            log::warn!("cloud_runner_cdp_nav_runtime_failed {}", error);
            return false;
        }
    };
    runtime.block_on(async {
        let (mut socket, _) = match tokio::time::timeout(
            Duration::from_secs(4),
            tokio_tungstenite::connect_async(page.web_socket_url.as_str()),
        )
        .await
        {
            Ok(Ok(pair)) => pair,
            Ok(Err(error)) => {
                log::warn!("cloud_runner_cdp_nav_connect_failed {}", error);
                return false;
            }
            Err(_) => {
                log::warn!("cloud_runner_cdp_nav_connect_timeout");
                return false;
            }
        };
        let request = serde_json::json!({
            "id": 1,
            "method": "Page.navigate",
            "params": { "url": target_url }
        })
        .to_string();
        if let Err(error) = socket.send(Message::Text(request.into())).await {
            log::warn!("cloud_runner_cdp_nav_send_failed {}", error);
            return false;
        }
        let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
        loop {
            let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
            if remaining.is_zero() {
                log::warn!("cloud_runner_cdp_nav_response_timeout");
                return false;
            }
            match tokio::time::timeout(remaining, socket.next()).await {
                Ok(Some(Ok(Message::Text(text)))) => {
                    let Ok(value) = serde_json::from_str::<serde_json::Value>(&text) else {
                        continue;
                    };
                    if value.get("id").and_then(serde_json::Value::as_u64) != Some(1) {
                        continue;
                    }
                    if value.get("error").is_some_and(|error| !error.is_null()) {
                        log::warn!("cloud_runner_cdp_nav_error {}", value["error"]);
                        return false;
                    }
                    return true;
                }
                Ok(Some(Ok(_))) => continue,
                Ok(Some(Err(error))) => {
                    log::warn!("cloud_runner_cdp_nav_read_failed {}", error);
                    return false;
                }
                Ok(None) => return false,
                Err(_) => {
                    log::warn!("cloud_runner_cdp_nav_response_timeout");
                    return false;
                }
            }
        }
    })
}

#[cfg(target_os = "linux")]
fn finish_mobile_startup(id: Option<&str>) {
    if !interactive_mobile() {
        return;
    }
    if let Some(id) = id {
        enter_mobile_fullscreen(id);
        return;
    }
    for _ in 0..40 {
        if let Some(id) = primary_browser_window_id() {
            enter_mobile_fullscreen(&id);
            return;
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    log::warn!("cloud_runner_mobile_fullscreen_skipped no_browser_window");
}

#[cfg(target_os = "linux")]
fn browser_window_title(id: &str) -> Option<String> {
    let output = Command::new("xprop")
        .args(["-id", id, "_NET_WM_NAME"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&output.stdout);
    let (_, value) = text.split_once('=')?;
    Some(value.trim().trim_matches('"').trim().to_string())
}

fn gecko_title_looks_blank(title: &str) -> bool {
    let normalized = title.trim().to_ascii_lowercase();
    normalized.is_empty()
        || matches!(
            normalized.as_str(),
            "mozilla firefox" | "firefox" | "camoufox"
        )
        || normalized.starts_with("about:blank")
        || normalized.contains("about:blank")
        || normalized == "new tab"
        || normalized.starts_with("new tab ")
}

#[cfg(target_os = "linux")]
fn open_login_url(url: &str, browser_data_dir: Option<PathBuf>, gecko: bool) {
    let mut target = if is_blank_login_url(url) {
        None
    } else {
        Some(StartupTarget::Url(url.trim().to_string()))
    };
    let mut cdp_wait = 0u8;
    for _ in 0..120 {
        if target.is_none() {
            if let Some(dir) = browser_data_dir.as_deref() {
                if let Some(pages) = chromium_pages(dir) {
                    if let Some(page) = pages.iter().find(|page| is_real_restored_page(&page.url)) {
                        let activated = preserve_cdp_page(dir, page);
                        log::info!(
                            "cloud_runner_restored_session_preserved pages={} active={activated}",
                            pages.len()
                        );
                        finish_mobile_startup(primary_browser_window_id().as_deref());
                        return;
                    }
                    if !pages.is_empty() || cdp_wait >= 8 {
                        target = Some(choose_startup_target(url, false));
                    } else {
                        cdp_wait = cdp_wait.saturating_add(1);
                    }
                } else {
                    cdp_wait = cdp_wait.saturating_add(1);
                    if cdp_wait >= 24 {
                        if gecko {
                            let id = primary_browser_window_id();
                            let blank = id
                                .as_deref()
                                .and_then(browser_window_title)
                                .as_deref()
                                .is_some_and(gecko_title_looks_blank);
                            if blank {
                                log::info!(
                                    "cloud_runner_gecko_blank_start_page id={}",
                                    id.unwrap_or_default()
                                );
                                target = Some(StartupTarget::Url(CLOUD_START_URL.to_string()));
                            } else {
                                log::info!(
                                    "cloud_runner_login_url_preserved gecko_restored_session"
                                );
                                finish_mobile_startup(id.as_deref());
                                return;
                            }
                        } else {
                            log::info!("cloud_runner_login_url_preserved no_devtools_pages");
                            finish_mobile_startup(primary_browser_window_id().as_deref());
                            return;
                        }
                    }
                }
            } else {
                log::info!("cloud_runner_login_url_preserved no_profile_dir");
                finish_mobile_startup(primary_browser_window_id().as_deref());
                return;
            }
        }
        let Some(StartupTarget::Url(target_url)) = target.clone() else {
            finish_mobile_startup(primary_browser_window_id().as_deref());
            return;
        };
        let Some(id) = primary_browser_window_id() else {
            std::thread::sleep(Duration::from_millis(250));
            continue;
        };
        let target_is_start = target_url == CLOUD_START_URL;
        if !gecko && interactive_mobile() {
            if let Some(dir) = browser_data_dir.as_deref() {
                if navigate_chromium_cdp(dir, &target_url) {
                    if target_is_start {
                        log::info!("cloud_runner_start_page_opened cdp=true");
                    } else {
                        log::info!("cloud_runner_login_url_opened cdp=true");
                    }
                    std::thread::sleep(Duration::from_millis(450));
                    enter_mobile_fullscreen(&id);
                    return;
                }
            }
        }
        focus_browser_window(&id);
        std::thread::sleep(Duration::from_millis(800));
        xdotool(&["key", "--window", &id, "--clearmodifiers", "ctrl+l"]);
        xdotool(&[
            "type",
            "--window",
            &id,
            "--clearmodifiers",
            "--delay",
            "20",
            &target_url,
        ]);
        xdotool(&["key", "--window", &id, "Return"]);
        if target_url == CLOUD_START_URL {
            log::info!("cloud_runner_start_page_opened");
        } else {
            log::info!("cloud_runner_login_url_opened");
        }
        std::thread::sleep(Duration::from_millis(900));
        enter_mobile_fullscreen(&id);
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

fn wait_for_stream_http(session_id: &str, timeout: std::time::Duration) -> bool {
    let deadline = std::time::Instant::now() + timeout;
    let address = std::net::SocketAddr::from(([127, 0, 0, 1], 6080));
    let path = format!("/v1/cloud/sessions/{}/stream/", safe_session_id(session_id));
    let request = format!("GET {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n");
    loop {
        if let Ok(mut stream) =
            std::net::TcpStream::connect_timeout(&address, std::time::Duration::from_millis(250))
        {
            let _ = stream.set_read_timeout(Some(std::time::Duration::from_millis(1000)));
            let _ = stream.set_write_timeout(Some(std::time::Duration::from_millis(1000)));
            if stream.write_all(request.as_bytes()).is_ok() {
                let mut buf = [0u8; 256];
                if let Ok(read) = stream.read(&mut buf) {
                    if read > 0 {
                        let head = String::from_utf8_lossy(&buf[..read]);
                        let status = head
                            .lines()
                            .next()
                            .and_then(|line| line.split_whitespace().nth(1))
                            .and_then(|value| value.parse::<u16>().ok());
                        if status == Some(200) {
                            return true;
                        }
                    }
                }
            }
        }
        if std::time::Instant::now() >= deadline {
            return false;
        }
        std::thread::sleep(std::time::Duration::from_millis(250));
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
    for attempt in 0..80 {
        if client
            .mark_session_phase(session_id, phase, error_code, error_message)
            .is_ok()
        {
            return;
        }
        if attempt < 79 {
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

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::{
        choose_startup_target, gecko_title_looks_blank, gecko_xft_dpi, is_blank_login_url,
        is_real_restored_page, parse_display_geometry, StartupTarget, CLOUD_START_URL,
    };

    #[test]
    fn chooses_start_page_only_when_no_tab_was_restored() {
        assert!(is_blank_login_url("about:blank"));
        assert!(is_blank_login_url("about:newtab"));
        assert!(is_blank_login_url("chrome://newtab/"));
        assert_eq!(
            choose_startup_target("about:blank", false),
            StartupTarget::Url(CLOUD_START_URL.to_string())
        );
        assert_eq!(choose_startup_target("", true), StartupTarget::Preserve);
        assert_eq!(
            choose_startup_target("https://example.com", false),
            StartupTarget::Url("https://example.com".to_string())
        );
    }

    #[test]
    fn only_real_web_tabs_count_as_restored_pages() {
        assert!(is_real_restored_page("https://example.com"));
        assert!(is_real_restored_page("http://localhost:8080/"));
        assert!(!is_real_restored_page("chrome://newtab/"));
        assert!(!is_real_restored_page("about:blank"));
        assert!(!is_real_restored_page(
            "devtools://devtools/bundled/inspector.html"
        ));
    }

    #[test]
    fn parses_xdotool_shell_display_geometry() {
        assert_eq!(
            parse_display_geometry("WIDTH=1280\nHEIGHT=480\n"),
            Some((1280, 480))
        );
        assert_eq!(parse_display_geometry("1280 480\n"), Some((1280, 480)));
    }

    #[test]
    fn rejects_invalid_display_geometry() {
        assert_eq!(parse_display_geometry("0 480"), None);
        assert_eq!(parse_display_geometry("1280"), None);
        assert_eq!(parse_display_geometry(""), None);
    }

    #[test]
    fn accepts_border_trimmed_geometry_but_rejects_min_width_clipping() {
        assert!(super::geometry_matches_display(
            Some((0, 0, 1079, 2178)),
            1081,
            2178
        ));
        assert!(!super::geometry_matches_display(
            Some((0, 0, 1375, 2178)),
            1081,
            2178
        ));
    }

    #[test]
    fn gecko_xft_dpi_matches_phone_device_scale() {
        assert_eq!(gecko_xft_dpi(2.75), 264);
        assert_eq!(gecko_xft_dpi(3.0), 288);
        assert_eq!(gecko_xft_dpi(1.0), 96);
        assert_eq!(gecko_xft_dpi(f64::NAN), 96);
        assert_eq!(gecko_xft_dpi(99.0), 384);
    }

    #[test]
    fn detects_gecko_blank_window_titles_without_overwriting_restored_pages() {
        assert!(gecko_title_looks_blank("Mozilla Firefox"));
        assert!(gecko_title_looks_blank("Camoufox"));
        assert!(gecko_title_looks_blank("about:blank — Mozilla Firefox"));
        assert!(!gecko_title_looks_blank("Example Domain — Mozilla Firefox"));
        assert!(!gecko_title_looks_blank(
            "Keres Cloud Browser — Mozilla Firefox"
        ));
    }
}
