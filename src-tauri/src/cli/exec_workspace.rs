//! CLI workspace commands: profiles, sessions, runtimes, engines,
//! environments, networks (Stage 28).
//!
//! Each arm mirrors its IPC twin (same manager call, same enterprise guard,
//! same licensing gate) and only adds CLI presentation.

use crate::enterprise::{Permission, ResourceKind};
use crate::errors::KeresError;
use crate::profile::model::{
    CreateProfileRequest, NetworkMode, ProfileEngine, ProfileEnvironment, ProfileNetwork,
    ProxyAuth, ProxyConfig, ProxyProtocol, UpdateProfileRequest,
};
use crate::runtime::model::Engine;
use crate::session::model::SessionOwner;

use super::exec::Ctx;
use super::output::{print_json, print_success, print_table, CliError, OutputFormat};
use super::parser::{EngineCmd, EnvCmd, NetworkCmd, ProfileCmd, RuntimeCmd, SessionCmd};
use super::resolve::resolve_id;

fn val(value: &impl serde::Serialize) -> serde_json::Value {
    serde_json::to_value(value).unwrap_or(serde_json::Value::Null)
}

fn str_field(value: &serde_json::Value, keys: &[&str]) -> String {
    for key in keys {
        if let Some(found) = value.get(key).and_then(|v| v.as_str()) {
            return found.to_string();
        }
    }
    String::new()
}

// --- profiles ---------------------------------------------------------------

fn profile_pairs(ctx: &Ctx) -> Vec<(String, String)> {
    ctx.core
        .profiles
        .list()
        .into_iter()
        .map(|d| (d.id, d.name))
        .collect()
}

fn resolve_profile(ctx: &Ctx, query: &str) -> Result<String, CliError> {
    resolve_id(query, &profile_pairs(ctx), "profile")
}

fn parse_profile_engine(raw: Option<&str>) -> Result<Option<ProfileEngine>, CliError> {
    match raw.map(str::to_lowercase).as_deref() {
        None => Ok(None),
        Some("automatic" | "auto") => Ok(Some(ProfileEngine::Automatic)),
        Some("chromium") => Ok(Some(ProfileEngine::Chromium)),
        Some("gecko" | "firefox") => Ok(Some(ProfileEngine::Gecko)),
        Some("camoufox") => Ok(Some(ProfileEngine::Camoufox)),
        Some(other) => Err(CliError::usage(format!(
            "unknown engine `{other}` (choose automatic|chromium|gecko|camoufox)"
        ))),
    }
}

fn parse_profile_env(raw: Option<&str>) -> Result<Option<ProfileEnvironment>, CliError> {
    match raw.map(str::to_lowercase).as_deref() {
        None => Ok(None),
        Some("standard") => Ok(Some(ProfileEnvironment::Standard)),
        Some("private") => Ok(Some(ProfileEnvironment::Private)),
        Some("automation") => Ok(Some(ProfileEnvironment::Automation)),
        Some("developer") => Ok(Some(ProfileEnvironment::Developer)),
        Some("custom") => Ok(Some(ProfileEnvironment::Custom)),
        Some(other) => Err(CliError::usage(format!(
            "unknown environment `{other}` (choose standard|private|automation|developer)"
        ))),
    }
}

fn parse_proxy_proto(raw: Option<&str>) -> Result<ProxyProtocol, CliError> {
    match raw.map(str::to_lowercase).as_deref() {
        None | Some("socks5") => Ok(ProxyProtocol::Socks5),
        Some("http") => Ok(ProxyProtocol::Http),
        Some("https") => Ok(ProxyProtocol::Https),
        Some(other) => Err(CliError::usage(format!(
            "unknown proxy protocol `{other}` (choose socks5|http|https)"
        ))),
    }
}

