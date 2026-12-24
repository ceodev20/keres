//! Cloud control-plane commands (Stage 31D) for the CLI.
//!
//! These are thin typed wrappers over [`ControlClient`], the same HTTP client
//! the Desktop uses. Cloud is account-scoped, so every command requires a
//! signed-in Pro account unless the server itself says otherwise.

use zeroize::Zeroizing;

use super::exec::Ctx;
use super::output::{print_json, print_success, CliError};
use super::parser::CloudCmd;
use super::resolve::resolve_id;
use crate::cloud::control::{ControlClient, EnableCloudRequest};
use crate::errors::KeresError;
use crate::network::credential_store::{CredentialStore, KeyringCredentialStore};

const CLOUD_BUNDLE_KEY_ID: &str = "cloud.bundle.data-key";

fn client(ctx: &Ctx) -> Result<ControlClient, CliError> {
    let auth = &ctx.core.auth;
    if !auth.is_signed_in() {
        return Err(CliError::usage(
            "sign in first: `keres auth login` (cloud is part of Pro)",
        ));
    }
    let backend = auth.backend_info();
    let url = backend.url.as_deref().unwrap_or("");
    let mut token = auth.personal_feed_token().unwrap_or_default();
    if token.trim().is_empty() {
        let _ = auth.refresh_entitlements();
        token = auth.personal_feed_token().unwrap_or_default();
    }
    ControlClient::new(url, &token).map_err(CliError::from)
}

fn profile_id(ctx: &Ctx, selector: Option<&str>) -> Result<String, CliError> {
    let profiles = ctx.core.profiles.list();
    let fallback = profiles
        .first()
        .map(|profile| profile.id.clone())
        .ok_or_else(|| CliError::usage("no profiles exist yet - create one first"))?;
    match selector {
        Some(query) => {
            let pairs: Vec<(String, String)> = profiles
                .into_iter()
                .map(|profile| (profile.id, profile.name))
                .collect();
            resolve_id(query, &pairs, "profile")
        }
        None => Ok(fallback),
    }
}

fn task_id(ctx: &Ctx, selector: &str) -> Result<(String, String), CliError> {
    let tasks = ctx.core.tasks.list().map_err(CliError::from)?;
    let pairs: Vec<(String, String)> = tasks
        .iter()
        .map(|task| (task.id.clone(), task.name.clone()))
        .collect();
    let id = resolve_id(selector, &pairs, "task")?;
    let name = tasks
        .into_iter()
        .find(|task| task.id == id)
        .map(|task| task.name)
        .unwrap_or_default();
    Ok((id, name))
}

fn machine_id(client: &ControlClient) -> Result<String, CliError> {
    let status = client.status(None).map_err(CliError::from)?;
    status
        .machines
        .first()
        .map(|machine| machine.machine_id.clone())
        .ok_or_else(|| CliError::usage("cloud is not enabled - run `keres cloud enable`"))
}

