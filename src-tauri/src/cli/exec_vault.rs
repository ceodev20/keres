//! CLI session-vault orchestration (Stage 29 / ADR-035).
//!
//! Capture reads a RUNNING profile's login state through the live automation
//! API (the browser decrypts its own OS-bound stores) and stores an encrypted
//! vault at `profiles/<id>/state/session.vault`. Inject reverses it. Export
//! (`--include-logins`) embeds that vault into `.kprofile` v2; import restores
//! it. Passwords come from stdin or `KERES_VAULT_PASSWORD` — never flags,
//! never logs.

use zeroize::Zeroizing;

use crate::automation::model::{AutomationOperation, AutomationRequest, StorageStateModel};
use crate::enterprise::{Permission, ResourceKind};
use crate::errors::KeresError;
use crate::session::model::{PageState, SessionState};
use crate::session_vault::{
    compatibility_report_with_counts, create_vault, inspect_vault_text, open_vault,
    password_from_env_or_stdin, CompatibilityReport, ReportTarget, VaultFile, VaultMeta,
};

use super::exec::Ctx;
use super::output::{print_json, CliError, OutputFormat};
use super::resolve::resolve_id;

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

fn val(value: &impl serde::Serialize) -> serde_json::Value {
    serde_json::to_value(value).unwrap_or(serde_json::Value::Null)
}

/// On-disk home of a profile's vault. `state/` already exists per the
/// profile repository layout and is removed with the profile directory.
pub fn vault_path(ctx: &Ctx, profile_id: &str) -> std::path::PathBuf {
    ctx.core
        .storage
        .profiles_dir
        .join(profile_id)
        .join("state")
        .join("session.vault")
}

/// A live (Ready/Active/Idle) session for the profile plus its best page.
/// Prefers Active pages, then Ready, then any drivable page.
fn live_session_page(
    ctx: &Ctx,
    profile_id: &str,
    profile_name: &str,
) -> Result<(String, String), CliError> {
    let session = ctx
        .core
        .sessions
        .list_sessions()
        .into_iter()
        .find(|descriptor| {
            descriptor.profile_id.as_deref() == Some(profile_id)
                && matches!(
                    descriptor.state,
                    SessionState::Ready | SessionState::Active | SessionState::Idle
                )
        })
        .ok_or_else(|| CliError::from(KeresError::session_vault_no_session(profile_name)))?;
    let pages = ctx.core.sessions.list_pages(&session.session_id)?;
    let page = pages
        .iter()
        .find(|page| page.state == PageState::Active)
        .or_else(|| pages.iter().find(|page| page.state == PageState::Ready))
        .or_else(|| {
            pages.iter().find(|page| {
                !matches!(
                    page.state,
                    PageState::Closed | PageState::Closing | PageState::Failed
                )
            })
        })
        .ok_or_else(|| {
            CliError::usage(format!(
                "session {} has no drivable page — open a page in `{}` first",
                session.session_id, profile_name
            ))
        })?;
    Ok((session.session_id.clone(), page.page_id.clone()))
}

fn vault_meta(ctx: &Ctx, profile_id: &str) -> Result<VaultMeta, CliError> {
    let env = ctx.core.environments.get_model(profile_id)?;
    let descriptor = ctx.core.profiles.get(profile_id)?;
    Ok(VaultMeta {
        profile_id: profile_id.to_string(),
        environment_id: env.environment_id.clone(),
        target_os: env.os.target_os.clone(),
        engine: descriptor.engine.to_string(),
        captured_at_ms: crate::runtime::model::now_millis(),
    })
}

fn report_target(ctx: &Ctx, profile_id: &str) -> Result<ReportTarget, CliError> {
    let env = ctx.core.environments.get_model(profile_id)?;
    let descriptor = ctx.core.profiles.get(profile_id)?;
    Ok(ReportTarget {
        target_os: env.os.target_os.clone(),
        engine: descriptor.engine.to_string(),
        headless: descriptor.headless,
        host_os: crate::platform::os().to_string(),
    })
}

fn print_report(
    format: OutputFormat,
    action: &str,
    profile_name: &str,
    report: &CompatibilityReport,
    extra: serde_json::Value,
) {
    match format {
        OutputFormat::Json => print_json(&serde_json::json!({
            "action": action,
            "profile": profile_name,
            "report": val(report),
            "detail": extra,
        })),
        OutputFormat::Table => {
            println!(
                "{} `{}`: {} cookies, {} storage origins.",
                action, profile_name, report.cookies, report.origins
            );
            for warning in &report.warnings {
                println!("  ⚠ {warning}");
            }
        }
    }
}