pub fn profile(ctx: &Ctx, action: &ProfileCmd) -> Result<(), CliError> {
    let format = ctx.format();
    match action {
        ProfileCmd::List => {
            let profiles = ctx.core.profiles.list();
            match format {
                OutputFormat::Json => print_json(&val(&profiles)),
                OutputFormat::Table => print_table(
                    &["NAME", "ENGINE", "ENV", "STATUS", "ID"],
                    &profiles
                        .iter()
                        .map(|p| {
                            vec![
                                p.name.clone(),
                                p.engine.to_string(),
                                p.environment.to_string(),
                                format!("{:?}", p.status).to_uppercase(),
                                p.id.clone(),
                            ]
                        })
                        .collect::<Vec<_>>(),
                ),
            }
            Ok(())
        }
        ProfileCmd::Create {
            name,
            engine,
            env,
            appearance,
            device,
            network,
            proxy_host,
            proxy_port,
            proxy_proto,
            proxy_user,
            startup_url,
            headless,
        } => {
            if ctx.global.dry_run {
                println!("Would create profile `{name}` (dry run).");
                return Ok(());
            }
            let engine = parse_profile_engine(engine.as_deref())?;
            let env = parse_profile_env(env.as_deref())?;
            let profile_network = match network.as_deref().map(str::to_lowercase).as_deref() {
                None | Some("direct") => {
                    if proxy_host.is_some() {
                        return Err(CliError::usage(
                            "proxy options need --network socks5|http|https (or omit them for a direct connection)",
                        ));
                    }
                    None
                }
                Some("socks5" | "http" | "https" | "proxy") => {
                    let host = proxy_host.clone().ok_or_else(|| {
                        CliError::usage("proxy networking needs --proxy-host HOST")
                    })?;
                    let proto = if network
                        .as_deref()
                        .is_some_and(|n| n.eq_ignore_ascii_case("proxy"))
                    {
                        parse_proxy_proto(proxy_proto.as_deref())?
                    } else {
                        parse_proxy_proto(network.as_deref())?
                    };
                    let port = proxy_port.unwrap_or(match proto {
                        ProxyProtocol::Http | ProxyProtocol::Https => 8080,
                        ProxyProtocol::Socks5 => 1080,
                    });
                    Some(ProfileNetwork {
                        mode: NetworkMode::Proxy,
                        proxy: Some(ProxyConfig {
                            protocol: proto,
                            host,
                            port,
                            auth: ProxyAuth::None,
                        }),
                        dns_mode: Default::default(),
                    })
                }
                Some(other) => {
                    return Err(CliError::usage(format!(
                        "unknown network `{other}` (choose direct|socks5|http|https)"
                    )));
                }
            };
            // Stage 26 licensing gate runs before authorization so the message
            // is about the plan, never a permission denial (mirrors IPC).
            ctx.core
                .auth
                .check_profile_create(ctx.core.profiles.list().len())?;
            let request = CreateProfileRequest {
                name: name.clone(),
                engine,
                environment: env,
                appearance: appearance.clone(),
                device: device.clone(),
                network: profile_network,
                startup_url: startup_url.clone(),
                headless: Some(*headless),
                auto_restart: None,
                chromium_browser: None,
            };
            let descriptor = ctx.core.enterprise.guarded(
                "cli.profile.create",
                Permission::ProfileCreate,
                None,
                None,
                || ctx.core.profiles.create(&request),
            )?;
            if let Err(error) = ctx
                .core
                .enterprise
                .register_resource(ResourceKind::Profile, &descriptor.id)
            {
                eprintln!("warning: ownership registration failed: {error}");
            }
            // Optional proxy credentials: secret goes straight to the keyring,
            // exactly like the IPC `credential_set` path — never printed.
            if let Some(username) = proxy_user {
                let password = super::output::prompt_secret("Proxy password")?;
                attach_proxy_credentials(ctx, &descriptor.id, username, &password)?;
            }
            print_success(
                format,
                &format!("Created profile `{}` ({}).", descriptor.name, descriptor.id),
                val(&descriptor),
            );
            Ok(())
        }
        ProfileCmd::Open { name } | ProfileCmd::Start { name } => {
            let id = resolve_profile(ctx, name)?;
            let descriptor = ctx.core.enterprise.guarded(
                "cli.profile.launch",
                Permission::ProfileLaunch,
                Some(ResourceKind::Profile),
                Some(&id),
                || ctx.core.profiles.launch(&id),
            )?;
            print_success(
                format,
                &format!("`{}` is running.", descriptor.name),
                val(&descriptor),
            );
            Ok(())
        }
        ProfileCmd::Get { name } => {
            let id = resolve_profile(ctx, name)?;
            let descriptor = ctx.core.profiles.get(&id)?;
            match format {
                OutputFormat::Json => print_json(&val(&descriptor)),
                OutputFormat::Table => {
                    println!("Name:        {}", descriptor.name);
                    println!("ID:          {}", descriptor.id);
                    println!("Engine:      {}", descriptor.engine);
                    println!("Environment: {}", descriptor.environment);
                    println!("Status:      {:?}", descriptor.status);
                    println!(
                        "Runtime:     {}",
                        descriptor.runtime_id.as_deref().unwrap_or("(stopped)")
                    );
                    println!("Headless:    {}", descriptor.headless);
                    if let Some(url) = &descriptor.startup_url {
                        println!("Start page:  {url}");
                    }
                    if let Some(error) = &descriptor.error {
                        println!("Error:       {error}");
                    }
                }
            }
            Ok(())
        }
        ProfileCmd::Stop { name, force } => {
            let id = resolve_profile(ctx, name)?;
            if *force {
                // `force` here mirrors the manager flag for stuck runtimes;
                // stopping itself needs no confirmation (same as the UI stop).
                let _ = ctx.global.yes;
            }
            let descriptor = ctx.core.profiles.stop(&id)?;
            print_success(
                format,
                &format!("`{}` stopped.", descriptor.name),
                val(&descriptor),
            );
            Ok(())
        }
        ProfileCmd::Update {
            name,
            rename,
            engine,
            env,
        } => {
            let id = resolve_profile(ctx, name)?;
            let request = UpdateProfileRequest {
                name: rename.clone(),
                engine: parse_profile_engine(engine.as_deref())?,
                environment: parse_profile_env(env.as_deref())?,
                ..Default::default()
            };
            let descriptor = ctx.core.enterprise.guarded(
                "cli.profile.update",
                Permission::ProfileUpdate,
                Some(ResourceKind::Profile),
                Some(&id),
                || ctx.core.profiles.update(&id, &request),
            )?;
            print_success(
                format,
                &format!("Updated `{}`.", descriptor.name),
                val(&descriptor),
            );
            Ok(())
        }
        ProfileCmd::Delete { name, force } => {
            let id = resolve_profile(ctx, name)?;
            let descriptor = ctx.core.profiles.get(&id)?;
            if super::output::confirm(
                &format!(
                    "Delete profile `{}` and all its browsing data? This cannot be undone.",
                    descriptor.name
                ),
                ctx.global.yes,
            )? {
                ctx.core.enterprise.guarded(
                    "cli.profile.delete",
                    Permission::ProfileDelete,
                    Some(ResourceKind::Profile),
                    Some(&id),
                    || ctx.core.profiles.delete(&id, *force),
                )?;
                ctx.core.network.delete_profile(&id);
                let _ = ctx
                    .core
                    .enterprise
                    .remove_resource(ResourceKind::Profile, &id);
                println!("Deleted `{}`.", descriptor.name);
            } else {
                println!("Kept `{}`.", descriptor.name);
            }
            Ok(())
        }
        ProfileCmd::Export {
            name,
            output,
            include_logins,
            from_state,
        } => {
            let id = resolve_profile(ctx, name)?;
            let descriptor = ctx.core.profiles.get(&id)?;
            let path = output
                .clone()
                .unwrap_or_else(|| format!("{}.kprofile", descriptor.name));
            if *include_logins {
                let vault_json = super::exec_vault::vault_json_for_export(
                    ctx,
                    &id,
                    &descriptor.name,
                    from_state.as_deref(),
                )?;
                super::exec_system::backup_create_for(ctx, &id, &path, Some(vault_json))?;
            } else {
                if from_state.is_some() {
                    return Err(CliError::usage(
                        "--from-state needs --include-logins (it supplies the logins to encrypt)",
                    ));
                }
                super::exec_system::backup_create_for(ctx, &id, &path, None)?;
            }
            print_success(
                format,
                &format!("Exported `{}` to {path}.", descriptor.name),
                serde_json::json!({ "profile": descriptor.id, "file": path }),
            );
            Ok(())
        }
        ProfileCmd::Import { file, name_as } => {
            super::exec_system::backup_restore_file(ctx, file, name_as.as_deref())
        }
        ProfileCmd::CaptureLogins { name } => super::exec_vault::capture_logins(ctx, name),
        ProfileCmd::InjectLogins { name } => super::exec_vault::inject_logins(ctx, name),
    }
}

