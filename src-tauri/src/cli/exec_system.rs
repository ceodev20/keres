//! CLI system commands: status, doctor, logs, updates, backups, server,
//! MCP/gateway access, connectors, DWIM verbs, interactive menu (Stage 28).

use std::io::IsTerminal;

use crate::enterprise::{AuditResult, Permission, ResourceKind};
use crate::errors::KeresError;

use super::exec::Ctx;
use super::output::{confirm, print_json, print_success, print_table, CliError, OutputFormat};
use super::parser::{
    BackupCmd, ConnectorsCmd, GatewayCmd, GlobalFlags, KoofrCmd, McpCmd, ServerCmd, TaskCmd,
    UpdateCmd,
};
use super::resolve::resolve_id;

fn val(value: &impl serde::Serialize) -> serde_json::Value {
    serde_json::to_value(value).unwrap_or(serde_json::Value::Null)
}

// --- status / doctor -----------------------------------------------------------

pub fn status(ctx: &Ctx) -> Result<(), CliError> {
    let format = ctx.format();
    let profiles = ctx.core.profiles.list();
    let sessions = ctx.core.sessions.list_sessions();
    let runtimes = ctx.core.runtime.list_runtimes();
    let tasks = ctx.core.tasks.list().unwrap_or_default();
    let agents = ctx.core.agents.store_clone().list().unwrap_or_default();
    let auth = ctx.core.auth.status();
    let scheduled = tasks.iter().filter(|t| t.schedule.is_some()).count();
    match format {
        OutputFormat::Json => print_json(&serde_json::json!({
            "version": env!("CARGO_PKG_VERSION"),
            "plan": auth.plan,
            "signedIn": auth.signed_in,
            "profiles": profiles.len(),
            "sessions": sessions.len(),
            "runtimes": runtimes.len(),
            "agents": agents.len(),
            "tasks": tasks.len(),
            "scheduled": scheduled,
        })),
        OutputFormat::Table => {
            println!("Keres {} — all systems local.", env!("CARGO_PKG_VERSION"));
            println!(
                "Account:  {} ({})",
                auth.display_label.as_deref().unwrap_or("not signed in"),
                auth.plan
            );
            println!(
                "Profiles: {}   Sessions: {}   Runtimes: {}",
                profiles.len(),
                sessions.len(),
                runtimes.len()
            );
            println!(
                "Agents:   {}   Tasks: {} ({} scheduled)",
                agents.len(),
                tasks.len(),
                scheduled
            );
        }
    }
    Ok(())
}

pub fn doctor(ctx: &Ctx) -> Result<(), CliError> {
    let format = ctx.format();
    let mut checks: Vec<(String, bool, String)> = Vec::new();

    // 1. Storage directories exist and are writable.
    let probe = ctx.core.storage.data_dir.join(".cli-write-probe");
    let storage_ok = std::fs::write(&probe, b"ok")
        .and_then(|_| std::fs::remove_file(&probe))
        .is_ok();
    checks.push((
        "storage".to_string(),
        storage_ok,
        ctx.core.storage.data_dir.display().to_string(),
    ));

    // 2. Profiles readable.
    let profiles = ctx.core.profiles.list();
    let unreadable = profiles.iter().filter(|p| p.error.is_some()).count();
    checks.push((
        "profiles".to_string(),
        true,
        if unreadable == 0 {
            format!("{} readable", profiles.len())
        } else {
            format!("{} readable, {unreadable} with errors", profiles.len())
        },
    ));

    // 3. Engines discoverable.
    let engines = ctx.core.engines.descriptors();
    checks.push((
        "engines".to_string(),
        !engines.is_empty(),
        if engines.is_empty() {
            "none discovered — install one from the Desktop app".to_string()
        } else {
            format!("{} discovered", engines.len())
        },
    ));

    // 4. Account server reachable (remote mode only; best effort, short timeout).
    let backend = ctx.core.auth.backend_info();
    if let Some(url) = backend.url.clone() {
        let reachable = ureq::get(&format!("{url}/health"))
            .timeout(std::time::Duration::from_secs(8))
            .call()
            .map(|response| (200..300).contains(&response.status()))
            .unwrap_or(false);
        checks.push((
            "account server".to_string(),
            reachable,
            if reachable {
                url
            } else {
                format!("{url} unreachable — Keres keeps working offline with cached entitlements")
            },
        ));
    } else {
        checks.push((
            "account server".to_string(),
            true,
            "local-only mode".to_string(),
        ));
    }

    let all_ok = checks.iter().all(|(_, ok, _)| *ok);
    match format {
        OutputFormat::Json => print_json(
            &serde_json::to_value(
                checks
                    .iter()
                    .map(|(name, ok, detail)| {
                        serde_json::json!({ "check": name, "ok": ok, "detail": detail })
                    })
                    .collect::<Vec<_>>(),
            )
            .unwrap_or(serde_json::Value::Null),
        ),
        OutputFormat::Table => {
            for (name, ok, detail) in &checks {
                println!("{}  {name}: {detail}", if *ok { "ok  " } else { "FAIL" });
            }
            if all_ok {
                println!("Keres looks healthy.");
            } else {
                println!("Something needs attention above.");
            }
        }
    }
    Ok(())
}

// --- logs ------------------------------------------------------------------------

pub fn logs(
    ctx: &Ctx,
    profile: Option<&str>,
    agent: Option<&str>,
    task: Option<&str>,
    lines: usize,
) -> Result<(), CliError> {
    let dir = &ctx.core.storage.log_dir;
    let mut files: Vec<std::path::PathBuf> = std::fs::read_dir(dir)
        .map_err(|_| CliError::not_found(format!("no logs yet in {}", dir.display())))?
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.starts_with("keres.log"))
        })
        .collect();
    files.sort();
    if files.is_empty() {
        println!("No logs yet — launch Keres once to generate them.");
        return Ok(());
    }
    // Resolve filters to ids when possible so `--profile "Client A"` matches
    // `profile_9f3…` lines too; fall back to the raw text.
    let mut needles: Vec<String> = Vec::new();
    for query in [profile, agent, task].into_iter().flatten() {
        needles.push(query.to_lowercase());
    }
    let mut collected: Vec<String> = Vec::new();
    for file in &files {
        let bytes = std::fs::read(file).unwrap_or_default();
        let capped = if bytes.len() > 2_000_000 {
            &bytes[bytes.len() - 2_000_000..]
        } else {
            &bytes[..]
        };
        let text = String::from_utf8_lossy(capped);
        for line in text.lines() {
            if needles.is_empty()
                || needles
                    .iter()
                    .any(|needle| line.to_lowercase().contains(needle))
            {
                collected.push(line.to_string());
            }
        }
    }
    let take = lines.clamp(1, 2000);
    let start = collected.len().saturating_sub(take);
    for line in &collected[start..] {
        println!("{line}");
    }
    if collected.is_empty() {
        println!("(no matching log lines)");
    }
    Ok(())
}

// --- updates -----------------------------------------------------------------------

