#![cfg(test)]
use std::sync::Arc;
use std::time::Duration;

use crate::automation::manager::AutomationManager;
use crate::automation::model::AutomationOperation;
use crate::engines::EngineRegistry;
use crate::profile::events::ProfileEventBus;
use crate::profile::manager::ProfileManager;
use crate::profile::repository::ProfileRepository;
use crate::runtime::health::HealthMonitor;
use crate::runtime::manager::RuntimeManager;
use crate::runtime::model::ResourceLimits;
use crate::runtime::provider::ProviderRegistry;
use crate::runtime::registry::RuntimeRegistry;
use crate::session::manager::SessionManager;
use crate::session::model::SessionOwner;

struct ChromiumSelector;
impl crate::engines::core::selection::EngineSelector for ChromiumSelector {
    fn resolve(
        &self,
        preference: crate::profile::model::ProfileEngine,
    ) -> Result<crate::runtime::model::Engine, crate::errors::KeresError> {
        Ok(match preference {
            crate::profile::model::ProfileEngine::Chromium => {
                crate::runtime::model::Engine::Chromium
            }
            crate::profile::model::ProfileEngine::Gecko => crate::runtime::model::Engine::Gecko,
            crate::profile::model::ProfileEngine::Camoufox => {
                crate::runtime::model::Engine::Camoufox
            }
            crate::profile::model::ProfileEngine::Automatic => {
                crate::runtime::model::Engine::Chromium
            }
        })
    }
    fn ensure_launchable(
        &self,
        _engine: crate::runtime::model::Engine,
    ) -> Result<(), crate::errors::KeresError> {
        Ok(())
    }
}

/// Live diagnostic for AI-preview page attach: reproduces EXACTLY what
/// `human_ai_run` validates — session by runtime, then `list_pages` — but
/// against the real "Testing Profile" runtime the app launched. Run with the
/// profile browser open:
///
/// ```text
/// set KERES_LIVE_SMOKE=1 && cargo test --lib live_preview_session_diagnostic -- --nocapture
/// ```
///
/// Every line names the failing half (no runtime / session refused / pages
/// unreadable), matching the `page_attach_note` strings the preview shows.
#[test]
#[ignore]
fn live_preview_session_diagnostic() {
    if std::env::var_os("KERES_LIVE_SMOKE").is_none() {
        eprintln!("skipping: set KERES_LIVE_SMOKE=1 with Testing Profile running");
        return;
    }
    fn short(id: &str) -> String {
        format!("{}…", id.chars().take(6).collect::<String>())
    }
    let Some(appdata) = std::env::var_os("APPDATA").map(std::path::PathBuf::from) else {
        panic!("APPDATA must exist");
    };
    let base = appdata.join("com.keres.browser");
    let runtimes_dir = base.join("runtimes");
    let profiles_dir = base.join("profiles");

    let engines = Arc::new(EngineRegistry::new(runtimes_dir.clone()));
    let providers = Arc::new(ProviderRegistry::new());
    engines.register_into(&providers);
    let registry = Arc::new(RuntimeRegistry::new());
    let events = Arc::new(crate::runtime::EventBus::new());
    let health = Arc::new(HealthMonitor::new(
        Arc::clone(&registry),
        Arc::clone(&events),
        Duration::from_secs(5),
    ));
    let runtime_manager = Arc::new(RuntimeManager::new(
        Arc::clone(&registry),
        providers,
        events,
        health,
        ResourceLimits::default(),
    ));
    let sessions = Arc::new(SessionManager::new(
        Arc::clone(&runtime_manager),
        Arc::new(crate::session::events::SessionEventBus::new()),
    ));

    // Half 1: is Testing Profile's runtime alive in THIS manager's view?
    // (The app and this test each own a RuntimeManager over the same
    // runtimes dir; a runtime the app launched may not be visible here —
    // that itself is a finding.)
    let runtimes = runtime_manager.list_runtimes();
    eprintln!("[diag] runtimes visible here: {}", runtimes.len());
    for runtime in &runtimes {
        eprintln!(
            "[diag]   {} state={:?}",
            short(&runtime.runtime_id),
            runtime.state
        );
    }
    let mut runtimes = runtimes;
    if !runtimes
        .iter()
        .any(|r| format!("{:?}", r.state).contains("Running"))
    {
        // Nothing alive: launch Testing Profile ourselves (same calls the
        // app makes from the Launch button).
        use crate::fingerprint::{manager::EnvironmentManager, repository::EnvironmentRepository};
        use crate::network::{
            credential_store::KeyringCredentialStore, events::NetworkEventBus as NetworkEvents,
            manager::NetworkManager,
        };
        let repository = ProfileRepository::new(profiles_dir.clone());
        repository.ensure_root().expect("profiles root");
        let env_runtime = Arc::clone(&runtime_manager);
        let profiles = Arc::new(ProfileManager::new(
            repository,
            Arc::new(crate::profile::events::ProfileEventBus::new()),
            Arc::clone(&runtime_manager),
            Arc::new(ChromiumSelector),
            Arc::new(EnvironmentManager::new(
                EnvironmentRepository::new(profiles_dir.clone()),
                Box::new(move |pid| env_runtime.profile_has_active_runtime(pid)),
            )),
            Arc::new(NetworkManager::new(
                Arc::new(KeyringCredentialStore),
                Arc::new(NetworkEvents::new()),
            )),
        ));
        let target = profiles
            .list()
            .into_iter()
            .find(|p| p.name.to_ascii_lowercase().contains("testing profile"))
            .expect("a profile named 'Testing Profile'")
            .id
            .clone();
        eprintln!("[diag] launching Testing Profile ({}) ...", short(&target));
        profiles.launch(&target).expect("profile launch");
        std::thread::sleep(Duration::from_secs(6));
        runtimes = runtime_manager.list_runtimes();
        eprintln!("[diag] runtimes visible after launch: {}", runtimes.len());
    }
    let Some(runtime) = runtimes
        .iter()
        .find(|r| format!("{:?}", r.state).contains("Running"))
        .cloned()
    else {
        panic!("still no Running runtime after launching Testing Profile");
    };
    eprintln!("[diag] using runtime {}", short(&runtime.runtime_id));

    // Half 2: the recorder's exact calls — create session (owner user),
    // then list_pages (the preview validation).
    let sess = sessions
        .create_session(&runtime.runtime_id, SessionOwner::User { id: None })
        .expect("recorder-style session creation");
    eprintln!("[diag] session {} created", short(&sess.session_id));
    let pages = sessions
        .list_pages(&sess.session_id)
        .expect("preview-style list_pages");
    eprintln!("[diag] pages live: {}", pages.len());
    for page in &pages {
        eprintln!(
            "[diag]   {} url={} title={}",
            short(&page.page_id),
            page.url.chars().take(80).collect::<String>(),
            page.title.chars().take(60).collect::<String>()
        );
    }
    assert!(
        !pages.is_empty(),
        "session has no open pages — open a page in Testing Profile"
    );
    eprintln!("[diag] SESSION PATH OK — preview attach should succeed for these ids");
}

#[test]
#[ignore]
fn live_tab_smoke_two_sites_visibility_and_drain() {
    if std::env::var_os("KERES_LIVE_SMOKE").is_none() {
        eprintln!("skipping: set KERES_LIVE_SMOKE=1 to run live tab smoke (visits example.com + google.com)");
        return;
    }
    let Some(appdata) = std::env::var_os("APPDATA").map(std::path::PathBuf::from) else {
        panic!("APPDATA must exist");
    };
    let base = appdata.join("com.keres.browser");
    let runtimes_dir = base.join("runtimes");
    let profiles_dir = base.join("profiles");

    let engines = Arc::new(EngineRegistry::new(runtimes_dir.clone()));
    let providers = Arc::new(ProviderRegistry::new());
    engines.register_into(&providers);
    let registry = Arc::new(RuntimeRegistry::new());
    let events = Arc::new(crate::runtime::EventBus::new());
    let health = Arc::new(HealthMonitor::new(
        Arc::clone(&registry),
        Arc::clone(&events),
        Duration::from_secs(5),
    ));
    let runtime_manager = Arc::new(RuntimeManager::new(
        Arc::clone(&registry),
        providers,
        events,
        health,
        ResourceLimits::default(),
    ));
    let sessions = Arc::new(SessionManager::new(
        Arc::clone(&runtime_manager),
        Arc::new(crate::session::events::SessionEventBus::new()),
    ));
    let automation = Arc::new(AutomationManager::new(
        Arc::clone(&sessions),
        Arc::new(crate::automation::events::AutomationEventBus::new()),
    ));

    // Find running runtime or launch a profile
    let runtime = {
        let list = runtime_manager.list_runtimes();
        println!("[smoke_tabs] runtimes: {}", list.len());
        let running = list
            .iter()
            .find(|r| format!("{:?}", r.state).contains("Running"))
            .cloned();
        if let Some(r) = running {
            println!("[smoke_tabs] using running runtime {}", r.runtime_id);
            r
        } else {
            let repository = ProfileRepository::new(profiles_dir.clone());
            repository.ensure_root().expect("profiles root");
            let env_runtime = Arc::clone(&runtime_manager);
            use crate::fingerprint::{
                manager::EnvironmentManager, repository::EnvironmentRepository,
            };
            use crate::network::{
                credential_store::KeyringCredentialStore, events::NetworkEventBus as NetworkEvents,
                manager::NetworkManager,
            };
            let environments = Arc::new(EnvironmentManager::new(
                EnvironmentRepository::new(profiles_dir.clone()),
                Box::new(move |pid| env_runtime.profile_has_active_runtime(pid)),
            ));
            let profiles = Arc::new(ProfileManager::new(
                repository,
                Arc::new(ProfileEventBus::new()),
                Arc::clone(&runtime_manager),
                Arc::new(ChromiumSelector),
                environments,
                Arc::new(NetworkManager::new(
                    Arc::new(KeyringCredentialStore),
                    Arc::new(NetworkEvents::new()),
                )),
            ));
            let all_profiles = profiles.list();
            let target = all_profiles
                .first()
                .expect("at least one profile")
                .id
                .clone();
            if let Some(rt) = runtime_manager.find_active_runtime_for_profile(&target) {
                println!(
                    "[smoke_tabs] profile {} already has runtime {}",
                    target, rt.runtime_id
                );
                rt
            } else {
                println!("[smoke_tabs] launching profile {} ...", target);
                let _desc = profiles.launch(&target).expect("profile launch");
                std::thread::sleep(Duration::from_secs(4));
                runtime_manager
                    .find_active_runtime_for_profile(&target)
                    .expect("runtime after launch")
            }
        }
    };
    println!("[smoke_tabs] runtime {} ready", runtime.runtime_id);
    let sess = sessions
        .create_session_with_permissions(
            &runtime.runtime_id,
            SessionOwner::Agent {
                id: "smoke_tabs".into(),
            },
            crate::agent::permissions::session_permissions(
                crate::config::McpAccessPreset::FullyAutomate,
            ),
        )
        .expect("session");
    println!("[smoke_tabs] session {}", sess.session_id);
    let mut pages = sessions.list_pages(&sess.session_id).expect("list pages");
    println!("[smoke_tabs] initial pages: {}", pages.len());
    if pages.is_empty() {
        let p = sessions.create_page(&sess.session_id).expect("create page");
        pages = sessions.list_pages(&sess.session_id).expect("pages");
        println!("[smoke_tabs] created page {}", p.page_id);
    }
    let page1 = pages[0].page_id.clone();
    println!("[smoke_tabs] page1={} -> https://example.com", page1);
    let r = automation.execute(crate::automation::model::AutomationRequest {
        session_id: sess.session_id.clone(),
        action_id: None,
        operation: AutomationOperation::Navigate {
            page_id: page1.clone(),
            url: "https://example.com".to_string(),
            wait_until: None,
        },
    });
    println!(
        "[smoke_tabs] navigate page1: {:?}",
        r.as_ref()
            .map(|v| v.status)
            .unwrap_or(crate::automation::model::ActionStatus::Failed)
    );
    std::thread::sleep(Duration::from_secs(2));
    pages = sessions.list_pages(&sess.session_id).expect("pages");
    for p in &pages {
        println!(
            "[smoke_tabs]  page {} url={} title={}",
            p.page_id, p.url, p.title
        );
    }

    println!("[smoke_tabs] creating page2 (second new tab) -> https://www.google.com");
    let page2 = sessions
        .create_page(&sess.session_id)
        .expect("create page2")
        .page_id;
    println!("[smoke_tabs] page2={}", page2);
    let r2 = automation.execute(crate::automation::model::AutomationRequest {
        session_id: sess.session_id.clone(),
        action_id: None,
        operation: AutomationOperation::Navigate {
            page_id: page2.clone(),
            url: "https://www.google.com".to_string(),
            wait_until: None,
        },
    });
    println!(
        "[smoke_tabs] navigate page2: {:?}",
        r2.as_ref()
            .map(|v| v.status)
            .unwrap_or(crate::automation::model::ActionStatus::Failed)
    );
    std::thread::sleep(Duration::from_secs(3));
    pages = sessions.list_pages(&sess.session_id).expect("pages");
    println!("[smoke_tabs] pages after page2 ({} total):", pages.len());
    for p in &pages {
        println!(
            "[smoke_tabs]  page {} url={} title={}",
            p.page_id, p.url, p.title
        );
    }

    // Activate page2, then probe visibility
    println!("[smoke_tabs] activating page2 {} ...", page2);
    let act = sessions.activate_page(&sess.session_id, &page2);
    println!("[smoke_tabs] activate page2: {:?}", act);
    std::thread::sleep(Duration::from_millis(800));
    for p in &pages {
        let r = automation.execute(crate::automation::model::AutomationRequest {
            session_id: sess.session_id.clone(),
            action_id: None,
            operation: AutomationOperation::Evaluate {
                page_id: p.page_id.clone(),
                script: "JSON.stringify({visible: document.visibilityState, url: location.href})"
                    .to_string(),
            },
        });
        println!(
            "[smoke_tabs] visibility page {} -> {:?}",
            p.page_id,
            r.map(|v| v.data)
        );
    }

    // Inject capture + drain envelope
    let cap = crate::human::capture::capture_script();
    let drain = crate::human::capture::drain_script();
    println!("[smoke_tabs] injecting capture on all pages...");
    for p in &pages {
        let r = automation.execute(crate::automation::model::AutomationRequest {
            session_id: sess.session_id.clone(),
            action_id: None,
            operation: AutomationOperation::Evaluate {
                page_id: p.page_id.clone(),
                script: cap.clone(),
            },
        });
        println!(
            "[smoke_tabs] inject page {} -> {:?}",
            p.page_id,
            r.map(|v| v.data)
        );
    }
    // Simulate events
    let sim1 = r#"window.__keresHumanEvents = window.__keresHumanEvents || []; window.__keresHumanEvents.push({kind:"click", selector:"a", tag:"a", text:"link", pageUrl: location.href, href:"https://example.com/a", ts: Date.now()}); "1";"#;
    let sim2 = r#"window.__keresHumanEvents = window.__keresHumanEvents || []; window.__keresHumanEvents.push({kind:"fill", selector:"input", tag:"input", value:"hello", pageUrl: location.href, ts: Date.now()+5}); "1";"#;
    let _ = automation.execute(crate::automation::model::AutomationRequest {
        session_id: sess.session_id.clone(),
        action_id: None,
        operation: AutomationOperation::Evaluate {
            page_id: page1.clone(),
            script: sim1.to_string(),
        },
    });
    let _ = automation.execute(crate::automation::model::AutomationRequest {
        session_id: sess.session_id.clone(),
        action_id: None,
        operation: AutomationOperation::Evaluate {
            page_id: page2.clone(),
            script: sim2.to_string(),
        },
    });
    println!("[smoke_tabs] draining...");
    for p in &pages {
        let r = automation.execute(crate::automation::model::AutomationRequest {
            session_id: sess.session_id.clone(),
            action_id: None,
            operation: AutomationOperation::Evaluate {
                page_id: p.page_id.clone(),
                script: drain.clone(),
            },
        });
        println!(
            "[smoke_tabs] drain page {} -> {:?}",
            p.page_id,
            r.as_ref().map(|v| v.data.clone())
        );
        if let Ok(v) = r {
            if let Some(data) = v.data {
                let s = data.to_string();
                println!("[smoke_tabs]  raw: {}", &s[..std::cmp::min(400, s.len())]);
            }
        }
    }

    // Also test create third page (switch tab)
    println!("[smoke_tabs] creating page3 (third tab) -> https://example.org");
    let page3 = sessions
        .create_page(&sess.session_id)
        .expect("page3")
        .page_id;
    println!("[smoke_tabs] page3={}", page3);
    let _ = automation.execute(crate::automation::model::AutomationRequest {
        session_id: sess.session_id.clone(),
        action_id: None,
        operation: AutomationOperation::Navigate {
            page_id: page3.clone(),
            url: "https://example.org".to_string(),
            wait_until: None,
        },
    });
    std::thread::sleep(Duration::from_secs(2));
    let _ = sessions.activate_page(&sess.session_id, &page3);
    std::thread::sleep(Duration::from_millis(500));
    for p in sessions.list_pages(&sess.session_id).expect("pages") {
        let r = automation.execute(crate::automation::model::AutomationRequest {
            session_id: sess.session_id.clone(),
            action_id: None,
            operation: AutomationOperation::Evaluate {
                page_id: p.page_id.clone(),
                script: "JSON.stringify(document.visibilityState)".to_string(),
            },
        });
        println!(
            "[smoke_tabs] after page3 visibility {} -> {:?}",
            p.page_id,
            r.map(|v| v.data)
        );
    }
    let snap = automation.execute(crate::automation::model::AutomationRequest {
        session_id: sess.session_id.clone(),
        action_id: None,
        operation: AutomationOperation::Snapshot {
            page_id: page3.clone(),
            limits: None,
        },
    });
    println!(
        "[smoke_tabs] page3 snapshot: {:?}",
        snap.map(|v| v
            .data
            .map(|d| d.to_string().chars().take(300).collect::<String>()))
    );

    println!("[smoke_tabs] DONE");
    let _ = sessions.close_session(&sess.session_id);
}