/// Shared with `profile create --proxy-user`: keyring-first credential attach.
fn attach_proxy_credentials(
    ctx: &Ctx,
    profile_id: &str,
    username: &str,
    password: &str,
) -> Result<(), CliError> {
    ctx.core.enterprise.enforce_local(
        Permission::ProfileCredentials,
        Some((&ResourceKind::Profile, profile_id)),
    )?;
    let descriptor = ctx.core.profiles.get(profile_id)?;
    if descriptor.network.proxy.is_none() {
        return Err(KeresError::network_configuration_invalid(
            "the profile has no proxy to attach credentials to",
        )
        .into());
    }
    let existing = descriptor
        .network
        .proxy
        .as_ref()
        .and_then(|proxy| match &proxy.auth {
            ProxyAuth::Credentials { credential_id } => Some(credential_id.clone()),
            ProxyAuth::None => None,
        });
    let credential_id =
        ctx.core
            .network
            .store_credentials(existing.as_deref(), username, password)?;
    let mut network = descriptor.network.clone();
    if let Some(proxy) = network.proxy.as_mut() {
        proxy.auth = ProxyAuth::Credentials {
            credential_id: credential_id.clone(),
        };
    }
    ctx.core.profiles.update(
        profile_id,
        &UpdateProfileRequest {
            network: Some(network),
            ..Default::default()
            },
    )?;
    ctx.core.network.on_configured(profile_id);
    Ok(())
}

// --- sessions ---------------------------------------------------------------

pub fn session(ctx: &Ctx, action: &SessionCmd) -> Result<(), CliError> {
    let format = ctx.format();
    match action {
        SessionCmd::List => {
            let sessions = ctx.core.sessions.list_sessions();
            let values: Vec<serde_json::Value> = sessions.iter().map(val).collect();
            match format {
                OutputFormat::Json => print_json(&serde_json::Value::Array(values.clone())),
                OutputFormat::Table => print_table(
                    &["SESSION", "RUNTIME", "STATE"],
                    &values
                        .iter()
                        .map(|v| {
                            vec![
                                str_field(v, &["id", "sessionId"]),
                                str_field(v, &["runtimeId", "runtime_id"]),
                                str_field(v, &["state", "status"]),
                            ]
                        })
                        .collect::<Vec<_>>(),
                ),
            }
            Ok(())
        }
        SessionCmd::Open { profile, runtime } => {
            let runtime_id = match (profile, runtime) {
                (_, Some(runtime)) => runtime.clone(),
                (Some(name), None) => {
                    let id = resolve_profile(ctx, name)?;
                    let descriptor = ctx.core.profiles.get(&id)?;
                    match descriptor.runtime_id {
                        Some(running) => running,
                        None => {
                            println!("Starting `{}`…", descriptor.name);
                            ctx.core
                                .enterprise
                                .guarded(
                                    "cli.profile.launch",
                                    Permission::ProfileLaunch,
                                    Some(ResourceKind::Profile),
                                    Some(&id),
                                    || ctx.core.profiles.launch(&id),
                                )?
                                .runtime_id
                                .ok_or_else(|| {
                                    CliError::from(KeresError::runtime_unavailable(id.as_str()))
                                })?
                        }
                    }
                }
                (None, None) => {
                    return Err(CliError::usage(
                        "session open needs --profile NAME or --runtime ID",
                    ));
                }
            };
            let descriptor = ctx
                .core
                .sessions
                .create_session(&runtime_id, SessionOwner::User { id: None })?;
            print_success(
                format,
                &format!(
                    "Session {} ready on runtime {runtime_id}.",
                    str_field(&val(&descriptor), &["id", "sessionId"])
                ),
                val(&descriptor),
            );
            Ok(())
        }
        SessionCmd::Close { id } => {
            ctx.core.sessions.close_session(id)?;
            println!("Session {id} closed.");
            Ok(())
        }
        SessionCmd::Pages { id } => {
            let pages = ctx.core.sessions.list_pages(id)?;
            let values: Vec<serde_json::Value> = pages.iter().map(val).collect();
            match format {
                OutputFormat::Json => print_json(&serde_json::Value::Array(values.clone())),
                OutputFormat::Table => print_table(
                    &["PAGE", "URL", "TITLE"],
                    &values
                        .iter()
                        .map(|v| {
                            vec![
                                str_field(v, &["id", "pageId"]),
                                str_field(v, &["url"]),
                                str_field(v, &["title"]),
                            ]
                        })
                        .collect::<Vec<_>>(),
                ),
            }
            Ok(())
        }
        SessionCmd::PageOpen { id, url } => {
            let page = ctx.core.sessions.create_page(id)?;
            let value = val(&page);
            let page_id = str_field(&value, &["id", "pageId"]);
            if let Some(target) = url {
                navigate(ctx, id, &page_id, target)?;
            }
            print_success(
                format,
                &format!("Opened page {page_id} in session {id}."),
                value,
            );
            Ok(())
        }
        SessionCmd::PageClose { id, page } => {
            ctx.core.sessions.close_page(id, page)?;
            println!("Closed page {page}.");
            Ok(())
        }
        SessionCmd::PageFocus { id, page } => {
            ctx.core.sessions.activate_page(id, page)?;
            println!("Focused page {page}.");
            Ok(())
        }
        SessionCmd::Snapshot {
            id,
            page,
            profile,
            runtime,
            url,
        } => session_snapshot(
            ctx,
            id,
            page.as_deref(),
            profile.as_deref(),
            runtime.as_deref(),
            url.as_deref(),
        ),
        SessionCmd::Evaluate {
            id,
            page,
            script,
            profile,
            runtime,
            url,
        } => session_evaluate(
            ctx,
            id,
            page.as_deref(),
            script,
            profile.as_deref(),
            runtime.as_deref(),
            url.as_deref(),
        ),
        SessionCmd::Read {
            id,
            page,
            target,
            kind,
            name,
            profile,
            runtime,
            url,
        } => session_read(
            ctx,
            id,
            page.as_deref(),
            target,
            kind,
            name.as_deref(),
            profile.as_deref(),
            runtime.as_deref(),
            url.as_deref(),
        ),
        SessionCmd::Scrape {
            id,
            page,
            url,
            top,
            open_topics,
            profile,
            runtime,
            selector,
        } => session_scrape(
            ctx,
            id,
            page.as_deref(),
            url.as_deref(),
            *top,
            *open_topics,
            profile.as_deref(),
            runtime.as_deref(),
            selector.as_deref(),
        ),
    }
}

