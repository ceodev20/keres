//! CLI dispatch + auth commands (Stage 28).
//!
//! Every mutating or workspace-reading command enforces the same enterprise
//! authorization and the same Pro entitlement gate as its IPC twin. Auth,
//! diagnostics (`status`, `doctor`, `logs`), and updates stay ungated so a
//! user can always sign in, inspect, and patch.

use super::core::CliCore;
use super::output::{print_json, print_success, print_table, CliError, OutputFormat};
use super::parser::{AuthCmd, Command, GatewayCmd, GlobalFlags, Parsed};

pub struct Ctx {
    pub core: CliCore,
    pub global: GlobalFlags,
}

impl Ctx {
    pub(crate) fn format(&self) -> OutputFormat {
        self.global.output
    }
}

/// Commands that work without the Pro CLI entitlement.
fn is_ungated(command: &Command) -> bool {
    matches!(
        command,
        Command::Help { .. }
            | Command::Version
            | Command::Menu
            | Command::Status
            | Command::Doctor
            | Command::Logs { .. }
            | Command::Auth(_)
            | Command::Update(_)
    )
}

/// Human upgrade hint attached to entitlement refusals.
fn pro_hint() -> &'static str {
    "The CLI needs Keres Pro — run `keres auth upgrade` to get it."
}

pub fn execute(parsed: Parsed) -> Result<(), CliError> {
    if matches!(parsed.command, Command::Menu) {
        return super::exec_system::interactive_menu(parsed.global);
    }
    // The headless gateway is a long-running process, not a one-shot
    // command: it opens its OWN core (without the MCP listener, so other
    // `keres` commands keep working while it serves) and stays up.
    if matches!(parsed.command, Command::Gateway(GatewayCmd::Serve)) {
        let core = CliCore::open_for_serving().map_err(CliError::from)?;
        let ctx = Ctx {
            core,
            global: parsed.global,
        };
        let result = super::exec_system::gateway(&ctx, &GatewayCmd::Serve);
        ctx.core.shutdown();
        return result;
    }
    let core = CliCore::open().map_err(CliError::from)?;
    if !is_ungated(&parsed.command) {
        core.require_cli().map_err(CliError::from)?;
    }
    let Parsed { global, command } = parsed;
    let ctx = Ctx { core, global };
    let result = with_pro_hint(dispatch(&ctx, &command));
    ctx.core.shutdown();
    result
}

fn dispatch(ctx: &Ctx, command: &Command) -> Result<(), CliError> {
    match command {
        Command::Help { topic } => {
            print!("{}", super::parser::help_text(topic.as_deref()));
            Ok(())
        }
        Command::Version | Command::Menu => Ok(()),
        Command::Status => super::exec_system::status(ctx),
        Command::Doctor => super::exec_system::doctor(ctx),
        Command::Logs {
            profile,
            agent,
            task,
            lines,
        } => super::exec_system::logs(
            ctx,
            profile.as_deref(),
            agent.as_deref(),
            task.as_deref(),
            *lines,
        ),
        Command::Auth(action) => auth(ctx, action),
        Command::Profile(action) => super::exec_workspace::profile(ctx, action),
        Command::Session(action) => super::exec_workspace::session(ctx, action),
        Command::Runtime(action) => super::exec_workspace::runtime(ctx, action),
        Command::Engine(action) => super::exec_workspace::engine(ctx, action),
        Command::Env(action) => super::exec_workspace::env(ctx, action),
        Command::Network(action) => super::exec_workspace::network(ctx, action),
        Command::Agent(action) => super::exec_agent_task::agent(ctx, action),
        Command::Task(action) => super::exec_agent_task::task(ctx, action),
        Command::Schedule(action) => super::exec_agent_task::schedule(ctx, action),
        Command::Provider(action) => super::exec_agent_task::provider(ctx, action),
        Command::Mcp(action) => super::exec_system::mcp(ctx, action),
        Command::Gateway(action) => super::exec_system::gateway(ctx, action),
        Command::Connectors(action) => super::exec_system::connectors(ctx, action),
        Command::Backup(action) => super::exec_system::backup(ctx, action),
        Command::Koofr(action) => super::exec_system::koofr(ctx, action),
        Command::Server(action) => super::exec_system::server(ctx, action),
        Command::Update(action) => super::exec_system::update(ctx, action),
        Command::Open { target } => super::exec_system::open_profile(ctx, target),
        Command::Run { target, goal } => {
            super::exec_system::run_target(ctx, target, goal.as_deref())
        }
        Command::Stop { target } => super::exec_system::stop_target(ctx, target),
    }
}