pub fn update(ctx: &Ctx, action: &UpdateCmd) -> Result<(), CliError> {
    let format = ctx.format();
    match action {
        UpdateCmd::Status => {
            let update = &ctx.core.config.update;
            let last_check = ctx.core.updates.last_check.read().unwrap().clone();
            let value = serde_json::json!({
                "currentVersion": ctx.core.updates.current_version(),
                "channel": update.channel,
                "enabled": update.enabled,
                "checkOnStartup": update.check_on_startup,
                "lastCheck": last_check,
            });
            match format {
                OutputFormat::Json => print_json(&value),
                OutputFormat::Table => {
                    println!("Version: {}", ctx.core.updates.current_version());
                    println!("Channel: {}", update.channel);
                    println!(
                        "Automatic updates: {}",
                        if update.enabled { "on" } else { "off" }
                    );
                    match &last_check {
                        Some(check) => println!(
                            "Last check: {}",
                            serde_json::to_string(&val(check)).unwrap_or_default()
                        ),
                        None => println!("Last check: never"),
                    }
                }
            }
            Ok(())
        }
        UpdateCmd::Check => {
            if !ctx.core.config.update.enabled {
                return Err(CliError::from(KeresError::update_not_configured()));
            }
            let feed = crate::updates::model::effective_feed_url(&ctx.core.config.update.feed_url);
            println!("Checking for updates…");
            let outcome = ctx.core.updates.check(&feed)?;
            print_success(format, "Update check complete.", val(&outcome));
            Ok(())
        }
        UpdateCmd::Install => {
            if !ctx.core.config.update.enabled {
                return Err(CliError::from(KeresError::update_not_configured()));
            }
            if !super::output::confirm(
                "Download, verify, and install the latest update now? Keres will exit for installation.",
                ctx.global.yes,
            )? {
                println!("Kept the current version.");
                return Ok(());
            }
            let feed = crate::updates::model::effective_feed_url(&ctx.core.config.update.feed_url);
            let outcome = ctx.core.updates.check(&feed)?;
            let info = match outcome {
                crate::updates::UpdateCheckOutcome::Available { info } => info,
                crate::updates::UpdateCheckOutcome::UpToDate { .. } => {
                    println!("Already up to date.");
                    return Ok(());
                }
            };
            let staged = ctx.core.updates.download_and_install(&info)?;
            println!("Update staged at {staged} — exiting for installation.");
            ctx.core.shutdown();
            std::process::exit(0);
        }
    }
}

// --- backups -------------------------------------------------------------------------
//
// Portable `.kprofile` files: a zip of one `profiles/<id>/` directory plus a
// manifest. The user owns the file — Keres never uploads it anywhere.

const BACKUP_FORMAT_VERSION: u32 = 1;
/// `.kprofile` v2 adds an encrypted login vault (`session.vault` at the
/// archive root, Stage 29 / ADR-035). v1 files (no vault) stay readable.
const BACKUP_FORMAT_VERSION_VAULT: u32 = 2;

fn backup_manifest(
    profile_id: &str,
    profile_name: &str,
    version: u32,
    has_vault: bool,
) -> serde_json::Value {
    serde_json::json!({
        "format": "kprofile",
        "version": version,
        "profileId": profile_id,
        "profileName": profile_name,
        "hasVault": has_vault,
        // Stage 30: every export carries `integrity.json` (SHA-256 per
        // archived file). Restores verify it when present; older Keres builds
        // simply skip the unknown entry, so the flag is forward-compatible.
        "integrity": true,
        "exportedAtMs": crate::runtime::model::now_millis(),
        "appVersion": env!("CARGO_PKG_VERSION"),
    })
}