/// Resolve the automation page: explicit `--page`, else first Ready/Active
/// page (same default as MCP/AI tools so scripts never track page ids).
fn resolve_cli_page(ctx: &Ctx, session_id: &str, page: Option<&str>) -> Result<String, CliError> {
    if let Some(page) = page.filter(|p| !p.trim().is_empty()) {
        return Ok(page.to_string());
    }
    let pages = ctx.core.sessions.list_pages(session_id)?;
    pages
        .iter()
        .find(|p| {
            matches!(
                p.state,
                crate::session::model::PageState::Ready | crate::session::model::PageState::Active
            )
        })
        .or_else(|| pages.first())
        .map(|p| p.page_id.clone())
        .ok_or_else(|| CliError::from(crate::errors::KeresError::page_not_found("no open pages")))
}

/// Ensure a live page exists for single-invocation reads: open via
/// `--profile/--runtime` when given (sessions are process-local), create a
/// page when fresh, and navigate to `--url` when given. Returns the
/// (session_id, page_id) to drive.
fn ensure_cli_page(
    ctx: &Ctx,
    session_id: &str,
    page: Option<&str>,
    profile: Option<&str>,
    runtime: Option<&str>,
    url: Option<&str>,
) -> Result<(String, String), CliError> {
    use crate::automation::model::{AutomationOperation, AutomationRequest, NavigationWaitUntil};
    let session_id_owned;
    let session_id = if profile.is_some() || runtime.is_some() || session_id.trim().is_empty() {
        session_id_owned = open_scrape_session(ctx, session_id, profile, runtime)?;
        session_id_owned.as_str()
    } else {
        session_id
    };
    let mut pages = ctx.core.sessions.list_pages(session_id)?;
    if pages.is_empty() {
        ctx.core.sessions.create_page(session_id)?;
        pages = ctx.core.sessions.list_pages(session_id)?;
    }
    let _ = pages;
    let page_id = resolve_cli_page(ctx, session_id, page)?;
    if let Some(target) = url.filter(|u| !u.trim().is_empty()) {
        let out = ctx.core.automation.execute(AutomationRequest {
            session_id: session_id.to_string(),
            action_id: None,
            operation: AutomationOperation::Navigate {
                page_id: page_id.clone(),
                url: target.to_string(),
                wait_until: Some(NavigationWaitUntil::Load),
            },
        })?;
        if out.status != crate::automation::model::ActionStatus::Completed {
            return Err(CliError::from(
                crate::errors::KeresError::navigation_failed(target),
            ));
        }
    }
    Ok((session_id.to_string(), page_id))
}

/// `session snapshot`: the same AI-friendly tree the recorder/AI steps see
/// (refs + `-> href`). JSON by default for scripts; table for humans.
fn session_snapshot(
    ctx: &Ctx,
    session_id: &str,
    page: Option<&str>,
    profile: Option<&str>,
    runtime: Option<&str>,
    url: Option<&str>,
) -> Result<(), CliError> {
    use crate::automation::model::{AutomationOperation, AutomationRequest};
    let format = ctx.format();
    let (session_id, page_id) = ensure_cli_page(ctx, session_id, page, profile, runtime, url)?;
    let out = ctx.core.automation.execute(AutomationRequest {
        session_id: session_id.to_string(),
        action_id: None,
        operation: AutomationOperation::Snapshot {
            page_id,
            limits: None,
        },
    })?;
    let data = out.data.unwrap_or(serde_json::Value::Null);
    match format {
        OutputFormat::Json => print_json(&data),
        OutputFormat::Table => {
            let snapshot: crate::automation::model::PageSnapshot =
                serde_json::from_value(data.clone()).map_err(|e| {
                    CliError::from(crate::errors::KeresError::internal(format!(
                        "snapshot payload was malformed: {e}"
                    )))
                })?;
            println!("{}", crate::agent::runtime::render_snapshot(&snapshot));
        }
    }
    Ok(())
}

/// `session evaluate --script JS`: page-context JavaScript, JSON-safe result.
/// Same operation the AI scraping tools use for bulk extraction. Accepts
/// `--profile/--url` for single-invocation ANY-content extraction.
fn session_evaluate(
    ctx: &Ctx,
    session_id: &str,
    page: Option<&str>,
    script: &str,
    profile: Option<&str>,
    runtime: Option<&str>,
    url: Option<&str>,
) -> Result<(), CliError> {
    use crate::automation::model::{AutomationOperation, AutomationRequest};
    if script.trim().is_empty() {
        return Err(CliError::usage(
            "session evaluate needs a non-empty --script",
        ));
    }
    let (session_id, page_id) = ensure_cli_page(ctx, session_id, page, profile, runtime, url)?;
    let out = ctx.core.automation.execute(AutomationRequest {
        session_id: session_id.to_string(),
        action_id: None,
        operation: AutomationOperation::Evaluate {
            page_id,
            script: script.to_string(),
        },
    })?;
    print_json(&out.data.unwrap_or(serde_json::Value::Null));
    Ok(())
}