// --- auth --------------------------------------------------------------------

fn auth(ctx: &Ctx, action: &AuthCmd) -> Result<(), CliError> {
    let format = ctx.format();
    match action {
        AuthCmd::Login { email } => {
            if ctx.core.auth.is_signed_in() {
                let status = ctx.core.auth.status();
                print_success(
                    format,
                    &format!(
                        "Already signed in as {} ({}).",
                        status.display_label.as_deref().unwrap_or("unknown"),
                        status.plan
                    ),
                    serde_json::to_value(&status).unwrap_or(serde_json::Value::Null),
                );
                return Ok(());
            }
            let link = ctx.core.auth.begin_sign_in(email.clone())?;
            println!("Sign in to Keres:");
            println!();
            println!("  {}", link.url);
            println!();
            println!("Open that link in your browser and complete sign-in, then come back here.");
            if !super::output::confirm("I have completed sign-in — check now?", false)? {
                println!("No problem. Re-run `keres auth login` when you are ready.");
                return Ok(());
            }
            // Poll until the backend confirms (or the link expires). Bounded:
            // link TTL is 10 minutes; we stop a little before it.
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(9 * 60);
            loop {
                if ctx.core.auth.poll_sign_in(&link.link_id)? {
                    break;
                }
                if std::time::Instant::now() >= deadline {
                    return Err(CliError::from(crate::errors::KeresError::configuration(
                        "the sign-in link expired before it was completed — run `keres auth login` for a fresh one",
                    )));
                }
                println!("Still waiting… (press Ctrl+C to stop, then re-run `keres auth login`)");
                std::thread::sleep(std::time::Duration::from_secs(5));
            }
            let status = ctx.core.auth.status();
            print_success(
                format,
                &format!(
                    "Signed in as {} ({}).",
                    status.display_label.as_deref().unwrap_or("unknown"),
                    status.plan
                ),
                serde_json::to_value(&status).unwrap_or(serde_json::Value::Null),
            );
            Ok(())
        }
        AuthCmd::Logout => {
            if !ctx.core.auth.is_signed_in() {
                println!("Not signed in.");
                return Ok(());
            }
            if super::output::confirm(
                "Sign out of your Keres account on this device?",
                ctx.global.yes,
            )? {
                ctx.core.auth.sign_out()?;
                println!("Signed out. Your profiles and browsing data stay on this device.");
            } else {
                println!("Stayed signed in.");
            }
            Ok(())
        }
        AuthCmd::Status => {
            let status = ctx.core.auth.status();
            match format {
                OutputFormat::Json => {
                    print_json(&serde_json::to_value(&status).unwrap_or(serde_json::Value::Null))
                }
                OutputFormat::Table => {
                    println!(
                        "Signed in:  {}",
                        if status.signed_in {
                            format!(
                                "yes ({})",
                                status.display_label.as_deref().unwrap_or("unknown")
                            )
                        } else {
                            "no".to_string()
                        }
                    );
                    println!("Plan:       {}", status.plan);
                    println!(
                        "CLI access: {}",
                        if status.cli_available {
                            "yes"
                        } else {
                            "no — run `keres auth upgrade`"
                        }
                    );
                    println!(
                        "Profiles:   {}",
                        status
                            .profile_cap
                            .map(|cap| format!("up to {cap} (Free)"))
                            .unwrap_or_else(|| "unlimited".to_string())
                    );
                    println!("Devices:    {}", status.device_count);
                    if status.stale {
                        println!("Note:       entitlement is cached and stale (offline) — reconnect to refresh.");
                    }
                    let backend = ctx.core.auth.backend_info();
                    println!(
                        "Server:     {}",
                        backend.url.as_deref().unwrap_or("local-only")
                    );
                }
            }
            Ok(())
        }
        AuthCmd::Devices => {
            let devices = ctx.core.auth.devices()?;
            match format {
                OutputFormat::Json => {
                    print_json(&serde_json::to_value(&devices).unwrap_or(serde_json::Value::Null))
                }
                OutputFormat::Table => print_table(
                    &["DEVICE", "NAME", "PLATFORM", "USED VIA", "STATUS"],
                    &devices
                        .iter()
                        .map(|device| {
                            vec![
                                device.device_id.clone(),
                                device.name.clone(),
                                device.platform.clone(),
                                if device.clients_seen.is_empty() {
                                    "—".to_string()
                                } else {
                                    device.clients_seen.join(" + ")
                                },
                                if device.revoked {
                                    "revoked".to_string()
                                } else if device.pending {
                                    "waiting for approval".to_string()
                                } else if device.is_this_device {
                                    "this device".to_string()
                                } else {
                                    "active".to_string()
                                },
                            ]
                        })
                        .collect::<Vec<_>>(),
                ),
            }
            Ok(())
        }
        AuthCmd::DeviceRevoke { id } => {
            if super::output::confirm(
                &format!("Revoke device `{id}`? It will be signed out immediately."),
                ctx.global.yes,
            )? {
                ctx.core.auth.revoke_device(id)?;
                println!("Device revoked.");
            } else {
                println!("Kept the device.");
            }
            Ok(())
        }
        AuthCmd::DeviceApprove { id, deny } => {
            if *deny {
                if super::output::confirm(
                    &format!("Deny device `{id}`? It will never get Pro on this account."),
                    ctx.global.yes,
                )? {
                    ctx.core.auth.approve_device(id, false)?;
                    println!("Device denied.");
                } else {
                    println!("Kept the request pending.");
                }
            } else {
                if super::output::confirm(
                    &format!("Approve device `{id}`? It gets full Pro on this account."),
                    ctx.global.yes,
                )? {
                    ctx.core.auth.approve_device(id, true)?;
                    println!("Device approved.");
                } else {
                    println!("Kept the request pending.");
                }
            }
            Ok(())
        }
        AuthCmd::Upgrade => {
            let url = ctx.core.auth.checkout()?;
            println!("Upgrade to Keres Pro for unlimited devices, sync, and cloud features:");
            println!();
            println!("  {url}");
            Ok(())
        }
        AuthCmd::Backend {
            set,
            default,
            local_only,
        } => {
            if let Some(url) = set {
                let info = ctx.core.auth.set_backend_url(Some(url.clone()))?;
                println!(
                    "Account server: {}",
                    info.url.as_deref().unwrap_or("local-only")
                );
            } else if *default {
                let info = ctx.core.auth.set_backend_url(Some(
                    crate::auth::provider::DEFAULT_BACKEND_URL.to_string(),
                ))?;
                println!(
                    "Account server reset to {}",
                    info.url.as_deref().unwrap_or("local-only")
                );
            } else if *local_only {
                ctx.core.auth.set_backend_url(None)?;
                println!("Account server: local-only (no Keres account features).");
            } else {
                let info = ctx.core.auth.backend_info();
                match format {
                    OutputFormat::Json => {
                        print_json(&serde_json::to_value(&info).unwrap_or(serde_json::Value::Null))
                    }
                    OutputFormat::Table => {
                        println!("Mode: {}", info.mode);
                        println!("URL:  {}", info.url.as_deref().unwrap_or("(local-only)"));
                        println!("Default: {}", info.default_url);
                        if info.env_override {
                            println!("Note: KERES_BACKEND_URL overrides Settings.");
                        }
                    }
                }
            }
            Ok(())
        }
    }
}

/// Attach the Pro hint to entitlement refusals from any gated command.
pub fn with_pro_hint(result: Result<(), CliError>) -> Result<(), CliError> {
    match result {
        Err(error) if error.code() == super::output::ExitCode::Permission => {
            Err(error.with_hint(pro_hint()))
        }
        other => other,
    }
}
