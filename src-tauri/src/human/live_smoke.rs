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