/// `session read --target REF --kind text|attr|html`: per-element scraping
/// without script permission (same Safe-tier ops as the AI step). Accepts
/// `--profile/--url` for single-invocation ANY-element reads.
#[allow(clippy::too_many_arguments)]
fn session_read(
    ctx: &Ctx,
    session_id: &str,
    page: Option<&str>,
    target: &str,
    kind: &str,
    name: Option<&str>,
    profile: Option<&str>,
    runtime: Option<&str>,
    url: Option<&str>,
) -> Result<(), CliError> {
    use crate::automation::model::{
        AutomationOperation, AutomationRequest, ElementTarget, Locator,
    };
    let (session_id, page_id) = ensure_cli_page(ctx, session_id, page, profile, runtime, url)?;
    let target = {
        let t = target.trim();
        if t.starts_with("el_") {
            ElementTarget::Ref {
                ref_id: t.to_string(),
            }
        } else {
            ElementTarget::Locator {
                locator: Locator::Css {
                    selector: t.to_string(),
                },
            }
        }
    };
    let operation = match kind {
        "text" => AutomationOperation::GetText { page_id, target },
        "html" => AutomationOperation::GetHtml { page_id, target },
        "attr" | "attribute" => {
            let attr = name.filter(|n| !n.trim().is_empty()).ok_or_else(|| {
                CliError::usage("session read --kind attr needs --name ATTR (e.g. href)")
            })?;
            AutomationOperation::GetAttribute {
                page_id,
                target,
                name: attr.to_string(),
            }
        }
        other => {
            return Err(CliError::usage(format!(
                "unknown --kind `{other}` (choose text|attr|html)"
            )));
        }
    };
    let out = ctx.core.automation.execute(AutomationRequest {
        session_id: session_id.to_string(),
        action_id: None,
        operation,
    })?;
    print_json(&out.data.unwrap_or(serde_json::Value::Null));
    Ok(())
}

/// `session scrape`: generic top-N list scraper for any page, plus the
/// nairaland-style title+url+poster flow the AI step performs.
/// Generic mode (any URL): collects `--selector` anchors (default `a`) with
/// visible text, returning text/href/abs. On nairaland URLs it auto-applies
/// the live-proven topic filter (6+ digits, never `/hopto/`); with
/// `--open-topics` each link is visited and a poster/author is extracted via
/// `by Name(op)` → meta/rel-author fallbacks. Fully custom extractions remain
/// `session evaluate --script JS` (arbitrary page JavaScript).
/// Single-invocation `--profile/--runtime` mode opens (launching if needed),
/// creates a page, and scrapes in one process because CLI sessions are
/// process-local.
#[allow(clippy::too_many_arguments)]
fn session_scrape(
    ctx: &Ctx,
    session_id: &str,
    page: Option<&str>,
    url: Option<&str>,
    top: usize,
    open_topics: bool,
    profile: Option<&str>,
    runtime: Option<&str>,
    selector: Option<&str>,
) -> Result<(), CliError> {
    use crate::automation::model::{AutomationOperation, AutomationRequest, NavigationWaitUntil};
    let (session_id, page_id) = ensure_cli_page(ctx, session_id, page, profile, runtime, url)?;
    let eval = |script: String| -> Result<serde_json::Value, CliError> {
        let out = ctx.core.automation.execute(AutomationRequest {
            session_id: session_id.to_string(),
            action_id: None,
            operation: AutomationOperation::Evaluate {
                page_id: page_id.clone(),
                script,
            },
        })?;
        Ok(out.data.unwrap_or(serde_json::Value::Null))
    };
    let selector_js =
        serde_json::to_string(selector.unwrap_or("a")).unwrap_or_else(|_| "\"a\"".to_string());
    // Nairaland homepages need the strict topic filter (ads also match `a`);
    // every other page gets the generic visible-link collector so ANY
    // scrapable list works. Auto-detected from the navigated/current URL.
    let list_script = format!(
        r#"(() => {{
      const sel = {selector_js};
      const pageUrl = location.href || '';
      const nairaland = pageUrl.includes('nairaland.com');
      const isTopic = (h, abs) => {{
        const v = (abs || h || '');
        return /nairaland\.com\/\d{{6,}}\//.test(v) && !v.includes('/hopto/');
      }};
      let els;
      try {{ els = Array.from(document.querySelectorAll(sel)); }}
      catch (_) {{ return JSON.stringify({{ error: 'bad selector: ' + sel }}); }}
      const anchors = els
        .map(a => {{
          const tag = (a.tagName || '').toLowerCase();
          const text = (a.innerText || a.textContent || a.getAttribute('alt') || a.getAttribute('title') || '').trim();
          return {{ text, href: a.getAttribute('href') || '', abs: a.href || '', tag }};
        }})
        .filter(x => x.text.length > 1 && (x.href || x.abs));
      const pool = nairaland ? anchors.filter(x => isTopic(x.href, x.abs)) : anchors;
      return JSON.stringify(pool.slice(0, {top}));
    }})()"#
    );
    let list_value = eval(list_script)?;
    let list_text = match &list_value {
        serde_json::Value::String(s) => s.clone(),
        other => serde_json::to_string(other).unwrap_or_default(),
    };
    let mut items: Vec<serde_json::Value> = serde_json::from_str(&list_text).unwrap_or_default();
    items.truncate(top);
    if open_topics {
        for item in items.iter_mut() {
            let abs = item
                .get("abs")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            if abs.is_empty() {
                continue;
            }
            let nav = ctx.core.automation.execute(AutomationRequest {
                session_id: session_id.to_string(),
                action_id: None,
                operation: AutomationOperation::Navigate {
                    page_id: page_id.clone(),
                    url: abs,
                    wait_until: Some(NavigationWaitUntil::Load),
                },
            })?;
            if nav.status != crate::automation::model::ActionStatus::Completed {
                item["poster"] = serde_json::Value::String(String::new());
                continue;
            }
            let poster_value = eval(
                r#"(() => {
                  const body = document.body.innerText || '';
                  const op = body.match(/by\s+([A-Za-z0-9_]+)\(op\)/i);
                  const meta = document.querySelector('meta[name="author"], meta[property="article:author"]');
                  const relAuthor = document.querySelector('a[rel="author"]');
                  const plain = body.match(/by\s+([A-Za-z0-9_]{3,})/i);
                  const poster = op ? op[1]
                    : (meta && meta.getAttribute('content')) ? meta.getAttribute('content').trim()
                    : relAuthor ? (relAuthor.innerText || '').trim()
                    : (plain ? plain[1] : '');
                  return JSON.stringify({ poster });
                })()"#
                    .to_string(),
            )?;
            let poster_text = match &poster_value {
                serde_json::Value::String(s) => s.clone(),
                other => serde_json::to_string(other).unwrap_or_default(),
            };
            let poster_json: serde_json::Value =
                serde_json::from_str(&poster_text).unwrap_or_default();
            item["poster"] = poster_json
                .get("poster")
                .cloned()
                .unwrap_or(serde_json::Value::String(String::new()));
        }
    }
    print_json(&serde_json::Value::Array(items));
    Ok(())
}