#[test]
#[ignore]
fn live_replay_saved_recording() {
    if std::env::var_os("KERES_LIVE_SMOKE").is_none() {
        eprintln!("skipping: set KERES_LIVE_SMOKE=1 to run live replay of the saved recording");
        return;
    }
    let Some(appdata) = std::env::var_os("APPDATA").map(std::path::PathBuf::from) else {
        panic!("APPDATA must exist");
    };
    let base = appdata.join("com.keres.browser");
    let runtimes_dir = base.join("runtimes");
    let profiles_dir = base.join("profiles");
    let recordings_dir = base.join("human_recordings");

    let engines = Arc::new(EngineRegistry::new(runtimes_dir.clone()));
    let providers = Arc::new(ProviderRegistry::new());
    engines.register_into(&providers);
    let registry = Arc::new(RuntimeRegistry::new());
    let events = Arc::new(crate::runtime::EventBus::new());
    let health = Arc::new(HealthMonitor::new(
        Arc::clone(&registry),
        Arc::clone(&events),
        Duration::from_secs(5),
    ));
    let runtime_manager = Arc::new(RuntimeManager::new(
        Arc::clone(&registry),
        providers,
        events,
        health,
        ResourceLimits::default(),
    ));
    let sessions = Arc::new(SessionManager::new(
        Arc::clone(&runtime_manager),
        Arc::new(crate::session::events::SessionEventBus::new()),
    ));
    let automation = Arc::new(AutomationManager::new(
        Arc::clone(&sessions),
        Arc::new(crate::automation::events::AutomationEventBus::new()),
    ));

    let repository = ProfileRepository::new(profiles_dir.clone());
    repository.ensure_root().expect("profiles root");
    let env_runtime = Arc::clone(&runtime_manager);
    use crate::fingerprint::{manager::EnvironmentManager, repository::EnvironmentRepository};
    use crate::network::{
        credential_store::KeyringCredentialStore, events::NetworkEventBus as NetworkEvents,
        manager::NetworkManager,
    };
    let environments = Arc::new(EnvironmentManager::new(
        EnvironmentRepository::new(profiles_dir.clone()),
        Box::new(move |pid| env_runtime.profile_has_active_runtime(pid)),
    ));
    let profiles = Arc::new(ProfileManager::new(
        repository,
        Arc::new(ProfileEventBus::new()),
        Arc::clone(&runtime_manager),
        Arc::new(ChromiumSelector),
        environments,
        Arc::new(NetworkManager::new(
            Arc::new(KeyringCredentialStore),
            Arc::new(NetworkEvents::new()),
        )),
    ));

    // Google AI Mode capture probe: prove the network-body path against a
    // real page, without persisting cookies or headers.
    if std::env::var_os("KERES_TEST_GOOGLE_AI").is_some() {
        let target = std::env::var("KERES_TEST_PROFILE")
            .unwrap_or_else(|_| "profile_1787686329291_0".to_string());
        let runtime = match runtime_manager.find_active_runtime_for_profile(&target) {
            Some(runtime) => runtime,
            None => {
                profiles.launch(&target).expect("profile launch");
                std::thread::sleep(Duration::from_secs(4));
                runtime_manager
                    .find_active_runtime_for_profile(&target)
                    .expect("runtime after launch")
            }
        };
        let session = sessions
            .create_session_with_permissions(
                &runtime.runtime_id,
                SessionOwner::User { id: None },
                crate::agent::permissions::session_permissions(
                    crate::config::McpAccessPreset::FullyAutomate,
                ),
            )
            .expect("google session");
        let page = sessions
            .create_page(&session.session_id)
            .expect("google page");
        println!(
            "[google] page {} session {}",
            page.page_id, session.session_id
        );
        let nav = automation.execute(crate::automation::model::AutomationRequest {
            session_id: session.session_id.clone(),
            action_id: None,
            operation: AutomationOperation::Navigate {
                page_id: page.page_id.clone(),
                url: "https://www.google.com/search?udm=50&q=what+is+automation&hl=en".to_string(),
                wait_until: Some(crate::automation::model::NavigationWaitUntil::Commit),
            },
        });
        println!("[google] navigate: {:?}", nav.map(|r| r.status));
        for pattern in ["batchexecute", "/async/", "google.com"] {
            println!("[google] waiting for {pattern}");
            let captured = automation.execute(crate::automation::model::AutomationRequest {
                session_id: session.session_id.clone(),
                action_id: None,
                operation: AutomationOperation::WaitForResponse {
                    page_id: page.page_id.clone(),
                    url_pattern: pattern.to_string(),
                    method: None,
                    timeout_ms: Some(15_000),
                    max_bytes: Some(2 * 1024 * 1024),
                    include_existing: true,
                },
            });
            match captured {
                Ok(result)
                    if result.status == crate::automation::model::ActionStatus::Completed =>
                {
                    if let Some(data) = result.data {
                        let body = data.get("body").and_then(|v| v.as_str()).unwrap_or("");
                        let cleaned = body
                            .trim_start()
                            .strip_prefix(")]}'")
                            .map(str::trim_start)
                            .unwrap_or(body);
                        let shape = serde_json::from_str::<serde_json::Value>(cleaned)
                            .ok()
                            .and_then(|value| value.as_object().cloned())
                            .map(|object| object.keys().take(12).cloned().collect::<Vec<String>>());
                        println!(
                            "[google] captured {} status={:?} mime={:?} bytes={} json_keys={:?} prefix={}",
                            data.get("url").and_then(|v| v.as_str()).unwrap_or(""),
                            data.get("status"),
                            data.get("mime"),
                            body.len(),
                            shape,
                            body.chars().take(180).collect::<String>()
                        );
                    }
                }
                Ok(result) => println!("[google] {pattern} failed: {:?}", result.error),
                Err(error) => println!("[google] {pattern} error: {}", error.message),
            }
        }
        for p in sessions.list_pages(&session.session_id).unwrap_or_default() {
            println!(
                "[google] page {} url={} title={}",
                p.page_id, p.url, p.title
            );
        }
        let _ = sessions.close_session(&session.session_id);
        return;
    }

    // Load a recording from the real human_recordings dir. `KERES_TEST_RECORDING`
    // selects by name or id; absent that, replay the most recent one.
    let store = crate::human::recording::HumanRecordingStore::new(recordings_dir);
    let list = store.list().expect("list recordings");
    println!("[replay] found {} recordings", list.len());
    let wanted = std::env::var("KERES_TEST_RECORDING").ok();
    let recording = match wanted.as_deref() {
        Some(query) => list
            .into_iter()
            .find(|r| r.name == query || r.recording_id == query)
            .unwrap_or_else(|| panic!("no recording named/id '{query}'")),
        None => list
            .into_iter()
            .next()
            .expect("no saved recordings to replay"),
    };
    println!(
        "[replay] replaying '{}' ({} steps) for profile {}",
        recording.name,
        recording.steps.len(),
        recording.profile_id
    );

    // Launch the recording's profile if not already running.
    let target = recording.profile_id.clone();
    let runtime = if let Some(rt) = runtime_manager.find_active_runtime_for_profile(&target) {
        println!("[replay] profile already running runtime {}", rt.runtime_id);
        rt
    } else {
        println!("[replay] launching profile {} ...", target);
        let _desc = profiles.launch(&target).expect("profile launch");
        std::thread::sleep(Duration::from_secs(4));
        runtime_manager
            .find_active_runtime_for_profile(&target)
            .expect("runtime after launch")
    };
    println!("[replay] runtime {} ready", runtime.runtime_id);

    // Reproduce the APP path: reuse an existing session if one is already open
    // for the runtime (the recorder keeps one), instead of always creating a
    // fresh session like an isolated test would.
    let (sess, owns_session) = {
        let existing = sessions.list_sessions().into_iter().find(|s| {
            s.runtime_id == runtime.runtime_id
                && !matches!(
                    s.state,
                    crate::session::model::SessionState::Closed
                        | crate::session::model::SessionState::Failed
                )
        });
        if let Some(existing) = existing {
            println!("[replay] reusing existing session {}", existing.session_id);
            (existing, false)
        } else {
            let created = sessions
                .create_session_with_permissions(
                    &runtime.runtime_id,
                    SessionOwner::User { id: None },
                    crate::agent::permissions::session_permissions(
                        crate::config::McpAccessPreset::FullyAutomate,
                    ),
                )
                .expect("session");
            println!("[replay] created session {}", created.session_id);
            (created, true)
        }
    };

    let page_id = {
        let pages = sessions.list_pages(&sess.session_id).expect("list pages");
        if let Some(p) = pages.first() {
            p.page_id.clone()
        } else {
            sessions
                .create_page(&sess.session_id)
                .expect("create page")
                .page_id
        }
    };
    println!("[replay] page {}", page_id);

    // Mirror the recorder's exact state: inject the capture script into the
    // reused page (the recorder keeps it injected and re-injects on navigation),
    // so playback exercises the same page wiring a real app run sees.
    let cap = crate::human::capture::capture_script();
    let _ = automation.execute(crate::automation::model::AutomationRequest {
        session_id: sess.session_id.clone(),
        action_id: None,
        operation: AutomationOperation::Evaluate {
            page_id: page_id.clone(),
            script: cap,
        },
    });
    println!("[replay] capture script injected on {}", page_id);

    let result = super::playback::playback_recording_with_ai(
        &recording,
        &automation,
        &sessions,
        &sess.session_id,
        &page_id,
        None,
        &std::collections::HashMap::new(),
        // Live smoke has no integrations key: connector tools stay off.
        None,
        None,
        &super::playback::PlaybackRunOptions::default(),
    );
    println!(
        "[replay] RESULT completed={} failed_step={:?} error={:?}",
        result.completed, result.failed_step, result.error
    );
    println!("[replay] variables: {:?}", result.variables);
    // Debug aid: dump a large run variable (e.g. the extracted page HTML) so
    // the local extractor can be tuned against the real page offline.
    if let Ok(target) = std::env::var("KERES_TEST_DUMP_VAR") {
        if let Some((name, path)) = target.split_once('=') {
            if let Some(value) = result.variables.get(name) {
                if let Err(error) = std::fs::write(path, value) {
                    println!("[replay] dump {name} failed: {error}");
                } else {
                    println!("[replay] dumped {name} ({} chars) to {path}", value.len());
                }
            } else {
                println!("[replay] dump {name}: variable absent");
            }
        }
    }

    // Post-replay truth check: a green result must mean the page actually
    // moved/filled, not merely that each operation returned without an error.
    let post = format!(
        r#"(() => {{ {helpers} const fields = __keresDeepAll(document, "input,textarea,select,[contenteditable]").slice(0, 10).map(function (f) {{ const r = f.getBoundingClientRect(); return {{ tag: f.tagName.toLowerCase(), name: f.getAttribute("name"), placeholder: f.getAttribute("placeholder"), part: f.getAttribute("part"), value: f.value || null, visible: r.width > 0 && r.height > 0, focused: document.activeElement === f, path: __keresCssPath(f) }}; }}); const host = __keresResolveEl("reddit-search-large"); const edit = host ? __keresEditable(host) : null; return JSON.stringify({{ url: location.href, title: document.title, host: !!host, hostShadow: !!(host && host.shadowRoot), hostPath: host ? __keresCssPath(host) : null, editable: edit ? {{ tag: edit.tagName, value: edit.value || null, visible: __keresVisible(edit), path: __keresCssPath(edit) }} : null, hostShadowHtml: host && host.shadowRoot ? host.shadowRoot.innerHTML.slice(0, 1200) : null, active: document.activeElement ? document.activeElement.tagName : null, lastFill: window.__keresLastFill || null, fields: fields, bodyText: ((document.body && document.body.innerText) || "").slice(0, 400) }}); }})()"#,
        helpers = crate::engines::protocol::js::shadow_query_helpers()
    );
    for p in sessions.list_pages(&sess.session_id).unwrap_or_default() {
        let r = automation.execute(crate::automation::model::AutomationRequest {
            session_id: sess.session_id.clone(),
            action_id: None,
            operation: AutomationOperation::Evaluate {
                page_id: p.page_id.clone(),
                script: post.clone(),
            },
        });
        match r {
            Ok(v) => println!(
                "[replay] post page {} url={} title={} probe={:?}",
                p.page_id, p.url, p.title, v.data
            ),
            Err(e) => println!("[replay] post page {} probe failed: {e:?}", p.page_id),
        }
    }

    if recording.name == "reddit_test" {
        // The recording's purpose is a search: a green step list is not enough
        // (the pre-fix run filled a hidden decoy and stayed on the home page).
        let mut searched = false;
        for p in sessions.list_pages(&sess.session_id).unwrap_or_default() {
            let r = automation.execute(crate::automation::model::AutomationRequest {
                session_id: sess.session_id.clone(),
                action_id: None,
                operation: AutomationOperation::Evaluate {
                    page_id: p.page_id.clone(),
                    script: "location.href".to_string(),
                },
            });
            if let Ok(v) = r {
                let url = v
                    .data
                    .as_ref()
                    .and_then(|d| d.as_str())
                    .unwrap_or_default()
                    .to_string();
                println!("[replay] reddit URL check {}: {url}", p.page_id);
                if url.contains("reddit.com/search") {
                    searched = true;
                }
            }
        }
        assert!(
            searched,
            "reddit_test must land on a Reddit search URL, not the home page"
        );
    }

    // Diagnostics: dump the current state of every page so we can see what the
    // page looked like when the failing step's element could not be found.
    if let Some(fail) = result.failed_step {
        let step = recording.steps.iter().find(|s| s.seq == fail);
        if let Some(sel) = step.and_then(|s| s.selector.as_deref()) {
            println!("[replay] failing step {} selector: {}", fail, sel);
            // Shadow-aware probe: where did the selector land, and which real
            // fields exist (deep, open shadow roots included)?
            let probe = format!(
                r#"(() => {{ {helpers} const el = __keresResolveEl({sel:?}); const fields = __keresDeepAll(document, "input,textarea,select,[contenteditable]").slice(0, 8).map(function (f) {{ const r = f.getBoundingClientRect(); return {{ tag: f.tagName.toLowerCase(), name: f.getAttribute("name"), placeholder: f.getAttribute("placeholder"), part: f.getAttribute("part"), value: f.value || null, visible: r.width > 0 && r.height > 0, path: __keresCssPath(f) }}; }}); const edit = el ? __keresEditable(el) : null; return JSON.stringify({{ url: location.href, title: document.title, resolvedTag: el ? el.tagName.toLowerCase() : null, resolvedShadow: !!(el && el.shadowRoot), editableTag: edit ? edit.tagName.toLowerCase() : null, fields: fields }}); }})()"#,
                helpers = crate::engines::protocol::js::shadow_query_helpers(),
                sel = sel
            );
            for p in sessions.list_pages(&sess.session_id).unwrap_or_default() {
                let r = automation.execute(crate::automation::model::AutomationRequest {
                    session_id: sess.session_id.clone(),
                    action_id: None,
                    operation: AutomationOperation::Evaluate {
                        page_id: p.page_id.clone(),
                        script: probe.clone(),
                    },
                });
                if let Ok(v) = r {
                    println!("[replay] shadow probe {}: {:?}", p.page_id, v.data);
                }
            }
        }
        for p in sessions.list_pages(&sess.session_id).unwrap_or_default() {
            println!(
                "[replay]  page {} url={} title={}",
                p.page_id, p.url, p.title
            );
            let js = r#"(() => { const root = document.getElementById('app-root'); return JSON.stringify({bodyStart: (document.body.innerText||'').slice(0,500), appRootHtml: root ? root.innerHTML.slice(0,800) : null}); })()"#.to_string();
            let r = automation.execute(crate::automation::model::AutomationRequest {
                session_id: sess.session_id.clone(),
                action_id: None,
                operation: AutomationOperation::Evaluate {
                    page_id: p.page_id.clone(),
                    script: js,
                },
            });
            if let Ok(v) = r {
                if let Some(d) = v.data {
                    let s = d.to_string();
                    println!(
                        "[replay]  page {} dom: {}",
                        p.page_id,
                        &s[..std::cmp::min(1200, s.len())]
                    );
                }
            }
        }
    }

    if owns_session {
        let _ = sessions.close_session(&sess.session_id);
    }
}

/// Live record→replay contract, fully hermetic: TempDir profiles, headless
/// browser, `data:` test page (no external network). Engine via
/// `KERES_SMOKE_ENGINE=chromium|gecko|camoufox` (default chromium).
/// Gate: `KERES_LIVE_SMOKE=1`.
///
/// Proves, with zero human intervention:
/// 1. the capture script reports implicit roles + accessible names for plain
///    elements (`<input placeholder>`, `<button>`, `<a>`, `<select>`);
/// 2. a recording built from those semantic locators replays green —
///    including past a text decoy and a hidden same-name button (click
///    effects asserted via location hash, so wrong-element "success"
///    cannot hide);
/// 3. the alternate-locator fallback saves steps whose primary form is stale
///    (bogus semantic + valid CSS, and valid semantic + bogus CSS).
#[test]
#[ignore]
fn live_record_replay_contract() {
    use crate::automation::model::{ActionStatus, AutomationOperation, Locator};
    use crate::human::recording::{HumanRecording, HumanStep, HumanStepKind};
    use crate::profile::model::{CreateProfileRequest, ProfileEngine};

    if std::env::var_os("KERES_LIVE_SMOKE").is_none() {
        eprintln!("skipping: set KERES_LIVE_SMOKE=1 to run the live record→replay contract");
        return;
    }
    let engine_name = std::env::var("KERES_SMOKE_ENGINE").unwrap_or_else(|_| "chromium".into());
    let headed = std::env::var_os("KERES_SMOKE_HEADED").is_some();
    let profile_engine = match engine_name.as_str() {
        "gecko" => ProfileEngine::Gecko,
        "camoufox" => ProfileEngine::Camoufox,
        _ => ProfileEngine::Chromium,
    };

    let temp = tempfile::tempdir().expect("temp dir");
    let runtimes_dir = std::env::var_os("APPDATA")
        .map(std::path::PathBuf::from)
        .expect("APPDATA must exist")
        .join("com.keres.browser")
        .join("runtimes");
    let profiles_dir = temp.path().join("profiles");

    let engines = Arc::new(EngineRegistry::new(runtimes_dir));
    let providers = Arc::new(ProviderRegistry::new());
    engines.register_into(&providers);
    let registry = Arc::new(RuntimeRegistry::new());
    let events = Arc::new(crate::runtime::EventBus::new());
    let health = Arc::new(HealthMonitor::new(
        Arc::clone(&registry),
        Arc::clone(&events),
        Duration::from_secs(5),
    ));
    let runtime_manager = Arc::new(RuntimeManager::new(
        Arc::clone(&registry),
        providers,
        events,
        health,
        ResourceLimits::default(),
    ));
    let sessions = Arc::new(SessionManager::new(
        Arc::clone(&runtime_manager),
        Arc::new(crate::session::events::SessionEventBus::new()),
    ));
    let automation = Arc::new(AutomationManager::new(
        Arc::clone(&sessions),
        Arc::new(crate::automation::events::AutomationEventBus::new()),
    ));

    let repository = ProfileRepository::new(profiles_dir);
    repository.ensure_root().expect("profiles root");
    let env_runtime = Arc::clone(&runtime_manager);
    use crate::fingerprint::{manager::EnvironmentManager, repository::EnvironmentRepository};
    use crate::network::{
        credential_store::KeyringCredentialStore, events::NetworkEventBus as NetworkEvents,
        manager::NetworkManager,
    };
    let environments = Arc::new(EnvironmentManager::new(
        EnvironmentRepository::new(temp.path().join("envs")),
        Box::new(move |pid| env_runtime.profile_has_active_runtime(pid)),
    ));
    let profiles = Arc::new(ProfileManager::new(
        repository,
        Arc::new(ProfileEventBus::new()),
        Arc::clone(&runtime_manager),
        Arc::new(ChromiumSelector),
        environments,
        Arc::new(NetworkManager::new(
            Arc::new(KeyringCredentialStore),
            Arc::new(NetworkEvents::new()),
        )),
    ));

    let created = profiles
        .create(&CreateProfileRequest {
            name: format!("smoke-contract-{engine_name}"),
            engine: Some(profile_engine),
            headless: Some(!headed),
            ..Default::default()
        })
        .expect("create hermetic profile");
    println!(
        "[contract:{engine_name}] launching profile {} ...",
        created.id
    );
    profiles.launch(&created.id).expect("profile launch");
    // Poll for the runtime instead of a fixed sleep: Gecko-family cold
    // starts (10–30 s) always outlasted the old 4 s nap.
    let runtime = {
        let deadline = std::time::Instant::now() + Duration::from_secs(120);
        loop {
            if let Some(rt) = runtime_manager.find_active_runtime_for_profile(&created.id) {
                break rt;
            }
            if std::time::Instant::now() >= deadline {
                panic!("no runtime for profile {} after 120 s", created.id);
            }
            std::thread::sleep(Duration::from_secs(1));
        }
    };
    println!(
        "[contract:{engine_name}] runtime {} ready",
        runtime.runtime_id
    );

    let sess = {
        let mut attempt = 0;
        loop {
            match sessions.create_session_with_permissions(
                &runtime.runtime_id,
                SessionOwner::Agent {
                    id: "smoke_contract".into(),
                },
                crate::agent::permissions::session_permissions(
                    crate::config::McpAccessPreset::FullyAutomate,
                ),
            ) {
                Ok(session) => break session,
                Err(error) if error.code == "SESSION_START_FAILED" && attempt < 2 => {
                    attempt += 1;
                    std::thread::sleep(Duration::from_millis(500));
                }
                Err(error) => panic!("session: {error:?}"),
            }
        }
    };
    let exec = |op: AutomationOperation| {
        automation
            .execute(crate::automation::model::AutomationRequest {
                session_id: sess.session_id.clone(),
                action_id: None,
                operation: op,
            })
            .expect("automation execute")
    };
    let eval_data = |page_id: &str, script: &str| -> serde_json::Value {
        let res = exec(AutomationOperation::Evaluate {
            page_id: page_id.to_string(),
            script: script.to_string(),
        });
        assert_eq!(res.status, ActionStatus::Completed, "evaluate {script}");
        res.data.expect("evaluate data")
    };
    // Engines deliver evaluate results differently (BiDi normalizes to a
    // JSON string, CDP may hand back parsed JSON) — accept both.
    let eval_json = |page_id: &str, script: &str| -> serde_json::Value {
        match eval_data(page_id, script) {
            serde_json::Value::String(s) => {
                serde_json::from_str(&s).unwrap_or(serde_json::Value::String(s))
            }
            other => other,
        }
    };

    let page = match sessions.create_page(&sess.session_id) {
        Ok(p) => {
            println!("[contract:{engine_name}] create_page ok ({})", p.page_id);
            p.page_id
        }
        Err(e) => {
            // Diagnostic fallback: if tab creation stalls on an engine, log
            // the code, count the pages that DO exist, and continue on the
            // initial page so the rest of the contract still validates.
            let pages = sessions.list_pages(&sess.session_id).expect("list pages");
            println!(
                "[contract:{engine_name}] create_page failed (code={}); {} page(s) exist",
                e.code,
                pages.len()
            );
            pages.into_iter().next().expect("at least one page").page_id
        }
    };
    // The app activates tabs during recording (follow) and replay (TabOpen),
    // so the probe asserts it works wherever the browser answers.
    // Camoufox exception (proven live headed AND headless): its RemoteAgent
    // never answers browsingContext.activate — the command burns the full
    // 60 s response timeout. Activation is best-effort in every product path
    // (and skipped for Camoufox in TabOpen), so the contract skips the probe.
    if engine_name != "camoufox" {
        if let Err(e) = sessions.activate_page(&sess.session_id, &page) {
            panic!(
                "activate_page failed on {engine_name}: {} {}",
                e.code, e.message
            );
        }
        println!("[contract:{engine_name}] activate_page ok");
    } else {
        println!(
            "[contract:{engine_name}] activate_page skipped (camoufox never answers it headless)"
        );
    }
    const PAGE_HTML: &str = "<div id=decoy>Click Learn more today for details</div><button id=hidden-go style=\"display:none\">Go</button><input id=q placeholder=\"Search products\" data-testid=\"search-box\"><button id=go onclick=\"location.hash='go'\">Go</button><a href=\"#done\" id=more>Learn more</a><select id=country><option value=\"\">Choose</option><option value=\"ng\">Nigeria</option></select>";
    let nav = exec(AutomationOperation::Navigate {
        page_id: page.clone(),
        url: "about:blank".to_string(),
        wait_until: None,
    });
    assert_eq!(
        nav.status,
        ActionStatus::Completed,
        "navigate to about:blank: {:?}",
        nav.error
    );
    // data: URLs are blocked by navigation policy (INVALID_URL by design),
    // so install the deterministic test DOM with document.write instead.
    let wrote = eval_json(
        &page,
        &format!(
            "(() => {{ document.open(); document.write({}); document.close(); return document.getElementById(\"q\") ? \"wrote\" : \"missing\"; }})()",
            serde_json::to_string(PAGE_HTML).unwrap_or_default()
        ),
    );
    assert_eq!(wrote.as_str(), Some("wrote"), "test DOM installed");

    let installed = eval_json(&page, &crate::human::capture::capture_script());
    assert!(
        installed.as_str().unwrap_or("").contains("installed"),
        "capture script installed, got {installed}"
    );

    // Dispatch REAL DOM events (not synthetic queue pushes) so the capture
    // listeners prove they hear the page.
    let acted = eval_json(
        &page,
        r#"(() => {
  const q = document.getElementById("q");
  q.focus(); q.value = "hello";
  q.dispatchEvent(new Event("input", { bubbles: true }));
  q.dispatchEvent(new Event("change", { bubbles: true }));
  document.getElementById("go").click();
  const sel = document.getElementById("country");
  sel.value = "ng";
  sel.dispatchEvent(new Event("change", { bubbles: true }));
  document.getElementById("more").click();
  return "done";
})()"#,
    );
    assert_eq!(acted.as_str(), Some("done"));

    let envelope = eval_json(&page, &crate::human::capture::drain_script());
    let events = envelope
        .get("events")
        .and_then(|v| v.as_array())
        .expect("drain events");
    assert!(
        events.len() >= 4,
        "expected fill/click/select/click events, got {events:?}"
    );
    let find = |kind: &str, marker: &str| {
        events
            .iter()
            .find(|e| {
                e.get("kind").and_then(|v| v.as_str()) == Some(kind)
                    && e.to_string().contains(marker)
            })
            .unwrap_or_else(|| panic!("no {kind} event with {marker} in {events:?}"))
            .clone()
    };
    // 1. Plain <input placeholder> → implicit textbox role + placeholder name.
    let fill = find("fill", "hello");
    assert_eq!(
        fill.get("role").and_then(|v| v.as_str()),
        Some("textbox"),
        "implicit role {fill}"
    );
    assert_eq!(
        fill.get("name").and_then(|v| v.as_str()),
        Some("Search products"),
        "accessible name {fill}"
    );
    assert_eq!(
        fill.get("testId").and_then(|v| v.as_str()),
        Some("search-box"),
        "test id {fill}"
    );
    // 2. Plain <button> → implicit button role; text carries the identity.
    let btn = find("click", "\"Go\"");
    assert_eq!(
        btn.get("role").and_then(|v| v.as_str()),
        Some("button"),
        "implicit role {btn}"
    );
    assert_eq!(
        btn.get("text").and_then(|v| v.as_str()),
        Some("Go"),
        "button text {btn}"
    );
    // 3. Plain <a> → implicit link role + text.
    let link = find("click", "Learn more");
    assert_eq!(
        link.get("tag").and_then(|v| v.as_str()),
        Some("a"),
        "link tag {link}"
    );
    assert_eq!(
        link.get("role").and_then(|v| v.as_str()),
        Some("link"),
        "implicit role {link}"
    );
    // 4. Plain <select> → implicit combobox role + recorded value.
    let select = find("select", "");
    assert_eq!(
        select.get("role").and_then(|v| v.as_str()),
        Some("combobox"),
        "implicit role {select}"
    );
    assert_eq!(
        select.get("value").and_then(|v| v.as_str()),
        Some("ng"),
        "select value {select}"
    );
    println!(
        "[contract:{engine_name}] capture OK ({} events, semantic fields present)",
        events.len()
    );

    // In-page pill: present on first install, removed by clear, and re-created
    // by the already-installed capture path (the stale-tab bug).
    let overlay_host = |page: &str| {
        eval_json(
            page,
            "(() => !!document.getElementById('__keres_recorder_host'))()",
        )
    };
    assert_eq!(
        overlay_host(&page).as_bool(),
        Some(true),
        "[contract:{engine_name}] floating pill is not in the page"
    );
    let _ = eval_json(&page, &crate::human::capture::clear_capture_script());
    assert_eq!(
        overlay_host(&page).as_bool(),
        Some(false),
        "[contract:{engine_name}] clear did not remove the pill"
    );
    let reinstalled = eval_json(&page, &crate::human::capture::capture_script());
    assert!(
        reinstalled.as_str().unwrap_or("").contains("installed"),
        "[contract:{engine_name}] capture did not reinstall: {reinstalled}"
    );
    assert_eq!(
        overlay_host(&page).as_bool(),
        Some(true),
        "[contract:{engine_name}] stale-tab reinstall did not restore the pill"
    );
    // Real clicks through the open Shadow DOM: every pill button must queue
    // its command. This is the contract the UI E2E could not cover before.
    let ui = eval_json(
        &page,
        r#"(() => {
          const host = document.getElementById("__keres_recorder_host");
          const root = host && host.shadowRoot;
          if (!root) return JSON.stringify([]);
          const click = (id) => { const el = root.getElementById(id); if (el) el.click(); };
          click("keres-pill-add");
          click("keres-pill-watch");
          click("keres-pill-pause");
          click("keres-pill-pause");
          click("keres-pill-done");
          return JSON.stringify(window.__keresRecorderCommands || []);
        })()"#,
    );
    let command_types: Vec<String> = ui
        .as_array()
        .map(|items| {
            items
                .iter()
                .filter_map(|item| item.get("type").and_then(|value| value.as_str()))
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();
    for expected in ["watch_area", "pause", "resume", "finish"] {
        assert!(
            command_types.iter().any(|kind| kind == expected),
            "[contract:{engine_name}] pill button did not queue {expected}: {command_types:?}"
        );
    }
    println!("[contract:{engine_name}] pill buttons OK ({command_types:?})");
    let _ = eval_json(&page, &crate::human::capture::clear_capture_script());
    println!("[contract:{engine_name}] floating pill OK (install, clear, reinstall, clicks)");

    // Replay on a FRESH page from semantic locators. Two steps carry a
    // deliberately stale primary form so the alternate-locator fallback
    // must save them — otherwise this fails.
    let replay_page = match sessions.create_page(&sess.session_id) {
        Ok(p) => p.page_id,
        Err(e) => {
            let pages = sessions.list_pages(&sess.session_id).expect("list pages");
            println!(
                "[contract:{engine_name}] replay create_page failed (code={}); {} page(s) exist",
                e.code,
                pages.len()
            );
            // Reuse is impossible here (the record page holds option state),
            // so surface the failure loudly.
            panic!("replay page creation failed: {e:?}");
        }
    };
    let step = |seq: u32,
                kind: HumanStepKind,
                selector: Option<&str>,
                locator: Option<Locator>,
                value: Option<&str>| HumanStep {
        dynamic: None,
        alert: None,
        seq,
        kind,
        label: None,
        selector: selector.map(str::to_string),
        locator,
        tag: None,
        role: None,
        name: None,
        text: None,
        value: value.map(str::to_string),
        url: None,
        variable: None,
        attribute: None,
        key: None,
        condition: None,
        resilience: None,
        page_url: None,
        frame_selector: None,
        meta: Default::default(),
        transform: None,
        script: None,
        run_recording: None,
    };
    let mut recording = HumanRecording::new("smoke-contract", &created.id);
    recording.steps = vec![
        step(1, HumanStepKind::Navigate, None, None, None),
        step(
            2,
            HumanStepKind::Fill,
            Some("input.does-not-exist"),
            Some(Locator::Role {
                role: "textbox".into(),
                name: Some("Search products".into()),
            }),
            Some("replayed"),
        ),
        step(
            3,
            HumanStepKind::Click,
            Some("a.bogus"),
            Some(Locator::Text {
                text: "Learn more".into(),
                exact: false,
            }),
            None,
        ),
        // Hidden #hidden-go precedes the real button: only a
        // visible-first role match clicks the REAL one (hash #go).
        step(
            4,
            HumanStepKind::Click,
            Some("button.bogus"),
            Some(Locator::Role {
                role: "button".into(),
                name: Some("Go".into()),
            }),
            None,
        ),
        // Stale semantic + valid CSS → the CSS fallback must save it.
        step(
            5,
            HumanStepKind::Click,
            Some("#go"),
            Some(Locator::Role {
                role: "button".into(),
                name: Some("No Such Button".into()),
            }),
            None,
        ),
        step(6, HumanStepKind::Select, Some("#country"), None, Some("ng")),
    ];
    // Then-do restart proof (self-disarming so the test terminates): on the
    // first pass `did_restart` is unset (!= "1") so the then-do runs
    // set-variable + restart; the restart resets to step 1 and the second
    // pass finds the condition false and finishes. `restarts == 1` proves
    // the then-do restart actually executed (previously it silently no-op'd).
    {
        use crate::human::recording::{ConditionOperator, ConditionSource, HumanCondition};
        let set_flag = HumanStep {
            dynamic: None,
            alert: None,
            seq: 1,
            kind: HumanStepKind::SetVariable,
            label: None,
            selector: None,
            locator: None,
            tag: None,
            role: None,
            name: None,
            text: None,
            value: Some("1".to_string()),
            url: None,
            variable: Some("did_restart".to_string()),
            attribute: None,
            key: None,
            condition: None,
            resilience: None,
            page_url: None,
            frame_selector: None,
            meta: Default::default(),
            transform: None,
            script: None,
            run_recording: None,
        };
        let restart = HumanStep {
            dynamic: None,
            alert: None,
            seq: 2,
            kind: HumanStepKind::Restart,
            label: None,
            selector: None,
            locator: None,
            tag: None,
            role: None,
            name: None,
            text: None,
            value: None,
            url: None,
            variable: None,
            attribute: None,
            key: None,
            condition: None,
            resilience: None,
            page_url: None,
            frame_selector: None,
            meta: Default::default(),
            transform: None,
            script: None,
            run_recording: None,
        };
        recording.steps.push(HumanStep {
            dynamic: None,
            alert: None,
            seq: 7,
            kind: HumanStepKind::If,
            label: None,
            selector: None,
            locator: None,
            tag: None,
            role: None,
            name: None,
            text: None,
            value: None,
            url: None,
            variable: None,
            attribute: None,
            key: None,
            condition: Some(HumanCondition {
                source: ConditionSource::Variable,
                selector: Some("did_restart".to_string()),
                locator: None,
                frame_selector: None,
                attribute: None,
                operator: ConditionOperator::NotEquals,
                expected: "1".to_string(),
                timeout_ms: 1500,
                else_action: Some("continue".to_string()),
                then_do: Some(serde_json::to_string(&vec![set_flag, restart]).unwrap()),
            }),
            resilience: None,
            page_url: None,
            frame_selector: None,
            meta: Default::default(),
            transform: None,
            script: None,
            run_recording: None,
        });
    }
    recording.steps[0].url = Some("about:blank".to_string());
    // Install the test DOM on the fresh replay page (same document.write
    // route the record side used), then replay WITHOUT the Navigate step:
    // navigating would wipe the freshly written DOM. (The record side
    // already proved about:blank navigation completes.)
    let rewrote = eval_json(
        &replay_page,
        &format!(
            "(() => {{ document.open(); document.write({}); document.close(); return document.getElementById(\"country\") ? \"wrote\" : \"missing\"; }})()",
            serde_json::to_string(PAGE_HTML).unwrap_or_default()
        ),
    );
    assert_eq!(rewrote.as_str(), Some("wrote"), "replay DOM installed");
    recording.steps.remove(0);
    for (i, s) in recording.steps.iter_mut().enumerate() {
        s.seq = (i + 1) as u32;
    }
    // Mapping sanity probe: which (page_id → url) does the session see, and
    // what does the replay page itself report?
    for p in sessions.list_pages(&sess.session_id).expect("list pages") {
        println!(
            "[contract:{engine_name}] page {} url={} title={}",
            p.page_id, p.url, p.title
        );
    }
    let sanity = eval_json(
        &replay_page,
        "JSON.stringify({href: location.href, hasQ: !!document.getElementById(\"q\"), qValue: (document.getElementById(\"q\") || {}).value})",
    );
    println!("[contract:{engine_name}] replay-page sanity: {sanity}");
    let result = super::playback::playback_recording_with_ai(
        &recording,
        &automation,
        &sessions,
        &sess.session_id,
        &replay_page,
        None,
        &std::collections::HashMap::new(),
        // Live smoke has no integrations key: connector tools stay off.
        None,
        None,
        &super::playback::PlaybackRunOptions::default(),
    );
    assert_eq!(
        result.failed_step, None,
        "replay failed: {:?}",
        result.error
    );
    assert_eq!(result.completed, 6, "expected 6 completed steps");
    // And the effects actually landed in the page.
    let q_value = eval_json(&replay_page, "document.getElementById(\"q\").value");
    assert_eq!(q_value.as_str(), Some("replayed"), "fill replayed");
    let country = eval_json(&replay_page, "document.getElementById(\"country\").value");
    assert_eq!(country.as_str(), Some("ng"), "select replayed");
    // Click precision: step 3 must have hit the LINK (hash #done on the way)
    // and steps 4-5 the REAL button (hash #go) — not the decoy div, not the
    // hidden button. A wrong-element "success" cannot hide here.
    let hash = eval_json(&replay_page, "location.hash");
    assert_eq!(
        hash.as_str(),
        Some("#go"),
        "clicks landed on the right elements"
    );
    // Then-do restart proof: the flag is set AND the run restarted exactly
    // once (second pass disarmed the condition).
    assert_eq!(
        result.variables.get("did_restart").map(String::as_str),
        Some("1"),
        "then-do set-variable ran"
    );
    assert_eq!(result.restarts, 1, "then-do restart executed once");
    println!("[contract:{engine_name}] replay OK (6/6, effects + restart verified)");

    // Dynamic watch target: install the SAME supervisor the product uses,
    // append a new feed item, drain its event, then replay a click whose
    // dynamic target resolves from that event key.
    let feed = r#"<ul id="feed"><li data-id="a" onclick="location.hash='a'">Alpha</li></ul>"#;
    let feed_ready = eval_json(
        &replay_page,
        &format!(
            "(() => {{ document.open(); document.write({}); document.close(); return document.getElementById(\"feed\") ? \"wrote\" : \"missing\"; }})()",
            serde_json::to_string(feed).unwrap_or_default()
        ),
    );
    assert_eq!(feed_ready.as_str(), Some("wrote"), "feed DOM installed");
    let watch = crate::watch::model::WatchTrigger {
        watcher_id: "watch_live_dynamic".into(),
        profile_id: created.id.clone(),
        page_url: "about:blank".into(),
        target: crate::watch::model::WatchTarget {
            selector: "#feed".into(),
            locator: None,
            frame_selector: None,
        },
        event: crate::watch::model::WatchEventKind::ChildAdded,
        filter: None,
        cooldown_ms: 300,
        alert_include_text: true,
        health: Default::default(),
        attribute: "class".into(),
        item_key_attribute: "data-id".into(),
        open_mode: crate::watch::model::WatchOpenMode::SameTab,
        item_selector: None,
        list_edge: crate::watch::model::WatchListEdge::Any,
        ignore_scroll_ms: 0,
        fields: Vec::new(),
    };
    let installed = eval_json(
        &replay_page,
        &crate::watch::supervisor::install_script("task_live_dynamic", &watch),
    );
    println!("[contract:{engine_name}] watch install: {installed}");
    let appended = eval_json(
        &replay_page,
        r#"(() => {
  const li = document.createElement("li");
  li.dataset.id = "b";
  li.textContent = "Beta";
  li.addEventListener("click", () => { location.hash = "b"; });
  document.getElementById("feed").appendChild(li);
  return "appended";
})()"#,
    );
    assert_eq!(appended.as_str(), Some("appended"));
    std::thread::sleep(Duration::from_millis(350));
    let drained = eval_json(&replay_page, crate::watch::supervisor::drain_script());
    let event_value = match &drained {
        serde_json::Value::Array(items) => items.first().cloned(),
        serde_json::Value::String(text) => serde_json::from_str::<serde_json::Value>(text)
            .ok()
            .and_then(|value| value.as_array().and_then(|items| items.first().cloned())),
        _ => None,
    }
    .unwrap_or_else(|| panic!("no watch event drained: {drained}"));
    let event: crate::watch::model::WatchEvent =
        serde_json::from_value(event_value).expect("watch event shape");
    assert_eq!(event.key, "b", "new item key");
    let mut watch_vars = event.seed_vars();
    let dynamic_step = super::recording::HumanStep {
        alert: None,
        dynamic: Some(super::recording::DynamicTarget {
            container_selector: "#feed".into(),
            action_selector: None,
            item_selector: None,
            key_attribute: "data-id".into(),
            value: "{{event_key}}".into(),
            match_mode: super::recording::DynamicMatchMode::Attribute,
        }),
        seq: 1,
        kind: super::recording::HumanStepKind::Click,
        label: None,
        selector: Some("#feed > li:nth-of-type(1)".into()),
        locator: None,
        tag: Some("li".into()),
        role: None,
        name: None,
        text: None,
        value: None,
        url: None,
        variable: None,
        attribute: None,
        key: None,
        condition: None,
        resilience: None,
        page_url: None,
        frame_selector: None,
        meta: Default::default(),
        transform: None,
        script: None,
        run_recording: None,
    };
    let mut stack = Vec::new();
    super::playback::execute_step(
        &automation,
        &sessions,
        &sess.session_id,
        &replay_page,
        &dynamic_step,
        &mut watch_vars,
        None,
        None,
        &mut stack,
    )
    .expect("dynamic click replay");
    let dynamic_hash = eval_json(&replay_page, "location.hash");
    assert_eq!(
        dynamic_hash.as_str(),
        Some("#b"),
        "dynamic target clicked the fresh item, not the recorded item"
    );
    println!("[contract:{engine_name}] dynamic watch target OK (event key -> fresh item)");

    let _ = sessions.close_session(&sess.session_id);
    let _ = runtime_manager.stop_runtime(&runtime.runtime_id);
    println!("[contract:{engine_name}] DONE");
}