/// `keres profile capture-logins NAME`: encrypt the running profile's login
/// state into its vault file.
pub fn capture_logins(ctx: &Ctx, name: &str) -> Result<(), CliError> {
    let format = ctx.format();
    let id = resolve_profile(ctx, name)?;
    let descriptor = ctx.core.profiles.get(&id)?;
    ctx.core.enterprise.guarded(
        "cli.profile.capture_logins",
        Permission::ProfileCredentials,
        Some(ResourceKind::Profile),
        Some(&id),
        || Ok::<(), KeresError>(()),
    )?;
    let (session_id, page_id) = live_session_page(ctx, &id, &descriptor.name)?;
    let result = ctx.core.automation.execute(AutomationRequest {
        session_id,
        action_id: None,
        operation: AutomationOperation::ExportStorageState { page_id },
    })?;
    let state: StorageStateModel = serde_json::from_value(result.data.unwrap_or_default())
        .map_err(|error| {
            CliError::from(
                KeresError::session_vault_corrupt("live state unreadable")
                    .with_context(error.to_string()),
            )
        })?;
    if state.cookies.is_empty() && state.origins.is_empty() {
        return Err(CliError::usage(format!(
            "no login state found in `{}` — log in inside the running browser first",
            descriptor.name
        )));
    }
    let password = password_from_env_or_stdin("Vault password (encrypts these logins): ")?;
    let vault = create_vault(&state, &vault_meta(ctx, &id)?, &password)?;
    let path = vault_path(ctx, &id);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|error| {
            CliError::from(
                KeresError::storage("unable to store the login vault")
                    .with_context(error.to_string()),
            )
        })?;
    }
    crate::storage::atomic_write(
        &path,
        serde_json::to_string_pretty(&vault)
            .map_err(|error| CliError::from(KeresError::internal(error.to_string())))?
            .as_bytes(),
    )?;
    let report = compatibility_report_with_counts(&vault, &state, &report_target(ctx, &id)?);
    print_report(
        format,
        "Captured logins for",
        &descriptor.name,
        &report,
        serde_json::json!({ "vault": path.display().to_string() }),
    );
    Ok(())
}

/// `keres profile inject-logins NAME`: decrypt the stored vault into the
/// running profile's live session.
pub fn inject_logins(ctx: &Ctx, name: &str) -> Result<(), CliError> {
    let format = ctx.format();
    let id = resolve_profile(ctx, name)?;
    let descriptor = ctx.core.profiles.get(&id)?;
    ctx.core.enterprise.guarded(
        "cli.profile.inject_logins",
        Permission::ProfileCredentials,
        Some(ResourceKind::Profile),
        Some(&id),
        || Ok::<(), KeresError>(()),
    )?;
    let path = vault_path(ctx, &id);
    let text = std::fs::read_to_string(&path).map_err(|_| {
        CliError::not_found(format!(
            "no login vault for `{}` — run `keres profile capture-logins \"{}\"` (or import a backup with logins) first",
            descriptor.name, descriptor.name
        ))
    })?;
    let vault: VaultFile = inspect_vault_text(&text).map_err(CliError::from)?;
    let password = password_from_env_or_stdin("Vault password (decrypts these logins): ")?;
    let state = open_vault(&vault, &password).map_err(CliError::from)?;
    let (session_id, page_id) = live_session_page(ctx, &id, &descriptor.name)?;
    let result = ctx.core.automation.execute(AutomationRequest {
        session_id,
        action_id: None,
        operation: AutomationOperation::ImportStorageState {
            page_id,
            state: state.clone(),
        },
    })?;
    let report = compatibility_report_with_counts(&vault, &state, &report_target(ctx, &id)?);
    print_report(
        format,
        "Injected logins into",
        &descriptor.name,
        &report,
        result.data.unwrap_or_default(),
    );
    Ok(())
}

/// Vault JSON to embed in a `.kprofile` v2 export. Prefers an explicit
/// `--from-state FILE` (a `storageState` JSON captured from a live browser);
/// otherwise bundles the profile's stored vault (created by capture-logins).
pub fn vault_json_for_export(
    ctx: &Ctx,
    profile_id: &str,
    profile_name: &str,
    from_state: Option<&str>,
) -> Result<String, CliError> {
    if let Some(state_file) = from_state {
        let text = std::fs::read_to_string(state_file)
            .map_err(|_| CliError::not_found(format!("state file `{state_file}` not found")))?;
        let state: StorageStateModel = serde_json::from_str(&text).map_err(|error| {
            CliError::usage(format!(
                "state file is not a storageState document: {error}"
            ))
        })?;
        if state.cookies.is_empty() && state.origins.is_empty() {
            return Err(CliError::usage(
                "state file holds no cookies or storage — nothing to encrypt",
            ));
        }
        let password = password_from_env_or_stdin("Vault password (encrypts these logins): ")?;
        let vault = create_vault(&state, &vault_meta(ctx, profile_id)?, &password)?;
        return serde_json::to_string_pretty(&vault)
            .map_err(|error| CliError::from(KeresError::internal(error.to_string())));
    }
    let path = vault_path(ctx, profile_id);
    std::fs::read_to_string(&path).map_err(|_| {
        CliError::usage(format!(
            "profile `{profile_name}` has no stored login vault — run `keres profile capture-logins \"{profile_name}\"` first (profile must be running), or pass `--from-state STATE.json`"
        ))
    })
    .and_then(|text| {
        // Validate structure now so a corrupt vault fails export, not import.
        inspect_vault_text(&text).map_err(CliError::from)?;
        Ok(text)
    })
}

/// Prompts for the export password used by `--from-state` flows that need to
/// re-encrypt (currently unused; kept as the single password funnel).
#[allow(dead_code)]
pub fn export_password() -> Result<Zeroizing<String>, CliError> {
    password_from_env_or_stdin("Vault password: ").map_err(CliError::from)
}