/// Open (launching the profile if needed) and bind a CLI-owned session for
/// single-invocation `session scrape --profile/--runtime`. Mirrors
/// `SessionCmd::Open` so the scrape task never depends on a prior process.
fn open_scrape_session(
    ctx: &Ctx,
    session_or_profile: &str,
    profile: Option<&str>,
    runtime: Option<&str>,
) -> Result<String, CliError> {
    if let Some(runtime_id) = runtime.filter(|r| !r.trim().is_empty()) {
        let descriptor = ctx
            .core
            .sessions
            .create_session(runtime_id, SessionOwner::User { id: None })?;
        let value = val(&descriptor);
        return Ok(value
            .get("sessionId")
            .or_else(|| value.get("id"))
            .and_then(|v| v.as_str())
            .unwrap_or_default()
            .to_string());
    }
    let profile_query = profile
        .filter(|p| !p.trim().is_empty())
        .or_else(|| {
            if session_or_profile.trim().is_empty() {
                None
            } else {
                Some(session_or_profile)
            }
        })
        .ok_or_else(|| {
            CliError::usage("session scrape needs a session id or --profile NAME/--runtime ID")
        })?;
    // If it is already a live session id, reuse it directly.
    if ctx.core.sessions.list_pages(profile_query).is_ok() {
        return Ok(profile_query.to_string());
    }
    let id = resolve_profile(ctx, profile_query)?;
    let descriptor = ctx.core.profiles.get(&id)?;
    let runtime_id = match descriptor.runtime_id {
        Some(running) => running,
        None => ctx
            .core
            .enterprise
            .guarded(
                "cli.profile.launch",
                Permission::ProfileLaunch,
                Some(ResourceKind::Profile),
                Some(&id),
                || ctx.core.profiles.launch(&id),
            )?
            .runtime_id
            .ok_or_else(|| {
                CliError::from(crate::errors::KeresError::runtime_unavailable(id.as_str()))
            })?,
    };
    let descriptor = ctx
        .core
        .sessions
        .create_session(&runtime_id, SessionOwner::User { id: None })?;
    let value = val(&descriptor);
    Ok(value
        .get("sessionId")
        .or_else(|| value.get("id"))
        .and_then(|v| v.as_str())
        .unwrap_or_default()
        .to_string())
}

/// Best-effort navigation for `session page-open --url`: builds the same
/// automation request the Desktop issues for address-bar navigation.
fn navigate(ctx: &Ctx, session_id: &str, page_id: &str, url: &str) -> Result<(), CliError> {
    use crate::automation::model::{AutomationOperation, AutomationRequest};
    let request = AutomationRequest {
        session_id: session_id.to_string(),
        action_id: None,
        operation: AutomationOperation::Navigate {
            page_id: page_id.to_string(),
            url: url.to_string(),
            wait_until: None,
        },
    };
    ctx.core
        .automation
        .execute(request)
        .map(|_| ())
        .map_err(CliError::from)?;
    Ok(())
}

// --- runtimes ---------------------------------------------------------------

pub fn runtime(ctx: &Ctx, action: &RuntimeCmd) -> Result<(), CliError> {
    let format = ctx.format();
    match action {
        RuntimeCmd::List => {
            let runtimes = ctx.core.runtime.list_runtimes();
            let values: Vec<serde_json::Value> = runtimes.iter().map(val).collect();
            match format {
                OutputFormat::Json => print_json(&serde_json::Value::Array(values.clone())),
                OutputFormat::Table => print_table(
                    &["RUNTIME", "ENGINE", "STATE"],
                    &values
                        .iter()
                        .map(|v| {
                            vec![
                                str_field(v, &["id", "runtimeId"]),
                                str_field(v, &["engine"]),
                                str_field(v, &["state", "status"]),
                            ]
                        })
                        .collect::<Vec<_>>(),
                ),
            }
            Ok(())
        }
        RuntimeCmd::Health { id } => {
            match id {
                Some(runtime_id) => {
                    let health = ctx.core.runtime.get_runtime_health(runtime_id)?;
                    match format {
                        OutputFormat::Json => print_json(&val(&health)),
                        OutputFormat::Table => {
                            println!("Runtime: {runtime_id}");
                            println!(
                                "Health:  {}",
                                serde_json::to_string(&val(&health)).unwrap_or_default()
                            );
                        }
                    }
                }
                None => {
                    let runtimes = ctx.core.runtime.list_runtimes();
                    let rows = runtimes
                        .iter()
                        .map(|descriptor| {
                            let health = ctx
                                .core
                                .runtime
                                .get_runtime_health(&descriptor.runtime_id)
                                .map(|h| {
                                    serde_json::to_string(&val(&h))
                                        .unwrap_or_else(|_| "?".to_string())
                                })
                                .unwrap_or_else(|_| "unknown".to_string());
                            vec![descriptor.runtime_id.clone(), health]
                        })
                        .collect::<Vec<_>>();
                    match format {
                        OutputFormat::Json => print_json(
                            &serde_json::to_value(&runtimes).unwrap_or(serde_json::Value::Null),
                        ),
                        OutputFormat::Table => print_table(&["RUNTIME", "HEALTH"], &rows),
                    }
                }
            }
            Ok(())
        }
        RuntimeCmd::Start { id } => {
            let descriptor = ctx.core.runtime.start_runtime(id)?;
            print_success(
                format,
                &format!("Runtime {} started.", descriptor.runtime_id),
                val(&descriptor),
            );
            Ok(())
        }
        RuntimeCmd::Stop { id } => {
            let descriptor = ctx.core.runtime.stop_runtime(id)?;
            print_success(
                format,
                &format!("Runtime {} stopped.", descriptor.runtime_id),
                val(&descriptor),
            );
            Ok(())
        }
        RuntimeCmd::Restart { id } => {
            let descriptor = ctx.core.runtime.restart_runtime(id)?;
            print_success(
                format,
                &format!("Runtime {} restarted.", descriptor.runtime_id),
                val(&descriptor),
            );
            Ok(())
        }
        RuntimeCmd::Recover { id } => {
            let descriptor = ctx.core.runtime.recover_runtime(id)?;
            print_success(
                format,
                &format!("Runtime {} recovered.", descriptor.runtime_id),
                val(&descriptor),
            );
            Ok(())
        }
        RuntimeCmd::Endpoint { id, bidi } => {
            let endpoint = ctx.core.runtime.get_runtime_endpoint(id)?;
            let value = val(&endpoint);
            match format {
                OutputFormat::Json => print_json(&value),
                OutputFormat::Table => {
                    // Developer-facing surface: show the raw endpoint plus
                    // which protocol to use for this engine.
                    println!("Runtime:  {id}");
                    println!(
                        "Endpoint: {}",
                        serde_json::to_string(&value).unwrap_or_default()
                    );
                    println!(
                        "Use:      {}",
                        if *bidi {
                            "WebDriver BiDi"
                        } else {
                            "CDP (Chromium) or BiDi (Gecko)"
                        }
                    );
                }
            }
            Ok(())
        }
    }
}