/// Live replay of the user's real `emailnator_test` recording (15 steps:
/// emailnator + nairaland, If/restart, waits) on the engine named by
/// `KERES_SMOKE_ENGINE` (gecko|camoufox|chromium). Hermetic TempDir profile,
/// headless. Gate: `KERES_LIVE_SMOKE=1`.
///
/// Diagnoses "session is interrupted by runtime" on Gecko-family engines
/// with the exact steps that fail in the app instead of a synthetic page.
#[test]
#[ignore]
fn live_replay_emailnator_on_engine() {
    use crate::profile::model::{CreateProfileRequest, ProfileEngine};

    if std::env::var_os("KERES_LIVE_SMOKE").is_none() {
        eprintln!("skipping: set KERES_LIVE_SMOKE=1 to replay emailnator_test live");
        return;
    }
    let engine_name = std::env::var("KERES_SMOKE_ENGINE").unwrap_or_else(|_| "gecko".into());
    let profile_engine = match engine_name.as_str() {
        "camoufox" => ProfileEngine::Camoufox,
        "chromium" => ProfileEngine::Chromium,
        _ => ProfileEngine::Gecko,
    };

    // The user's saved recording, by name.
    let appdata: std::path::PathBuf = std::env::var_os("APPDATA")
        .map(std::path::PathBuf::from)
        .expect("APPDATA must exist")
        .join("com.keres.browser");
    let store = crate::human::recording::HumanRecordingStore::new(appdata.join("human_recordings"));
    let list = store.list().expect("list recordings");
    let recording = list
        .into_iter()
        .find(|r| r.name == "emailnator_test")
        .expect("emailnator_test recording must exist");
    println!(
        "[emailnator:{engine_name}] replaying '{}' ({} steps)",
        recording.name,
        recording.steps.len()
    );

    let temp = tempfile::tempdir().expect("temp dir");
    let runtimes_dir = appdata.join("runtimes");
    let engines = Arc::new(EngineRegistry::new(runtimes_dir));
    let providers = Arc::new(ProviderRegistry::new());
    engines.register_into(&providers);
    let registry = Arc::new(RuntimeRegistry::new());
    let events = Arc::new(crate::runtime::EventBus::new());
    let health = Arc::new(HealthMonitor::new(
        Arc::clone(&registry),
        Arc::clone(&events),
        Duration::from_secs(5),
    ));
    let runtime_manager = Arc::new(RuntimeManager::new(
        Arc::clone(&registry),
        providers,
        events,
        health,
        ResourceLimits::default(),
    ));
    let sessions = Arc::new(SessionManager::new(
        Arc::clone(&runtime_manager),
        Arc::new(crate::session::events::SessionEventBus::new()),
    ));
    let automation = Arc::new(AutomationManager::new(
        Arc::clone(&sessions),
        Arc::new(crate::automation::events::AutomationEventBus::new()),
    ));

    let repository = ProfileRepository::new(temp.path().join("profiles"));
    repository.ensure_root().expect("profiles root");
    let env_runtime = Arc::clone(&runtime_manager);
    use crate::fingerprint::{manager::EnvironmentManager, repository::EnvironmentRepository};
    use crate::network::{
        credential_store::KeyringCredentialStore, events::NetworkEventBus as NetworkEvents,
        manager::NetworkManager,
    };
    let environments = Arc::new(EnvironmentManager::new(
        EnvironmentRepository::new(temp.path().join("envs")),
        Box::new(move |pid| env_runtime.profile_has_active_runtime(pid)),
    ));
    let profiles = Arc::new(ProfileManager::new(
        repository,
        Arc::new(ProfileEventBus::new()),
        Arc::clone(&runtime_manager),
        Arc::new(ChromiumSelector),
        environments,
        Arc::new(NetworkManager::new(
            Arc::new(KeyringCredentialStore),
            Arc::new(NetworkEvents::new()),
        )),
    ));

    let created = profiles
        .create(&CreateProfileRequest {
            name: format!("smoke-emailnator-{engine_name}"),
            engine: Some(profile_engine),
            headless: Some(true),
            ..Default::default()
        })
        .expect("create hermetic profile");
    profiles.launch(&created.id).expect("profile launch");
    let runtime = {
        let deadline = std::time::Instant::now() + Duration::from_secs(120);
        loop {
            if let Some(rt) = runtime_manager.find_active_runtime_for_profile(&created.id) {
                break rt;
            }
            if std::time::Instant::now() >= deadline {
                panic!("no runtime for profile {} after 120 s", created.id);
            }
            std::thread::sleep(Duration::from_secs(1));
        }
    };
    println!(
        "[emailnator:{engine_name}] runtime {} ready",
        runtime.runtime_id
    );
    let sess = sessions
        .create_session_with_permissions(
            &runtime.runtime_id,
            SessionOwner::Agent {
                id: "smoke_emailnator".into(),
            },
            crate::agent::permissions::session_permissions(
                crate::config::McpAccessPreset::FullyAutomate,
            ),
        )
        .expect("session");
    let pages = sessions.list_pages(&sess.session_id).expect("list pages");
    let page_id = match pages.first() {
        Some(p) => p.page_id.clone(),
        None => {
            sessions
                .create_page(&sess.session_id)
                .expect("page")
                .page_id
        }
    };
    let result = super::playback::playback_recording_with_ai(
        &recording,
        &automation,
        &sessions,
        &sess.session_id,
        &page_id,
        None,
        &std::collections::HashMap::new(),
        // Live smoke has no integrations key: connector tools stay off.
        None,
        None,
        &super::playback::PlaybackRunOptions::default(),
    );
    println!(
        "[emailnator:{engine_name}] RESULT completed={} failed_step={:?} error={:?} vars={:?}",
        result.completed, result.failed_step, result.error, result.variables
    );
    for p in sessions.list_pages(&sess.session_id).unwrap_or_default() {
        println!(
            "[emailnator:{engine_name}] end page {} url={}",
            p.page_id, p.url
        );
    }
    let _ = sessions.close_session(&sess.session_id);
    let _ = runtime_manager.stop_runtime(&runtime.runtime_id);
    println!("[emailnator:{engine_name}] DONE");
}