fn sha256_hex_digest(digest: sha2::Sha256) -> String {
    use sha2::Digest as _;
    digest
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn zip_profile_dir(
    src: &std::path::Path,
    dest_file: &std::fs::File,
    manifest: &serde_json::Value,
    vault_json: Option<&str>,
) -> Result<(), KeresError> {
    use sha2::Digest as _;
    use std::io::{Read as _, Write as _};
    let mut zip = zip::ZipWriter::new(dest_file);
    let options = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    let manifest_text = serde_json::to_string_pretty(manifest)
        .map_err(|error| KeresError::internal(format!("backup manifest failed: {error}")))?;
    zip.start_file("manifest.json", options)
        .map_err(|error| KeresError::storage("backup failed").with_context(error.to_string()))?;
    zip.write_all(manifest_text.as_bytes())
        .map_err(|error| KeresError::storage("backup failed").with_context(error.to_string()))?;
    // Per-file integrity ledger, sealed as `integrity.json` at the end.
    let mut ledger: Vec<serde_json::Value> = Vec::new();
    // The vault travels as an opaque encrypted blob: Keres never inspects
    // its contents at export time.
    if let Some(vault) = vault_json {
        zip.start_file("session.vault", options).map_err(|error| {
            KeresError::storage("backup failed").with_context(error.to_string())
        })?;
        zip.write_all(vault.as_bytes()).map_err(|error| {
            KeresError::storage("backup failed").with_context(error.to_string())
        })?;
        let mut hasher = sha2::Sha256::new();
        hasher.update(vault.as_bytes());
        ledger.push(
            serde_json::json!({ "path": "session.vault", "sha256": sha256_hex_digest(hasher) }),
        );
    }
    let mut stack = vec![src.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let entries = std::fs::read_dir(&dir).map_err(|error| {
            KeresError::storage("backup failed").with_context(error.to_string())
        })?;
        for entry in entries.flatten() {
            let path = entry.path();
            let relative = path
                .strip_prefix(src)
                .map_err(|error| KeresError::internal(format!("backup path error: {error}")))?;
            let name = format!(
                "profile/{}",
                relative.display().to_string().replace('\\', "/")
            );
            if path.is_dir() {
                zip.add_directory(name, options).map_err(|error| {
                    KeresError::storage("backup failed").with_context(error.to_string())
                })?;
                stack.push(path);
            } else {
                zip.start_file(&name, options).map_err(|error| {
                    KeresError::storage("backup failed").with_context(error.to_string())
                })?;
                // Streamed with an incremental hash: browser-data files can be
                // large, and export must never buffer a whole file in memory.
                let mut source = std::fs::File::open(&path).map_err(|error| {
                    KeresError::storage("backup failed").with_context(error.to_string())
                })?;
                let mut hasher = sha2::Sha256::new();
                let mut buffer = [0u8; 65536];
                loop {
                    let read = source.read(&mut buffer).map_err(|error| {
                        KeresError::storage("backup failed").with_context(error.to_string())
                    })?;
                    if read == 0 {
                        break;
                    }
                    hasher.update(&buffer[..read]);
                    zip.write_all(&buffer[..read]).map_err(|error| {
                        KeresError::storage("backup failed").with_context(error.to_string())
                    })?;
                }
                ledger
                    .push(serde_json::json!({ "path": name, "sha256": sha256_hex_digest(hasher) }));
            }
        }
    }
    ledger.sort_by(|a, b| a["path"].as_str().cmp(&b["path"].as_str()));
    let integrity_text = serde_json::to_string_pretty(&serde_json::json!({ "files": ledger }))
        .map_err(|error| KeresError::internal(format!("backup integrity failed: {error}")))?;
    zip.start_file("integrity.json", options)
        .map_err(|error| KeresError::storage("backup failed").with_context(error.to_string()))?;
    zip.write_all(integrity_text.as_bytes())
        .map_err(|error| KeresError::storage("backup failed").with_context(error.to_string()))?;
    zip.finish()
        .map_err(|error| KeresError::storage("backup failed").with_context(error.to_string()))?;
    Ok(())
}

/// Shared by `backup create` and `profile export`. `vault_json` carries an
/// already-encrypted session vault (Stage 29); `None` keeps the v1 format.
pub fn backup_create_for(
    ctx: &Ctx,
    profile_id: &str,
    dest: &str,
    vault_json: Option<String>,
) -> Result<(), CliError> {
    let descriptor = ctx.core.profiles.get(profile_id)?;
    if descriptor.runtime_id.is_some() {
        return Err(CliError::usage(format!(
            "stop `{}` first — live browser data cannot be backed up consistently (`keres profile stop \"{}\"`",
            descriptor.name, descriptor.name
        )));
    }
    let src = ctx.core.storage.profiles_dir.join(profile_id);
    if !src.is_dir() {
        return Err(CliError::not_found(format!(
            "profile data for `{}` is missing",
            descriptor.name
        )));
    }
    if std::path::Path::new(dest).exists()
        && !ctx.global.yes
        && !super::output::confirm(&format!("Overwrite existing file {dest}?"), false)?
    {
        println!("Backup cancelled.");
        return Ok(());
    }
    let file = std::fs::File::create(dest).map_err(|error| {
        CliError::from(
            KeresError::storage("unable to create backup file").with_context(error.to_string()),
        )
    })?;
    let has_vault = vault_json.is_some();
    let version = if has_vault {
        BACKUP_FORMAT_VERSION_VAULT
    } else {
        BACKUP_FORMAT_VERSION
    };
    zip_profile_dir(
        &src,
        &file,
        &backup_manifest(&descriptor.id, &descriptor.name, version, has_vault),
        vault_json.as_deref(),
    )?;
    Ok(())
}

/// Shared by `backup restore` and `profile import`.
///
/// Thin CLI shell over [`crate::backup::single::restore_single_profile`]:
/// identical behavior and messages, historical exit codes preserved
/// (missing file → NotFound, existing target → usage error).
pub fn backup_restore_file(ctx: &Ctx, file: &str, name_as: Option<&str>) -> Result<(), CliError> {
    let format = ctx.format();
    let peek = match crate::backup::peek_archive(file) {
        Ok(peek) => peek,
        Err(error) if error.code == "BACKUP_NOT_FOUND" => {
            return Err(CliError::not_found(format!(
                "backup file `{file}` not found"
            )));
        }
        Err(error) => return Err(CliError::from(error)),
    };
    if peek.format != crate::backup::KPROFILE_FORMAT {
        return Err(CliError::from(KeresError::profile_data_corrupted(
            "not a Keres profile backup",
        )));
    }
    if let Some(id) = peek.profile_id.as_deref() {
        if ctx.core.storage.profiles_dir.join(id).exists() {
            return Err(CliError::usage(format!(
                "profile `{id}` already exists here — delete it first or restore on another machine"
            )));
        }
    }
    let report = crate::backup::restore_single_profile(
        &ctx.core.storage,
        &ctx.core.profiles,
        &ctx.core.enterprise,
        &ctx.core.environments,
        file,
        name_as,
    )
    .map_err(CliError::from)?;
    let mut message = format!("Restored profile `{}`.", report.profile_name);
    let mut vault_json = serde_json::Value::Null;
    if let Some(vault) = report.vault.as_ref() {
        message.push_str(&format!(
            " Encrypted logins from {} (appears as {}) travel with it — run `inject-logins` after launch.",
            vault.vault_profile, vault.vault_target_os
        ));
        vault_json = serde_json::json!({
            "vaultProfile": vault.vault_profile,
            "vaultTargetOs": vault.vault_target_os,
            "vaultEngine": vault.vault_engine,
            "warnings": vault.warnings,
        });
    }
    print_success(
        format,
        &message,
        serde_json::json!({ "profile": report.profile_id, "name": report.profile_name, "vault": vault_json }),
    );
    Ok(())
}

pub fn backup(ctx: &Ctx, action: &BackupCmd) -> Result<(), CliError> {
    let format = ctx.format();
    match action {
        BackupCmd::Create { profile, output } => {
            let pairs: Vec<(String, String)> = ctx
                .core
                .profiles
                .list()
                .into_iter()
                .map(|d| (d.id, d.name))
                .collect();
            let id = resolve_id(profile, &pairs, "profile")?;
            let descriptor = ctx.core.profiles.get(&id)?;
            let dest = output
                .clone()
                .unwrap_or_else(|| format!("{}.kprofile", descriptor.name));
            backup_create_for(ctx, &id, &dest, None)?;
            print_success(
                format,
                &format!("Backed up `{}` to {dest}.", descriptor.name),
                serde_json::json!({ "profile": id, "file": dest }),
            );
            Ok(())
        }
        BackupCmd::Restore {
            file,
            name_as,
            only,
            exclude,
            replace,
        } => match workspace_archive_format(file) {
            Some(kind) if kind == crate::backup::BACKUP_FORMAT => backup_workspace_restore(
                ctx,
                file,
                only.as_deref(),
                exclude.as_deref(),
                *replace,
                name_as.as_deref(),
            ),
            _ => {
                if only.is_some() || exclude.is_some() || *replace {
                    return Err(CliError::usage(
                            "--only/--exclude/--replace are workspace-backup (.kbackup) options; this is a single-profile (.kprofile) backup",
                        ));
                }
                backup_restore_file(ctx, file, name_as.as_deref())
            }
        },
        BackupCmd::Workspace {
            profiles,
            no_agents,
            no_tasks,
            no_config,
            no_enterprise,
            include_recordings,
            output,
            encrypt,
        } => backup_workspace_create(
            ctx,
            profiles,
            *no_agents,
            *no_tasks,
            *no_config,
            *no_enterprise,
            *include_recordings,
            output.as_deref(),
            *encrypt,
        ),
        BackupCmd::Inspect { file } => backup_workspace_inspect(ctx, file),
        BackupCmd::Verify { file } => backup_workspace_verify(ctx, file),
        BackupCmd::History => backup_workspace_history(ctx),
        BackupCmd::List { dir } => {
            let search = dir.clone().unwrap_or_else(|| ".".to_string());
            let entries = std::fs::read_dir(&search)
                .map_err(|_| CliError::not_found(format!("cannot read directory `{search}`")))?;
            let mut rows: Vec<Vec<String>> = Vec::new();
            let mut json: Vec<serde_json::Value> = Vec::new();
            for entry in entries.flatten() {
                let path = entry.path();
                let extension = path.extension().and_then(|e| e.to_str()).unwrap_or("");
                if extension != "kprofile" && extension != "kbackup" {
                    continue;
                }
                let manifest = read_archive_manifest(&path);
                let kind = manifest
                    .get("format")
                    .and_then(|v| v.as_str())
                    .unwrap_or("?");
                if kind == crate::backup::BACKUP_FORMAT {
                    let scope_profiles = manifest
                        .get("scope")
                        .and_then(|s| s.get("profiles"))
                        .and_then(|p| p.as_array())
                        .map(|a| a.len())
                        .unwrap_or(0);
                    let flags = if manifest
                        .get("encrypted")
                        .and_then(|v| v.as_bool())
                        .unwrap_or(false)
                    {
                        "encrypted".to_string()
                    } else {
                        "-".to_string()
                    };
                    rows.push(vec![
                        path.display().to_string(),
                        "workspace".to_string(),
                        format!("{scope_profiles} profile(s)"),
                        flags,
                    ]);
                } else {
                    rows.push(vec![
                        path.display().to_string(),
                        "profile".to_string(),
                        manifest
                            .get("profileName")
                            .and_then(|v| v.as_str())
                            .unwrap_or("?")
                            .to_string(),
                        if manifest
                            .get("hasVault")
                            .and_then(|v| v.as_bool())
                            .unwrap_or(false)
                        {
                            "vault".to_string()
                        } else if manifest
                            .get("integrity")
                            .and_then(|v| v.as_bool())
                            .unwrap_or(false)
                        {
                            "integrity".to_string()
                        } else {
                            "-".to_string()
                        },
                    ]);
                }
                json.push(serde_json::json!({
                    "file": path.display().to_string(),
                    "manifest": manifest,
                }));
            }
            match format {
                OutputFormat::Json => print_json(&serde_json::Value::Array(json)),
                OutputFormat::Table => print_table(&["FILE", "KIND", "CONTENTS", "FLAGS"], &rows),
            }
            Ok(())
        }
    }
}

// --- Koofr backup sync (Stage 29 setup surface) ---------------------------------

/// Manual Koofr sync over the same [`crate::koofr::KoofrManager`] the Desktop
/// Settings card uses: same keyring account, same WebDAV backend. Sync
/// actions are Pro-or-grandfathered per command (ADR-038); status and
/// disconnect stay ungated.
fn koofr_manager(ctx: &Ctx) -> crate::koofr::KoofrManager {
    crate::koofr::KoofrManager::new(
        ctx.core.storage.clone(),
        std::sync::Arc::new(crate::network::credential_store::KeyringCredentialStore)
            as std::sync::Arc<dyn crate::network::credential_store::CredentialStore>,
    )
}

/// `KOOFR_APP_PASSWORD` when set and non-empty, otherwise an interactive
/// stdin prompt — never a CLI flag (same precedent as
/// `KERES_BACKUP_PASSWORD`).
fn koofr_app_password() -> Result<String, CliError> {
    if let Ok(from_env) = std::env::var("KOOFR_APP_PASSWORD") {
        if !from_env.trim().is_empty() {
            return Ok(from_env);
        }
    }
    crate::backup::password::read_password_stdin("Koofr app password: ")
        .map_err(CliError::from)
        .map(|password| password.to_string())
}

/// ADR-038: Koofr sync is Pro; a pre-existing link keeps working. The link
/// check is local keyring state — no network, so offline use is unaffected.
fn require_koofr_sync(ctx: &Ctx, manager: &crate::koofr::KoofrManager) -> Result<(), CliError> {
    let linked = manager
        .status()
        .map(|status| status.connected)
        .unwrap_or(false);
    ctx.core
        .auth
        .require_feature_or_grandfathered(crate::auth::Feature::Sync, linked)
        .map_err(CliError::from)
}

pub fn koofr(ctx: &Ctx, action: &KoofrCmd) -> Result<(), CliError> {
    let format = ctx.format();
    let manager = koofr_manager(ctx);
    match action {
        KoofrCmd::Status => {
            let status = manager.status().map_err(CliError::from)?;
            match format {
                OutputFormat::Json => print_json(&val(&status)),
                OutputFormat::Table => match status.email {
                    Some(email) if status.connected => {
                        println!("Connected to Koofr as {email}.");
                    }
                    _ => println!("Not connected — run `keres koofr connect you@example.com`."),
                },
            }
            Ok(())
        }
        KoofrCmd::Connect { email } => {
            // ADR-038 D1/D2: a new link — Pro only.
            ctx.core
                .auth
                .require_feature(crate::auth::Feature::Sync)
                .map_err(CliError::from)?;
            let password = koofr_app_password()?;
            let status = manager.connect(email, &password).map_err(CliError::from)?;
            print_success(
                format,
                &format!(
                    "Connected to Koofr as {}.",
                    status.email.as_deref().unwrap_or(email)
                ),
                val(&status),
            );
            Ok(())
        }
        KoofrCmd::Disconnect => {
            manager.disconnect().map_err(CliError::from)?;
            print_success(
                format,
                "Forgot the Koofr account.",
                serde_json::json!({ "connected": false }),
            );
            Ok(())
        }
        KoofrCmd::Test => {
            require_koofr_sync(ctx, &manager)?;
            let report = manager.test_connection().map_err(CliError::from)?;
            print_success(
                format,
                &format!(
                    "Koofr reachable ({} remote backup(s)).",
                    report.remote_files
                ),
                val(&report),
            );
            Ok(())
        }
        KoofrCmd::List => {
            require_koofr_sync(ctx, &manager)?;
            let files = manager.list_backups().map_err(CliError::from)?;
            match format {
                OutputFormat::Json => {
                    print_json(&serde_json::Value::Array(files.iter().map(val).collect()))
                }
                OutputFormat::Table => {
                    if files.is_empty() {
                        println!("Nothing stored yet — `keres koofr upload FILE` first.");
                    } else {
                        print_table(
                            &["NAME", "BYTES"],
                            &files
                                .iter()
                                .map(|file| vec![file.name.clone(), file.size.to_string()])
                                .collect::<Vec<_>>(),
                        );
                    }
                }
            }
            Ok(())
        }
        KoofrCmd::Upload { file } => {
            require_koofr_sync(ctx, &manager)?;
            let result = manager
                .upload_file(std::path::Path::new(file))
                .map_err(CliError::from)?;
            print_success(
                format,
                &format!("Uploaded {} ({} bytes).", result.name, result.bytes),
                val(&result),
            );
            Ok(())
        }
        KoofrCmd::Download { name, output } => {
            require_koofr_sync(ctx, &manager)?;
            let dest = crate::backup::ensure_extension(output.as_deref().unwrap_or(name.trim()));
            let path = manager
                .download_file(name, std::path::Path::new(&dest))
                .map_err(CliError::from)?;
            print_success(
                format,
                &format!(
                    "Downloaded {name} to {} — restore it with `keres backup restore`.",
                    path.display()
                ),
                serde_json::json!({ "name": name, "file": path.display().to_string() }),
            );
            Ok(())
        }
        KoofrCmd::Delete { name } => {
            require_koofr_sync(ctx, &manager)?;
            if ctx.global.dry_run {
                print_success(
                    format,
                    &format!("Would delete {name} from Koofr."),
                    serde_json::json!({ "dryRun": true, "name": name }),
                );
                return Ok(());
            }
            // Deleting is the one irreversible thing on the shelf: ask.
            if !confirm(
                &format!("Delete {name} from your Koofr backup folder?"),
                ctx.global.yes,
            )? {
                println!("Delete cancelled.");
                return Ok(());
            }
            let removed = manager.delete_backup(name).map_err(CliError::from)?;
            print_success(
                format,
                &format!("Deleted {name} from Koofr."),
                serde_json::json!({ "name": name, "deleted": removed }),
            );
            Ok(())
        }
        KoofrCmd::BackupNow { encrypt } => {
            require_koofr_sync(ctx, &manager)?;
            if ctx.global.dry_run {
                print_success(
                    format,
                    &format!("Would back up the full workspace to Koofr (encrypted: {encrypt})."),
                    serde_json::json!({ "dryRun": true, "encrypt": encrypt }),
                );
                return Ok(());
            }
            let password = if *encrypt {
                Some(
                    crate::backup::password::password_from_env_or_stdin("Backup password: ")
                        .map_err(CliError::from)?,
                )
            } else {
                None
            };
            let stamp = crate::runtime::model::now_millis();
            let staged = manager.staging_file(&format!("backup-{stamp}.kbackup"));
            let options = crate::backup::CreateOptions {
                encrypt: *encrypt,
                ..crate::backup::CreateOptions::all()
            };
            let create = || {
                workspace_manager(ctx).create_workspace_staging(
                    &staged,
                    &options,
                    &live_profile_ids(ctx),
                    password.as_ref().map(|p| p.as_str()),
                )
            };
            let result = match create() {
                Ok(_) => manager.upload_file(&staged),
                Err(error) => Err(error),
            };
            let _ = std::fs::remove_file(&staged);
            let result = result.map_err(CliError::from)?;
            print_success(
                format,
                &format!(
                    "Backed up the workspace to Koofr as {} ({} bytes).",
                    result.name, result.bytes
                ),
                val(&result),
            );
            Ok(())
        }
    }
}

/// Reads an archive's `manifest.json` as untrusted JSON (never fails: missing
/// or invalid manifests become Null so `list` stays total).
fn read_archive_manifest(path: &std::path::Path) -> serde_json::Value {
    std::fs::File::open(path)
        .ok()
        .and_then(|f| zip::ZipArchive::new(f).ok())
        .and_then(|mut archive| {
            use std::io::Read as _;
            archive.by_name("manifest.json").ok().and_then(|mut entry| {
                if entry.size() > 16 * 1024 * 1024 {
                    return None;
                }
                let mut text = String::new();
                entry.read_to_string(&mut text).ok()?;
                serde_json::from_str::<serde_json::Value>(&text).ok()
            })
        })
        .unwrap_or(serde_json::Value::Null)
}

/// The workspace/screening gate for `restore`: `Some("kbackup")` routes to
/// the Stage 30 engine, anything else keeps the legacy `.kprofile` path.
fn workspace_archive_format(file: &str) -> Option<String> {
    read_archive_manifest(std::path::Path::new(file))
        .get("format")
        .and_then(|v| v.as_str())
        .map(str::to_string)
}

// --- workspace backups (Stage 30) --------------------------------------------

fn workspace_manager(ctx: &Ctx) -> crate::backup::BackupManager {
    crate::backup::BackupManager::new(ctx.core.storage.clone())
}

fn profile_pairs(ctx: &Ctx) -> Vec<(String, String)> {
    ctx.core
        .profiles
        .list()
        .into_iter()
        .map(|d| (d.id, d.name))
        .collect()
}

fn live_profile_ids(ctx: &Ctx) -> Vec<String> {
    ctx.core
        .profiles
        .list()
        .into_iter()
        .filter(|d| d.runtime_id.is_some())
        .map(|d| d.id)
        .collect()
}

#[allow(clippy::too_many_arguments)]
fn backup_workspace_create(
    ctx: &Ctx,
    profiles: &[String],
    no_agents: bool,
    no_tasks: bool,
    no_config: bool,
    no_enterprise: bool,
    include_recordings: bool,
    output: Option<&str>,
    encrypt: bool,
) -> Result<(), CliError> {
    use crate::backup::CreateOptions;
    let format = ctx.format();
    let pairs = profile_pairs(ctx);
    let mut profile_ids: Vec<String> = Vec::new();
    for query in profiles {
        profile_ids.push(resolve_id(query, &pairs, "profile")?);
    }
    profile_ids.sort();
    profile_ids.dedup();
    let options = CreateOptions {
        profile_ids: if profile_ids.is_empty() {
            None
        } else {
            Some(profile_ids.clone())
        },
        include_agents: !no_agents,
        include_tasks: !no_tasks,
        include_config: !no_config,
        include_enterprise: !no_enterprise,
        include_recordings,
        encrypt,
    };
    options.validate().map_err(CliError::from)?;
    if ctx.global.dry_run {
        let scope = if profile_ids.is_empty() {
            "every profile".to_string()
        } else {
            format!("{} profile(s)", profile_ids.len())
        };
        print_success(
            format,
            &format!(
                "Would back up {scope} (agents: {}, tasks: {}, config: {}, enterprise: {}, recordings: {}, encrypted: {encrypt}).",
                !no_agents, !no_tasks, !no_config, !no_enterprise, include_recordings
            ),
            serde_json::json!({ "dryRun": true, "profiles": profile_ids, "encrypt": encrypt }),
        );
        return Ok(());
    }
    let password = if encrypt {
        Some(
            crate::backup::password::password_from_env_or_stdin("Backup password: ")
                .map_err(CliError::from)?,
        )
    } else {
        None
    };
    let dest = crate::backup::ensure_extension(output.unwrap_or("keres-backup.kbackup"));
    if std::path::Path::new(&dest).exists()
        && !confirm(
            &format!("Overwrite existing backup {dest}?"),
            ctx.global.yes,
        )?
    {
        println!("Backup cancelled.");
        return Ok(());
    }
    let entry = workspace_manager(ctx)
        .create_workspace(
            std::path::Path::new(&dest),
            &options,
            &live_profile_ids(ctx),
            password.as_ref().map(|p| p.as_str()),
        )
        .map_err(CliError::from)?;
    print_success(
        format,
        &format!(
            "Backed up {} profile(s), {} file(s) ({}) to {dest}{}.",
            entry.profiles,
            entry.files,
            crate::profile::housekeeping::format_bytes(entry.total_plain_bytes),
            if entry.encrypted { " (encrypted)" } else { "" },
        ),
        serde_json::to_value(&entry).unwrap_or(serde_json::Value::Null),
    );
    Ok(())
}

fn backup_workspace_inspect(ctx: &Ctx, file: &str) -> Result<(), CliError> {
    let format = ctx.format();
    let report = workspace_manager(ctx)
        .inspect(std::path::Path::new(file))
        .map_err(CliError::from)?;
    match format {
        OutputFormat::Json => {
            print_json(&serde_json::to_value(&report).unwrap_or(serde_json::Value::Null))
        }
        OutputFormat::Table => {
            println!(
                "Backup {} (Keres {}, {}):",
                report.backup_id, report.app_version, file
            );
            println!(
                "  Profiles:    {}",
                if report.profiles.is_empty() {
                    "(none)".to_string()
                } else {
                    report.profiles.join(", ")
                }
            );
            println!(
                "  Agents: {}   Tasks: {}   Config: {}   Enterprise: {}   Recordings: {}",
                report.agents, report.tasks, report.config, report.enterprise, report.recordings
            );
            println!(
                "  Files: {}   Size: {}   Encrypted: {}",
                report.file_count,
                crate::profile::housekeeping::format_bytes(report.total_plain_bytes),
                report.encrypted
            );
            for warning in &report.warnings {
                println!("  ! {warning}");
            }
        }
    }
    Ok(())
}

fn backup_workspace_verify(ctx: &Ctx, file: &str) -> Result<(), CliError> {
    let format = ctx.format();
    let report = workspace_manager(ctx)
        .verify(std::path::Path::new(file))
        .map_err(CliError::from)?;
    if report.valid {
        print_success(
            format,
            &format!(
                "Backup {} is valid ({} file(s) checked).",
                report.backup_id, report.checked_files
            ),
            serde_json::to_value(&report).unwrap_or(serde_json::Value::Null),
        );
        Ok(())
    } else {
        match format {
            OutputFormat::Json => {
                print_json(&serde_json::to_value(&report).unwrap_or(serde_json::Value::Null))
            }
            OutputFormat::Table => {
                println!("Backup {} is INVALID:", report.backup_id);
                for failure in &report.failures {
                    println!("  x {failure}");
                }
            }
        }
        Err(CliError::from(KeresError::backup_corrupted(format!(
            "{} check(s) failed",
            report.failures.len()
        ))))
    }
}

fn backup_workspace_history(ctx: &Ctx) -> Result<(), CliError> {
    let format = ctx.format();
    let history = workspace_manager(ctx)
        .list_history()
        .map_err(CliError::from)?;
    match format {
        OutputFormat::Json => {
            print_json(&serde_json::to_value(&history).unwrap_or(serde_json::Value::Null))
        }
        OutputFormat::Table => {
            let rows: Vec<Vec<String>> = history
                .iter()
                .map(|entry| {
                    vec![
                        entry.backup_id.clone(),
                        entry.profiles.to_string(),
                        entry.files.to_string(),
                        crate::profile::housekeeping::format_bytes(entry.total_plain_bytes),
                        if entry.encrypted {
                            "yes".to_string()
                        } else {
                            "no".to_string()
                        },
                        entry.destination.clone(),
                    ]
                })
                .collect();
            print_table(
                &["BACKUP", "PROFILES", "FILES", "SIZE", "ENC", "FILE"],
                &rows,
            );
        }
    }
    Ok(())
}

fn backup_workspace_restore(
    ctx: &Ctx,
    file: &str,
    only: Option<&str>,
    exclude: Option<&str>,
    replace: bool,
    name_as: Option<&str>,
) -> Result<(), CliError> {
    use crate::backup::{parse_selector_list, RestoreOptions};
    let format = ctx.format();
    let only = parse_selector_list(only).map_err(CliError::from)?;
    let exclude = parse_selector_list(exclude).map_err(CliError::from)?;
    // Peek first: dry runs and password prompts both need the manifest, and a
    // non-workspace file here is a usage error, not corruption.
    let inspect = workspace_manager(ctx)
        .inspect(std::path::Path::new(file))
        .map_err(CliError::from)?;
    if ctx.global.dry_run {
        print_success(
            format,
            &format!(
                "Would restore backup {} ({} profile(s), agents: {}, tasks: {}, config: {}, enterprise: {}).",
                inspect.backup_id,
                inspect.profiles.len(),
                inspect.agents,
                inspect.tasks,
                inspect.config,
                inspect.enterprise
            ),
            serde_json::json!({ "dryRun": true, "backup": inspect.backup_id }),
        );
        return Ok(());
    }
    if replace
        && !confirm(
            "Replace conflicting profiles, agents, tasks, and settings with the backup contents?",
            ctx.global.yes,
        )?
    {
        println!("Restore cancelled.");
        return Ok(());
    }
    let password = if inspect.encrypted {
        Some(
            crate::backup::password::password_from_env_or_stdin("Backup password: ")
                .map_err(CliError::from)?,
        )
    } else {
        None
    };
    let options = RestoreOptions {
        only,
        exclude,
        replace,
        rename_profile_to: name_as.map(str::to_string),
    };
    let report = workspace_manager(ctx)
        .restore(
            std::path::Path::new(file),
            &options,
            password.as_ref().map(|p| p.as_str()),
        )
        .map_err(CliError::from)?;
    // Adopt restored profiles into the ownership registry and validate them
    // through the real manager (mirrors the `.kprofile` restore contract: a
    // corrupt restore never leaves a half-restored profile behind).
    if !report.restored_profiles.is_empty() {
        let _ = ctx
            .core
            .enterprise
            .adopt_profiles(&report.restored_profiles);
        for id in &report.restored_profiles {
            if let Err(error) = ctx.core.profiles.get(id) {
                for stale in &report.restored_profiles {
                    let _ = ctx.core.profiles.delete(stale, true);
                }
                return Err(CliError::from(error));
            }
        }
    }
    let mut human = format!("Restored backup {}.", inspect.backup_id);
    if !report.restored_profiles.is_empty() {
        human.push_str(&format!(
            " Profiles: {}.",
            report.restored_profiles.join(", ")
        ));
    }
    if !report.skipped_existing.is_empty() {
        human.push_str(&format!(
            " Skipped (already exist, pass --replace to overwrite): {}.",
            report.skipped_existing.join(", ")
        ));
    }
    if !report.needs_reauth.is_empty() {
        human.push_str(" Re-enter credentials for proxy/provider access after restore.");
    }
    print_success(
        format,
        &human,
        serde_json::to_value(&report).unwrap_or(serde_json::Value::Null),
    );
    Ok(())
}

// --- server ----------------------------------------------------------------------

pub fn server(ctx: &Ctx, action: &ServerCmd) -> Result<(), CliError> {
    match action {
        ServerCmd::Status => {
            let mcp = ctx.core.mcp.status(&ctx.core.config);
            let gateway = ctx.core.gateway.status(&ctx.core.config);
            match ctx.format() {
                OutputFormat::Json => print_json(&serde_json::json!({
                    "version": env!("CARGO_PKG_VERSION"),
                    "runtimes": ctx.core.runtime.list_runtimes().len(),
                    "sessions": ctx.core.sessions.list_sessions().len(),
                    "mcp": val(&mcp),
                    "gateway": val(&gateway),
                })),
                OutputFormat::Table => {
                    println!("Keres {} headless core: running.", env!("CARGO_PKG_VERSION"));
                    println!(
                        "Runtimes: {}   Sessions: {}",
                        ctx.core.runtime.list_runtimes().len(),
                        ctx.core.sessions.list_sessions().len()
                    );
                    println!("AI access:  {}", serde_json::to_string(&val(&mcp)).unwrap_or_default());
                    println!("Dev access: {}", serde_json::to_string(&val(&gateway)).unwrap_or_default());
                }
            }
            Ok(())
        }
        // Long-running headless daemons arrive with Stage 31 (cloud
        // execution). Saying so honestly beats faking a daemon that dies
        // with the command (AGENTS.md §48).
        ServerCmd::Start | ServerCmd::Stop | ServerCmd::Restart => Err(CliError::unsupported(
            "Running Keres as a background service",
            "manage the Desktop app for now — `keres server status` already reports headless health.",
        )),
    }
}

// --- MCP / gateway ------------------------------------------------------------------

fn guard_security(ctx: &Ctx, action: &'static str) -> Result<(), CliError> {
    ctx.core
        .enterprise
        .enforce_local(Permission::SecurityManage, None)
        .map_err(|error| {
            ctx.core.enterprise.record_event(
                action,
                None,
                None,
                AuditResult::Denied,
                Some(error.message.clone()),
            );
            CliError::from(error)
        })
}

pub fn mcp(ctx: &Ctx, action: &McpCmd) -> Result<(), CliError> {
    match action {
        McpCmd::Status => {
            let dto = ctx.core.mcp.status(&ctx.core.config);
            match ctx.format() {
                OutputFormat::Json => print_json(&val(&dto)),
                OutputFormat::Table => {
                    println!(
                        "{}",
                        serde_json::to_string_pretty(&val(&dto)).unwrap_or_default()
                    );
                }
            }
            Ok(())
        }
        McpCmd::RotateToken { reveal } => {
            guard_security(ctx, "cli.mcp_rotate_token")?;
            if super::output::confirm(
                "Rotate the AI-access token? Connected AI clients stop working until updated.",
                ctx.global.yes,
            )? {
                let rotated = ctx.core.mcp.tokens.rotate()?;
                ctx.core.enterprise.record_event(
                    "cli.mcp_rotate_token",
                    None,
                    None,
                    AuditResult::Allowed,
                    None,
                );
                if *reveal {
                    println!("New token (copy it now — it is never shown again):");
                    println!("{rotated}");
                } else {
                    println!("Token rotated. Pass --reveal to display the new value once.");
                }
            } else {
                println!("Kept the current token.");
            }
            Ok(())
        }
    }
}

pub fn gateway(ctx: &Ctx, action: &GatewayCmd) -> Result<(), CliError> {
    match action {
        GatewayCmd::Status => {
            let dto = ctx.core.gateway.status(&ctx.core.config);
            match ctx.format() {
                OutputFormat::Json => print_json(&val(&dto)),
                OutputFormat::Table => {
                    println!(
                        "{}",
                        serde_json::to_string_pretty(&val(&dto)).unwrap_or_default()
                    );
                }
            }
            Ok(())
        }
        GatewayCmd::RotateToken { reveal } => {
            guard_security(ctx, "cli.gateway_rotate_token")?;
            if super::output::confirm(
                "Rotate the developer-access token? Connected Playwright clients stop working until updated.",
                ctx.global.yes,
            )? {
                let rotated = ctx.core.gateway.tokens.rotate()?;
                ctx.core.enterprise.record_event(
                    "cli.gateway_rotate_token",
                    None,
                    None,
                    AuditResult::Allowed,
                    None,
                );
                if *reveal {
                    println!("New token (copy it now — it is never shown again):");
                    println!("{rotated}");
                } else {
                    println!("Token rotated. Pass --reveal to display the new value once.");
                }
            } else {
                println!("Kept the current token.");
            }
            Ok(())
        }
        GatewayCmd::Token => {
            // Reveal WITHOUT rotating: reading the token must not
            // disconnect a client that already has it.
            guard_security(ctx, "cli.gateway_reveal_token")?;
            let token = ctx.core.gateway.tokens.token().map_err(CliError::from)?;
            ctx.core.enterprise.record_event(
                "cli.gateway_reveal_token",
                None,
                None,
                AuditResult::Allowed,
                None,
            );
            println!("{token}");
            Ok(())
        }
        GatewayCmd::Serve => {
            // Headless Keres as a backend for automation: the gateway stays
            // up, the desktop app does not have to be open. This is what
            // makes a Playwright script work from CI or a shell, with
            // Keres still owning the profile, the session, and the audit
            // trail.
            let url = ctx.core.gateway.url().unwrap_or_default();
            println!("Keres gateway listening on {url}");
            println!("Connect with: KERES_GATEWAY_ENDPOINT={url} KERES_GATEWAY_TOKEN=<token>");
            println!("Press Ctrl+C to stop.");
            // Stay up until the process is interrupted; the Core owns the
            // listeners, so dropping it stops the gateway cleanly.
            loop {
                std::thread::sleep(std::time::Duration::from_secs(3600));
            }
        }
    }
}

// --- connectors ------------------------------------------------------------------------

pub fn connectors(ctx: &Ctx, action: &ConnectorsCmd) -> Result<(), CliError> {
    let format = ctx.format();
    match action {
        ConnectorsCmd::Status => {
            let dto = ctx.core.composio.status();
            match format {
                OutputFormat::Json => print_json(&val(&dto)),
                OutputFormat::Table => {
                    println!(
                        "{}",
                        serde_json::to_string_pretty(&val(&dto)).unwrap_or_default()
                    );
                }
            }
            // Also show connected accounts — the thing users actually check.
            let accounts = ctx.core.enterprise.guarded(
                "cli.connector.accounts",
                Permission::ConnectorRead,
                None,
                None,
                || ctx.core.composio.list_accounts(),
            )?;
            if !accounts.is_empty() && matches!(format, OutputFormat::Table) {
                println!("Connected accounts:");
                for account in &accounts {
                    println!("  {} ({})", account.id, account.toolkit);
                }
            }
            Ok(())
        }
        ConnectorsCmd::Connect {
            service,
            account: _,
        } => {
            if service.trim().is_empty() || service.len() > 160 {
                return Err(CliError::usage(
                    "choose a service (e.g. `keres connectors connect slack`)",
                ));
            }
            // ADR-039 taste-then-pay: starting a new OAuth flow enrolls
            // the free trial (connects are free); runs are metered.
            ctx.core
                .auth
                .integrations_trial_enroll()
                .map_err(CliError::from)?;
            let (_, session) = ctx.core.enterprise.guarded(
                "cli.connector.connect_service",
                Permission::ConnectorCreate,
                None,
                None,
                || ctx.core.composio.connect_service(service),
            )?;
            println!("Connect {} in your browser:", service);
            println!();
            println!("  {}", session.redirect_url);
            println!();
            println!("Then verify with `keres connectors status`.");
            Ok(())
        }
        ConnectorsCmd::Tools { toolkit } => {
            let tools = ctx.core.enterprise.guarded(
                "cli.connector.tools",
                Permission::ConnectorRead,
                None,
                None,
                || ctx.core.composio.list_tools(toolkit.as_deref(), 100),
            )?;
            match format {
                OutputFormat::Json => {
                    print_json(&serde_json::to_value(&tools).unwrap_or(serde_json::Value::Null))
                }
                OutputFormat::Table => print_table(
                    &["TOOL", "APP", "NAME"],
                    &tools
                        .iter()
                        .map(|t| vec![t.slug.clone(), t.toolkit.clone(), truncate(&t.name, 50)])
                        .collect::<Vec<_>>(),
                ),
            }
            Ok(())
        }
        ConnectorsCmd::Run { tool, params } => {
            let arguments: serde_json::Value = match params {
                Some(raw) => serde_json::from_str(raw).map_err(|_| {
                    CliError::usage(
                        "--params must be valid JSON (e.g. --params '{\"to\":\"a@b.c\"}')",
                    )
                })?,
                None => serde_json::Value::Object(Default::default()),
            };
            let inner = crate::integrations::composio::ExecuteRequest {
                tool_slug: tool.clone(),
                arguments,
                connected_account_id: None,
            };
            inner.validate()?;
            let result = ctx.core.enterprise.guarded(
                "cli.connector.execute",
                Permission::ConnectorUpdate,
                None,
                None,
                || ctx.core.composio.execute(&inner),
            )?;
            if result.successful {
                print_success(
                    format,
                    "Tool ran successfully.",
                    serde_json::json!({
                        "successful": true,
                        "preview": crate::integrations::composio::ComposioManager::preview_result(&result),
                    }),
                );
            } else {
                print_json(&serde_json::json!({
                    "ok": false,
                    "error": { "code": "CONNECTOR_TOOL_FAILED", "message": result.error.or(result.error_code).unwrap_or_else(|| "the tool reported failure".to_string()) },
                }));
            }
            Ok(())
        }
        ConnectorsCmd::Disconnect { id } => {
            if super::output::confirm(
                &format!("Disconnect `{id}`? Automations using it will fail until reconnected."),
                ctx.global.yes,
            )? {
                ctx.core.enterprise.guarded(
                    "cli.connector.disconnect",
                    Permission::ConnectorDelete,
                    None,
                    None,
                    || ctx.core.composio.disconnect(id.trim()),
                )?;
                println!("Disconnected `{id}`.");
            } else {
                println!("Kept the connection.");
            }
            Ok(())
        }
    }
}

fn truncate(text: &str, max: usize) -> String {
    if text.len() <= max {
        return text.to_string();
    }
    format!(
        "{}…",
        text.chars().take(max.saturating_sub(1)).collect::<String>()
    )
}

// --- DWIM verbs --------------------------------------------------------------------------

/// `keres open "Client A"`: launch the profile, creating it with sane
/// defaults when it does not exist yet.
pub fn open_profile(ctx: &Ctx, target: &str) -> Result<(), CliError> {
    let format = ctx.format();
    let pairs: Vec<(String, String)> = ctx
        .core
        .profiles
        .list()
        .into_iter()
        .map(|d| (d.id, d.name))
        .collect();
    let id = match resolve_id(target, &pairs, "profile") {
        Ok(id) => id,
        Err(_) => {
            if ctx.global.dry_run {
                println!("Would create and open profile `{target}` (dry run).");
                return Ok(());
            }
            ctx.core
                .auth
                .check_profile_create(ctx.core.profiles.list().len())?;
            let request = crate::profile::model::CreateProfileRequest {
                name: target.to_string(),
                engine: None,
                environment: None,
                appearance: None,
                device: None,
                network: None,
                startup_url: None,
                headless: None,
                auto_restart: None,
            };
            let created = ctx.core.enterprise.guarded(
                "cli.profile.create",
                Permission::ProfileCreate,
                None,
                None,
                || ctx.core.profiles.create(&request),
            )?;
            let _ = ctx
                .core
                .enterprise
                .register_resource(ResourceKind::Profile, &created.id);
            println!("Created profile `{}`.", created.name);
            created.id
        }
    };
    let descriptor = ctx.core.enterprise.guarded(
        "cli.profile.launch",
        Permission::ProfileLaunch,
        Some(ResourceKind::Profile),
        Some(&id),
        || ctx.core.profiles.launch(&id),
    )?;
    print_success(
        format,
        &format!("`{}` is running — enjoy.", descriptor.name),
        val(&descriptor),
    );
    Ok(())
}

/// `keres run <name>`: tasks first (the durable unit), then agents.
pub fn run_target(ctx: &Ctx, target: &str, goal: Option<&str>) -> Result<(), CliError> {
    let task_pairs: Vec<(String, String)> = ctx
        .core
        .tasks
        .list()
        .unwrap_or_default()
        .into_iter()
        .map(|d| (d.id, d.name))
        .collect();
    if resolve_id(target, &task_pairs, "task").is_ok() {
        return super::exec_agent_task::task(
            ctx,
            &TaskCmd::Run {
                id: target.to_string(),
            },
        );
    }
    let agent_pairs: Vec<(String, String)> = ctx
        .core
        .agents
        .store_clone()
        .list()
        .unwrap_or_default()
        .into_iter()
        .map(|d| (d.id, d.name))
        .collect();
    if let Ok(agent_id) = resolve_id(target, &agent_pairs, "agent") {
        let resolved_goal = match goal.map(str::to_string) {
            Some(explicit) => explicit,
            None => super::output::prompt_line()
                .filter(|line| !line.is_empty())
                .ok_or_else(|| {
                    CliError::usage(
                        "the agent needs a goal — re-run as `keres run NAME --goal \"…\"`",
                    )
                })?,
        };
        return super::exec_agent_task::run_agent(ctx, &agent_id, &resolved_goal, false, None);
    }
    Err(CliError::not_found(format!(
        "no task or agent matches `{target}` — see `keres task list` and `keres agent list`"
    )))
}

/// `keres stop <name>`: profiles, sessions, runtimes, then running executions.
pub fn stop_target(ctx: &Ctx, target: &str) -> Result<(), CliError> {
    let profile_pairs: Vec<(String, String)> = ctx
        .core
        .profiles
        .list()
        .into_iter()
        .map(|d| (d.id, d.name))
        .collect();
    if let Ok(id) = resolve_id(target, &profile_pairs, "profile") {
        let descriptor = ctx.core.profiles.stop(&id)?;
        println!("`{}` stopped.", descriptor.name);
        return Ok(());
    }
    if ctx.core.sessions.get_session(target).is_ok() {
        ctx.core.sessions.close_session(target)?;
        println!("Session {target} closed.");
        return Ok(());
    }
    if ctx.core.runtime.get_runtime(target).is_ok() {
        let descriptor = ctx.core.runtime.stop_runtime(target)?;
        println!("Runtime {} stopped.", descriptor.runtime_id);
        return Ok(());
    }
    let running = ctx.core.agents.list_running();
    let matches: Vec<_> = running
        .iter()
        .filter(|d| d.execution_id == target || d.execution_id.starts_with(target))
        .collect();
    if matches.len() == 1 {
        ctx.core
            .enterprise
            .enforce_local(Permission::AgentExecute, None::<(&ResourceKind, &str)>)?;
        ctx.core.agents.cancel(&matches[0].execution_id)?;
        println!("Execution {} cancelled.", matches[0].execution_id);
        return Ok(());
    }
    Err(CliError::not_found(format!(
        "nothing running matches `{target}` — try `keres status` to see what is up"
    )))
}

// --- interactive menu ---
/// Bare `keres` in a terminal: a numbered menu over the same executors.
/// Scripts (non-TTY) get help text instead of a hanging prompt.
pub fn interactive_menu(global: GlobalFlags) -> Result<(), CliError> {
    if !std::io::stdin().is_terminal() {
        print!("{}", super::parser::help_text(None));
        return Ok(());
    }
    let core = super::core::CliCore::open().map_err(CliError::from)?;
    // Menu actions run through the entitlement gate, but the menu itself
    // always opens so Free users can still check status and sign in.
    let ctx = Ctx { core, global };
    loop {
        println!();
        println!("Keres");
        println!();
        println!("  1. Profiles      2. Open a profile   3. Agents");
        println!("  4. Run something 5. Tasks            6. Schedules");
        println!("  7. Sessions      8. Status           9. Doctor");
        println!("  0. Exit");
        println!();
        eprint!("Select: ");
        use std::io::Write as _;
        let _ = std::io::stderr().flush();
        let choice = super::output::prompt_line().unwrap_or_default();
        let gated = ctx.core.require_cli().map_err(CliError::from);
        let result = match choice.as_str() {
            "1" => gated.and(super::exec_workspace::profile(
                &ctx,
                &super::parser::ProfileCmd::List,
            )),
            "2" => gated.and_then(|()| {
                eprint!("Profile name: ");
                let _ = std::io::stderr().flush();
                match super::output::prompt_line() {
                    Some(name) => open_profile(&ctx, &name),
                    None => Ok(()),
                }
            }),
            "3" => gated.and(super::exec_agent_task::agent(
                &ctx,
                &super::parser::AgentCmd::List,
            )),
            "4" => gated.and_then(|()| {
                eprint!("Task or agent name: ");
                let _ = std::io::stderr().flush();
                match super::output::prompt_line() {
                    Some(name) => run_target(&ctx, &name, None),
                    None => Ok(()),
                }
            }),
            "5" => gated.and(super::exec_agent_task::task(
                &ctx,
                &super::parser::TaskCmd::List { status: None },
            )),
            "6" => gated.and(super::exec_agent_task::schedule(
                &ctx,
                &super::parser::ScheduleCmd::List,
            )),
            "7" => gated.and(super::exec_workspace::session(
                &ctx,
                &super::parser::SessionCmd::List,
            )),
            "8" => status(&ctx),
            "9" => doctor(&ctx),
            "0" | "exit" | "quit" | "q" => break,
            "" => continue,
            _ => {
                println!("Unknown choice `{choice}` — pick 0-9.");
                continue;
            }
        };
        if let Err(error) = result {
            error.report(ctx.format());
        }
    }
    ctx.core.shutdown();
    println!("Bye.");
    Ok(())
}