// --- engines -----------------------------------------------------------------

fn parse_engine(name: &str) -> Result<Engine, CliError> {
    match name.to_lowercase().as_str() {
        "chromium" | "chrome" => Ok(Engine::Chromium),
        "gecko" | "firefox" => Ok(Engine::Gecko),
        "camoufox" | "camou" => Ok(Engine::Camoufox),
        other => Err(CliError::usage(format!(
            "unknown engine `{other}` (choose chromium|gecko|camoufox)"
        ))),
    }
}

pub fn engine(ctx: &Ctx, action: &EngineCmd) -> Result<(), CliError> {
    let format = ctx.format();
    match action {
        EngineCmd::Status { engine } => {
            match engine.as_deref() {
                Some(name) => {
                    let parsed = parse_engine(name)?;
                    let entry = ctx.core.engines.get(parsed).ok_or_else(|| {
                        CliError::from(KeresError::engine_provider_not_found(parsed))
                    })?;
                    let status = entry.manager.status();
                    match format {
                        OutputFormat::Json => print_json(&val(&status)),
                        OutputFormat::Table => {
                            println!("Engine: {parsed}");
                            println!(
                                "Status: {}",
                                serde_json::to_string(&val(&status)).unwrap_or_default()
                            );
                        }
                    }
                }
                None => {
                    let descriptors = ctx.core.engines.descriptors();
                    let values: Vec<serde_json::Value> = descriptors.iter().map(val).collect();
                    match format {
                        OutputFormat::Json => print_json(&serde_json::Value::Array(values.clone())),
                        OutputFormat::Table => print_table(
                            &["ENGINE", "STATE"],
                            &values
                                .iter()
                                .map(|v| {
                                    vec![
                                        str_field(v, &["engine", "id", "name"]),
                                        str_field(v, &["state", "status", "installed"]),
                                    ]
                                })
                                .collect::<Vec<_>>(),
                        ),
                    }
                }
            }
            Ok(())
        }
        EngineCmd::Discover => {
            let descriptors = ctx.core.engines.descriptors();
            match format {
                OutputFormat::Json => print_json(
                    &serde_json::to_value(&descriptors).unwrap_or(serde_json::Value::Null),
                ),
                OutputFormat::Table => {
                    for descriptor in &descriptors {
                        println!(
                            "{}",
                            serde_json::to_string(&val(descriptor)).unwrap_or_default()
                        );
                    }
                    if descriptors.is_empty() {
                        println!("(no engines discovered)");
                    }
                }
            }
            Ok(())
        }
        EngineCmd::Install { engine } => {
            let parsed = parse_engine(engine)?;
            ctx.core
                .enterprise
                .enforce_local(Permission::EngineManage, None)?;
            // ADR-038 D1/D2: installing Camoufox is always new — Pro only.
            if parsed == crate::runtime::model::Engine::Camoufox {
                ctx.core
                    .auth
                    .require_feature(crate::auth::Feature::Camoufox)
                    .map_err(CliError::from)?;
            }
            println!("Installing the {parsed} runtime — downloads can take a few minutes…");
            let entry = ctx
                .core
                .engines
                .get(parsed)
                .ok_or_else(|| CliError::from(KeresError::engine_provider_not_found(parsed)))?;
            let manager = entry.manager.clone();
            let outcome = manager.install()?;
            crate::engines::common::resolution_cache::ResolutionCache::invalidate_engine(parsed);
            print_success(
                format,
                &format!("{parsed} runtime installed."),
                val(&outcome),
            );
            Ok(())
        }
        EngineCmd::Diagnostics { engine } => {
            let parsed = parse_engine(engine)?;
            let entry = ctx
                .core
                .engines
                .get(parsed)
                .ok_or_else(|| CliError::from(KeresError::engine_provider_not_found(parsed)))?;
            let diagnostics = crate::engines::core::diagnostics::engine_diagnostics(entry);
            print_json(&val(&diagnostics));
            Ok(())
        }
        EngineCmd::UpdateCheck { engine } => {
            let parsed = parse_engine(engine)?;
            let entry = ctx
                .core
                .engines
                .get(parsed)
                .ok_or_else(|| CliError::from(KeresError::engine_provider_not_found(parsed)))?;
            let manager = entry.manager.clone();
            let info = crate::engines::common::updates::check_for_engine_update(parsed, &*manager)?;
            print_success(format, "Engine update check complete.", val(&info));
            Ok(())
        }
        EngineCmd::Rollback { engine } => {
            let parsed = parse_engine(engine)?;
            ctx.core
                .enterprise
                .enforce_local(Permission::EngineManage, None)?;
            let entry = ctx
                .core
                .engines
                .get(parsed)
                .ok_or_else(|| CliError::from(KeresError::engine_provider_not_found(parsed)))?;
            if super::output::confirm(
                &format!("Roll back the {parsed} runtime to the previous version?"),
                ctx.global.yes,
            )? {
                let manager = entry.manager.clone();
                let previous = manager.rollback()?;
                crate::engines::common::resolution_cache::ResolutionCache::invalidate_engine(
                    parsed,
                );
                println!("Rolled back to {previous}.");
            } else {
                println!("Kept the current version.");
            }
            Ok(())
        }
    }
}

// --- environments ------------------------------------------------------------