/// Live proof that framed content is extractable: the inbox URL in
/// `opencode_input.txt` renders its message body only inside a same-origin
/// viewer iframe (no textarea, no body text in the main document). Asserts
/// all three reader paths: element GetText on the frame, the playback
/// extract step, and whole-page extract.
/// Hermetic profile; live site (needs network). Gate: `KERES_LIVE_SMOKE=1`;
/// skips cleanly when `opencode_input.txt` is absent.
#[test]
#[ignore]
fn live_extract_email_body() {
    use crate::automation::model::{AutomationOperation, ElementTarget, Locator};
    use crate::profile::model::{CreateProfileRequest, ProfileEngine};

    if std::env::var_os("KERES_LIVE_SMOKE").is_none() {
        eprintln!("skipping: set KERES_LIVE_SMOKE=1 for the framed-extract proof");
        return;
    }
    let engine_name = std::env::var("KERES_SMOKE_ENGINE").unwrap_or_else(|_| "chromium".into());
    let profile_engine = match engine_name.as_str() {
        "gecko" => ProfileEngine::Gecko,
        "camoufox" => ProfileEngine::Camoufox,
        _ => ProfileEngine::Chromium,
    };
    let input_path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("opencode_input.txt");
    let Ok(raw) = std::fs::read_to_string(&input_path) else {
        eprintln!("skipping: opencode_input.txt not present");
        return;
    };
    let url = raw.trim().to_string();
    if url.is_empty() {
        eprintln!("skipping: opencode_input.txt is empty");
        return;
    }
    println!("[diag-extract] url={url}");

    let appdata: std::path::PathBuf = std::env::var_os("APPDATA")
        .map(std::path::PathBuf::from)
        .expect("APPDATA must exist")
        .join("com.keres.browser");
    let temp = tempfile::tempdir().expect("temp dir");
    let engines = Arc::new(EngineRegistry::new(appdata.join("runtimes")));
    let providers = Arc::new(ProviderRegistry::new());
    engines.register_into(&providers);
    let registry = Arc::new(RuntimeRegistry::new());
    let events = Arc::new(crate::runtime::EventBus::new());
    let health = Arc::new(HealthMonitor::new(
        Arc::clone(&registry),
        Arc::clone(&events),
        Duration::from_secs(5),
    ));
    let runtime_manager = Arc::new(RuntimeManager::new(
        Arc::clone(&registry),
        providers,
        events,
        health,
        ResourceLimits::default(),
    ));
    let sessions = Arc::new(SessionManager::new(
        Arc::clone(&runtime_manager),
        Arc::new(crate::session::events::SessionEventBus::new()),
    ));
    let automation = Arc::new(AutomationManager::new(
        Arc::clone(&sessions),
        Arc::new(crate::automation::events::AutomationEventBus::new()),
    ));
    let repository = ProfileRepository::new(temp.path().join("profiles"));
    repository.ensure_root().expect("profiles root");
    let env_runtime = Arc::clone(&runtime_manager);
    use crate::fingerprint::{manager::EnvironmentManager, repository::EnvironmentRepository};
    use crate::network::{
        credential_store::KeyringCredentialStore, events::NetworkEventBus as NetworkEvents,
        manager::NetworkManager,
    };
    let environments = Arc::new(EnvironmentManager::new(
        EnvironmentRepository::new(temp.path().join("envs")),
        Box::new(move |pid| env_runtime.profile_has_active_runtime(pid)),
    ));
    let profiles = Arc::new(ProfileManager::new(
        repository,
        Arc::new(ProfileEventBus::new()),
        Arc::clone(&runtime_manager),
        Arc::new(ChromiumSelector),
        environments,
        Arc::new(NetworkManager::new(
            Arc::new(KeyringCredentialStore),
            Arc::new(NetworkEvents::new()),
        )),
    ));
    let created = profiles
        .create(&CreateProfileRequest {
            name: format!("smoke-extract-{engine_name}"),
            engine: Some(profile_engine),
            headless: Some(true),
            ..Default::default()
        })
        .expect("create profile");
    println!(
        "[diag-extract:{engine_name}] launching profile {} ...",
        created.id
    );
    profiles.launch(&created.id).expect("launch");
    let runtime = {
        let deadline = std::time::Instant::now() + Duration::from_secs(120);
        loop {
            if let Some(rt) = runtime_manager.find_active_runtime_for_profile(&created.id) {
                break rt;
            }
            if std::time::Instant::now() >= deadline {
                panic!("no runtime after 120 s");
            }
            std::thread::sleep(Duration::from_secs(1));
        }
    };
    let sess = sessions
        .create_session_with_permissions(
            &runtime.runtime_id,
            SessionOwner::Agent {
                id: "smoke_diag".into(),
            },
            crate::agent::permissions::session_permissions(
                crate::config::McpAccessPreset::FullyAutomate,
            ),
        )
        .expect("session");
    let page = sessions
        .create_page(&sess.session_id)
        .expect("page")
        .page_id;
    let run_op = |op: AutomationOperation| {
        automation
            .execute(crate::automation::model::AutomationRequest {
                session_id: sess.session_id.clone(),
                action_id: None,
                operation: op,
            })
            .expect("automation execute")
    };
    let nav = run_op(AutomationOperation::Navigate {
        page_id: page.clone(),
        url: url.clone(),
        wait_until: None,
    });
    println!(
        "[diag-extract] navigate status={:?} error={:?}",
        nav.status, nav.error
    );
    std::thread::sleep(Duration::from_secs(6));
    let probe = run_op(AutomationOperation::Evaluate {
        page_id: page.clone(),
        script: r#"JSON.stringify({ url: location.href, title: document.title, bodyStart: (document.body.innerText || "").slice(0, 400) })"#.to_string(),
    });
    println!(
        "[diag-extract] probe status={:?} data={:?} error={:?}",
        probe.status, probe.data, probe.error
    );
    for p in sessions.list_pages(&sess.session_id).expect("list pages") {
        println!(
            "[diag-extract] page {} url={} title={}",
            p.page_id, p.url, p.title
        );
    }
    // Where is the email content? Textareas, inputs, frames, rich editors?
    let dom = run_op(AutomationOperation::Evaluate {
        page_id: page.clone(),
        script: r#"(() => {
  const tas = Array.from(document.querySelectorAll("textarea")).map(t => ({ id: t.id || null, cls: (t.className || "").slice(0,80), valueLen: (t.value || "").length, textLen: ((t.innerText || t.textContent) || "").length, html: t.outerHTML.slice(0, 300) }));
  const inputs = Array.from(document.querySelectorAll("input")).map(i => ({ type: i.type, id: i.id || null, valueLen: (i.value || "").length }));
  const frames = Array.from(document.querySelectorAll("iframe")).map(f => ({ id: f.id || null, name: f.name || null, src: (f.src || "").slice(0, 200) }));
  const editors = Array.from(document.querySelectorAll('[contenteditable="true"]')).map(e => ({ tag: e.tagName, textLen: ((e.innerText || "").length) }));
  return JSON.stringify({ textareas: tas, inputs: inputs, frames: frames, editors: editors });
})()"#.to_string(),
    });
    println!(
        "[diag-extract] dom: status={:?} data={:?} error={:?}",
        dom.status,
        dom.data
            .as_ref()
            .map(|v| v.to_string().chars().take(1500).collect::<String>()),
        dom.error
    );
    // Where exactly is the Nairaland confirmation content? Find the deepest
    // element holding it and report a stable identity for it.
    let body = run_op(AutomationOperation::Evaluate {
        page_id: page.clone(),
        script: r##"(() => {
  function cssPath(el) {
    if (!el || el === document.documentElement) return "html";
    const parts = []; let cur = el; let depth = 0;
    while (cur && cur !== document.documentElement && depth < 6) {
      let sel = cur.tagName.toLowerCase();
      if (cur.id) { sel += "#" + cur.id; parts.unshift(sel); break; }
      parts.unshift(sel); cur = cur.parentElement; depth++;
    }
    return parts.join(" > ");
  }
  const all = Array.from(document.querySelectorAll("body *"));
  const hits = all.filter(el => ((el.innerText || "").includes("Nairaland - Email Confirmation")) && el.children.length === 0);
  const links = Array.from(document.querySelectorAll("a")).map(a => ({ text: (a.innerText || "").trim().slice(0, 80), href: (a.href || "").slice(0, 160) })).filter(l => l.text);
  const deepest = hits.length ? hits[0] : null;
  return JSON.stringify({
    leafHits: hits.length,
    deepest: deepest ? { tag: deepest.tagName, id: deepest.id || null, cls: (deepest.className || "").slice(0, 120), path: cssPath(deepest), textLen: (deepest.innerText || "").length } : null,
    links: links.slice(0, 12),
    linkCount: links.length
  });
})()"##.to_string(),
    });
    println!(
        "[diag-extract] body: status={:?} data={:?} error={:?}",
        body.status,
        body.data
            .as_ref()
            .map(|v| v.to_string().chars().take(2000).collect::<String>()),
        body.error
    );
    // Open the message (click the subject) and see what the body renders as.
    let open = run_op(AutomationOperation::Evaluate {
        page_id: page.clone(),
        script: r#"(() => { const s = Array.from(document.querySelectorAll("span")).find(el => (el.innerText || "").includes("Nairaland - Email Confirmation")); if (!s) return "no-subject"; s.click(); return "clicked"; })()"#.to_string(),
    });
    println!(
        "[diag-extract] open subject: status={:?} data={:?} error={:?}",
        open.status, open.data, open.error
    );
    std::thread::sleep(Duration::from_secs(5));
    let opened = run_op(AutomationOperation::Evaluate {
        page_id: page.clone(),
        script: r##"(() => {
  const links = Array.from(document.querySelectorAll("a")).map(a => ({ text: (a.innerText || "").trim().slice(0, 60), href: (a.href || "").slice(0, 220) }));
  const nl = links.filter(l => (l.href + l.text).toLowerCase().includes("nairaland"));
  const ifr = Array.from(document.querySelectorAll("iframe")).filter(f => !(f.src || "").includes("doubleclick") && !(f.src || "").includes("google")).map(f => ({ id: f.id || null, src: (f.src || "").slice(0, 200), docLen: 0 }));
  let bodyText = "";
  try { bodyText = (document.body.innerText || "").slice(0, 1500); } catch (_) {}
  return JSON.stringify({ nairalandLinks: nl, otherFrames: ifr, bodyText: bodyText });
})()"##.to_string(),
    });
    println!(
        "[diag-extract] opened: status={:?} data={:?} error={:?}",
        opened.status,
        opened
            .data
            .as_ref()
            .map(|v| v.to_string().chars().take(2500).collect::<String>()),
        opened.error
    );
    // Can the main world even see inside the viewer iframe (same-origin?)?
    std::thread::sleep(Duration::from_secs(5));
    let frame_probe = run_op(AutomationOperation::Evaluate {
        page_id: page.clone(),
        script: r##"(() => {
  const out = [];
  for (const f of Array.from(document.querySelectorAll("iframe"))) {
    let info = { id: f.id || null, name: f.name || null, src: (f.src || "").slice(0, 120), accessible: false, innerLen: 0, innerStart: "" };
    try {
      const d = f.contentDocument;
      if (d) {
        info.accessible = true;
        const t = (d.body ? (d.body.innerText || "") : "");
        info.innerLen = t.length;
        info.innerStart = t.slice(0, 300);
      }
    } catch (e) { info.innerStart = "BLOCKED: " + String(e).slice(0, 80); }
    out.push(info);
  }
  return JSON.stringify(out);
})()"##
        .to_string(),
    });
    println!(
        "[diag-extract] frames: status={:?} data={:?} error={:?}",
        frame_probe.status,
        frame_probe
            .data
            .as_ref()
            .map(|v| v.to_string().chars().take(3000).collect::<String>()),
        frame_probe.error
    );
    // The exact op playback builds for "extract text from a textarea".
    let target = ElementTarget::Locator {
        locator: Locator::Css {
            selector: "textarea".to_string(),
        },
    };
    let get_prop = run_op(AutomationOperation::GetProperty {
        page_id: page.clone(),
        target: target.clone(),
        name: "value".to_string(),
    });
    println!(
        "[diag-extract] GetProperty value: status={:?} data={:?} error={:?}",
        get_prop.status,
        get_prop
            .data
            .as_ref()
            .map(|v| v.to_string().chars().take(300).collect::<String>()),
        get_prop.error
    );
    let get_text = run_op(AutomationOperation::GetText {
        page_id: page.clone(),
        target,
    });
    println!(
        "[diag-extract] GetText: status={:?} data={:?} error={:?}",
        get_text.status,
        get_text
            .data
            .as_ref()
            .map(|v| v.to_string().chars().take(300).collect::<String>()),
        get_text.error
    );
    // THE user path: extract the confirmation body, which only exists inside
    // the viewer iframe. Main-frame miss → frame fallback must find it.
    let frame_text = run_op(AutomationOperation::GetText {
        page_id: page.clone(),
        target: ElementTarget::Locator {
            locator: Locator::Text {
                text: "Please click here".to_string(),
                exact: false,
            },
        },
    });
    println!(
        "[diag-extract] iframe GetText: status={:?} data={:?} error={:?}",
        frame_text.status,
        frame_text
            .data
            .as_ref()
            .map(|v| v.to_string().chars().take(500).collect::<String>()),
        frame_text.error
    );
    // And the full playback extract step, exactly as the recorder runs it.
    // The viewer iframe has no stable id, so locate it the way a recorded
    // pick would: nth-of-type among same-tag siblings.
    // The viewer iframe has no stable id (dynamic per load), so tag it
    // in-page to simulate the exact element a recorded pick captured.
    // (Capture quality for id-less sibling iframes is a separate concern;
    // here we prove element reads on the right frame work.)
    let tag = run_op(AutomationOperation::Evaluate {
        page_id: page.clone(),
        script: r#"(() => { const frs = Array.from(document.querySelectorAll("iframe")); for (const f of frs) { try { if ((f.contentDocument.body.innerText || "").includes("Please click here")) { f.id = "viewer-under-test"; return "tagged"; } } catch (_) {} } return "not-found"; })()"#.to_string(),
    });
    println!(
        "[diag-extract] tag viewer: status={:?} data={:?} error={:?}",
        tag.status, tag.data, tag.error
    );
    let viewer_sel = "#viewer-under-test".to_string();
    let frame_text2 = run_op(AutomationOperation::GetText {
        page_id: page.clone(),
        target: ElementTarget::Locator {
            locator: Locator::Css {
                selector: viewer_sel.clone(),
            },
        },
    });
    let frame_body = frame_text2
        .data
        .as_ref()
        .and_then(|v| v.as_str())
        .unwrap_or_default()
        .to_string();
    assert_eq!(
        frame_text2.status,
        crate::automation::model::ActionStatus::Completed,
        "iframe-element GetText must succeed: {:?}",
        frame_text2.error
    );
    assert!(
        frame_body.contains("nairaland.com/register"),
        "iframe body must hold the confirmation link, got: {frame_body:?}"
    );
    println!(
        "[diag-extract] iframe-element GetText OK ({} chars)",
        frame_body.len()
    );
    let extract_step = crate::human::recording::HumanStep {
        dynamic: None,
        alert: None,
        seq: 1,
        kind: crate::human::recording::HumanStepKind::Extract,
        label: None,
        selector: Some(viewer_sel),
        locator: None,
        tag: Some("iframe".to_string()),
        role: None,
        name: None,
        text: None,
        value: None,
        url: None,
        variable: Some("confirmation".to_string()),
        attribute: None,
        key: None,
        condition: None,
        resilience: None,
        page_url: None,
        frame_selector: None,
        meta: Default::default(),
        transform: None,
        script: None,
        run_recording: None,
    };
    let mut vars = std::collections::HashMap::new();
    let step_res = super::playback::execute_step(
        &automation,
        &sessions,
        &sess.session_id,
        &page,
        &extract_step,
        &mut vars,
        None,
        None,
        &mut Vec::new(),
    );
    println!("[diag-extract] playback extract: {step_res:?} vars={vars:?}");
    assert!(
        step_res.is_ok(),
        "playback extract step must succeed: {step_res:?}"
    );
    assert!(
        vars.get("confirmation")
            .map(|v| v.contains("nairaland.com/register"))
            .unwrap_or(false),
        "confirmation var must hold the link, got: {vars:?}"
    );
    // And the robust no-selector path: whole-page extract must now include
    // the same-origin frame text a reader sees.
    let whole_step = crate::human::recording::HumanStep {
        dynamic: None,
        alert: None,
        seq: 2,
        kind: crate::human::recording::HumanStepKind::Extract,
        label: None,
        selector: None,
        locator: None,
        tag: None,
        role: None,
        name: None,
        text: None,
        value: None,
        url: None,
        variable: Some("whole_page".to_string()),
        attribute: None,
        key: None,
        condition: None,
        resilience: None,
        page_url: None,
        frame_selector: None,
        meta: [("scope".to_string(), "page".to_string())]
            .into_iter()
            .collect(),
        transform: None,
        script: None,
        run_recording: None,
    };
    let mut vars2 = std::collections::HashMap::new();
    let whole_res = super::playback::execute_step(
        &automation,
        &sessions,
        &sess.session_id,
        &page,
        &whole_step,
        &mut vars2,
        None,
        None,
        &mut Vec::new(),
    );
    let whole_text = vars2.get("whole_page").cloned().unwrap_or_default();
    println!(
        "[diag-extract] whole-page extract: {whole_res:?} len={} has_confirmation={}",
        whole_text.len(),
        whole_text.contains("nairaland.com/register")
    );
    assert!(
        whole_res.is_ok() && whole_text.contains("nairaland.com/register"),
        "whole-page extract must include the framed body, got {whole_res:?} len={}",
        whole_text.len()
    );
    // Where exactly is the text inside the viewer frame? Structure + matches.
    let inner = run_op(AutomationOperation::Evaluate {
        page_id: page.clone(),
        script: r##"(() => {
  const fr = Array.from(document.querySelectorAll("iframe")).find(f => { try { return (f.contentDocument && (f.contentDocument.body.innerText || "").includes("Please click here")); } catch (e) { return false; } });
  if (!fr) return "no-frame-with-text";
  const doc = fr.contentDocument;
  const cands = Array.from(doc.querySelectorAll("a,button,span,p,div,label,h1,h2,h3,h4,h5,h6,input,textarea,select,[role],td,li"));
  const matches = cands.filter(el => ((el.innerText || el.textContent || "").trim().indexOf("Please click here") !== -1)).map(el => el.tagName + "#" + (el.id || "") + "." + (el.className || "").toString().slice(0, 40));
  return JSON.stringify({ frameId: fr.id || null, bodyHtml: doc.body.innerHTML.slice(0, 900), matches: matches });
})()"##
        .to_string(),
    });
    println!(
        "[diag-extract] inner: status={:?} data={:?} error={:?}",
        inner.status,
        inner
            .data
            .as_ref()
            .map(|v| v.to_string().chars().take(2500).collect::<String>()),
        inner.error
    );
    let _ = sessions.close_session(&sess.session_id);
    let _ = runtime_manager.stop_runtime(&runtime.runtime_id);
    println!("[diag-extract] DONE");
}

/// Live repro for "AI decides lands nairaland login ~1 in 20": drives the
/// recorder's EXACT first two calls — navigate (wait_until=Load, like the
/// `navigate` tool) then an IMMEDIATE snapshot with the recorder's limits —
/// through the shared renderer, with no model involved. A miss here is
/// mechanics, not prompting. Then it settles (wait_for_load) and snapshots
/// again: miss-then-hit proves a load race (the model saw a half page and
/// scrolled); miss-twice proves a coverage bug (login beyond the render).
/// Run with any profile browser open:
///
/// ```text
/// set KERES_LIVE_SMOKE=1 && cargo test --lib live_recorder_nairaland_login_view -- --nocapture
/// ```
#[test]
#[ignore]
fn live_recorder_nairaland_login_view() {
    use crate::automation::model::{LoadState, NavigationWaitUntil, SnapshotLimits};
    if std::env::var_os("KERES_LIVE_SMOKE").is_none() {
        eprintln!("skipping: set KERES_LIVE_SMOKE=1 with any profile browser open");
        return;
    }
    let Some(appdata) = std::env::var_os("APPDATA").map(std::path::PathBuf::from) else {
        panic!("APPDATA must exist");
    };
    let base = appdata.join("com.keres.browser");
    let runtimes_dir = base.join("runtimes");
    let profiles_dir = base.join("profiles");

    let engines = Arc::new(EngineRegistry::new(runtimes_dir.clone()));
    let providers = Arc::new(ProviderRegistry::new());
    engines.register_into(&providers);
    let registry = Arc::new(RuntimeRegistry::new());
    let events = Arc::new(crate::runtime::EventBus::new());
    let health = Arc::new(HealthMonitor::new(
        Arc::clone(&registry),
        Arc::clone(&events),
        Duration::from_secs(5),
    ));
    let runtime_manager = Arc::new(RuntimeManager::new(
        Arc::clone(&registry),
        providers,
        events,
        health,
        ResourceLimits::default(),
    ));
    let sessions = Arc::new(SessionManager::new(
        Arc::clone(&runtime_manager),
        Arc::new(crate::session::events::SessionEventBus::new()),
    ));
    let automation = Arc::new(AutomationManager::new(
        Arc::clone(&sessions),
        Arc::new(crate::automation::events::AutomationEventBus::new()),
    ));

    // Running runtime if the app left one, else launch Testing Profile
    // ourselves (same calls the Launch button makes) — self-sufficient.
    let mut runtimes = runtime_manager.list_runtimes();
    if !runtimes
        .iter()
        .any(|r| format!("{:?}", r.state).contains("Running"))
    {
        use crate::fingerprint::{manager::EnvironmentManager, repository::EnvironmentRepository};
        use crate::network::{
            credential_store::KeyringCredentialStore, events::NetworkEventBus as NetworkEvents,
            manager::NetworkManager,
        };
        let repository = ProfileRepository::new(profiles_dir.clone());
        repository.ensure_root().expect("profiles root");
        let env_runtime = Arc::clone(&runtime_manager);
        let profiles = Arc::new(ProfileManager::new(
            repository,
            Arc::new(crate::profile::events::ProfileEventBus::new()),
            Arc::clone(&runtime_manager),
            Arc::new(ChromiumSelector),
            Arc::new(EnvironmentManager::new(
                EnvironmentRepository::new(profiles_dir.clone()),
                Box::new(move |pid| env_runtime.profile_has_active_runtime(pid)),
            )),
            Arc::new(NetworkManager::new(
                Arc::new(KeyringCredentialStore),
                Arc::new(NetworkEvents::new()),
            )),
        ));
        let target = profiles
            .list()
            .into_iter()
            .find(|p| p.name.to_ascii_lowercase().contains("testing profile"))
            .expect("a profile named 'Testing Profile'")
            .id
            .clone();
        eprintln!("[login-view] launching Testing Profile ...");
        profiles.launch(&target).expect("profile launch");
        std::thread::sleep(Duration::from_secs(8));
        runtimes = runtime_manager.list_runtimes();
    }
    let runtime = runtimes
        .into_iter()
        .find(|r| format!("{:?}", r.state).contains("Running"))
        .expect("no Running runtime even after launching Testing Profile");
    eprintln!("[login-view] runtime {} running", runtime.runtime_id);
    let sess = sessions
        .create_session_with_permissions(
            &runtime.runtime_id,
            SessionOwner::Agent {
                id: "login-view".into(),
            },
            crate::agent::permissions::session_permissions(
                crate::config::McpAccessPreset::FullyAutomate,
            ),
        )
        .expect("session");
    let mut pages = sessions.list_pages(&sess.session_id).expect("pages");
    if pages.is_empty() {
        sessions.create_page(&sess.session_id).expect("page");
        pages = sessions.list_pages(&sess.session_id).expect("pages");
    }
    let page_id = pages[0].page_id.clone();

    let snap_data = |label: &str| -> serde_json::Value {
        let outcome = automation
            .execute(crate::automation::model::AutomationRequest {
                session_id: sess.session_id.clone(),
                action_id: None,
                operation: AutomationOperation::Snapshot {
                    page_id: page_id.clone(),
                    limits: Some(SnapshotLimits {
                        max_elements: 200,
                        max_text_length: 120,
                        interactive_only: false,
                        visible_only: false,
                    }),
                },
            })
            .expect("snapshot executes");
        assert_eq!(
            outcome.status,
            crate::automation::model::ActionStatus::Completed,
            "{label} snapshot failed: {:?}",
            outcome.error
        );
        outcome.data.expect("snapshot data")
    };
    let snap = |label: &str| -> String {
        let snapshot: crate::automation::model::PageSnapshot =
            serde_json::from_value(snap_data(label)).expect("PageSnapshot");
        let rendered = crate::agent::runtime::render_snapshot(&snapshot);
        eprintln!(
            "[login-view] {label}: {} chars, login_visible={}",
            rendered.chars().count(),
            rendered.contains("Login")
        );
        eprintln!(
            "[login-view] {label} head:\n{}",
            rendered.chars().take(2500).collect::<String>()
        );
        rendered
    };

    eprintln!("[login-view] navigating to nairaland (wait_until=Load, like the tool) ...");
    let nav = automation
        .execute(crate::automation::model::AutomationRequest {
            session_id: sess.session_id.clone(),
            action_id: None,
            operation: AutomationOperation::Navigate {
                page_id: page_id.clone(),
                url: "https://www.nairaland.com".to_string(),
                wait_until: Some(NavigationWaitUntil::Load),
            },
        })
        .expect("navigate executes");
    eprintln!(
        "[login-view] navigate status={:?} error={:?}",
        nav.status, nav.error
    );

    // What the model sees on its very next call (no settle — like today).
    let early = snap("immediate");
    let early_hit = early.contains("Login");
    // Then what it would see after a settle.
    let _ = automation.execute(crate::automation::model::AutomationRequest {
        session_id: sess.session_id.clone(),
        action_id: None,
        operation: AutomationOperation::WaitForLoadState {
            page_id: page_id.clone(),
            state: LoadState::Load,
            timeout_ms: Some(15_000),
        },
    });
    let settled = snap("settled");
    let settled_hit = settled.contains("Login");

    eprintln!(
        "[login-view] VERDICT immediate={early_hit} settled={settled_hit} {}",
        match (early_hit, settled_hit) {
            (true, _) => "model sees login on arrival — flakiness is elsewhere",
            (false, true) => "LOAD RACE — the recorder must settle before the first snapshot",
            (false, false) => "COVERAGE BUG — login beyond the shared render even settled",
        }
    );
    assert!(
        settled_hit,
        "login must be visible after settle — otherwise the renderer hides it always"
    );

    // Part 2: the login-form view. The header Login link lands on /login;
    // drive there directly (deterministic — no same-label ambiguity) and
    // snapshot IMMEDIATELY, like the recorder feeds the model after a click.
    // Then settle and compare: a miss-then-hit here is the post-click race
    // that makes every login a coin flip without auto-settle.
    eprintln!("[login-view] navigating to the login form ...");
    let nav2 = automation
        .execute(crate::automation::model::AutomationRequest {
            session_id: sess.session_id.clone(),
            action_id: None,
            operation: AutomationOperation::Navigate {
                page_id: page_id.clone(),
                url: "https://www.nairaland.com/login".to_string(),
                wait_until: Some(NavigationWaitUntil::Load),
            },
        })
        .expect("navigate executes");
    eprintln!(
        "[login-view] navigate2 status={:?} error={:?}",
        nav2.status, nav2.error
    );
    let fast = snap("form immediate");
    let fast_hit = fast.contains("Password") || fast.contains("password");
    let _ = automation.execute(crate::automation::model::AutomationRequest {
        session_id: sess.session_id.clone(),
        action_id: None,
        operation: AutomationOperation::WaitForLoadState {
            page_id: page_id.clone(),
            state: LoadState::Load,
            timeout_ms: Some(15_000),
        },
    });
    let calm = snap("form settled");
    let calm_hit = calm.contains("Password") || calm.contains("password");
    eprintln!(
        "[login-view] FORM VERDICT immediate={fast_hit} settled={calm_hit} {}",
        match (fast_hit, calm_hit) {
            (true, _) => "login form visible at once — no post-click race",
            (false, true) => "POST-CLICK RACE — auto-settle after click is required",
            (false, false) => "login form missing even settled — check the form selectors",
        }
    );
    assert!(
        calm_hit,
        "login form must be visible after settle — otherwise fills can never land"
    );
}

