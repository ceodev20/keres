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

    // Load the most recent recording from the real human_recordings dir.
    let store = crate::human::recording::HumanRecordingStore::new(recordings_dir);
    let list = store.list().expect("list recordings");
    println!("[replay] found {} recordings", list.len());
    let Some(recording) = list.first() else {
        panic!("no saved recordings to replay");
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
    );
    println!(
        "[replay] RESULT completed={} failed_step={:?} error={:?}",
        result.completed, result.failed_step, result.error
    );
    println!("[replay] variables: {:?}", result.variables);

    // Diagnostics: dump the current state of every page so we can see what the
    // page looked like when the failing step's element could not be found.
    if let Some(fail) = result.failed_step {
        let step = recording.steps.iter().find(|s| s.seq == fail);
        if let Some(sel) = step.and_then(|s| s.selector.as_deref()) {
            println!("[replay] failing step {} selector: {}", fail, sel);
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

    let sess = sessions
        .create_session_with_permissions(
            &runtime.runtime_id,
            SessionOwner::Agent {
                id: "smoke_contract".into(),
            },
            crate::agent::permissions::session_permissions(
                crate::config::McpAccessPreset::FullyAutomate,
            ),
        )
        .expect("session");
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
        meta: Default::default(),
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
            meta: Default::default(),
        };
        let restart = HumanStep {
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
            meta: Default::default(),
        };
        recording.steps.push(HumanStep {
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
                attribute: None,
                operator: ConditionOperator::NotEquals,
                expected: "1".to_string(),
                timeout_ms: 1500,
                else_action: Some("continue".to_string()),
                then_do: Some(serde_json::to_string(&vec![set_flag, restart]).unwrap()),
            }),
            resilience: None,
            page_url: None,
            meta: Default::default(),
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
        meta: Default::default(),
    };
    let mut vars = std::collections::HashMap::new();
    let step_res = super::playback::execute_step(
        &automation,
        &sessions,
        &sess.session_id,
        &page,
        &extract_step,
        &mut vars,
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
        meta: [("scope".to_string(), "page".to_string())]
            .into_iter()
            .collect(),
    };
    let mut vars2 = std::collections::HashMap::new();
    let whole_res = super::playback::execute_step(
        &automation,
        &sessions,
        &sess.session_id,
        &page,
        &whole_step,
        &mut vars2,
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