pub fn cloud(ctx: &Ctx, action: &CloudCmd) -> Result<(), CliError> {
    let format = ctx.format();
    let client = client(ctx)?;
    match action {
        CloudCmd::Status => {
            let status = client.status(None).map_err(CliError::from)?;
            let value = serde_json::to_value(&status).unwrap_or(serde_json::Value::Null);
            if format == super::output::OutputFormat::Json {
                print_json(&value);
            } else {
                let machines = status.machines.len();
                let jobs = status.jobs.len();
                let schedules = status.schedules.len();
                print_success(
                    format,
                    &format!(
                        "Cloud: {} machine(s), {} job(s), {} schedule(s), {} minute(s) used.",
                        machines, jobs, schedules, status.usage_minutes
                    ),
                    value,
                );
            }
            Ok(())
        }
        CloudCmd::Api { method, path, body } => {
            let parsed = body
                .as_deref()
                .map(serde_json::from_str::<serde_json::Value>)
                .transpose()
                .map_err(|error| CliError::usage(format!("--body is not valid JSON: {error}")))?;
            let result = client
                .call_cloud_api(method, path, parsed.as_ref())
                .map_err(CliError::from)?;
            print_json(&result);
            Ok(())
        }
        CloudCmd::Enable { profile, pack } => {
            let profile_group_id = profile_id(ctx, profile.as_deref())?;
            let size = match pack.as_str() {
                "efficient" | "light" => "light",
                "power" | "heavy" => "heavy",
                _ => "standard",
            };
            let machine = client
                .enable(&EnableCloudRequest {
                    mode: "managed",
                    profile_group_id,
                    region: "fra".to_string(),
                    size: size.to_string(),
                    cloud_pack: pack.clone(),
                    key_mode: "escrow".to_string(),
                    connection_mode: None,
                    workspace_id: None,
                })
                .map_err(CliError::from)?;
            print_success(
                format,
                &format!("Cloud enabled ({}, {}).", machine.machine_id, pack),
                serde_json::to_value(&machine).unwrap_or(serde_json::Value::Null),
            );
            Ok(())
        }
        CloudCmd::Disable => {
            let machine = machine_id(&client)?;
            client.disable(&machine, None).map_err(CliError::from)?;
            print_success(
                format,
                "Cloud is asleep.",
                serde_json::json!({ "ok": true }),
            );
            Ok(())
        }
        CloudCmd::Remove => {
            let machine = machine_id(&client)?;
            client.remove(&machine, None).map_err(CliError::from)?;
            print_success(
                format,
                "Cloud setup removed.",
                serde_json::json!({ "ok": true }),
            );
            Ok(())
        }
        CloudCmd::Sync { profile } => {
            let profile_group_id = profile_id(ctx, profile.as_deref())?;
            let credentials = KeyringCredentialStore;
            let (_, stored_key) = credentials
                .get(CLOUD_BUNDLE_KEY_ID)
                .map_err(CliError::from)?
                .unwrap_or_else(|| (String::new(), String::new()));
            let data_key = if stored_key.trim().is_empty() {
                use rand::RngCore;
                let mut bytes = [0u8; 32];
                rand::thread_rng().fill_bytes(&mut bytes);
                use base64::Engine as _;
                let key = base64::engine::general_purpose::STANDARD.encode(bytes);
                credentials
                    .set(CLOUD_BUNDLE_KEY_ID, "cloud-bundle", &key)
                    .map_err(CliError::from)?;
                key
            } else {
                stored_key
            };
            let passphrase = Zeroizing::new(data_key.clone());
            let mut provider_keys = Vec::new();
            for kind in crate::agent::model::ProviderKind::USER_SELECTABLE {
                let id = crate::agent::manager::credential_id(kind);
                if let Ok(Some((_, key))) = credentials.get(&id) {
                    if !key.trim().is_empty() {
                        provider_keys.push((kind.as_str().to_string(), key));
                    }
                }
            }
            let output = ctx.core.storage.temp_dir.join(format!(
                "keres-cloud-bundle-{}.json",
                crate::runtime::model::now_millis()
            ));
            let created = crate::cloud::sync::create_bundle(
                &ctx.core.storage,
                &passphrase,
                &provider_keys,
                &output,
            );
            let result = created.and_then(|created| {
                let bytes = std::fs::read(&output)
                    .map_err(|error| KeresError::io("unable to read the cloud bundle", error))?;
                client.sync_bundle(
                    Some(ctx.core.storage.workspace_id.as_str()),
                    &profile_group_id,
                    1,
                    &created.sha256,
                    created.bytes,
                    "escrow",
                    Some(data_key.as_str()),
                    "",
                    "desktop",
                    &bytes,
                )
            });
            let _ = std::fs::remove_file(&output);
            let bundle_id = result.map_err(CliError::from)?;
            print_success(
                format,
                &format!("Profile data synced (bundle {bundle_id})."),
                serde_json::json!({ "bundleId": bundle_id }),
            );
            Ok(())
        }
        CloudCmd::Run { task, profile } => {
            let (id, name) = task_id(ctx, task)?;
            let profile_group_id = profile_id(ctx, profile.as_deref())?;
            let job = client
                .run_now(&id, &name, &profile_group_id, None)
                .map_err(CliError::from)?;
            print_success(
                format,
                &format!("Queued \"{name}\" in the cloud ({}).", job.job_id),
                serde_json::to_value(&job).unwrap_or(serde_json::Value::Null),
            );
            Ok(())
        }
        CloudCmd::Schedules => {
            let status = client.status(None).map_err(CliError::from)?;
            let value = serde_json::to_value(&status.schedules).unwrap_or_default();
            if format == super::output::OutputFormat::Json {
                print_json(&value);
            } else if status.schedules.is_empty() {
                print_success(format, "No cloud schedules.", value);
            } else {
                let rows: Vec<Vec<String>> = status
                    .schedules
                    .iter()
                    .map(|schedule| {
                        vec![
                            schedule.schedule_id.clone(),
                            if schedule.task_name.is_empty() {
                                schedule.task_id.clone()
                            } else {
                                schedule.task_name.clone()
                            },
                            schedule.schedule_label.clone(),
                            schedule.state.clone(),
                            schedule.timezone.clone(),
                        ]
                    })
                    .collect();
                super::output::print_table(&["ID", "TASK", "LABEL", "STATE", "TIMEZONE"], &rows);
            }
            Ok(())
        }
        CloudCmd::Jobs => {
            let status = client.status(None).map_err(CliError::from)?;
            let value = serde_json::to_value(&status.jobs).unwrap_or_default();
            if format == super::output::OutputFormat::Json {
                print_json(&value);
            } else if status.jobs.is_empty() {
                print_success(format, "No cloud runs.", value);
            } else {
                let rows: Vec<Vec<String>> = status
                    .jobs
                    .iter()
                    .map(|job| {
                        vec![
                            job.job_id.clone(),
                            job.task_name.clone(),
                            job.schedule_label.clone(),
                            job.state.clone(),
                            job.error_code.clone().unwrap_or_default(),
                        ]
                    })
                    .collect();
                super::output::print_table(&["ID", "TASK", "LABEL", "STATE", "ERROR"], &rows);
            }
            Ok(())
        }
        CloudCmd::Clear => {
            let cleared = client.clear_jobs().map_err(CliError::from)?;
            print_success(
                format,
                &format!("Cleared {cleared} finished cloud run(s)."),
                serde_json::json!({ "cleared": cleared }),
            );
            Ok(())
        }
        CloudCmd::FilesList { path } => {
            let list = client
                .list_cloud_files(
                    ctx.core.storage.workspace_id.as_str(),
                    path.as_deref().unwrap_or(""),
                )
                .map_err(CliError::from)?;
            print_success(
                format,
                &format!(
                    "{} entr{} · {} of {} used",
                    list.entries.len(),
                    if list.entries.len() == 1 { "y" } else { "ies" },
                    list.usage_bytes,
                    list.quota_bytes
                ),
                serde_json::to_value(&list).unwrap_or(serde_json::Value::Null),
            );
            Ok(())
        }
        CloudCmd::FilesUpload { local, path } => {
            let remote = path.clone().unwrap_or_else(|| {
                std::path::Path::new(local)
                    .file_name()
                    .map(|name| name.to_string_lossy().to_string())
                    .unwrap_or_else(|| "upload.bin".to_string())
            });
            let entry = client
                .upload_cloud_file(ctx.core.storage.workspace_id.as_str(), &remote, local)
                .map_err(CliError::from)?;
            print_success(
                format,
                &format!("Uploaded to {}.", entry.path),
                serde_json::to_value(&entry).unwrap_or(serde_json::Value::Null),
            );
            Ok(())
        }
        CloudCmd::FilesDownload { path, output } => {
            let destination = output.clone().unwrap_or_else(|| {
                std::path::Path::new(path)
                    .file_name()
                    .map(|name| name.to_string_lossy().to_string())
                    .unwrap_or_else(|| "download.bin".to_string())
            });
            let bytes = client
                .download_cloud_file(ctx.core.storage.workspace_id.as_str(), path, &destination)
                .map_err(CliError::from)?;
            print_success(
                format,
                &format!("Downloaded {bytes} byte(s) to {destination}."),
                serde_json::json!({ "path": destination, "bytes": bytes }),
            );
            Ok(())
        }
        CloudCmd::FilesMkdir { path } => {
            let entry = client
                .create_cloud_folder(ctx.core.storage.workspace_id.as_str(), path)
                .map_err(CliError::from)?;
            print_success(
                format,
                &format!("Created {}.", entry.path),
                serde_json::to_value(&entry).unwrap_or(serde_json::Value::Null),
            );
            Ok(())
        }
        CloudCmd::FilesDelete { path } => {
            client
                .delete_cloud_path(ctx.core.storage.workspace_id.as_str(), path)
                .map_err(CliError::from)?;
            print_success(
                format,
                &format!("Deleted {path}."),
                serde_json::json!({ "ok": true }),
            );
            Ok(())
        }
        CloudCmd::FilesCopy { from, to } => {
            client
                .copy_cloud_path(ctx.core.storage.workspace_id.as_str(), from, to)
                .map_err(CliError::from)?;
            print_success(
                format,
                &format!("Copied {from} to {to}."),
                serde_json::json!({ "ok": true }),
            );
            Ok(())
        }
        CloudCmd::FilesMove { from, to } => {
            client
                .move_cloud_path(ctx.core.storage.workspace_id.as_str(), from, to)
                .map_err(CliError::from)?;
            print_success(
                format,
                &format!("Moved {from} to {to}."),
                serde_json::json!({ "ok": true }),
            );
            Ok(())
        }
        CloudCmd::Browser { profile } => {
            let profile_group_id = profile_id(ctx, profile.as_deref())?;
            let machine = machine_id(&client)?;
            let login = client
                .remote_login(&machine, &profile_group_id, "about:blank")
                .map_err(CliError::from)?;
            print_success(
                format,
                &format!("Cloud browser ready: {}", login.view_url),
                serde_json::to_value(&login).unwrap_or(serde_json::Value::Null),
            );
            Ok(())
        }
        CloudCmd::Enroll { profile } => {
            let profile_group_id = profile_id(ctx, profile.as_deref())?;
            let enrolled = client
                .enroll_byo(&profile_group_id, None, false)
                .map_err(CliError::from)?;
            print_success(
                format,
                &enrolled.run_command,
                serde_json::to_value(&enrolled).unwrap_or(serde_json::Value::Null),
            );
            Ok(())
        }
    }
}