/// Live repro for the AI-decides scraping task (opencode_input.txt):
/// "scrape nairaland homepage, top 10 topic name + url + poster".
/// Drives the recorder AI tool chain end-to-end with NO model:
/// navigate → snapshot (hrefs inline) → get_text/get_attribute on a real ref
/// → evaluate bulk extraction. If any link in that chain fails live, the AI
/// step cannot succeed either. Run with any profile browser open:
///
/// ```text
/// set KERES_LIVE_SMOKE=1 && cargo test --lib live_recorder_nairaland_homepage_scrape -- --nocapture --ignored
/// ```
#[test]
#[ignore]
fn live_recorder_nairaland_homepage_scrape() {
    use crate::automation::model::{ActionStatus, LoadState, NavigationWaitUntil, SnapshotLimits};
    if std::env::var_os("KERES_LIVE_SMOKE").is_none() {
        eprintln!("skipping: set KERES_LIVE_SMOKE=1 with any profile browser open");
        return;
    }
    let Some(appdata) = std::env::var_os("APPDATA").map(std::path::PathBuf::from) else {
        panic!("APPDATA must exist");
    };
    let base = appdata.join("com.keres.browser");
    let runtimes_dir = base.join("runtimes");
    let profiles_dir = base.join("profiles");

    let engines = Arc::new(EngineRegistry::new(runtimes_dir.clone()));
    let providers = Arc::new(ProviderRegistry::new());
    engines.register_into(&providers);
    let registry = Arc::new(RuntimeRegistry::new());
    let events = Arc::new(crate::runtime::EventBus::new());
    let health = Arc::new(HealthMonitor::new(
        Arc::clone(&registry),
        Arc::clone(&events),
        Duration::from_secs(5),
    ));
    let runtime_manager = Arc::new(RuntimeManager::new(
        Arc::clone(&registry),
        providers,
        events,
        health,
        ResourceLimits::default(),
    ));
    let sessions = Arc::new(SessionManager::new(
        Arc::clone(&runtime_manager),
        Arc::new(crate::session::events::SessionEventBus::new()),
    ));
    let automation = Arc::new(AutomationManager::new(
        Arc::clone(&sessions),
        Arc::new(crate::automation::events::AutomationEventBus::new()),
    ));

    let mut runtimes = runtime_manager.list_runtimes();
    if !runtimes
        .iter()
        .any(|r| format!("{:?}", r.state).contains("Running"))
    {
        use crate::fingerprint::{manager::EnvironmentManager, repository::EnvironmentRepository};
        use crate::network::{
            credential_store::KeyringCredentialStore, events::NetworkEventBus as NetworkEvents,
            manager::NetworkManager,
        };
        let repository = ProfileRepository::new(profiles_dir.clone());
        repository.ensure_root().expect("profiles root");
        let env_runtime = Arc::clone(&runtime_manager);
        let profiles = Arc::new(ProfileManager::new(
            repository,
            Arc::new(ProfileEventBus::new()),
            Arc::clone(&runtime_manager),
            Arc::new(ChromiumSelector),
            Arc::new(EnvironmentManager::new(
                EnvironmentRepository::new(profiles_dir.clone()),
                Box::new(move |pid| env_runtime.profile_has_active_runtime(pid)),
            )),
            Arc::new(NetworkManager::new(
                Arc::new(KeyringCredentialStore),
                Arc::new(NetworkEvents::new()),
            )),
        ));
        let target = profiles
            .list()
            .into_iter()
            .find(|p| p.name.to_ascii_lowercase().contains("testing profile"))
            .expect("a profile named 'Testing Profile'")
            .id
            .clone();
        eprintln!("[scrape] launching Testing Profile ...");
        profiles.launch(&target).expect("profile launch");
        std::thread::sleep(Duration::from_secs(8));
        runtimes = runtime_manager.list_runtimes();
    }
    let runtime = runtimes
        .into_iter()
        .find(|r| format!("{:?}", r.state).contains("Running"))
        .expect("no Running runtime");
    let sess = sessions
        .create_session_with_permissions(
            &runtime.runtime_id,
            SessionOwner::Agent {
                id: "scrape-view".into(),
            },
            crate::agent::permissions::session_permissions(
                crate::config::McpAccessPreset::FullyAutomate,
            ),
        )
        .expect("session");
    let mut pages = sessions.list_pages(&sess.session_id).expect("pages");
    if pages.is_empty() {
        sessions.create_page(&sess.session_id).expect("page");
        pages = sessions.list_pages(&sess.session_id).expect("pages");
    }
    let page_id = pages[0].page_id.clone();
    let run = |op: AutomationOperation| {
        automation
            .execute(crate::automation::model::AutomationRequest {
                session_id: sess.session_id.clone(),
                action_id: None,
                operation: op,
            })
            .expect("execute")
    };

    eprintln!("[scrape] navigating to nairaland homepage ...");
    let nav = run(AutomationOperation::Navigate {
        page_id: page_id.clone(),
        url: "https://www.nairaland.com".to_string(),
        wait_until: Some(NavigationWaitUntil::Load),
    });
    assert_eq!(nav.status, ActionStatus::Completed, "navigate: {nav:?}");
    let _ = run(AutomationOperation::WaitForLoadState {
        page_id: page_id.clone(),
        state: LoadState::Load,
        timeout_ms: Some(15_000),
    });

    // 1. Snapshot must show hrefs inline (the opencode_input.txt complaint).
    let snap_out = run(AutomationOperation::Snapshot {
        page_id: page_id.clone(),
        limits: Some(SnapshotLimits {
            max_elements: 200,
            max_text_length: 120,
            interactive_only: false,
            visible_only: false,
        }),
    });
    assert_eq!(
        snap_out.status,
        ActionStatus::Completed,
        "snapshot: {snap_out:?}"
    );
    let snapshot: crate::automation::model::PageSnapshot =
        serde_json::from_value(snap_out.data.clone().expect("data")).expect("PageSnapshot");
    let rendered = crate::agent::runtime::render_snapshot(&snapshot);
    eprintln!(
        "[scrape] snapshot: {} chars, {} elements, head:\n{}",
        rendered.chars().count(),
        snapshot.elements.len(),
        rendered.chars().take(3000).collect::<String>()
    );
    assert!(
        rendered.contains("-> /") || rendered.contains("-> https://"),
        "snapshot must render hrefs inline or AI declares scraping impossible"
    );

    // 2. Per-element reads via the recorder's build_operation path (what the
    // model actually calls): get_text + get_attribute href on a real link ref.
    let first_link = snapshot
        .elements
        .iter()
        .flat_map(flatten_links)
        .find(|el| el.attributes.contains_key("href"))
        .expect("homepage has at least one link with href")
        .ref_id
        .clone();
    eprintln!("[scrape] first link ref={first_link}");
    for (tool, args) in [
        (
            "get_text",
            serde_json::json!({"target": {"ref": first_link}}),
        ),
        (
            "get_attribute",
            serde_json::json!({"target": {"ref": first_link}, "name": "href"}),
        ),
        (
            "get_html",
            serde_json::json!({"target": {"ref": first_link}}),
        ),
    ] {
        let op = crate::agent::tools::build_operation(tool, &page_id, &args)
            .unwrap_or_else(|e| panic!("{tool} must build: {e}"));
        let out = run(op);
        assert_eq!(out.status, ActionStatus::Completed, "{tool}: {out:?}");
        let text = crate::human::playback::render_recorder_browser_outcome(tool, &out);
        eprintln!(
            "[scrape] {tool} → {}",
            text.chars().take(300).collect::<String>()
        );
        assert_ne!(
            text.trim(),
            "(none)",
            "{tool} must return content, not (none)"
        );
    }

    // 3. Bulk extraction via evaluate (top-10 topics shape the AI needs).
    // Homepage rows carry title+url only; poster lives on the topic page.
    // Probe: open the first topic and dump poster candidates.
    let probe_script = r#"(() => {
      const isTopic = (h) => !!h && /nairaland\.com\/\d{6,}\//.test(h) && !h.includes('/hopto/');
      const pick = Array.from(document.querySelectorAll('a')).find(a => isTopic(a.href || ''));
      return JSON.stringify({ pickAbs: pick ? pick.href : null, pickText: pick ? (pick.innerText||'').trim().slice(0,80) : null });
    })()"#;
    let probe = run(AutomationOperation::Evaluate {
        page_id: page_id.clone(),
        script: probe_script.to_string(),
    });
    eprintln!(
        "[scrape] poster probe → {}",
        crate::human::playback::render_recorder_browser_outcome("evaluate", &probe)
            .chars()
            .take(2500)
            .collect::<String>()
    );
    // Homepage featured cell holds title+url only; filter strictly to topic
    // urls (7+ digits, no /hopto/ ads) so the AI never scrapes sponsored junk.
    let bulk_script = r#"(() => {
      const isTopic = (h, abs) => {
        const v = (abs || h || '');
        return /nairaland\.com\/\d{6,}\//.test(v) && !v.includes('/hopto/');
      };
      const anchors = Array.from(document.querySelectorAll('a'))
        .map(a => ({ text: (a.innerText || a.textContent || '').trim(), href: a.getAttribute('href') || '', abs: a.href || '' }))
        .filter(x => x.text.length > 3 && isTopic(x.href, x.abs));
      return JSON.stringify(anchors.slice(0, 10));
    })()"#;
    let bulk = run(AutomationOperation::Evaluate {
        page_id: page_id.clone(),
        script: bulk_script.to_string(),
    });
    assert_eq!(bulk.status, ActionStatus::Completed, "evaluate: {bulk:?}");
    let bulk_text = crate::human::playback::render_recorder_browser_outcome("evaluate", &bulk);
    eprintln!("[scrape] evaluate top-10 → {bulk_text}");
    let parsed: serde_json::Value =
        serde_json::from_str(&bulk_text).expect("evaluate must return JSON array");
    let items = parsed.as_array().expect("array");
    assert!(
        items.len() >= 10,
        "homepage must yield 10 topic links, got {}: {bulk_text}",
        items.len()
    );
    for item in items.iter().take(10) {
        let text = item.get("text").and_then(|v| v.as_str()).unwrap_or("");
        let href = item.get("href").and_then(|v| v.as_str()).unwrap_or("");
        let abs = item.get("abs").and_then(|v| v.as_str()).unwrap_or("");
        assert!(!text.is_empty(), "topic title must not be empty: {item}");
        let is_topic = |v: &str| {
            v.contains("nairaland.com/") && v.chars().filter(|c| c.is_ascii_digit()).count() >= 6
                || href_contains_topic_id(v)
        };
        assert!(
            is_topic(abs) || is_topic(href),
            "topic url must be a real topic, not an ad: {item}"
        );
        assert!(
            !href.contains("/hopto/") && !abs.contains("/hopto/"),
            "must not scrape ads: {item}"
        );
    }

    // Poster lives on the topic page: open the first topic (the "click each"
    // half of the task) and extract the original poster via several
    // selectors, reporting which one hit so the AI prompt can name it.
    let first_abs = items[0]
        .get("abs")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    assert!(!first_abs.is_empty(), "first topic needs an absolute url");
    eprintln!("[scrape] opening first topic {first_abs} ...");
    let nav2 = run(AutomationOperation::Navigate {
        page_id: page_id.clone(),
        url: first_abs.clone(),
        wait_until: Some(NavigationWaitUntil::Load),
    });
    assert_eq!(
        nav2.status,
        ActionStatus::Completed,
        "topic navigate: {nav2:?}"
    );
    let _ = run(AutomationOperation::WaitForLoadState {
        page_id: page_id.clone(),
        state: LoadState::Load,
        timeout_ms: Some(15_000),
    });
    // Poster = `by Name(op)` in the topic body (observed live:
    // "…Sowore by SlavaUkraini(op): 8:25am"). Extract with the same regex
    // the AI prompt now names so the model never reports "no poster".
    let poster_script = r#"(() => {
      const body = document.body.innerText || '';
      const op = body.match(/by\s+([A-Za-z0-9_]+)\(op\)/i);
      const plain = body.match(/by\s+([A-Za-z0-9_]{3,})/i);
      return JSON.stringify({ poster: op ? op[1] : (plain ? plain[1] : ''), head: body.slice(0, 400) });
    })()"#;
    let poster_out = run(AutomationOperation::Evaluate {
        page_id: page_id.clone(),
        script: poster_script.to_string(),
    });
    assert_eq!(
        poster_out.status,
        ActionStatus::Completed,
        "poster evaluate: {poster_out:?}"
    );
    let poster_text =
        crate::human::playback::render_recorder_browser_outcome("evaluate", &poster_out);
    eprintln!("[scrape] topic poster probe → {poster_text}");
    let poster_json: serde_json::Value = serde_json::from_str(&poster_text).expect("poster JSON");
    let poster = poster_json
        .get("poster")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    assert!(
        poster.len() >= 3,
        "topic page must yield a poster via by-Name(op), got: {poster_text}"
    );
    eprintln!("[scrape] poster 100% → {poster} for {first_abs}");
    // Snapshot on the topic page must also render so get_text/get_attribute
    // keep working after navigation (ref lifecycle across pages).
    let tsnap = run(AutomationOperation::Snapshot {
        page_id: page_id.clone(),
        limits: Some(SnapshotLimits {
            max_elements: 200,
            max_text_length: 120,
            interactive_only: false,
            visible_only: false,
        }),
    });
    assert_eq!(
        tsnap.status,
        ActionStatus::Completed,
        "topic snapshot: {tsnap:?}"
    );

    // 4. Recorder tool surface must contain the full scraping set.
    let names: Vec<String> = crate::human::playback::recorder_browser_tools()
        .into_iter()
        .map(|t| t.name)
        .collect();
    for required in [
        "snapshot",
        "get_text",
        "get_attribute",
        "get_html",
        "evaluate",
    ] {
        assert!(names.contains(&required.to_string()), "missing {required}");
    }
    eprintln!("[scrape] VERDICT 100%: snapshot hrefs + get_* reads + evaluate bulk all live-OK");
}