pub fn env(ctx: &Ctx, action: &EnvCmd) -> Result<(), CliError> {
    let format = ctx.format();
    let profile_of = |query: &str| resolve_profile(ctx, query);
    match action {
        EnvCmd::Get { profile } => {
            let id = profile_of(profile)?;
            let descriptor = ctx.core.environments.get(&id)?;
            match format {
                OutputFormat::Json => print_json(&val(&descriptor)),
                OutputFormat::Table => {
                    println!(
                        "{}",
                        serde_json::to_string_pretty(&val(&descriptor)).unwrap_or_default()
                    );
                }
            }
            Ok(())
        }
        EnvCmd::Validate { profile } => {
            let id = profile_of(profile)?;
            let report = ctx.core.environments.validate_stored(&id)?;
            match format {
                OutputFormat::Json => print_json(&val(&report)),
                OutputFormat::Table => {
                    println!(
                        "{}",
                        serde_json::to_string_pretty(&val(&report)).unwrap_or_default()
                    );
                }
            }
            Ok(())
        }
        EnvCmd::Audit { profile } => {
            let id = profile_of(profile)?;
            let descriptor = ctx.core.profiles.get(&id)?;
            let engine = ctx
                .core
                .profiles
                .resolve_engine_preference(descriptor.engine)
                .ok();
            let report = ctx.core.environments.audit(&id, engine)?;
            print_json(&val(&report));
            Ok(())
        }
        EnvCmd::Regenerate { profile } => {
            let id = profile_of(profile)?;
            if super::output::confirm(
                "Regenerate this profile's browser environment? Sites will see a new identity.",
                ctx.global.yes,
            )? {
                let descriptor = ctx.core.profiles.get(&id)?;
                let regenerated = ctx.core.environments.regenerate(&id, descriptor.engine)?;
                print_success(format, "Environment regenerated.", val(&regenerated));
            } else {
                println!("Kept the current environment.");
            }
            Ok(())
        }
        EnvCmd::Appearance { profile, set } => {
            let id = profile_of(profile)?;
            match set.as_deref() {
                None => {
                    let descriptor = ctx.core.environments.get(&id)?;
                    match format {
                        OutputFormat::Json => print_json(&val(&descriptor)),
                        OutputFormat::Table => {
                            println!(
                                "Profile `{}` appears as `{}` (platform signals: {}).",
                                profile, descriptor.os.target_os, descriptor.os.platform
                            );
                        }
                    }
                    Ok(())
                }
                Some(choice) => {
                    if super::output::confirm(
                        &format!(
                            "Change this profile's browser OS appearance to `{choice}`? Sites may see a new environment."
                        ),
                        ctx.global.yes,
                    )? {
                        // The profile's real engine drives regeneration so the
                        // Camoufox mobile refusal applies here as at creation.
                        let engine = ctx.core.profiles.get(&id)?.engine;
                        let updated = ctx.core.enterprise.guarded(
                            "cli.environment.appearance",
                            Permission::ProfileUpdate,
                            Some(ResourceKind::Profile),
                            Some(&id),
                            || ctx.core.environments.set_appearance(&id, choice, engine),
                        )?;
                        print_success(
                            format,
                            &format!("Profile now appears as `{}`.", updated.os.target_os),
                            val(&updated),
                        );
                    } else {
                        println!("Kept the current appearance.");
                    }
                    Ok(())
                }
            }
        }
        EnvCmd::Device { profile, set } => {
            let id = profile_of(profile)?;
            match set.as_deref() {
                None => {
                    let descriptor = ctx.core.environments.get(&id)?;
                    match format {
                        OutputFormat::Json => print_json(&val(&descriptor)),
                        OutputFormat::Table => {
                            println!(
                                "Profile `{}` uses a `{}` device ({}x{} @{}).",
                                profile,
                                descriptor.os.device_class,
                                descriptor.display.width,
                                descriptor.display.height,
                                descriptor.display.device_pixel_ratio
                            );
                        }
                    }
                    Ok(())
                }
                Some(choice) => {
                    if super::output::confirm(
                        &format!(
                            "Change this profile's device to `{choice}`? Sites may see a new environment."
                        ),
                        ctx.global.yes,
                    )? {
                        let engine = ctx.core.profiles.get(&id)?.engine;
                        let updated = ctx.core.enterprise.guarded(
                            "cli.environment.device",
                            Permission::ProfileUpdate,
                            Some(ResourceKind::Profile),
                            Some(&id),
                            || ctx.core.environments.set_device(&id, choice, engine),
                        )?;
                        print_success(
                            format,
                            &format!(
                                "Profile now uses a `{}` device.",
                                updated.os.device_class
                            ),
                            val(&updated),
                        );
                    } else {
                        println!("Kept the current device.");
                    }
                    Ok(())
                }
            }
        }
    }
}

// --- networks ----------------------------------------------------------------

pub fn network(ctx: &Ctx, action: &NetworkCmd) -> Result<(), CliError> {
    let format = ctx.format();
    let profile_of = |query: &str| resolve_profile(ctx, query);
    match action {
        NetworkCmd::Get { profile } => {
            let id = profile_of(profile)?;
            ctx.core.profiles.get(&id)?;
            let status = ctx.core.network.status(&id);
            match format {
                OutputFormat::Json => print_json(&val(&status)),
                OutputFormat::Table => {
                    println!(
                        "{}",
                        serde_json::to_string_pretty(&val(&status)).unwrap_or_default()
                    );
                }
            }
            Ok(())
        }
        NetworkCmd::Validate { profile } => {
            let id = profile_of(profile)?;
            let descriptor = ctx.core.profiles.get(&id)?;
            ctx.core.network.validate(&descriptor.network)?;
            print_success(
                format,
                &format!("Network configuration for `{}` is valid.", descriptor.name),
                serde_json::json!({ "profile": id, "valid": true }),
            );
            Ok(())
        }
        NetworkCmd::Test { profile } => {
            let id = profile_of(profile)?;
            let descriptor = ctx.core.profiles.get(&id)?;
            let engine = ctx
                .core
                .profiles
                .resolve_engine_preference(descriptor.engine)?;
            println!("Testing the {} connection…", descriptor.name);
            let result = ctx.core.network.test(&id, &descriptor.network, engine);
            print_success(format, "Network test complete.", val(&result));
            Ok(())
        }
    }
}