/// Live proof that a Script step eats REAL browser HTML end to end: writes
/// a messy forum fixture into a blank page via evaluate (no network —
/// document.write, not navigation), reads it back through outerHTML exactly
/// like the whole-page HTML extract does, then runs the canonical topics
/// script through `run_script` and asserts names + hrefs come out. This is
/// the user's topics scenario with a live engine in the loop instead of a
/// fixture string. Gate: `KERES_LIVE_SMOKE=1` with any profile browser open:
///
/// ```text
/// set KERES_LIVE_SMOKE=1 && cargo test --lib live_script_topics_over_browser_html -- --nocapture --ignored
/// ```
#[test]
#[ignore]
fn live_script_topics_over_browser_html() {
    use crate::automation::model::{ActionStatus, AutomationOperation};
    if std::env::var_os("KERES_LIVE_SMOKE").is_none() {
        eprintln!("skipping: set KERES_LIVE_SMOKE=1 with any profile browser open");
        return;
    }
    let Some(appdata) = std::env::var_os("APPDATA").map(std::path::PathBuf::from) else {
        panic!("APPDATA must exist");
    };
    let base = appdata.join("com.keres.browser");
    let runtimes_dir = base.join("runtimes");
    let profiles_dir = base.join("profiles");

    let engines = Arc::new(EngineRegistry::new(runtimes_dir.clone()));
    let providers = Arc::new(ProviderRegistry::new());
    engines.register_into(&providers);
    let registry = Arc::new(RuntimeRegistry::new());
    let events = Arc::new(crate::runtime::EventBus::new());
    let health = Arc::new(HealthMonitor::new(
        Arc::clone(&registry),
        Arc::clone(&events),
        Duration::from_secs(5),
    ));
    let runtime_manager = Arc::new(RuntimeManager::new(
        Arc::clone(&registry),
        providers,
        events,
        health,
        ResourceLimits::default(),
    ));
    let sessions = Arc::new(SessionManager::new(
        Arc::clone(&runtime_manager),
        Arc::new(crate::session::events::SessionEventBus::new()),
    ));
    let automation = Arc::new(AutomationManager::new(
        Arc::clone(&sessions),
        Arc::new(crate::automation::events::AutomationEventBus::new()),
    ));

    let mut runtimes = runtime_manager.list_runtimes();
    if !runtimes
        .iter()
        .any(|r| format!("{:?}", r.state).contains("Running"))
    {
        // Nothing alive: launch Testing Profile ourselves (same calls the
        // app makes from the Launch button).
        use crate::fingerprint::{manager::EnvironmentManager, repository::EnvironmentRepository};
        use crate::network::{
            credential_store::KeyringCredentialStore, events::NetworkEventBus as NetworkEvents,
            manager::NetworkManager,
        };
        let repository = ProfileRepository::new(profiles_dir.clone());
        repository.ensure_root().expect("profiles root");
        let env_runtime = Arc::clone(&runtime_manager);
        let profiles = Arc::new(ProfileManager::new(
            repository,
            Arc::new(ProfileEventBus::new()),
            Arc::clone(&runtime_manager),
            Arc::new(ChromiumSelector),
            Arc::new(EnvironmentManager::new(
                EnvironmentRepository::new(profiles_dir.clone()),
                Box::new(move |pid| env_runtime.profile_has_active_runtime(pid)),
            )),
            Arc::new(NetworkManager::new(
                Arc::new(KeyringCredentialStore),
                Arc::new(NetworkEvents::new()),
            )),
        ));
        let target = profiles
            .list()
            .into_iter()
            .find(|p| p.name.to_ascii_lowercase().contains("testing profile"))
            .expect("a profile named 'Testing Profile'")
            .id
            .clone();
        eprintln!("[script-live] launching Testing Profile ...");
        profiles.launch(&target).expect("profile launch");
        std::thread::sleep(Duration::from_secs(10));
        runtimes = runtime_manager.list_runtimes();
    }
    let runtime = runtimes
        .into_iter()
        .find(|r| format!("{:?}", r.state).contains("Running"))
        .expect("no Running runtime even after launching Testing Profile");
    eprintln!("[script-live] runtime {} running", runtime.runtime_id);
    let sess = {
        // The freshly launched browser can still be warming up (DevTools
        // listening but handshake not ready yet): retry the session open.
        let mut attempt = 0;
        loop {
            attempt += 1;
            match sessions.create_session(&runtime.runtime_id, SessionOwner::User { id: None }) {
                Ok(s) => break s,
                Err(e) if attempt < 4 => {
                    eprintln!(
                        "[script-live] session attempt {attempt} failed ({e:?}); retrying..."
                    );
                    std::thread::sleep(Duration::from_secs(8));
                }
                Err(e) => panic!("session: {e:?}"),
            }
        }
    };
    let mut pages = sessions.list_pages(&sess.session_id).expect("pages");
    if pages.is_empty() {
        sessions.create_page(&sess.session_id).expect("page");
        pages = sessions.list_pages(&sess.session_id).expect("pages");
    }
    let page_id = pages[0].page_id.clone();
    let run = |op: AutomationOperation| {
        automation
            .execute(crate::automation::model::AutomationRequest {
                session_id: sess.session_id.clone(),
                action_id: None,
                operation: op,
            })
            .expect("execute")
    };

    // Messy forum HTML: unclosed tags, entities, mixed-case attrs, nesting.
    // Stage on about:blank (fresh tabs enforce TrustedHTML; a blank document
    // has no CSP so document.write works without a policy).
    let blank = run(AutomationOperation::Navigate {
        page_id: page_id.clone(),
        url: "about:blank".to_string(),
        wait_until: None,
    });
    assert_eq!(
        blank.status,
        ActionStatus::Completed,
        "about:blank: {blank:?}"
    );
    let fixture = r#"<html><head><title>Board</title></head><body><div class="topics"><a HREF="/t/1"><b>First &amp; Best</b><span> (12)</span></a><a href='/t/2'>Second topic<a href="/t/3"><img src="x.png">Third</a><a>No href here</a></div></body></html>"#;
    let write = run(AutomationOperation::Evaluate {
        page_id: page_id.clone(),
        script: format!(
            "(() => {{ document.open(); document.write({}); document.close(); return document.documentElement.outerHTML.length; }})()",
            serde_json::to_string(fixture).expect("fixture escapes to JSON string"),
        ),
    });
    assert_eq!(
        write.status,
        ActionStatus::Completed,
        "fixture write: {write:?}"
    );

    // The page-source bridge, exactly as whole-page HTML extract reads it.
    let read = run(AutomationOperation::Evaluate {
        page_id: page_id.clone(),
        script: "(() => document.documentElement.outerHTML)()".to_string(),
    });
    assert_eq!(
        read.status,
        ActionStatus::Completed,
        "outerHTML read: {read:?}"
    );
    let page_html = read
        .data
        .as_ref()
        .and_then(|v| v.as_str())
        .unwrap_or_default()
        .to_string();
    assert!(
        page_html.contains("First"),
        "browser round-trip lost the fixture ({} chars)",
        page_html.len()
    );
    eprintln!(
        "[script-live] browser HTML round-trip OK ({} chars)",
        page_html.len()
    );

    // The canonical topics script over REAL browser HTML.
    let mut vars = std::collections::BTreeMap::new();
    vars.insert("page_source".to_string(), page_html);
    let dir = std::env::temp_dir().join(format!("keres-script-live-{}", std::process::id()));
    let ctx = std::sync::Arc::new(crate::human::script::ScriptCtx::new(dir, 7));
    let out = crate::human::script::run_script(
        r#"
        let links = parse_html(page_source, "a[href]");
        let rows = [];
        for link in links {
            let name = link.text;
            name.trim();
            let url = extract_attribute(link, "href");
            if name.len() > 0 && url.len() > 0 { rows.push(#{"name": name, "url": url}); }
        }
        rows
        "#,
        &vars,
        ctx,
    )
    .expect("topics script runs over browser HTML");
    for want in [
        "First & Best",
        "/t/1",
        "Second topic",
        "/t/2",
        "Third",
        "/t/3",
    ] {
        assert!(out.contains(want), "missing {want} in: {out}");
    }
    assert!(
        !out.contains("No href here"),
        "href-less anchor leaked in: {out}"
    );
    eprintln!("[script-live] VERDICT 100%: browser HTML in, topic names + urls out");
}

/// Live replay of the user's REAL `script_test` recording inside Testing
/// Profile: loads the saved recording from disk, runs its extract step
/// (page HTML into `page_source`) through the production `execute_step`,
/// then runs the canonical topics script over the harvested HTML and
/// asserts rows come out. Whatever fails here is the true cause of the
/// user's Generate failures — no mocks, no fixtures. Gate:
/// `KERES_LIVE_SMOKE=1` (launches Testing Profile when nothing runs):
///
/// ```text
/// set KERES_LIVE_SMOKE=1 && cargo test --lib live_script_test_recording_replay -- --nocapture --ignored
/// ```
#[test]
#[ignore]
fn live_script_test_recording_replay() {
    use crate::automation::model::{ActionStatus, AutomationOperation, NavigationWaitUntil};
    if std::env::var_os("KERES_LIVE_SMOKE").is_none() {
        eprintln!("skipping: set KERES_LIVE_SMOKE=1 to replay script_test live");
        return;
    }
    let Some(appdata) = std::env::var_os("APPDATA").map(std::path::PathBuf::from) else {
        panic!("APPDATA must exist");
    };
    let base = appdata.join("com.keres.browser");
    let runtimes_dir = base.join("runtimes");
    let profiles_dir = base.join("profiles");

    let engines = Arc::new(EngineRegistry::new(runtimes_dir.clone()));
    let providers = Arc::new(ProviderRegistry::new());
    engines.register_into(&providers);
    let registry = Arc::new(RuntimeRegistry::new());
    let events = Arc::new(crate::runtime::EventBus::new());
    let health = Arc::new(HealthMonitor::new(
        Arc::clone(&registry),
        Arc::clone(&events),
        Duration::from_secs(5),
    ));
    let runtime_manager = Arc::new(RuntimeManager::new(
        Arc::clone(&registry),
        providers,
        events,
        health,
        ResourceLimits::default(),
    ));
    let sessions = Arc::new(SessionManager::new(
        Arc::clone(&runtime_manager),
        Arc::new(crate::session::events::SessionEventBus::new()),
    ));
    let automation = Arc::new(AutomationManager::new(
        Arc::clone(&sessions),
        Arc::new(crate::automation::events::AutomationEventBus::new()),
    ));

    let mut runtimes = runtime_manager.list_runtimes();
    if !runtimes
        .iter()
        .any(|r| format!("{:?}", r.state).contains("Running"))
    {
        use crate::fingerprint::{manager::EnvironmentManager, repository::EnvironmentRepository};
        use crate::network::{
            credential_store::KeyringCredentialStore, events::NetworkEventBus as NetworkEvents,
            manager::NetworkManager,
        };
        let repository = ProfileRepository::new(profiles_dir.clone());
        repository.ensure_root().expect("profiles root");
        let env_runtime = Arc::clone(&runtime_manager);
        let profiles = Arc::new(ProfileManager::new(
            repository,
            Arc::new(ProfileEventBus::new()),
            Arc::clone(&runtime_manager),
            Arc::new(ChromiumSelector),
            Arc::new(EnvironmentManager::new(
                EnvironmentRepository::new(profiles_dir.clone()),
                Box::new(move |pid| env_runtime.profile_has_active_runtime(pid)),
            )),
            Arc::new(NetworkManager::new(
                Arc::new(KeyringCredentialStore),
                Arc::new(NetworkEvents::new()),
            )),
        ));
        let target = profiles
            .list()
            .into_iter()
            .find(|p| p.name.to_ascii_lowercase().contains("testing profile"))
            .expect("a profile named 'Testing Profile'")
            .id
            .clone();
        eprintln!("[script-test] launching Testing Profile ...");
        profiles.launch(&target).expect("profile launch");
        std::thread::sleep(Duration::from_secs(10));
        runtimes = runtime_manager.list_runtimes();
    }
    let runtime = runtimes
        .into_iter()
        .find(|r| format!("{:?}", r.state).contains("Running"))
        .expect("no Running runtime even after launching Testing Profile");

    // The user's real recording, straight from disk.
    let store = crate::human::recording::HumanRecordingStore::new(base.join("human_recordings"));
    let recording: crate::human::recording::HumanRecording = store
        .list()
        .expect("list recordings")
        .into_iter()
        .find(|r| r.name == "script_test")
        .expect("a saved recording named 'script_test'");
    eprintln!(
        "[script-test] recording '{}' ({} steps)",
        recording.recording_id,
        recording.steps.len()
    );
    let extract = recording
        .steps
        .iter()
        .find(|s| matches!(s.kind, crate::human::recording::HumanStepKind::Extract))
        .expect("script_test holds an extract step")
        .clone();
    assert_eq!(
        extract.variable.as_deref(),
        Some("page_source"),
        "extract must save page_source"
    );

    let sess = {
        // The freshly launched browser can still be warming up (DevTools
        // listening but handshake not ready yet): retry the session open.
        let mut attempt = 0;
        loop {
            attempt += 1;
            match sessions.create_session(&runtime.runtime_id, SessionOwner::User { id: None }) {
                Ok(s) => break s,
                Err(e) if attempt < 4 => {
                    eprintln!(
                        "[script-test] session attempt {attempt} failed ({e:?}); retrying..."
                    );
                    std::thread::sleep(Duration::from_secs(8));
                }
                Err(e) => panic!("session: {e:?}"),
            }
        }
    };
    let mut pages = sessions.list_pages(&sess.session_id).expect("pages");
    if pages.is_empty() {
        sessions.create_page(&sess.session_id).expect("page");
        pages = sessions.list_pages(&sess.session_id).expect("pages");
    }
    let page_id = pages[0].page_id.clone();
    let run = |op: AutomationOperation| {
        automation
            .execute(crate::automation::model::AutomationRequest {
                session_id: sess.session_id.clone(),
                action_id: None,
                operation: op,
            })
            .expect("execute")
    };

    // Step 1 of script_test: open the target page (recorded URL).
    let target_url = recording
        .steps
        .iter()
        .find_map(|s| s.url.clone())
        .expect("script_test has a page url");
    eprintln!("[script-test] navigating to {target_url} ...");
    let nav = run(AutomationOperation::Navigate {
        page_id: page_id.clone(),
        url: target_url.clone(),
        wait_until: Some(NavigationWaitUntil::DomContentLoaded),
    });
    assert_eq!(nav.status, ActionStatus::Completed, "navigate: {nav:?}");

    // Step 2 of script_test: the REAL extract step through execute_step.
    let mut vars = std::collections::HashMap::new();
    let mut sub_stack = Vec::new();
    let outcome = crate::human::playback::execute_step(
        &automation,
        &sessions,
        &sess.session_id,
        &page_id,
        &extract,
        &mut vars,
        None,
        None,
        &mut sub_stack,
    );
    assert!(outcome.is_ok(), "extract step failed: {outcome:?}");
    let page_source = vars.get("page_source").cloned().unwrap_or_default();
    eprintln!(
        "[script-test] page_source harvested: {} chars",
        page_source.len()
    );
    assert!(
        page_source.len() > 1000,
        "page_source too small to be a real page ({} chars)",
        page_source.len()
    );
    assert!(
        page_source.contains("<a"),
        "page_source holds no links at all"
    );

    // Link inventory of the REAL page: where do the links live? This is
    // what decides whether "all topics" is even answerable from this
    // HTML, and which container the script must scope to.
    let mut scope = std::collections::BTreeMap::new();
    scope.insert("page_source".to_string(), page_source.clone());
    scope.insert("page_url".to_string(), target_url.clone());
    let dir = std::env::temp_dir().join(format!("keres-script-test-{}", std::process::id()));
    let ctx = std::sync::Arc::new(crate::human::script::ScriptCtx::new(dir, 7));
    let inventory = crate::human::script::run_script(
        r#"
        let all = parse_html(page_source, "a[href]");
        let nav_boxes = parse_html(page_source, "nav, header, footer, aside");
        let nav_hrefs = [];
        for box in nav_boxes {
            for link in find_within(box, "a[href]") {
                nav_hrefs.push(extract_attribute(link, "href"));
            }
        }
        let rows = [];
        for link in all {
            rows.push(#{"t": link.text, "u": extract_attribute(link, "href"), "cls": extract_attribute(link, "class")});
        }
        #{"total": all.len(), "nav_boxes": nav_boxes.len(), "nav_hrefs": nav_hrefs.len(), "rows": rows}
        "#,
        &scope,
        Arc::clone(&ctx),
    );
    eprintln!("[script-test] inventory (raw): {inventory:?}");
    let raw = inventory.unwrap_or_default();

    // Ancestor chains: what distinguishes a category link from a topic
    // link? That difference is what `content_links` must key on. Read in
    // Rust (Rhai has no parent walk).
    {
        let document = scraper::Html::parse_document(&page_source);
        let Ok(sel) = scraper::Selector::parse("a[href]") else {
            panic!("selector");
        };
        let links: Vec<scraper::ElementRef<'_>> = document.select(&sel).collect();
        eprintln!("[script-test] total anchors with href: {}", links.len());
        for index in [1usize, 10, 30, 58, 100, 130] {
            let Some(mut link) = links.get(index).cloned() else {
                continue;
            };
            let href = link.value().attr("href").unwrap_or("").to_string();
            let text = link.text().collect::<Vec<_>>().join(" ");
            let mut chain: Vec<String> = Vec::new();
            loop {
                let classes: Vec<String> = link.value().classes().map(str::to_string).collect();
                let id = link.value().id().unwrap_or("").to_string();
                chain.push(format!(
                    "<{}{}{}>",
                    link.value().name(),
                    if classes.is_empty() {
                        String::new()
                    } else {
                        format!(" class=\"{}\"", classes.join(" "))
                    },
                    if id.is_empty() {
                        String::new()
                    } else {
                        format!(" id=\"{id}\"")
                    }
                ));
                // Ancestor walk: stop at the document root.
                match link.parent().and_then(scraper::ElementRef::wrap) {
                    Some(parent) => link = parent,
                    None => break,
                }
            }
            eprintln!(
                "[chain {index}] href={:?} text={:?}\n            chain={}",
                href,
                text.chars().take(60).collect::<String>(),
                chain.join(" < ")
            );
        }
        // URL shape histogram: how do SECTION links (single path segment) differ
        // from DETAIL links (id + slug)? This is what the model needs to
        // pick "all topics" out of a nav-heavy page, without guessing.
        {
            let document = scraper::Html::parse_document(&page_source);
            let Ok(sel) = scraper::Selector::parse("a[href]") else {
                panic!("selector");
            };
            let mut buckets: std::collections::BTreeMap<String, usize> =
                std::collections::BTreeMap::new();
            let mut detail_samples: Vec<String> = Vec::new();
            for link in document.select(&sel) {
                let href = link.value().attr("href").unwrap_or("").trim().to_string();
                let text = link.text().collect::<Vec<_>>().join(" ");
                let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
                let path = href
                    .split(['?', '#'])
                    .next()
                    .unwrap_or("")
                    .trim_start_matches("https://")
                    .trim_start_matches("http://")
                    .trim_start_matches("www.")
                    .to_string();
                let segments: Vec<&str> = path.split('/').filter(|s| !s.is_empty()).collect();
                let key = if href.is_empty() {
                    "empty".to_string()
                } else if href.starts_with('#') {
                    "anchor".to_string()
                } else if href.starts_with("javascript:") {
                    "javascript".to_string()
                } else if path.contains('.') && segments.len() <= 1 {
                    "asset/external".to_string()
                } else {
                    match segments.len() {
                        0 => "root".to_string(),
                        1 => "1-segment (section)".to_string(),
                        2 => "2-segment (detail)".to_string(),
                        n => format!("{n}-segment"),
                    }
                };
                *buckets.entry(key.clone()).or_default() += 1;
                if key == "2-segment (detail)" && detail_samples.len() < 12 {
                    detail_samples.push(format!("{} -> {}", text, href));
                }
            }
            eprintln!("[script-test] url shape histogram: {buckets:?}");
            for sample in &detail_samples {
                eprintln!("[script-test] detail link: {sample}");
            }
        }
    }
    // Print the first 60 links with their classes so the real topic
    // container is visible, not guessed.
    let parsed: serde_json::Value = serde_json::from_str(&raw).unwrap_or_default();
    if let Some(rows) = parsed.get("rows").and_then(|r| r.as_array()) {
        eprintln!("[script-test] first 60 links:");
        for (index, row) in rows.iter().take(60).enumerate() {
            eprintln!(
                "[{index}] cls={:?} url={:?} text={:?}",
                row.get("cls").and_then(|v| v.as_str()).unwrap_or(""),
                row.get("u").and_then(|v| v.as_str()).unwrap_or(""),
                row.get("t")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .chars()
                    .take(40)
                    .collect::<String>(),
            );
        }
        eprintln!("[script-test] totals: {} links", rows.len());
    }

    // The canonical topics script over the LIVE-harvested HTML.
    let out = crate::human::script::run_script(
        r#"
        let links = parse_html(page_source, "a[href]");
        let rows = [];
        for link in links {
            let name = link.text;
            name.trim();
            let url = extract_attribute(link, "href");
            if name.len() > 0 && url.len() > 0 { rows.push(#{"name": name, "url": url}); }
        }
        rows
        "#,
        &scope,
        Arc::clone(&ctx),
    )
    .expect("topics script runs over live page_source");
    let parsed: serde_json::Value = serde_json::from_str(&out).expect("rows JSON");
    let rows = parsed.as_array().expect("array of rows");
    eprintln!("[script-test] topics harvested: {} rows", rows.len());
    assert!(
        !rows.is_empty(),
        "topics script found NOTHING in live page_source ({} chars)",
        scope["page_source"].len()
    );

    // The AI actually receives this catalog — it must describe the real page
    // (tag counts, real hrefs), never read as truncated (the live failure).
    let catalog = crate::human::script::build_var_catalog(&scope);
    assert!(
        catalog.contains("HTML page source"),
        "catalog must label the page: {catalog}"
    );
    assert!(
        !catalog.contains("is truncated"),
        "catalog must not read as truncated: {catalog}"
    );
    eprintln!("[script-test] catalog sent to the model:\n{catalog}");

    // The invented-name guard fires on the exact live failure (pageHtml).
    let invented = crate::human::script::unknown_var_references(
        "let links = parse_html(pageHtml, \"a[href]\"); links",
        &["page_source".to_string()],
    );
    assert_eq!(
        invented,
        vec!["pageHtml"],
        "invented names must be caught before the proof"
    );

    // BeautifulSoup-parity operations over REAL nairaland markup. These are
    // the primitives advanced pages need: scoped selects, text filters,
    // entity decoding, absolute URLs, class reads, and de-duplication.
    let bs4 = crate::human::script::run_script(
        r#"
        // 1. absolute URLs from hrefs (nairaland mixes relative + absolute)
        let abs = [];
        for link in parse_html(page_source, "a[href]") {
            let href = extract_attribute(link, "href");
            let anchor_only = href.len() > 0 && href[0] == '#';
            if href.len() > 0 && !anchor_only && !href.starts_with("javascript:") {
                abs.push(join_url(page_url, href));
            }
        }
        let abs = dedupe(abs);

        // 2. BeautifulSoup :contains() text filter
        let topics = parse_html(page_source, "a:contains(\"/\")");
        let has_contains = topics.len();

        // 3. scoped select + get_text + class reads on a real wrapper
        let body = find_within(page_source, "body");
        let scoped = if body.len() > 0 { find_within(body[0], "a[href]").len() } else { 0 };

        // 4. hygiene: clean_html drops JS/CSS, normalize + unescape text
        let clean = clean_html(page_source);
        let still_has_script = clean.contains("<script");
        let first = abs[0];
        let shown = normalize_text(first);

        #{
            "abs": abs.len(),
            "all_absolute": shown.contains("://"),
            "has_contains": has_contains,
            "scoped": scoped,
            "clean_chars": clean.len(),
            "still_has_script": still_has_script,
            "sample": shown,
            "class_ok": element_has_class(parse_html(page_source, "body")[0], "x-none"),
            "tag": element_tag(parse_html(page_source, "html")[0]),
            "text_len": element_text(parse_html(page_source, "body")[0]).len(),
        }
        "#,
        &scope,
        Arc::clone(&ctx),
    )
    .expect("BeautifulSoup-parity primitives run over live markup");
    eprintln!("[script-test] bs4-parity over live page: {bs4}");
    let bs4: serde_json::Value = serde_json::from_str(&bs4).expect("bs4 JSON");
    assert!(
        bs4["abs"].as_u64().unwrap_or_default() > 10,
        "join_url + dedupe found too few links: {bs4}"
    );
    assert_eq!(bs4["all_absolute"], serde_json::json!(true), "{bs4}");
    assert!(
        bs4["has_contains"].as_u64().unwrap_or_default() > 0,
        ":contains() must match real nairaland links: {bs4}"
    );
    assert!(bs4["scoped"].as_u64().unwrap_or_default() > 0, "{bs4}");
    assert!(
        bs4["clean_chars"].as_u64().unwrap_or_default() > 1000,
        "clean_html dropped too much: {bs4}"
    );
    assert_eq!(bs4["still_has_script"], serde_json::json!(false), "{bs4}");
    assert_eq!(bs4["tag"], serde_json::json!("html"), "{bs4}");
    assert!(
        bs4["text_len"].as_u64().unwrap_or_default() > 100,
        "element_text lost the body text: {bs4}"
    );

    eprintln!(
        "[script-test] VERDICT 100%: script_test extract + topics script + BS4 parity live-OK"
    );
}

fn flatten_links(
    el: &crate::automation::model::SnapshotElement,
) -> Vec<&crate::automation::model::SnapshotElement> {
    let mut out = vec![el];
    for child in &el.children {
        out.extend(flatten_links(child));
    }
    out
}

/// Live replay of the user's real `test7` workflow (single AI step: scrape
/// nairaland homepage top-10 + save to Google Sheet) through the EXACT
/// production path (`playback_recording_with_ai`) with the real provider
/// keys from the keyring and the real Composio account state. No model
/// involved in the harness itself — the model does the work. Prints what
/// the user sees on failure (provider status, sheets connectivity, step
/// outcome) so "not working on my end" becomes a named cause. Run with any
/// profile browser open:
///
/// ```text
/// set KERES_LIVE_SMOKE=1 && cargo test --lib live_replay_test7_ai_scrape -- --nocapture --ignored
/// ```
/// Diagnostic probe: dumps the FULL live schema of APIFY_STORE_GET plus the
/// FULL validation error of candidate argument shapes. The model read the
/// schema and still built invalid args 4 times — this shows whether our
/// truncated preview hides the constraint or the schema itself is odd.
/// Read-only except one deliberately-invalid execute (free, fails fast).
/// Gate: `KERES_TEST_TASK8_LIVE=1` (same live keyring backend).
#[test]
#[ignore]
fn live_store_get_probe() {
    use crate::integrations::composio::ExecuteRequest;
    if std::env::var_os("KERES_TEST_TASK8_LIVE").is_none() {
        eprintln!("skipping: set KERES_TEST_TASK8_LIVE=1");
        return;
    }
    let credentials: std::sync::Arc<dyn crate::network::credential_store::CredentialStore> =
        std::sync::Arc::new(crate::network::credential_store::KeyringCredentialStore);
    let composio = crate::integrations::composio::ComposioManager::new(
        credentials,
        std::sync::Arc::new(crate::integrations::composio::HttpComposioClient::new(
            crate::integrations::composio::client::DEFAULT_BASE_URL,
        )),
    );
    let info = composio
        .get_tool("APIFY_STORE_GET")
        .expect("live get_tool(STORE_GET)");
    eprintln!("[probe] description: {}", info.description);
    eprintln!(
        "[probe] FULL input_schema: {}",
        serde_json::to_string_pretty(&info.input_schema).unwrap_or_default()
    );
    for (label, arguments) in [
        ("empty", serde_json::json!({})),
        ("search-reddit", serde_json::json!({"search": "reddit"})),
        ("q-reddit", serde_json::json!({"q": "reddit"})),
    ] {
        let request = ExecuteRequest {
            tool_slug: "APIFY_STORE_GET".to_string(),
            arguments: arguments.clone(),
            connected_account_id: None,
        };
        match composio.execute(&request) {
            Ok(result) => eprintln!(
                "[probe] {label}: successful={} data={} error={:?}",
                result.successful,
                serde_json::to_string(&result.data)
                    .unwrap_or_default()
                    .chars()
                    .take(300)
                    .collect::<String>(),
                result.error
            ),
            Err(error) => eprintln!(
                "[probe] {label}: CLIENT error: code={} message={}",
                error.code, error.message
            ),
        }
    }
    eprintln!("[probe] DONE");
}

/// task8 live replay: the REAL "AI decides" scrape-then-save step from the
/// user's failing runs, executed services-only (no browser) through the
/// production recorder path — real keyring providers, real Composio, the
/// user's connected Apify + Google accounts.
///
/// This test SPENDS real Apify credit (a few small scraper runs) and
/// CREATES a real Google Sheet in the user's Drive (the task's own goal —
/// delete it afterwards). That is why it has its own gate SEPARATE from
/// `KERES_LIVE_SMOKE` and is `#[ignore]`d from ordinary suites:
///
/// ```text
/// set KERES_TEST_TASK8_LIVE=1 && cargo test --lib live_task8_services_replay -- --nocapture --ignored
/// ```
///
/// Assertions are the task's definition of done: no step error, an answer
/// naming the new sheet URL, and a bounded number of service executes
/// (the money rails hold). Everything is printed — calls, durations,
/// refusals, answer — so a failure reads as a diagnosis, not a code.
#[test]
#[ignore]
fn live_task8_services_replay() {
    use crate::agent::manager::AiProviderManager;
    use crate::agent::store::AgentStore;
    use crate::human::playback::PlaybackRunOptions;
    use crate::human::playback::{run_recorder_ai_step, RecorderAiContext, RECORDER_EXECUTE_TOOL};
    if std::env::var_os("KERES_TEST_TASK8_LIVE").is_none() {
        eprintln!("skipping: set KERES_TEST_TASK8_LIVE=1 to replay task8 live (SPENDS Apify credit + creates a real sheet)");
        return;
    }
    let started = std::time::Instant::now();
    let credentials: std::sync::Arc<dyn crate::network::credential_store::CredentialStore> =
        std::sync::Arc::new(crate::network::credential_store::KeyringCredentialStore);
    let ai_manager = std::sync::Arc::new(AiProviderManager::new(
        crate::agent::manager::production_adapters(),
        std::sync::Arc::clone(&credentials),
        AgentStore::new(
            std::env::var_os("APPDATA")
                .map(std::path::PathBuf::from)
                .expect("APPDATA must exist")
                .join("com.keres.browser")
                .join("agents"),
        ),
    ));
    let configured: Vec<String> = ai_manager
        .status()
        .iter()
        .filter(|s| s.configured)
        .map(|s| format!("{:?}", s.provider_id))
        .collect();
    eprintln!("[task8] configured providers: {configured:?}");
    let composio = crate::integrations::composio::ComposioManager::new(
        credentials,
        std::sync::Arc::new(crate::integrations::composio::HttpComposioClient::new(
            crate::integrations::composio::client::DEFAULT_BASE_URL,
        )),
    );
    eprintln!("[task8] composio key saved: {}", composio.has_api_key());
    let accounts = composio.list_accounts().expect("live list_accounts");
    eprintln!(
        "[task8] connected accounts ({}): {:?}",
        accounts.len(),
        accounts
            .iter()
            .map(|a| format!("{}/{:?}", a.toolkit, a.status))
            .collect::<Vec<_>>()
    );

    let options = PlaybackRunOptions {
        run_id: "live-task8".to_string(),
        cancel: std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
        progress: Some(std::sync::Arc::new(
            |event: crate::human::playback::PlaybackProgress| {
                eprintln!("[task8][{}] {}", event.event, event.message);
            },
        )),
        ..Default::default()
    };
    let ctx = RecorderAiContext {
        ai: &ai_manager,
        composio: Some(&composio),
        automation: None,
        sessions: None,
        session_id: None,
        page_id: None,
        storage: None,
        profile_id: None,
        jobs: None,
        download_since_ms: 0,
    };
    let prompt = "Use the connected Apify account to scrape 5 Reddit posts from people complaining about scheduling clients (client-scheduling pain, scheduling-nightmare type posts). Then create a NEW Google Sheet and write ALL records in ONE batch write with columns title, author, text, url. Answer with the new sheet's URL and the number of records saved.";
    let vars = std::collections::HashMap::new();
    let outcome = run_recorder_ai_step(
        &ctx,
        prompt,
        "",
        &vars,
        None,
        None,
        1,
        0.7,
        false,
        None,
        &[],
        &options,
        None,
    );
    // Diagnostic: which reddit/scraper/runner actions exist at all? (The
    // model invents slugs when discovery fails — this print shows whether
    // the catalog or the model is at fault.) Full slug list, untruncated.
    let all = composio
        .list_tools(Some("apify"), 200)
        .expect("live diagnostic list");
    for tool in all.iter().filter(|tool| {
        let slug = tool.slug.to_uppercase();
        slug.contains("REDDIT") || slug.contains("SCRAPE") || slug.contains("RUN_ACTOR")
    }) {
        eprintln!("[task8][catalog] {}", tool.slug);
    }
    eprintln!("[task8] wall time: {:.1}s", started.elapsed().as_secs_f32());
    eprintln!("[task8] error: {:?}", outcome.error);
    eprintln!("[task8] answer: {:?}", outcome.text);
    let mut executes = 0usize;
    let mut slugs: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    for record in &outcome.records {
        if record.kind == "connector" && record.detail.starts_with(RECORDER_EXECUTE_TOOL) {
            executes += 1;
            let slug = record
                .detail
                .split_whitespace()
                .nth(1)
                .unwrap_or("?")
                .to_string();
            *slugs.entry(slug).or_insert(0) += 1;
        }
    }
    eprintln!(
        "[task8] tool calls: {}, executes: {executes}, per-slug: {slugs:?}",
        outcome.records.len()
    );
    for record in &outcome.records {
        // UNTRUNCATED: the evidence (hints, receipts, refusals) lives past
        // 220 chars and truncation has hidden it before.
        eprintln!("[task8][{}] {}", record.kind, record.detail);
    }
    assert!(
        outcome.error.is_none(),
        "task8 live replay errored: {:?}",
        outcome.error
    );
    let answer = outcome.text.expect("task8 live replay gave no answer");
    assert!(
        answer.contains("docs.google.com"),
        "answer names no sheet URL: {answer}"
    );
    assert!(
        executes <= 12,
        "money rails failed: {executes} executes in one step"
    );
    eprintln!("[task8] LIVE REPLAY OK — sheet saved within {executes} executes");
}

#[test]
#[ignore]
fn live_replay_test7_ai_scrape() {
    use crate::agent::manager::AiProviderManager;
    use crate::agent::store::AgentStore;
    use crate::human::recording::HumanRecordingStore;
    if std::env::var_os("KERES_LIVE_SMOKE").is_none() {
        eprintln!("skipping: set KERES_LIVE_SMOKE=1 with any profile browser open");
        return;
    }
    let Some(appdata) = std::env::var_os("APPDATA").map(std::path::PathBuf::from) else {
        panic!("APPDATA must exist");
    };
    let base = appdata.join("com.keres.browser");
    let storage = crate::storage::StoragePaths::from_base(
        base.clone(),
        base.join("cache"),
        base.join("logs"),
        std::env::temp_dir(),
    );

    // 1. The workflow itself.
    let store = HumanRecordingStore::new(storage.human_recordings_dir.clone());
    let recording = store
        .load("hrec_1789742960971_155")
        .expect("test7 recording must exist");
    eprintln!(
        "[test7] workflow '{}' ({} steps)",
        recording.name,
        recording.steps.len()
    );
    for step in &recording.steps {
        eprintln!(
            "[test7]   seq={} kind={:?} var={:?} prompt={}",
            step.seq,
            step.kind,
            step.variable,
            step.value
                .as_deref()
                .unwrap_or("")
                .chars()
                .take(120)
                .collect::<String>()
        );
    }

    // 2. Provider + Sheets readiness (the two external causes of "not working").
    let credentials: std::sync::Arc<dyn crate::network::credential_store::CredentialStore> =
        std::sync::Arc::new(crate::network::credential_store::KeyringCredentialStore);
    let ai_manager = std::sync::Arc::new(AiProviderManager::new(
        crate::agent::manager::production_adapters(),
        std::sync::Arc::clone(&credentials),
        AgentStore::new(storage.agents_dir.clone()),
    ));
    let status = ai_manager.status();
    let configured: Vec<String> = status
        .iter()
        .filter(|s| s.configured)
        .map(|s| format!("{:?}", s.provider_id))
        .collect();
    eprintln!("[test7] configured providers: {configured:?}");
    let composio = std::sync::Arc::new(crate::integrations::composio::ComposioManager::new(
        credentials,
        std::sync::Arc::new(crate::integrations::composio::HttpComposioClient::new(
            crate::integrations::composio::client::DEFAULT_BASE_URL,
        )),
    ));
    eprintln!("[test7] composio key saved: {}", composio.has_api_key());
    match composio.list_accounts() {
        Ok(accounts) => {
            let names: Vec<String> = accounts
                .iter()
                .map(|a| format!("{}/{}", a.toolkit, a.id))
                .collect();
            eprintln!("[test7] connected accounts ({}): {names:?}", accounts.len());
        }
        Err(error) => eprintln!("[test7] connected accounts lookup failed: {error}"),
    }

    // 3. Live browser: running runtime or launch Testing Profile ourselves.
    let runtimes_dir = base.join("runtimes");
    let profiles_dir = base.join("profiles");
    let engines = Arc::new(EngineRegistry::new(runtimes_dir.clone()));
    let providers = Arc::new(ProviderRegistry::new());
    engines.register_into(&providers);
    let registry = Arc::new(RuntimeRegistry::new());
    let events = Arc::new(crate::runtime::EventBus::new());
    let health = Arc::new(HealthMonitor::new(
        Arc::clone(&registry),
        Arc::clone(&events),
        Duration::from_secs(5),
    ));
    let runtime_manager = Arc::new(RuntimeManager::new(
        Arc::clone(&registry),
        providers,
        events,
        health,
        ResourceLimits::default(),
    ));
    let sessions = Arc::new(SessionManager::new(
        Arc::clone(&runtime_manager),
        Arc::new(crate::session::events::SessionEventBus::new()),
    ));
    let automation = Arc::new(AutomationManager::new(
        Arc::clone(&sessions),
        Arc::new(crate::automation::events::AutomationEventBus::new()),
    ));
    let mut runtimes = runtime_manager.list_runtimes();
    if !runtimes
        .iter()
        .any(|r| format!("{:?}", r.state).contains("Running"))
    {
        use crate::fingerprint::{manager::EnvironmentManager, repository::EnvironmentRepository};
        use crate::network::{
            credential_store::KeyringCredentialStore, events::NetworkEventBus as NetworkEvents,
            manager::NetworkManager,
        };
        let repository = ProfileRepository::new(profiles_dir.clone());
        repository.ensure_root().expect("profiles root");
        let env_runtime = Arc::clone(&runtime_manager);
        let profiles = Arc::new(ProfileManager::new(
            repository,
            Arc::new(crate::profile::events::ProfileEventBus::new()),
            Arc::clone(&runtime_manager),
            Arc::new(ChromiumSelector),
            Arc::new(EnvironmentManager::new(
                EnvironmentRepository::new(profiles_dir.clone()),
                Box::new(move |pid| env_runtime.profile_has_active_runtime(pid)),
            )),
            Arc::new(NetworkManager::new(
                Arc::new(KeyringCredentialStore),
                Arc::new(NetworkEvents::new()),
            )),
        ));
        let target = profiles
            .list()
            .into_iter()
            .find(|p| p.name.to_ascii_lowercase().contains("testing profile"))
            .expect("a profile named 'Testing Profile'")
            .id
            .clone();
        eprintln!("[test7] launching Testing Profile ...");
        profiles.launch(&target).expect("profile launch");
        std::thread::sleep(Duration::from_secs(8));
        runtimes = runtime_manager.list_runtimes();
    }
    let runtime = runtimes
        .into_iter()
        .find(|r| format!("{:?}", r.state).contains("Running"))
        .expect("no Running runtime");
    let sess = sessions
        .create_session_with_permissions(
            &runtime.runtime_id,
            SessionOwner::Agent {
                id: "test7-replay".into(),
            },
            crate::agent::permissions::session_permissions(
                crate::config::McpAccessPreset::FullyAutomate,
            ),
        )
        .expect("session");
    let mut pages = sessions.list_pages(&sess.session_id).expect("pages");
    if pages.is_empty() {
        sessions.create_page(&sess.session_id).expect("page");
        pages = sessions.list_pages(&sess.session_id).expect("pages");
    }
    let page_id = pages[0].page_id.clone();

    // 4. Replay exactly like the app does.
    eprintln!("[test7] replaying (this takes a few minutes with a real model) ...");
    let result = super::playback::playback_recording_with_ai(
        &recording,
        &automation,
        &sessions,
        &sess.session_id,
        &page_id,
        Some(ai_manager),
        &std::collections::HashMap::new(),
        Some(composio),
        Some(storage),
        &super::playback::PlaybackRunOptions::default(),
    );
    eprintln!(
        "[test7] RESULT completed={} failed_step={:?} error={:?}",
        result.completed, result.failed_step, result.error
    );
    for (key, value) in &result.variables {
        eprintln!(
            "[test7] var {key} = {}",
            value.chars().take(500).collect::<String>()
        );
    }
    for fix in &result.ai_fixes {
        eprintln!(
            "[test7] ai_fix seq={} kind={} detail={}",
            fix.step_seq, fix.kind, fix.detail
        );
    }
    assert!(
        result.failed_step.is_none(),
        "test7 replay failed: {:?}",
        result.error
    );
}

/// Framed copy + frame-aware conditions + challenge-aware If, proved
/// against a real headless Chromium with a self-contained fixture (no
/// network, no side effects). Covers the nairaland_new6 step-20 class
/// (copy of body text inside an embedded message iframe) and the
/// challenge-blocked condition path (honest stop, never auto-false).
///
/// Run with a built test harness (Chromium/CDP by default; the Gecko family
/// via BiDi with `KERES_SMOKE_ENGINE=camoufox` or `=gecko`, headed anywhere
/// with `KERES_SMOKE_HEADED=1`). Live browser tests also need
/// `KERES_TEST_TASK_LIVE=1` — test builds use a 200 ms connect ceiling
/// otherwise and every live smoke fails fast at session creation.
/// ```text
/// set KERES_LIVE_SMOKE=1 && set KERES_TEST_TASK_LIVE=1 && cargo test -p keres --lib live_copy_condition_frame_smoke -- --nocapture
/// ```
#[test]
#[ignore]
fn live_copy_condition_frame_smoke() {
    use crate::automation::model::{AutomationOperation, ElementTarget, Locator};
    use crate::human::playback::{
        eval_condition, execute_step, playback_recording_with_ai, probe_challenge_page,
        selector_syntax_probe_script, wait_for_condition_challenge, ConditionChallenge,
    };
    use crate::human::recording::{
        ConditionOperator, ConditionSource, HumanCondition, HumanRecording, HumanStep,
        HumanStepKind,
    };
    use crate::profile::model::{CreateProfileRequest, ProfileEngine};

    if std::env::var_os("KERES_LIVE_SMOKE").is_none() {
        eprintln!("skipping: set KERES_LIVE_SMOKE=1 for the framed copy + condition proof");
        return;
    }
    // Engine under test (same convention as the record→replay contract):
    // `chromium` (CDP) by default, `camoufox` or `gecko` (BiDi) to prove the
    // same copy/condition/challenge paths on the Gecko family. Plain `gecko`
    // resolves a system Firefox when no managed build exists.
    let engine_name = std::env::var("KERES_SMOKE_ENGINE").unwrap_or_else(|_| "chromium".into());
    let profile_engine = match engine_name.as_str() {
        "gecko" => ProfileEngine::Gecko,
        "camoufox" => ProfileEngine::Camoufox,
        _ => ProfileEngine::Chromium,
    };
    // Headed on request (KERES_SMOKE_HEADED=1, same convention as the
    // record→replay contract): some hosts refuse the headless sandbox while
    // a visible browser on the same binary runs fine.
    let headed = std::env::var_os("KERES_SMOKE_HEADED").is_some();
    let appdata: std::path::PathBuf = std::env::var_os("APPDATA")
        .map(std::path::PathBuf::from)
        .expect("APPDATA must exist")
        .join("com.keres.browser");
    let temp = tempfile::tempdir().expect("temp dir");
    let engines = Arc::new(EngineRegistry::new(appdata.join("runtimes")));
    let providers = Arc::new(ProviderRegistry::new());
    engines.register_into(&providers);
    let registry = Arc::new(RuntimeRegistry::new());
    let events = Arc::new(crate::runtime::EventBus::new());
    let health = Arc::new(HealthMonitor::new(
        Arc::clone(&registry),
        Arc::clone(&events),
        Duration::from_secs(5),
    ));
    let runtime_manager = Arc::new(RuntimeManager::new(
        Arc::clone(&registry),
        providers,
        events,
        health,
        ResourceLimits::default(),
    ));
    let sessions = Arc::new(SessionManager::new(
        Arc::clone(&runtime_manager),
        Arc::new(crate::session::events::SessionEventBus::new()),
    ));
    let automation = Arc::new(AutomationManager::new(
        Arc::clone(&sessions),
        Arc::new(crate::automation::events::AutomationEventBus::new()),
    ));
    let repository = ProfileRepository::new(temp.path().join("profiles"));
    repository.ensure_root().expect("profiles root");
    let env_runtime = Arc::clone(&runtime_manager);
    use crate::fingerprint::{manager::EnvironmentManager, repository::EnvironmentRepository};
    use crate::network::{
        credential_store::KeyringCredentialStore, events::NetworkEventBus as NetworkEvents,
        manager::NetworkManager,
    };
    let environments = Arc::new(EnvironmentManager::new(
        EnvironmentRepository::new(temp.path().join("envs")),
        Box::new(move |pid| env_runtime.profile_has_active_runtime(pid)),
    ));
    let profiles = Arc::new(ProfileManager::new(
        repository,
        Arc::new(ProfileEventBus::new()),
        Arc::clone(&runtime_manager),
        Arc::new(ChromiumSelector),
        environments,
        Arc::new(NetworkManager::new(
            Arc::new(KeyringCredentialStore),
            Arc::new(NetworkEvents::new()),
        )),
    ));
    let created = profiles
        .create(&CreateProfileRequest {
            name: format!("smoke-copy-frame-{engine_name}"),
            engine: Some(profile_engine),
            headless: Some(!headed),
            ..Default::default()
        })
        .expect("create profile");
    profiles.launch(&created.id).expect("launch");
    let runtime = {
        let deadline = std::time::Instant::now() + Duration::from_secs(120);
        loop {
            if let Some(rt) = runtime_manager.find_active_runtime_for_profile(&created.id) {
                break rt;
            }
            if std::time::Instant::now() >= deadline {
                panic!("no runtime after 120 s");
            }
            std::thread::sleep(Duration::from_secs(1));
        }
    };
    let sess = sessions
        .create_session_with_permissions(
            &runtime.runtime_id,
            SessionOwner::Agent {
                id: "smoke_copy_frame".into(),
            },
            crate::agent::permissions::session_permissions(
                crate::config::McpAccessPreset::FullyAutomate,
            ),
        )
        .expect("session");
    let page = sessions
        .create_page(&sess.session_id)
        .expect("page")
        .page_id;
    let run_op = |op: AutomationOperation| {
        automation
            .execute(crate::automation::model::AutomationRequest {
                session_id: sess.session_id.clone(),
                action_id: None,
                operation: op,
            })
            .expect("automation execute")
    };
    let completed_data = |op: AutomationOperation| {
        let res = run_op(op);
        assert_eq!(
            res.status,
            crate::automation::model::ActionStatus::Completed,
            "op failed: {:?}",
            res.error
        );
        res.data.unwrap_or(serde_json::Value::Null)
    };

    // 1. Same-origin iframe inbox, written by page script (about:blank +
    // document.write keeps one origin — cross-origin would only prove the
    // honest failure path, not the copy).
    run_op(AutomationOperation::Navigate {
        page_id: page.clone(),
        url: "about:blank".to_string(),
        wait_until: None,
    });
    let seed = completed_data(AutomationOperation::Evaluate {
        page_id: page.clone(),
        script: r#"(() => {
  document.open();
  document.write('<html><head><title>Smoke inbox</title></head><body><h1>Outside</h1><iframe id="mail"></iframe></body></html>');
  document.close();
  const f = document.getElementById('mail');
  const d = f.contentDocument;
  d.open();
  d.write('<html><body><p>Please click here: https://example.com/verify?code=ABC123</p></body></html>');
  d.close();
  return 'ready:' + (d.body ? d.body.innerText.slice(0, 80) : 'no-body');
})()"#
        .to_string(),
    });
    let seed_text = seed.as_str().unwrap_or("");
    println!("[smoke-frame] seed: {seed_text}");
    assert!(
        seed_text.contains("ABC123"),
        "fixture frame is not same-origin readable: {seed_text}"
    );

    // 2. The step-20 class: GetText on body INSIDE the iframe.
    let got = completed_data(AutomationOperation::GetText {
        page_id: page.clone(),
        target: ElementTarget::Frame {
            frame: Locator::Css {
                selector: "#mail".to_string(),
            },
            locator: Locator::Css {
                selector: "body".to_string(),
            },
        },
    });
    let got_text = got.as_str().unwrap_or("");
    println!("[smoke-frame] frame body: {got_text}");
    assert!(
        got_text.contains("ABC123"),
        "frame body copy missed: {got_text}"
    );

    // Model-reply syntax gate, live: a plain selector parses, the
    // jQuery `:contains()` form from the nairaland_new6 AI repair does not.
    // (No model needed — this is the probe `ai_repair_selector` runs before
    // spending the retry, so a bad reply stops honestly instead of dying as
    // a SCRIPT_ERROR at replay.)
    let probe_ok = completed_data(AutomationOperation::Evaluate {
        page_id: page.clone(),
        script: selector_syntax_probe_script("div.a > p"),
    });
    assert_eq!(probe_ok.as_str(), Some("ok"));
    let probe_bad = completed_data(AutomationOperation::Evaluate {
        page_id: page.clone(),
        script: selector_syntax_probe_script("body:contains(\"Please\")"),
    });
    assert_eq!(probe_bad.as_str(), Some("bad"));
    println!("[smoke-frame] syntax probe ok/bad as expected");

    // Raw probe of the exact read the framed condition performs.
    let raw_p = run_op(AutomationOperation::GetText {
        page_id: page.clone(),
        target: ElementTarget::Frame {
            frame: Locator::Css {
                selector: "#mail".to_string(),
            },
            locator: Locator::Css {
                selector: "p".to_string(),
            },
        },
    });
    println!(
        "[smoke-frame] frame p: status={:?} data={:?} error={:?}",
        raw_p.status, raw_p.data, raw_p.error
    );

    // 3. execute_step clipboard_copy end-to-end (the unmasked path): the
    // code writes the OS clipboard AND the named variable.
    let mut vars = std::collections::HashMap::new();
    let mut meta = std::collections::BTreeMap::new();
    meta.insert("copySource".to_string(), "element".to_string());
    let copy_step = HumanStep {
        dynamic: None,
        alert: None,
        seq: 20,
        kind: HumanStepKind::ClipboardCopy,
        label: None,
        selector: Some("body".to_string()),
        locator: None,
        tag: Some("body".to_string()),
        role: None,
        name: None,
        text: None,
        value: None,
        url: None,
        variable: Some("verification_link".to_string()),
        attribute: None,
        key: None,
        condition: None,
        resilience: None,
        page_url: None,
        frame_selector: Some("#mail".to_string()),
        meta,
        transform: None,
        script: None,
        run_recording: None,
    };
    execute_step(
        &automation,
        &sessions,
        &sess.session_id,
        &page,
        &copy_step,
        &mut vars,
        None,
        None,
        &mut Vec::new(),
    )
    .expect("copy step");
    let saved = vars.get("verification_link").cloned().unwrap_or_default();
    println!(
        "[smoke-frame] verification_link: {}",
        saved.chars().take(120).collect::<String>()
    );
    assert!(
        saved.contains("ABC123"),
        "copy step saved the wrong text: {saved}"
    );

    // 3b. Frame-text excerpt (the AI-repair input for iframe steps): the same
    // iframe read the way scoped repair reads it must surface the mail text.
    // A blind model guesses; this text is what lets it propose a real inner
    // selector on Camoufox/Firefox. Must run before section 6 rewrites the
    // document.
    let excerpt = super::playback::frame_text_excerpt(
        &automation,
        &sess.session_id,
        &page,
        "#mail",
        1500,
        None,
    );
    println!(
        "[smoke-frame] frame excerpt len={} has_code={}",
        excerpt.len(),
        excerpt.contains("ABC123")
    );
    assert!(
        excerpt.contains("ABC123"),
        "frame text excerpt missed the mail body: {excerpt:?}"
    );

    // 4. Frame-aware condition reads inside the iframe. The same selector
    // without the frame ALSO matches through the engine's child-frame
    // fallback (documented replay semantics); the recorded frame keeps the
    // read precise instead of relying on that fallback. A selector that
    // exists nowhere misses under both forms (genuine negative control).
    let cond = HumanCondition {
        source: ConditionSource::Element,
        selector: Some("p".to_string()),
        locator: None,
        frame_selector: Some("#mail".to_string()),
        attribute: Some("text".to_string()),
        operator: ConditionOperator::Contains,
        expected: "ABC123".to_string(),
        timeout_ms: 1000,
        else_action: None,
        then_do: None,
    };
    assert!(
        eval_condition(
            &automation,
            &sessions,
            &sess.session_id,
            &page,
            &cond,
            &vars,
            None
        )
        .expect("eval"),
        "framed condition should match"
    );
    let no_frame = HumanCondition {
        frame_selector: None,
        ..cond.clone()
    };
    assert!(
        eval_condition(
            &automation,
            &sessions,
            &sess.session_id,
            &page,
            &no_frame,
            &vars,
            None
        )
        .expect("eval"),
        "frameless condition matches through the child-frame fallback"
    );
    let missing = HumanCondition {
        selector: Some("p.nope-missing".to_string()),
        ..cond.clone()
    };
    assert!(
        !eval_condition(
            &automation,
            &sessions,
            &sess.session_id,
            &page,
            &missing,
            &vars,
            None
        )
        .expect("eval"),
        "a selector that exists nowhere must miss, framed or not"
    );

    // 5. Challenge probe: clean page reads clean (no false positives that
    // would stall runs waiting for a human with nothing to solve).
    assert!(
        probe_challenge_page(&automation, &sess.session_id, &page).is_none(),
        "clean fixture page must not read as a challenge"
    );

    // 6. Seed challenge markup (title + body + challenge frame src — the
    // probe reads attributes, nothing must actually load) and prove the
    // honest stop instead of an auto-false.
    completed_data(AutomationOperation::Evaluate {
        page_id: page.clone(),
        script: r#"(() => {
  document.open();
  document.write('<html><head><title>Just a moment...</title></head><body><p>Verifying you are human. Cloudflare security check.</p><iframe src="https://challenges.cloudflare.com/turnstile/v0/x"></iframe></body></html>');
  document.close();
  return document.title;
})()"#
        .to_string(),
    });
    let kind = probe_challenge_page(&automation, &sess.session_id, &page)
        .expect("seeded challenge must probe");
    println!("[smoke-frame] probe: {kind:?}");
    let no_wait = crate::human::playback::PlaybackRunOptions {
        human_wait_secs: 0,
        ..Default::default()
    };
    match wait_for_condition_challenge(
        &automation,
        &sessions,
        &sess.session_id,
        &page,
        &cond,
        19,
        21,
        &no_wait,
    ) {
        ConditionChallenge::Stop(msg) => {
            println!("[smoke-frame] honest stop: {msg}");
            assert!(msg.contains("can't be checked"), "wrong stop text: {msg}");
        }
        _ => panic!("a challenge-blocked check must stop, never auto-false"),
    }

    // 7. Full If integration on the challenge page with a 1s budget: the
    // run stops at the If naming it, instead of running otherwise-actions.
    let if_step = HumanStep {
        dynamic: None,
        alert: None,
        seq: 1,
        kind: HumanStepKind::If,
        label: None,
        selector: None,
        locator: None,
        tag: None,
        role: None,
        name: None,
        text: None,
        value: None,
        url: None,
        variable: None,
        attribute: None,
        key: None,
        condition: Some(HumanCondition {
            expected: "Nairaland".to_string(),
            timeout_ms: 1000,
            ..cond.clone()
        }),
        resilience: None,
        page_url: None,
        frame_selector: None,
        meta: Default::default(),
        transform: None,
        script: None,
        run_recording: None,
    };
    let recording = HumanRecording {
        schema_version: 2,
        recording_id: "hrec_smoke_frame".to_string(),
        name: "smoke-frame".to_string(),
        profile_id: created.id.clone(),
        engine: None,
        status: "ready".to_string(),
        created_at_ms: 0,
        updated_at_ms: 0,
        duration_ms: 0,
        steps: vec![if_step],
        ai_fix_budget: None,
        warnings: Vec::new(),
    };
    let short_wait = crate::human::playback::PlaybackRunOptions {
        run_id: "smoke-frame".to_string(),
        human_wait_secs: 1,
        ..Default::default()
    };
    let outcome = playback_recording_with_ai(
        &recording,
        &automation,
        &sessions,
        &sess.session_id,
        &page,
        None,
        &std::collections::HashMap::new(),
        None,
        None,
        &short_wait,
    );
    println!(
        "[smoke-frame] if RESULT failed_step={:?} error={:?}",
        outcome.failed_step, outcome.error
    );
    assert_eq!(outcome.failed_step, Some(1));
    assert!(
        outcome
            .error
            .unwrap_or_default()
            .contains("can't be checked"),
        "If must stop honestly on a challenge-blocked check"
    );

    // 8. Polling If bounds: restore the clean inbox fixture (section 6
    // replaced it with challenge markup), then an unsatisfiable check with
    // a 1.5s budget must resolve promptly (completed, no failure) — never
    // the minute-scale silence users read as "not responding".
    completed_data(AutomationOperation::Evaluate {
        page_id: page.clone(),
        script: r#"(() => {
  document.open();
  document.write('<html><head><title>Smoke inbox</title></head><body><h1>Outside</h1><iframe id="mail"></iframe></body></html>');
  document.close();
  const f = document.getElementById('mail');
  const d = f.contentDocument;
  d.open();
  d.write('<html><body><p>Please click here: https://example.com/verify?code=ABC123</p></body></html>');
  d.close();
  return 'ready:' + (d.body ? d.body.innerText.slice(0, 80) : 'no-body');
})()"#
        .to_string(),
    });
    let poll_step = HumanStep {
        dynamic: None,
        alert: None,
        seq: 1,
        kind: HumanStepKind::If,
        label: None,
        selector: None,
        locator: None,
        tag: None,
        role: None,
        name: None,
        text: None,
        value: None,
        url: None,
        variable: None,
        attribute: None,
        key: None,
        condition: Some(HumanCondition {
            selector: Some("p.nope-missing".to_string()),
            expected: "anything".to_string(),
            timeout_ms: 1500,
            else_action: Some("continue".to_string()),
            ..cond.clone()
        }),
        resilience: None,
        page_url: None,
        frame_selector: None,
        meta: Default::default(),
        transform: None,
        script: None,
        run_recording: None,
    };
    let poll_recording = HumanRecording {
        steps: vec![poll_step],
        ..recording.clone()
    };
    let poll_started = std::time::Instant::now();
    let poll_outcome = playback_recording_with_ai(
        &poll_recording,
        &automation,
        &sessions,
        &sess.session_id,
        &page,
        None,
        &std::collections::HashMap::new(),
        None,
        None,
        &short_wait,
    );
    let poll_secs = poll_started.elapsed().as_secs();
    println!(
        "[smoke-frame] poll RESULT failed_step={:?} completed={} secs={poll_secs}",
        poll_outcome.failed_step, poll_outcome.completed
    );
    assert_eq!(poll_outcome.failed_step, None);
    assert!(
        poll_secs < 30,
        "unmet condition must not hook the run ({poll_secs}s)"
    );

    // 9. Stop bites mid-If: a preset cancel ends the same unsatisfiable
    // check as cancelled immediately — the Stop button is never dead.
    let stop_opts = crate::human::playback::PlaybackRunOptions {
        run_id: "smoke-frame-stop".to_string(),
        cancel: std::sync::Arc::new(std::sync::atomic::AtomicBool::new(true)),
        human_wait_secs: 1,
        ..Default::default()
    };
    let stop_started = std::time::Instant::now();
    let stop_outcome = playback_recording_with_ai(
        &poll_recording,
        &automation,
        &sessions,
        &sess.session_id,
        &page,
        None,
        &std::collections::HashMap::new(),
        None,
        None,
        &stop_opts,
    );
    let stop_secs = stop_started.elapsed().as_secs();
    println!(
        "[smoke-frame] stop RESULT failed_step={:?} error={:?} secs={stop_secs}",
        stop_outcome.failed_step, stop_outcome.error
    );
    assert_eq!(stop_outcome.failed_step, None);
    assert_eq!(
        stop_outcome.error.as_deref(),
        Some(crate::human::playback::REPLAY_STOPPED_MSG)
    );
    assert!(
        stop_secs < 30,
        "preset cancel must stop the If at once ({stop_secs}s)"
    );

    // 10. Wrong-tab auto-adopt (the dropped-Switch-tabs recovery): run the
    // framed copy while parked on a fresh blank tab. The frame misses here
    // and exactly one other tab holds it, so the run must move over and
    // copy — completed with the link, never a blind guess on the blank tab.
    let blank = sessions
        .create_page(&sess.session_id)
        .expect("blank tab")
        .page_id;
    let adopt_recording = HumanRecording {
        steps: vec![copy_step.clone()],
        ..recording.clone()
    };
    let adopt_started = std::time::Instant::now();
    let adopt_outcome = playback_recording_with_ai(
        &adopt_recording,
        &automation,
        &sessions,
        &sess.session_id,
        &blank,
        None,
        &std::collections::HashMap::new(),
        None,
        None,
        &crate::human::playback::PlaybackRunOptions::default(),
    );
    let adopt_secs = adopt_started.elapsed().as_secs();
    let adopt_link = adopt_outcome
        .variables
        .get("verification_link")
        .cloned()
        .unwrap_or_default();
    println!(
        "[smoke-frame] adopt RESULT failed_step={:?} completed={} link_len={} secs={adopt_secs}",
        adopt_outcome.failed_step,
        adopt_outcome.completed,
        adopt_link.len()
    );
    assert_eq!(adopt_outcome.failed_step, None);
    assert!(
        adopt_link.contains("ABC123"),
        "adopted copy must save the link, got: {adopt_link:?}"
    );
    // Generous: the run acting on a milliseconds-old blank tab can absorb
    // engine command races (a swallowed CDP response burns its 60s command
    // timeout); the strict assertions above carry the proof, this only
    // guards against a true logic hook.
    assert!(adopt_secs < 240, "adopt must stay bounded ({adopt_secs}s)");
    println!("[smoke-frame] ALL GREEN");
}

/// True when a url carries a Nairaland topic id (6+ digit run): `/8750177/…`.
/// Pure, unit-tested below via the live assertion path.
fn href_contains_topic_id(href: &str) -> bool {
    let mut run = 0u32;
    for ch in href.chars() {
        if ch.is_ascii_digit() {
            run += 1;
            if run >= 6 {
                return true;
            }
        } else {
            run = 0;
        }
    }
    false
}

/// End-to-end connected-browser inspection proof. Runs the production
/// `execute_step` path against the real "Testing Profile":
///   1. `browser_visit` Nairaland (no http_get / no Cloudflare shell),
///   2. `page_source` auto-fill with NO earlier Extract step,
///   3. Google AI Mode: page visit + `browser_inspect` + `browser_network_body`.
///
/// Gate:
/// `set KERES_LIVE_SMOKE=1 && cargo test --lib live_browser_inspection_nairaland_google -- --ignored --nocapture`
#[test]
#[ignore]
fn live_browser_inspection_nairaland_google() {
    use crate::human::recording::{HumanStep, HumanStepKind};
    use crate::human::script::ScriptSpec;

    if std::env::var_os("KERES_LIVE_SMOKE").is_none() {
        eprintln!("skipping: set KERES_LIVE_SMOKE=1 with Testing Profile available");
        return;
    }
    let Some(appdata) = std::env::var_os("APPDATA").map(std::path::PathBuf::from) else {
        panic!("APPDATA must exist");
    };
    let base = appdata.join("com.keres.browser");
    let runtimes_dir = base.join("runtimes");
    let profiles_dir = base.join("profiles");

    let engines = Arc::new(EngineRegistry::new(runtimes_dir.clone()));
    let providers = Arc::new(ProviderRegistry::new());
    engines.register_into(&providers);
    let registry = Arc::new(RuntimeRegistry::new());
    let events = Arc::new(crate::runtime::EventBus::new());
    let health = Arc::new(HealthMonitor::new(
        Arc::clone(&registry),
        Arc::clone(&events),
        Duration::from_secs(5),
    ));
    let runtime_manager = Arc::new(RuntimeManager::new(
        Arc::clone(&registry),
        providers,
        events,
        health,
        ResourceLimits::default(),
    ));
    let sessions = Arc::new(SessionManager::new(
        Arc::clone(&runtime_manager),
        Arc::new(crate::session::events::SessionEventBus::new()),
    ));
    let automation = Arc::new(AutomationManager::new(
        Arc::clone(&sessions),
        Arc::new(crate::automation::events::AutomationEventBus::new()),
    ));

    let mut runtimes = runtime_manager.list_runtimes();
    if !runtimes
        .iter()
        .any(|r| format!("{:?}", r.state).contains("Running"))
    {
        use crate::fingerprint::{manager::EnvironmentManager, repository::EnvironmentRepository};
        use crate::network::{
            credential_store::KeyringCredentialStore, events::NetworkEventBus as NetworkEvents,
            manager::NetworkManager,
        };
        let repository = ProfileRepository::new(profiles_dir.clone());
        repository.ensure_root().expect("profiles root");
        let env_runtime = Arc::clone(&runtime_manager);
        let profiles = Arc::new(ProfileManager::new(
            repository,
            Arc::new(ProfileEventBus::new()),
            Arc::clone(&runtime_manager),
            Arc::new(ChromiumSelector),
            Arc::new(EnvironmentManager::new(
                EnvironmentRepository::new(profiles_dir.clone()),
                Box::new(move |pid| env_runtime.profile_has_active_runtime(pid)),
            )),
            Arc::new(NetworkManager::new(
                Arc::new(KeyringCredentialStore),
                Arc::new(NetworkEvents::new()),
            )),
        ));
        let target = profiles
            .list()
            .into_iter()
            .find(|p| p.name.to_ascii_lowercase().contains("testing profile"))
            .expect("a profile named 'Testing Profile'")
            .id
            .clone();
        eprintln!("[browser-inspect] launching Testing Profile ...");
        profiles.launch(&target).expect("profile launch");
        std::thread::sleep(Duration::from_secs(10));
        runtimes = runtime_manager.list_runtimes();
    }
    let runtime = runtimes
        .into_iter()
        .find(|r| format!("{:?}", r.state).contains("Running"))
        .expect("no Running runtime even after launching Testing Profile");
    eprintln!("[browser-inspect] runtime {} running", runtime.runtime_id);

    let sess = {
        let mut attempt = 0;
        loop {
            attempt += 1;
            match sessions.create_session(&runtime.runtime_id, SessionOwner::User { id: None }) {
                Ok(s) => break s,
                Err(e) if attempt < 4 => {
                    eprintln!(
                        "[browser-inspect] session attempt {attempt} failed ({e:?}); retrying..."
                    );
                    std::thread::sleep(Duration::from_secs(8));
                }
                Err(e) => panic!("session: {e:?}"),
            }
        }
    };
    let mut pages = sessions.list_pages(&sess.session_id).expect("pages");
    if pages.is_empty() {
        sessions.create_page(&sess.session_id).expect("page");
        pages = sessions.list_pages(&sess.session_id).expect("pages");
    }
    let page_id = pages[0].page_id.clone();

    let make_step = |seq: u32, source: &str, variable: &str| HumanStep {
        dynamic: None,
        alert: None,
        seq,
        kind: HumanStepKind::Script,
        label: None,
        selector: None,
        locator: None,
        tag: None,
        role: None,
        name: None,
        text: None,
        value: None,
        url: None,
        variable: Some(variable.to_string()),
        attribute: None,
        key: None,
        condition: None,
        resilience: None,
        page_url: None,
        frame_selector: None,
        meta: Default::default(),
        transform: None,
        script: Some(ScriptSpec {
            source: source.to_string(),
            version: crate::human::script::SCRIPT_PRIMITIVES_VERSION,
            batch: None,
            verified_output_hash: None,
        }),
        run_recording: None,
    };

    let run_script_step = |seq: u32, source: &str, variable: &str| {
        let step = make_step(seq, source, variable);
        let mut vars = std::collections::HashMap::new();
        let mut stack = Vec::new();
        let outcome = crate::human::playback::execute_step(
            &automation,
            &sessions,
            &sess.session_id,
            &page_id,
            &step,
            &mut vars,
            None,
            None,
            &mut stack,
        );
        assert!(outcome.is_ok(), "script step {seq} failed: {outcome:?}");
        vars.get(variable).cloned().unwrap_or_default()
    };

    // 1. The reported friction: "visit nairaland.com" as a script must hit
    //    the real browser (Cloudflare clearance), not http_get.
    eprintln!("[browser-inspect] Nairaland visit (browser_visit) ...");
    let nairaland = run_script_step(
        1,
        r#"
        let page = browser_visit("https://www.nairaland.com/");
        let html = page.html;
        let rows = [];
        for link in content_links(html) {
            let name = text_trim(link.text);
            let href = extract_attribute(link, "href");
            let url = join_url(page.url, href);
            // A forum topic is a detail-shaped URL (/:id/:slug), not a board,
            // menu, login or pagination link. This is structural, not a
            // Nairaland class name.
            let shape = url_shape(url);
            if name.len() > 2 && (shape.starts_with("/:id/") || shape == "/:id") {
                rows.push(#{"title": name, "url": url});
            }
        }
        #{"rows": rows, "title": page.title, "url": page.url, "html_len": html.len(), "challenge": text_contains(html, "Just a moment") || text_contains(html, "Performing security verification")}
        "#,
        "nairaland",
    );
    eprintln!(
        "[browser-inspect] nairaland output: {}",
        nairaland.chars().take(500).collect::<String>()
    );
    let parsed: serde_json::Value = serde_json::from_str(&nairaland).expect("nairaland JSON");
    assert_eq!(
        parsed["challenge"], false,
        "Nairaland returned a challenge: {parsed}"
    );
    assert!(
        parsed["html_len"].as_u64().unwrap_or(0) > 10_000,
        "Nairaland HTML too small: {parsed}"
    );
    let rows = parsed["rows"].as_array().expect("rows");
    assert!(rows.len() >= 5, "Nairaland rows missing: {parsed}");
    assert!(
        rows.iter().any(|row| row["url"]
            .as_str()
            .is_some_and(|url| url.contains("nairaland.com"))),
        "Nairaland rows are not absolute: {parsed}"
    );

    // 2. No Extract step: page_source is filled from the connected browser.
    eprintln!("[browser-inspect] Nairaland auto page_source ...");
    let auto = run_script_step(
        2,
        r#"
        let rows = [];
        for link in content_links(page_source) {
            let name = text_trim(link.text);
            let href = extract_attribute(link, "href");
            if name.len() > 2 && (url_shape(href).starts_with("/:id/") || url_shape(href) == "/:id") {
                rows.push(#{"title": name, "url": href});
            }
        }
        #{"rows": rows, "html_len": page_source.len()}
        "#,
        "nairaland_auto",
    );
    eprintln!(
        "[browser-inspect] auto output: {}",
        auto.chars().take(300).collect::<String>()
    );
    let parsed: serde_json::Value = serde_json::from_str(&auto).expect("auto JSON");
    assert!(
        parsed["html_len"].as_u64().unwrap_or(0) > 10_000,
        "auto page_source too small: {parsed}"
    );
    assert!(
        !parsed["rows"].as_array().expect("rows").is_empty(),
        "auto page_source found nothing: {parsed}"
    );

    // 3. The new contract: plain HTTP first, then browser transport sniff,
    //    then the approved browser-fetch fallback. No secret values are in the
    //    recipe; the browser is not clicked or typed into.
    eprintln!("[browser-inspect] Nairaland HTTP-first + sniff fallback ...");
    let http_first = run_script_step(
        4,
        r#"
        let url = "https://www.nairaland.com/";
        let first = http_get(url);
        let first_status = first.status;
        let first_len = first.body.len();
        let html = first.body;
        let stage = "http";
        if (first_status >= 400 || is_challenge_page(html) || !looks_like_html(html)) {
            browser_refresh_sniff(url);
            let sniffed = http_get_sniffed(url);
            html = sniffed.body;
            stage = "sniffed-http";
            if (sniffed.status >= 400 || is_challenge_page(html) || !looks_like_html(html)) {
                let fallback = browser_fetch(url);
                html = fallback.body;
                stage = "browser-fetch";
            }
        }
        let rows = [];
        for link in content_links(html) {
            let name = text_trim(link.text);
            let href = extract_attribute(link, "href");
            let absolute = join_url(url, href);
            let shape = url_shape(absolute);
            if name.len() > 2 && (shape.starts_with("/:id/") || shape == "/:id") {
                rows.push(#{"title": name, "url": absolute});
            }
        }
        #{"stage": stage, "firstStatus": first_status, "firstLen": first_len, "htmlLen": html.len(), "challenge": is_challenge_page(html), "rows": rows, "html": html}
        "#,
        "nairaland_http_first",
    );
    eprintln!(
        "[browser-inspect] HTTP-first output: {}",
        http_first.chars().take(500).collect::<String>()
    );
    let parsed: serde_json::Value = serde_json::from_str(&http_first).expect("HTTP-first JSON");
    if let Ok(path) = std::env::var("KERES_LIVE_DUMP") {
        std::fs::write(&path, parsed["html"].as_str().unwrap_or_default())
            .expect("write live HTML dump");
        eprintln!("[browser-inspect] wrote HTML dump to {path}");
    }
    let stage = parsed["stage"].as_str().unwrap_or_default();
    eprintln!("[browser-inspect] Nairaland transport stage: {stage}");
    assert_eq!(
        stage, "sniffed-http",
        "browser transport sniffing was not the stage that delivered Nairaland: {parsed:?}"
    );
    assert_eq!(
        parsed["challenge"], false,
        "HTTP-first chain still returned a challenge: {parsed}"
    );
    assert!(
        parsed["htmlLen"].as_u64().unwrap_or(0) > 10_000,
        "HTTP-first HTML too small: {parsed}"
    );
    assert!(
        parsed["rows"].as_array().map(Vec::len).unwrap_or(0) >= 5,
        "HTTP-first chain found no topics: {parsed}"
    );
    assert!(
        parsed["rows"].as_array().map(Vec::len).unwrap_or(0) >= 20,
        "Nairaland sniffed page did not yield all visible topics: {parsed:?}"
    );

    // 4. Local deterministic listing path: the same request with no AI
    //    provider must emit every topic, not the first row.
    eprintln!("[browser-inspect] Nairaland local all-topics recipe ...");
    let (local_source, _) = crate::human::script::local_http_page_recipe(
        "visit nairaland.com and scrape each topics title and url",
        &std::collections::BTreeMap::new(),
    )
    .expect("local all-topics recipe");
    let local = run_script_step(5, &local_source, "local_topics");
    eprintln!(
        "[browser-inspect] local topics output: {}",
        local.chars().take(400).collect::<String>()
    );
    let parsed: serde_json::Value = serde_json::from_str(&local).expect("local topics JSON");
    let rows = parsed.as_array().expect("local topics rows");
    assert!(
        rows.len() >= 20,
        "local recipe returned only {} topic row(s): {parsed:?}",
        rows.len()
    );
    assert!(
        rows.iter().all(|row| {
            let title = row["title"].as_str().unwrap_or_default();
            !title.contains("General entertainment discussion")
                && !title.contains("General science and technology discussion")
        }),
        "local recipe emitted category descriptions: {parsed:?}"
    );

    // 5. Google AI Mode: connected page + network inspection + body capture.
    eprintln!("[browser-inspect] Google AI Mode ...");
    let google = run_script_step(
        5,
        r#"
        let page = browser_visit("https://www.google.com/search?udm=50&q=what+is+automation&hl=en");
        let info = browser_inspect();
        #{"url": page.url, "title": page.title, "html_len": page.html.len(), "network": info.network.len(), "cookies": info.cookies.len(), "has_ai_answer": text_contains(page.html, "Automation is the application") || text_contains(page.html, "Core Types of Automation"), "has_ai_mode": text_contains(page.html, "AI Mode")}
        "#,
        "google_ai",
    );
    eprintln!("[browser-inspect] google output: {google}");
    let parsed: serde_json::Value = serde_json::from_str(&google).expect("google JSON");
    assert!(
        parsed["html_len"].as_u64().unwrap_or(0) > 10_000,
        "Google HTML too small: {parsed}"
    );
    assert!(
        parsed["network"].as_u64().unwrap_or(0) > 0,
        "Google network list empty: {parsed}"
    );
    assert_eq!(
        parsed["has_ai_answer"], true,
        "Google AI Mode did not render an AI answer: {parsed}"
    );
    assert_eq!(
        parsed["has_ai_mode"], true,
        "Google AI Mode marker missing: {parsed}"
    );

    // 6. Google AI Mode transport sniffing: capture the real browser request
    //    context, then replay it through raw HTTP. This is the same path the
    //    Nairaland challenge needs; both engines must agree.
    eprintln!("[browser-inspect] Google AI Mode transport sniff ...");
    let google_sniff = run_script_step(
        6,
        r#"
        let url = "https://www.google.com/search?udm=50&q=what+is+automation&hl=en";
        let sniff = browser_sniff(url);
        let response = http_get_sniffed(url);
        let body = response.body;
        #{"stage": "sniffed-http", "status": response.status, "bytes": body.len(), "challenge": is_challenge_page(body), "cookieCount": sniff.cookieCount, "headerCount": sniff.headerCount, "sniffUrl": sniff.url}
        "#,
        "google_sniff",
    );
    eprintln!("[browser-inspect] google sniff output: {google_sniff}");
    let parsed: serde_json::Value = serde_json::from_str(&google_sniff).expect("google sniff JSON");
    assert_eq!(parsed["status"], 200, "Google sniffer status: {parsed}");
    assert!(
        parsed["bytes"].as_u64().unwrap_or(0) > 1_000,
        "Google sniffer body too small: {parsed}"
    );
    assert!(
        parsed["cookieCount"].as_u64().unwrap_or(0) > 0,
        "Google sniffer captured no cookies: {parsed}"
    );

    // 7. The async endpoint itself, not just the document. This mirrors the
    //    user's DevTools cURL for Google AI Mode: discover the live URL,
    //    capture that exact XHR's request context, and replay it over HTTP.
    eprintln!("[browser-inspect] Google async endpoint transport sniff ...");
    let google_async = run_script_step(
        7,
        r#"
        let requests = browser_network("/async/folwr");
        let async_url = "";
        for request in requests { if request.url.len() > 0 { async_url = request.url; } }
        if async_url.len() == 0 { fail("Google AI Mode folwr request was not observed"); }
        let sniff = browser_sniff(async_url);
        let response = http_get_sniffed(async_url);
        let body = response.body;
        #{"stage": "sniffed-http", "url": async_url, "status": response.status, "bytes": body.len(), "challenge": is_challenge_page(body), "cookieCount": sniff.cookieCount, "headerCount": sniff.headerCount, "has_automation": text_contains(body, "automation") || text_contains(body, "Automation")}
        "#,
        "google_async_sniff",
    );
    eprintln!("[browser-inspect] google async sniff output: {google_async}");
    let parsed: serde_json::Value =
        serde_json::from_str(&google_async).expect("google async sniff JSON");
    assert_eq!(
        parsed["status"], 200,
        "Google async sniffer status: {parsed}"
    );
    assert!(
        parsed["bytes"].as_u64().unwrap_or(0) > 1_000,
        "Google async sniffer body too small: {parsed}"
    );
    assert!(
        parsed["cookieCount"].as_u64().unwrap_or(0) > 0,
        "Google async sniffer captured no cookies: {parsed}"
    );
    assert_eq!(
        parsed["has_automation"], true,
        "Google async body did not contain the query content: {parsed}"
    );

    let _ = sessions.close_session(&sess.session_id);
    println!("[browser-inspect] ALL GREEN: Nairaland browser check, HTTP-first sniff fallback, Google AI Mode answer, page sniff, and async XHR sniff");
}
