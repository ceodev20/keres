//! CLI agent, task, schedule, and provider commands (Stage 28).
//!
//! Mirrors the IPC permission seams exactly (AgentCreate/Delete/Execute,
//! TaskCreate/Update/Cancel/Delete) and adds the human-friendly layer: Helper vs
//! Observer modes, natural schedule presets (`--every weekday --at 09:00`),
//! name-or-id resolution everywhere, and `--wait` for agent runs.

use crate::agent::model::{AgentDefinition, ProviderKind, AGENT_SCHEMA_VERSION};
use crate::enterprise::{Permission, ResourceKind};
use crate::errors::KeresError;
use crate::tasks::model::{
    ExecutionTarget, OutputPolicy, TaskConstraints, TaskDefinition, TaskPriority, TaskRetryPolicy,
    TaskStatus, TASK_SCHEMA_VERSION,
};
use crate::tasks::schedule::{
    MissedRunPolicy, MonthDayPolicy, Schedule, ScheduleKind, MAX_CATCH_UP_DEFAULT,
    MISFIRE_GRACE_MS_DEFAULT, SCHEDULE_SCHEMA_VERSION,
};

use super::exec::Ctx;
use super::output::{print_json, print_success, print_table, CliError, OutputFormat};
use super::parser::{AgentCmd, ProviderCmd, ScheduleCmd, TaskCmd};
use super::resolve::resolve_id;
use crate::human::recording::HumanRecording;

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

// --- shared resolvers ----------------------------------------------------------

fn agent_pairs(ctx: &Ctx) -> Result<Vec<(String, String)>, CliError> {
    Ok(ctx
        .core
        .agents
        .store_clone()
        .list()?
        .into_iter()
        .map(|d| (d.id, d.name))
        .collect())
}

fn resolve_agent(ctx: &Ctx, query: &str) -> Result<String, CliError> {
    resolve_id(query, &agent_pairs(ctx)?, "agent")
}

/// A human recording by id or name. Recordings are the source material that
/// replay tasks are made from; the CLI resolves them the same name-or-id way
/// it resolves everything else.
fn resolve_recording(ctx: &Ctx, query: &str) -> Result<HumanRecording, CliError> {
    let pairs: Vec<(String, String)> = ctx
        .core
        .human_recordings
        .list()?
        .into_iter()
        .map(|entry| (entry.recording_id.clone(), entry.name.clone()))
        .collect();
    let id = resolve_id(query, &pairs, "recording")?;
    ctx.core.human_recordings.load(&id).map_err(CliError::from)
}

/// Owner for a recording-backed task without an explicit --agent: the runner
/// already on the recording's profile. The CLI never invents agents — pass
/// --agent when no runner exists there.
fn resolve_recording_owner(ctx: &Ctx, entry: &HumanRecording) -> Result<String, CliError> {
    let agents = ctx.core.agents.store_clone().list()?;
    if let Some(owner) = agents
        .iter()
        .find(|agent| agent.profile_id == entry.profile_id)
    {
        return Ok(owner.id.clone());
    }
    Err(CliError::usage(format!(
        "no agent runs on profile `{}` — pass --agent NAME (see `keres agent list`)",
        entry.profile_id
    )))
}

fn task_pairs(ctx: &Ctx) -> Result<Vec<(String, String)>, CliError> {
    Ok(ctx
        .core
        .tasks
        .list()?
        .into_iter()
        .map(|d| (d.id, d.name))
        .collect())
}

fn resolve_task(ctx: &Ctx, query: &str) -> Result<String, CliError> {
    resolve_id(query, &task_pairs(ctx)?, "task")
}

fn resolve_profile(ctx: &Ctx, query: &str) -> Result<String, CliError> {
    let pairs: Vec<(String, String)> = ctx
        .core
        .profiles
        .list()
        .into_iter()
        .map(|d| (d.id, d.name))
        .collect();
    resolve_id(query, &pairs, "profile")
}

// --- agents --------------------------------------------------------------------

fn parse_provider_kind(raw: &str) -> Result<ProviderKind, CliError> {
    let normalized = raw.to_lowercase().replace(['-', ' '], "_");
    let kind = match normalized.as_str() {
        "openai" => ProviderKind::Openai,
        "openai_compatible" | "compatible" | "custom" => ProviderKind::OpenAiCompatible,
        "anthropic" | "claude" => ProviderKind::Anthropic,
        "google" | "gemini" => ProviderKind::Google,
        "openrouter" => ProviderKind::Openrouter,
        "xai" | "grok" => ProviderKind::Xai,
        "groq" => ProviderKind::Groq,
        "deepseek" | "deep_seek" => ProviderKind::Deepseek,
        "mistral" => ProviderKind::Mistral,
        "together" => ProviderKind::Together,
        "fireworks" => ProviderKind::Fireworks,
        "ollama_cloud" => ProviderKind::OllamaCloud,
        "ollama" | "ollama_local" => ProviderKind::OllamaLocal,
        "lm_studio" | "lmstudio" => ProviderKind::LmStudio,
        "vllm" => ProviderKind::Vllm,
        _ => {
            return Err(CliError::usage(format!(
                "unknown provider `{raw}` (try openai|anthropic|google|deepseek|openrouter|groq|ollama|…)"
            )));
        }
    };
    if kind == ProviderKind::Mock {
        return Err(CliError::usage(
            "the mock provider is only available in tests",
        ));
    }
    if kind == ProviderKind::KeresLocal {
        return Err(CliError::usage(
            "Keres Local is retired — use a cloud provider (openai|anthropic|google|deepseek|…) or a self-hosted endpoint instead",
        ));
    }
    Ok(kind)
}

/// First provider with keyring credentials, in catalog order. Lets
/// `keres agent create` work with zero flags after one `provider setup`.
fn first_configured_provider(ctx: &Ctx) -> Option<ProviderKind> {
    const CATALOG: &[ProviderKind] = &[
        ProviderKind::Openai,
        ProviderKind::Anthropic,
        ProviderKind::Google,
        ProviderKind::Deepseek,
        ProviderKind::Openrouter,
        ProviderKind::Xai,
        ProviderKind::Groq,
        ProviderKind::Mistral,
        ProviderKind::Together,
        ProviderKind::Fireworks,
        ProviderKind::OllamaCloud,
        ProviderKind::OllamaLocal,
        ProviderKind::LmStudio,
        ProviderKind::Vllm,
        ProviderKind::OpenAiCompatible,
    ];
    CATALOG
        .iter()
        .copied()
        .find(|kind| ctx.core.agents.providers().has_credentials(*kind))
}

/// Default model for a provider: the first tool-capable catalog model, else
/// the first listed model. Users override with `--model`.
fn default_model_for(ctx: &Ctx, kind: ProviderKind) -> Option<String> {
    let models = ctx.core.agents.providers().list_models(kind).ok()?;
    models
        .iter()
        .find(|m| m.supports_tools)
        .or_else(|| models.first())
        .map(|m| m.id.clone())
}

pub fn agent(ctx: &Ctx, action: &AgentCmd) -> Result<(), CliError> {
    let format = ctx.format();
    match action {
        AgentCmd::List => {
            let summaries: Vec<_> = ctx
                .core
                .agents
                .store_clone()
                .list()?
                .iter()
                .map(AgentDefinition::summary)
                .collect();
            match format {
                OutputFormat::Json => {
                    print_json(&serde_json::to_value(&summaries).unwrap_or(serde_json::Value::Null))
                }
                OutputFormat::Table => print_table(
                    &["NAME", "PROFILE", "PROVIDER", "MODEL", "MODE"],
                    &summaries
                        .iter()
                        .map(|s| {
                            vec![
                                s.name.clone(),
                                s.profile_id.clone(),
                                s.provider_id.as_str().to_string(),
                                s.model.clone(),
                                format!("{:?}", s.permission_preset),
                            ]
                        })
                        .collect::<Vec<_>>(),
                ),
            }
            Ok(())
        }
        AgentCmd::Create {
            name,
            helper,
            observer,
            profile,
            goal,
            provider,
            model,
            instructions,
        } => {
            if ctx.global.dry_run {
                println!("Would create agent `{name}` (dry run).");
                return Ok(());
            }
            if *helper && *observer {
                return Err(CliError::usage(
                    "pick one mode: --helper (browse and interact) or --observer (read-only)",
                ));
            }
            // Helper (browse + interact) is the default; Observer is read-only.
            let preset = if *observer {
                crate::config::McpAccessPreset::ObserveOnly
            } else {
                crate::config::McpAccessPreset::BrowseAndInteract
            };
            let profile_id = match profile.as_deref() {
                Some(query) => resolve_profile(ctx, query)?,
                None => pick_profile(ctx)?,
            };
            let kind = match provider.as_deref() {
                Some(raw) => parse_provider_kind(raw)?,
                None => first_configured_provider(ctx).ok_or_else(|| {
                    CliError::usage(
                        "no AI provider is set up yet — run `keres provider setup openai` (or anthropic|google|deepseek|…) first",
                    )
                })?,
            };
            let model = match model.clone() {
                Some(explicit) => explicit,
                None => default_model_for(ctx, kind).ok_or_else(|| {
                    CliError::usage(format!(
                        "no default model known for {} — pass --model MODEL (see `keres provider status`)",
                        kind.as_str()
                    ))
                })?,
            };
            let now = crate::runtime::model::now_millis();
            let definition = AgentDefinition {
                id: crate::runtime::id::next_agent_id(),
                name: name.clone(),
                description: instructions.clone().unwrap_or_default(),
                profile_id,
                provider_id: kind,
                model,
                permission_preset: preset,
                limits: Default::default(),
                observation_level: Default::default(),
                memory_policy: Default::default(),
                approval_policy: crate::agent::policy::ApprovalPolicy::default().sanitized(),
                created_at_ms: now,
                updated_at_ms: now,
                schema_version: AGENT_SCHEMA_VERSION,
            };
            // Bound profile must exist (mirrors the IPC pre-check).
            ctx.core.profiles.get(&definition.profile_id)?;
            let saved = ctx.core.enterprise.guarded(
                "cli.agent.create",
                Permission::AgentCreate,
                None,
                None,
                || ctx.core.agents.store_clone().create(definition),
            )?;
            let _ = ctx
                .core
                .enterprise
                .register_resource(ResourceKind::Agent, &saved.id);
            print_success(
                format,
                &format!("Created agent `{}` ({}).", saved.name, saved.id),
                val(&saved),
            );
            // `--goal` at creation means "create and immediately run".
            if let Some(goal) = goal {
                println!("Starting the first run…");
                run_agent(ctx, &saved.id, goal, false, None)?;
            }
            Ok(())
        }
        AgentCmd::Get { name } => {
            let id = resolve_agent(ctx, name)?;
            let definition = ctx.core.agents.store_clone().load(&id)?;
            match format {
                OutputFormat::Json => print_json(&val(&definition)),
                OutputFormat::Table => {
                    println!("Name:     {}", definition.name);
                    println!("ID:       {}", definition.id);
                    println!("Profile:  {}", definition.profile_id);
                    println!(
                        "Provider: {} ({})",
                        definition.provider_id.as_str(),
                        definition.model
                    );
                    println!("Mode:     {:?}", definition.permission_preset);
                }
            }
            Ok(())
        }
        AgentCmd::Delete { name } => {
            let id = resolve_agent(ctx, name)?;
            let definition = ctx.core.agents.store_clone().load(&id)?;
            if ctx.core.agents.is_agent_running(&id) {
                return Err(CliError::from(KeresError::agent_already_running(&id)));
            }
            if super::output::confirm(
                &format!("Delete agent `{}`? Run history is kept.", definition.name),
                ctx.global.yes,
            )? {
                ctx.core.enterprise.guarded(
                    "cli.agent.delete",
                    Permission::AgentDelete,
                    Some(ResourceKind::Agent),
                    Some(&id),
                    || ctx.core.agents.store_clone().delete(&id),
                )?;
                let _ = ctx
                    .core
                    .enterprise
                    .remove_resource(ResourceKind::Agent, &id);
                println!("Deleted `{}`.", definition.name);
            } else {
                println!("Kept `{}`.", definition.name);
            }
            Ok(())
        }
        AgentCmd::Run {
            name,
            goal,
            prompt,
            wait,
            timeout_ms,
        } => {
            let id = resolve_agent(ctx, name)?;
            let resolved_goal = match (goal, prompt) {
                (Some(explicit), _) => explicit.clone(),
                (None, Some(raw)) => {
                    ctx.core.enterprise.enforce_local(
                        Permission::AgentExecute,
                        Some((&ResourceKind::Agent, &id)),
                    )?;
                    let interpreted = ctx.core.agents.interpret_prompt(&id, raw)?;
                    println!("Understood as: {}", interpreted.goal);
                    interpreted.goal
                }
                (None, None) => super::output::prompt_line()
                    .filter(|line| !line.is_empty())
                    .ok_or_else(|| {
                        CliError::usage(
                            "an agent needs a goal — pass --goal \"…\" or --prompt \"…\"",
                        )
                    })?,
            };
            run_agent(ctx, &id, &resolved_goal, *wait, *timeout_ms)
        }
        AgentCmd::Cancel { exec } => {
            ctx.core
                .enterprise
                .enforce_local(Permission::AgentExecute, None::<(&ResourceKind, &str)>)?;
            ctx.core.agents.cancel(exec)?;
            println!("Execution {exec} cancelled.");
            Ok(())
        }
        AgentCmd::Pause { exec } => {
            ctx.core.enterprise.guarded(
                "cli.agent.pause",
                Permission::AgentExecute,
                Some(ResourceKind::Agent),
                None,
                || ctx.core.agents.pause(exec),
            )?;
            println!("Execution {exec} paused.");
            Ok(())
        }
        AgentCmd::Resume { exec } => {
            ctx.core.enterprise.guarded(
                "cli.agent.resume",
                Permission::AgentExecute,
                Some(ResourceKind::Agent),
                None,
                || ctx.core.agents.resume(exec),
            )?;
            println!("Execution {exec} resumed.");
            Ok(())
        }
        AgentCmd::Approvals => {
            let pending = ctx.core.agents.approvals_list();
            match format {
                OutputFormat::Json => {
                    print_json(&serde_json::to_value(&pending).unwrap_or(serde_json::Value::Null))
                }
                OutputFormat::Table => print_table(
                    &["APPROVAL", "AGENT", "TOOL", "REASON"],
                    &pending
                        .iter()
                        .map(|a| {
                            vec![
                                a.id.clone(),
                                a.agent_id.clone(),
                                if a.tool.is_empty() {
                                    "(control)".to_string()
                                } else {
                                    a.tool.clone()
                                },
                                truncate(&a.reason, 60),
                            ]
                        })
                        .collect::<Vec<_>>(),
                ),
            }
            Ok(())
        }
        AgentCmd::Approve { id, allow } => {
            let verb = if *allow { "approve" } else { "deny" };
            if super::output::confirm(
                &format!("{verb} the pending action (approval {id})?"),
                ctx.global.yes,
            )? {
                let decided = ctx.core.enterprise.guarded(
                    "cli.agent.approval_decide",
                    Permission::AgentExecute,
                    Some(ResourceKind::Agent),
                    None,
                    || ctx.core.agents.approval_decide(id, *allow),
                )?;
                println!("Approval {id} {}d.", verb.trim_end_matches('e'));
                if matches!(format, OutputFormat::Json) {
                    print_json(&val(&decided));
                }
            } else {
                println!("Left the approval pending.");
            }
            Ok(())
        }
        AgentCmd::Executions { name } => {
            let id = resolve_agent(ctx, name)?;
            let records = ctx.core.agents.store_clone().list_executions(&id)?;
            match format {
                OutputFormat::Json => {
                    print_json(&serde_json::to_value(&records).unwrap_or(serde_json::Value::Null))
                }
                OutputFormat::Table => print_table(
                    &["EXECUTION", "STATUS", "GOAL"],
                    &records
                        .iter()
                        .map(|r| {
                            let v = val(r);
                            vec![
                                str_field(&v, &["executionId", "id"]),
                                str_field(&v, &["status"]),
                                truncate(&str_field(&v, &["goal"]), 60),
                            ]
                        })
                        .collect::<Vec<_>>(),
                ),
            }
            Ok(())
        }
        AgentCmd::Memory { name, add, clear } => {
            let id = resolve_agent(ctx, name)?;
            if let Some(note) = add {
                let item = ctx.core.enterprise.guarded(
                    "cli.agent.memory_add",
                    Permission::AgentUpdate,
                    Some(ResourceKind::Agent),
                    Some(&id),
                    || ctx.core.agents.memory_add_note(&id, note, None, None),
                )?;
                print_success(format, "Note saved to agent memory.", val(&item));
            } else if *clear {
                if super::output::confirm(
                    "Forget everything this agent remembers?",
                    ctx.global.yes,
                )? {
                    let removed = ctx.core.enterprise.guarded(
                        "cli.agent.memory_clear",
                        Permission::AgentUpdate,
                        Some(ResourceKind::Agent),
                        Some(&id),
                        || ctx.core.agents.memory_clear(&id),
                    )?;
                    println!(
                        "Forgot {removed} memor{}.",
                        if removed == 1 { "y" } else { "ies" }
                    );
                } else {
                    println!("Memory kept.");
                }
            } else {
                let items = ctx.core.agents.memory_list(&id)?;
                match format {
                    OutputFormat::Json => {
                        print_json(&serde_json::to_value(&items).unwrap_or(serde_json::Value::Null))
                    }
                    OutputFormat::Table => print_table(
                        &["MEMORY", "KIND", "CONTENT"],
                        &items
                            .iter()
                            .map(|item| {
                                let v = val(item);
                                vec![
                                    str_field(&v, &["id"]),
                                    str_field(&v, &["kind"]),
                                    truncate(&str_field(&v, &["content"]), 70),
                                ]
                            })
                            .collect::<Vec<_>>(),
                    ),
                }
            }
            Ok(())
        }
    }
}

/// Interactive profile picker for `agent create` without `--profile`.
fn pick_profile(ctx: &Ctx) -> Result<String, CliError> {
    let profiles = ctx.core.profiles.list();
    if profiles.is_empty() {
        return Err(CliError::usage(
            "no profiles yet — create one first: `keres open \"Client A\"`",
        ));
    }
    if profiles.len() == 1 {
        return Ok(profiles[0].id.clone());
    }
    if !std::io::IsTerminal::is_terminal(&std::io::stdin()) {
        return Err(CliError::usage(
            "several profiles exist — pass --profile NAME (see `keres profile list`)",
        ));
    }
    println!("Which browser profile should this agent use?");
    for (index, profile) in profiles.iter().enumerate() {
        println!("  {}. {} ({})", index + 1, profile.name, profile.engine);
    }
    eprint!("Number [1]: ");
    use std::io::Write as _;
    let _ = std::io::stderr().flush();
    let answer = super::output::prompt_line().unwrap_or_else(|| "1".to_string());
    let choice: usize = answer.parse().unwrap_or(1);
    profiles
        .get(choice.saturating_sub(1))
        .map(|p| p.id.clone())
        .ok_or_else(|| CliError::usage("that number is not on the list"))
}

pub(crate) fn run_agent(
    ctx: &Ctx,
    agent_id: &str,
    goal: &str,
    wait: bool,
    timeout_ms: Option<u64>,
) -> Result<(), CliError> {
    if goal.trim().is_empty() {
        return Err(CliError::usage("the goal must not be empty"));
    }
    ctx.core.enterprise.enforce_local(
        Permission::AgentExecute,
        Some((&ResourceKind::Agent, agent_id)),
    )?;
    let descriptor = ctx.core.agents.run(agent_id, goal)?;
    let format = ctx.format();
    if !wait {
        print_success(
            format,
            &format!("Agent started (execution {}).", descriptor.execution_id),
            val(&descriptor),
        );
        println!("Follow up with `keres agent executions <name>` or wait with --wait.");
        return Ok(());
    }
    println!("Running… (execution {})", descriptor.execution_id);
    let timeout = std::time::Duration::from_millis(timeout_ms.unwrap_or(10 * 60 * 1000));
    let started = std::time::Instant::now();
    loop {
        let running = ctx.core.agents.list_running();
        let still_running = running
            .iter()
            .any(|d| d.execution_id == descriptor.execution_id);
        if !still_running {
            break;
        }
        if started.elapsed() >= timeout {
            println!(
                "Still running after {}s — leaving it in the background (execution {}).",
                timeout.as_secs(),
                descriptor.execution_id
            );
            return Ok(());
        }
        std::thread::sleep(std::time::Duration::from_secs(3));
    }
    match ctx
        .core
        .agents
        .store_clone()
        .load_execution(agent_id, &descriptor.execution_id)
    {
        Ok(record) => print_success(format, "Run finished.", val(&record)),
        Err(_) => println!("Run finished (execution {}).", descriptor.execution_id),
    }
    Ok(())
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

// --- tasks ---------------------------------------------------------------------

fn parse_priority(raw: Option<&str>) -> Result<TaskPriority, CliError> {
    match raw.map(str::to_lowercase).as_deref() {
        None | Some("normal") => Ok(TaskPriority::Normal),
        Some("low") => Ok(TaskPriority::Low),
        Some("high") => Ok(TaskPriority::High),
        Some("critical" | "urgent") => Ok(TaskPriority::Critical),
        Some(other) => Err(CliError::usage(format!(
            "unknown priority `{other}` (choose low|normal|high|critical)"
        ))),
    }
}

pub fn task(ctx: &Ctx, action: &TaskCmd) -> Result<(), CliError> {
    let format = ctx.format();
    match action {
        TaskCmd::List { status } => {
            let mut tasks = ctx.core.tasks.list()?;
            if let Some(wanted) = status {
                let lowered = wanted.to_lowercase();
                tasks.retain(|t| t.status.as_str().eq_ignore_ascii_case(&lowered));
            }
            match format {
                OutputFormat::Json => {
                    print_json(&serde_json::to_value(&tasks).unwrap_or(serde_json::Value::Null))
                }
                OutputFormat::Table => print_table(
                    &["NAME", "STATUS", "AGENT", "ID"],
                    &tasks
                        .iter()
                        .map(|t| {
                            vec![
                                t.name.clone(),
                                t.status.as_str().to_string(),
                                t.agent_id.clone(),
                                t.id.clone(),
                            ]
                        })
                        .collect::<Vec<_>>(),
                ),
            }
            Ok(())
        }
        TaskCmd::Create {
            name,
            agent,
            goal,
            instructions,
            priority,
            timeout_ms,
            recording,
        } => {
            if ctx.global.dry_run {
                println!("Would create task `{name}` (dry run).");
                return Ok(());
            }
            // Recording-backed task: the replay path the UI's New-task dialog
            // takes. The recording is resolved by id or name; the owner is the
            // explicit --agent, else the runner already on the recording's
            // profile. The task is created AND activated (ready), mirroring
            // createRecordingReplay: schedule it with `keres schedule set`.
            let replay = match recording.as_deref() {
                Some(query) => Some(resolve_recording(ctx, query)?),
                None => None,
            };
            let agent_id = match agent.as_deref() {
                Some(query) => resolve_agent(ctx, query)?,
                None => match replay.as_ref() {
                    Some(entry) => resolve_recording_owner(ctx, entry)?,
                    None => {
                        return Err(CliError::usage(
                            "a task needs an agent — pass --agent NAME (see `keres agent list`)",
                        ));
                    }
                },
            };
            let goal = match goal.clone() {
                Some(explicit) if !explicit.trim().is_empty() => explicit,
                _ => match replay.as_ref() {
                    // A replay task's goal is the recording, unless the user
                    // said otherwise.
                    Some(entry) => format!("Replay \"{}\"", entry.name),
                    None => super::output::prompt_line()
                        .filter(|line| !line.is_empty())
                        .ok_or_else(|| {
                            CliError::usage(
                                "a task needs a goal — pass --goal \"what should happen\"",
                            )
                        })?,
                },
            };
            let replay_id = replay.as_ref().map(|entry| entry.recording_id.clone());
            let definition = TaskDefinition {
                id: String::new(),
                name: name.clone(),
                description: String::new(),
                agent_id,
                goal,
                instructions: instructions.clone().unwrap_or_default(),
                priority: parse_priority(priority.as_deref())?,
                output_policy: OutputPolicy::default(),
                delivery: None,
                execution_target: if replay_id.is_some() {
                    ExecutionTarget::Recording
                } else {
                    ExecutionTarget::default()
                },
                cloud_copy_of: None,
                workflow_id: None,
                workflow_revision: None,
                constraints: TaskConstraints::sanitized(*timeout_ms, None),
                retry: TaskRetryPolicy::default(),
                depends_on: Vec::new(),
                recording_id: replay_id,
                schedule: None,
                watches: Vec::new(),
                deprecated_schedule_id: None,
                status: TaskStatus::Draft,
                version: 0,
                created_at_ms: 0,
                updated_at_ms: 0,
                schema_version: TASK_SCHEMA_VERSION,
                authority: None,
            };
            let saved = ctx.core.enterprise.guarded(
                "cli.task.create",
                Permission::TaskCreate,
                None,
                None,
                || ctx.core.tasks.create(definition),
            )?;
            let _ = ctx
                .core
                .enterprise
                .register_resource(ResourceKind::Task, &saved.id);
            // Recording-backed tasks arm immediately (Draft → Ready), like the
            // UI path: a replay task with no schedule is for running now.
            let saved = match saved.recording_id.as_deref() {
                Some(_) => ctx.core.tasks.activate(&saved.id)?,
                None => saved,
            };
            print_success(
                format,
                &format!(
                    "Created task `{}` ({}). Run it with `keres task run \"{}\"`",
                    saved.name,
                    saved.status.as_str(),
                    saved.name
                ),
                val(&saved),
            );
            Ok(())
        }
        TaskCmd::Get { id } => {
            let resolved = resolve_task(ctx, id)?;
            let definition = ctx.core.tasks.get(&resolved)?;
            match format {
                OutputFormat::Json => print_json(&val(&definition)),
                OutputFormat::Table => {
                    println!("Name:     {}", definition.name);
                    println!("ID:       {}", definition.id);
                    println!("Status:   {}", definition.status.as_str());
                    println!("Agent:    {}", definition.agent_id);
                    println!("Goal:     {}", truncate(&definition.goal, 200));
                    println!("Priority: {:?}", definition.priority);
                    if let Some(schedule) = &definition.schedule {
                        println!(
                            "Schedule: {:?} (next: {})",
                            schedule.kind,
                            schedule
                                .next_run_at_ms
                                .map(fmt_relative)
                                .unwrap_or_else(|| "(pending)".to_string())
                        );
                    }
                }
            }
            Ok(())
        }
        TaskCmd::Validate { id } => {
            let resolved = resolve_task(ctx, id)?;
            let issues = ctx.core.tasks.validate(&resolved)?;
            if issues.is_empty() {
                print_success(
                    format,
                    "Task is valid and ready to run.",
                    serde_json::json!({ "task": resolved, "valid": true }),
                );
            } else {
                match format {
                    OutputFormat::Json => print_json(&serde_json::json!({
                        "task": resolved, "valid": false, "issues": issues
                    })),
                    OutputFormat::Table => {
                        println!("This task has problems:");
                        for issue in &issues {
                            println!("  - {issue}");
                        }
                    }
                }
            }
            Ok(())
        }
        TaskCmd::Run { id } => {
            // Mirrors IPC `task_run`: drafts activate, finished tasks re-arm,
            // everything funnels into QUEUED — never terminal→RUNNING.
            let resolved = resolve_task(ctx, id)?;
            ctx.core.enterprise.enforce_local(
                Permission::TaskCreate,
                Some((&ResourceKind::Task, &resolved)),
            )?;
            let current = ctx.core.tasks.get(&resolved)?;
            match current.status {
                TaskStatus::Draft => {
                    ctx.core.tasks.activate(&resolved)?;
                }
                TaskStatus::Completed
                | TaskStatus::Failed
                | TaskStatus::Cancelled
                | TaskStatus::Expired => {
                    println!("Re-opening the finished task…");
                    ctx.core.tasks.rearm(&resolved)?;
                }
                _ => {}
            }
            let queued = ctx.core.tasks.queue(&resolved)?;
            print_success(
                format,
                &format!("Task `{}` queued.", queued.name),
                val(&queued),
            );
            Ok(())
        }
        TaskCmd::Pause { id } => {
            let resolved = resolve_task(ctx, id)?;
            let updated = ctx.core.enterprise.guarded(
                "cli.task.pause",
                Permission::TaskCancel,
                Some(ResourceKind::Task),
                Some(&resolved),
                || ctx.core.tasks.pause(&resolved),
            )?;
            println!("Task `{}` paused.", updated.name);
            Ok(())
        }
        TaskCmd::Resume { id } => {
            let resolved = resolve_task(ctx, id)?;
            let updated = ctx.core.enterprise.guarded(
                "cli.task.resume",
                Permission::TaskCancel,
                Some(ResourceKind::Task),
                Some(&resolved),
                || ctx.core.tasks.resume(&resolved),
            )?;
            println!("Task `{}` resumed.", updated.name);
            Ok(())
        }
        TaskCmd::Cancel { id } => {
            let resolved = resolve_task(ctx, id)?;
            let updated = ctx.core.enterprise.guarded(
                "cli.task.cancel",
                Permission::TaskCancel,
                Some(ResourceKind::Task),
                Some(&resolved),
                || ctx.core.tasks.cancel(&resolved),
            )?;
            println!("Task `{}` cancelled.", updated.name);
            Ok(())
        }
        TaskCmd::Delete { id } => {
            let resolved = resolve_task(ctx, id)?;
            let definition = ctx.core.tasks.get(&resolved)?;
            if ctx.global.dry_run {
                println!("Would delete task `{}` (dry run).", definition.name);
                return Ok(());
            }
            if super::output::confirm(
                &format!(
                    "Delete task `{}` and its attempt history? This cannot be undone.",
                    definition.name
                ),
                ctx.global.yes,
            )? {
                ctx.core.enterprise.guarded(
                    "cli.task.delete",
                    Permission::TaskDelete,
                    Some(ResourceKind::Task),
                    Some(&resolved),
                    || ctx.core.tasks.delete(&resolved),
                )?;
                let _ = ctx
                    .core
                    .enterprise
                    .remove_resource(ResourceKind::Task, &resolved);
                println!("Deleted task `{}`.", definition.name);
            } else {
                println!("Kept task `{}`.", definition.name);
            }
            Ok(())
        }
        TaskCmd::Rearm { id } => {
            let resolved = resolve_task(ctx, id)?;
            let updated = ctx.core.enterprise.guarded(
                "cli.task.rearm",
                Permission::TaskUpdate,
                Some(ResourceKind::Task),
                Some(&resolved),
                || ctx.core.tasks.rearm(&resolved),
            )?;
            println!("Task `{}` re-armed as a fresh draft.", updated.name);
            Ok(())
        }
        TaskCmd::Duplicate { id } => {
            let resolved = resolve_task(ctx, id)?;
            let copy = ctx.core.enterprise.guarded(
                "cli.task.duplicate",
                Permission::TaskCreate,
                Some(ResourceKind::Task),
                Some(&resolved),
                || ctx.core.tasks.duplicate(&resolved),
            )?;
            let _ = ctx
                .core
                .enterprise
                .register_resource(ResourceKind::Task, &copy.id);
            print_success(
                format,
                &format!("Duplicated as `{}`.", copy.name),
                val(&copy),
            );
            Ok(())
        }
        TaskCmd::Attempts { id } => {
            let resolved = resolve_task(ctx, id)?;
            let attempts = ctx.core.tasks.attempts(&resolved)?;
            match format {
                OutputFormat::Json => {
                    print_json(&serde_json::to_value(&attempts).unwrap_or(serde_json::Value::Null))
                }
                OutputFormat::Table => print_table(
                    &["ATTEMPT", "STATUS", "TRIGGER"],
                    &attempts
                        .iter()
                        .map(|a| {
                            let v = val(a);
                            vec![
                                str_field(&v, &["attemptId", "id"]),
                                str_field(&v, &["status"]),
                                str_field(&v, &["trigger", "triggerSource"]),
                            ]
                        })
                        .collect::<Vec<_>>(),
                ),
            }
            Ok(())
        }
        TaskCmd::Deliveries { id } => {
            let resolved = resolve_task(ctx, id)?;
            let deliveries = ctx.core.tasks.deliveries(&resolved)?;
            match format {
                OutputFormat::Json => print_json(
                    &serde_json::to_value(&deliveries).unwrap_or(serde_json::Value::Null),
                ),
                OutputFormat::Table => print_table(
                    &["DELIVERY", "TARGET", "STATUS"],
                    &deliveries
                        .iter()
                        .map(|d| {
                            let v = val(d);
                            vec![
                                str_field(&v, &["id", "deliveryId"]),
                                str_field(&v, &["target", "destination"]),
                                str_field(&v, &["status"]),
                            ]
                        })
                        .collect::<Vec<_>>(),
                ),
            }
            Ok(())
        }
    }
}

// --- schedules -----------------------------------------------------------------

/// Relative time for humans; JSON callers get exact millis elsewhere.
pub fn fmt_relative(at_ms: u64) -> String {
    let now = crate::runtime::model::now_millis();
    if at_ms <= now {
        return "due now".to_string();
    }
    let mut remaining = (at_ms - now) / 1000;
    let days = remaining / 86_400;
    remaining %= 86_400;
    let hours = remaining / 3600;
    remaining %= 3600;
    let minutes = remaining / 60;
    if days > 0 {
        format!("in {days}d {hours}h")
    } else if hours > 0 {
        format!("in {hours}h {minutes}m")
    } else if minutes > 0 {
        format!("in {minutes}m")
    } else {
        format!("in {remaining}s")
    }
}

pub(crate) fn parse_hhmm(raw: &str) -> Result<(u8, u8), CliError> {
    let (hour, minute) = raw
        .split_once(':')
        .ok_or_else(|| CliError::usage("time must look like 09:00 (24-hour clock)".to_string()))?;
    let hour: u8 = hour
        .parse()
        .map_err(|_| CliError::usage("hour must be 0-23".to_string()))?;
    let minute: u8 = minute
        .parse()
        .map_err(|_| CliError::usage("minute must be 0-59".to_string()))?;
    if hour > 23 || minute > 59 {
        return Err(CliError::usage(
            "time must look like 09:00 (24-hour clock)".to_string(),
        ));
    }
    Ok((hour, minute))
}

pub(crate) fn parse_days(raw: &str) -> Result<Vec<u8>, CliError> {
    let mut days = Vec::new();
    for part in raw.split(',') {
        let day = match part.trim().to_lowercase().as_str() {
            "mon" | "monday" | "0" | "mo" => 0,
            "tue" | "tues" | "tuesday" | "1" | "tu" => 1,
            "wed" | "wednesday" | "2" | "we" => 2,
            "thu" | "thur" | "thursday" | "3" | "th" => 3,
            "fri" | "friday" | "4" | "fr" => 4,
            "sat" | "saturday" | "5" | "sa" => 5,
            "sun" | "sunday" | "6" | "su" => 6,
            other => {
                return Err(CliError::usage(format!(
                    "unknown weekday `{other}` (use mon,tue,wed,thu,fri,sat,sun)"
                )));
            }
        };
        days.push(day);
    }
    days.sort_unstable();
    days.dedup();
    Ok(days)
}

/// Days since the Unix epoch for a civil date (Howard Hinnant's algorithm).
pub(crate) fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let adjusted_year = if month <= 2 { year - 1 } else { year };
    let era = if adjusted_year >= 0 {
        adjusted_year
    } else {
        adjusted_year - 399
    } / 400;
    let year_of_era = adjusted_year - era * 400;
    let month_prime = (month + 9) % 12;
    let day_of_year = (153 * month_prime + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

/// Parses `YYYY-MM-DDTHH:MM[:SS]` (a space works too, trailing Z allowed) as a
/// wall-clock instant in `utc_offset_minutes`, returning UTC millis.
pub(crate) fn parse_once_at(raw: &str, utc_offset_minutes: i32) -> Result<u64, CliError> {
    let cleaned = raw.trim().trim_end_matches(['Z', 'z']).replace(' ', "T");
    let (date, time) = cleaned
        .split_once('T')
        .ok_or_else(|| CliError::usage("one-time runs look like 2026-10-01T09:00".to_string()))?;
    let date_parts: Vec<&str> = date.split('-').collect();
    let time_parts: Vec<&str> = time.split(':').collect();
    if date_parts.len() != 3 || time_parts.len() < 2 || time_parts.len() > 3 {
        return Err(CliError::usage(
            "one-time runs look like 2026-10-01T09:00".to_string(),
        ));
    }
    let parse = |part: &str, what: &str| {
        part.parse::<i64>()
            .map_err(|_| CliError::usage(format!("{what} is not a number in `{raw}`")))
    };
    let (year, month, day) = (
        parse(date_parts[0], "year")?,
        parse(date_parts[1], "month")?,
        parse(date_parts[2], "day")?,
    );
    let (hour, minute, second) = (
        parse(time_parts[0], "hour")?,
        parse(time_parts[1], "minute")?,
        if time_parts.len() == 3 {
            parse(time_parts[2], "second")?
        } else {
            0
        },
    );
    if !(1..=12).contains(&month)
        || !(1..=31).contains(&day)
        || hour > 23
        || minute > 59
        || second > 59
    {
        return Err(CliError::usage(format!(
            "`{raw}` is not a valid date and time"
        )));
    }
    let days = days_from_civil(year, month, day);
    let wall_ms = days * 86_400_000 + hour * 3_600_000 + minute * 60_000 + second * 1_000;
    Ok((wall_ms - i64::from(utc_offset_minutes) * 60_000).max(0) as u64)
}

/// Machine local UTC offset in minutes (best effort; 0 when undetectable).
fn local_offset_minutes() -> i32 {
    time::OffsetDateTime::now_local()
        .map(|local| local.offset().whole_minutes())
        .unwrap_or(0) as i32
}

pub fn schedule(ctx: &Ctx, action: &ScheduleCmd) -> Result<(), CliError> {
    let format = ctx.format();
    match action {
        ScheduleCmd::List => {
            let tasks = ctx.core.tasks.list()?;
            let scheduled: Vec<_> = tasks.iter().filter(|t| t.schedule.is_some()).collect();
            match format {
                OutputFormat::Json => {
                    print_json(&serde_json::to_value(&scheduled).unwrap_or(serde_json::Value::Null))
                }
                OutputFormat::Table => print_table(
                    &["TASK", "EVERY", "NEXT RUN", "STATUS"],
                    &scheduled
                        .iter()
                        .map(|t| {
                            let every = t
                                .schedule
                                .as_ref()
                                .map(|s| format!("{:?}", s.kind).to_lowercase())
                                .unwrap_or_default();
                            let next = t
                                .schedule
                                .as_ref()
                                .and_then(|s| s.next_run_at_ms)
                                .map(fmt_relative)
                                .unwrap_or_else(|| "(pending)".to_string());
                            vec![t.name.clone(), every, next, t.status.as_str().to_string()]
                        })
                        .collect::<Vec<_>>(),
                ),
            }
            Ok(())
        }
        ScheduleCmd::Set {
            task,
            every,
            at,
            days,
            date,
            once_at,
            interval_ms,
            timezone,
            cron,
        } => {
            if ctx.global.dry_run {
                println!("Would set the schedule (dry run).");
                return Ok(());
            }
            let resolved = resolve_task(ctx, task)?;
            let preset_owned = every.as_deref().map(str::to_lowercase);
            let preset = preset_owned.as_deref();
            let kind = match (preset, cron.is_some(), interval_ms.is_some()) {
                (_, true, _) => ScheduleKind::Cron,
                (_, _, true) => ScheduleKind::Interval,
                (Some("once"), _, _) => ScheduleKind::Once,
                (Some("daily"), _, _) | (Some("everyday"), _, _) | (None, _, _) => {
                    ScheduleKind::Daily
                }
                (Some("weekday" | "weekdays"), _, _) => ScheduleKind::Weekly,
                (Some("weekend" | "weekends"), _, _) => ScheduleKind::Weekly,
                (Some("weekly"), _, _) => ScheduleKind::Weekly,
                (Some("monthly"), _, _) => ScheduleKind::Monthly,
                (Some(other), _, _) => {
                    return Err(CliError::usage(format!(
                        "unknown rhythm `{other}` (choose once|daily|weekday|weekend|weekly|monthly|interval)"
                    )));
                }
            };
            // Timezone: explicit IANA name or UTC. The wall-clock offset comes
            // from the flag when given, else the machine's local offset for a
            // named zone (same contract as the Desktop's Intl-supplied
            // offset), else 0 for UTC.
            let zone = timezone.clone().unwrap_or_else(|| "UTC".to_string());
            let offset = if zone.eq_ignore_ascii_case("utc") || zone.eq_ignore_ascii_case("etc/utc")
            {
                0
            } else {
                local_offset_minutes()
            };
            if !zone.eq_ignore_ascii_case("utc") {
                println!("Timezone {zone} with your machine's UTC offset ({offset:+} min).");
            }
            let (hour, minute) = match at.as_deref() {
                Some(raw) => {
                    let (h, m) = parse_hhmm(raw)?;
                    (Some(h), Some(m))
                }
                None => (None, None),
            };
            let days_of_week = match preset {
                Some("weekday") | Some("weekdays") => vec![0, 1, 2, 3, 4],
                Some("weekend") | Some("weekends") => vec![5, 6],
                _ => match days.as_deref() {
                    Some(raw) => parse_days(raw)?,
                    None => Vec::new(),
                },
            };
            let run_at_ms = match once_at.as_deref() {
                Some(raw) => Some(parse_once_at(raw, offset)?),
                None => None,
            };
            if kind == ScheduleKind::Daily && hour.is_none() {
                return Err(CliError::usage(
                    "a daily rhythm needs --at HH:MM (e.g. --at 09:00)",
                ));
            }
            if kind == ScheduleKind::Weekly && days_of_week.is_empty() {
                return Err(CliError::usage(
                    "a weekly rhythm needs --days (e.g. --days mon,wed,fri)",
                ));
            }
            let schedule = Schedule {
                kind,
                timezone: zone,
                utc_offset_minutes: offset,
                run_at_ms,
                hour,
                minute,
                days_of_week,
                day_of_month: *date,
                month_policy: MonthDayPolicy::default(),
                interval_ms: *interval_ms,
                anchor_ms: None,
                cron_expr: cron.clone(),
                start_at_ms: None,
                end_at_ms: None,
                missed_policy: MissedRunPolicy::default(),
                misfire_grace_ms: MISFIRE_GRACE_MS_DEFAULT,
                max_catch_up: MAX_CATCH_UP_DEFAULT,
                paused: false,
                next_run_at_ms: None,
                last_triggered_at_ms: None,
                last_occurrence_id: None,
                pending_occurrence: None,
                trigger_count: 0,
                schema_version: SCHEDULE_SCHEMA_VERSION,
            };
            // Drafts arm through validation first (same sanctioned route the
            // Desktop uses before a schedule can attach).
            let current = ctx.core.tasks.get(&resolved)?;
            if current.status == TaskStatus::Draft {
                ctx.core.enterprise.guarded(
                    "cli.task.activate",
                    Permission::TaskUpdate,
                    Some(ResourceKind::Task),
                    Some(&resolved),
                    || ctx.core.tasks.activate(&resolved),
                )?;
                println!("Activated the draft task.");
            }
            let updated = ctx.core.enterprise.guarded(
                "cli.schedule.set",
                Permission::TaskUpdate,
                Some(ResourceKind::Task),
                Some(&resolved),
                || ctx.core.tasks.set_schedule(&resolved, schedule),
            )?;
            let next = updated
                .schedule
                .as_ref()
                .and_then(|s| s.next_run_at_ms)
                .map(fmt_relative)
                .unwrap_or_else(|| "(pending)".to_string());
            print_success(
                format,
                &format!("Task `{}` scheduled — next run {next}.", updated.name),
                val(&updated),
            );
            Ok(())
        }
        ScheduleCmd::Preview { task, count } => {
            let resolved = resolve_task(ctx, task)?;
            let definition = ctx.core.tasks.get(&resolved)?;
            let schedule = definition.schedule.as_ref().ok_or_else(|| {
                CliError::usage(format!(
                    "task `{}` has no schedule — set one with `keres schedule set --task \"{}\"`",
                    definition.name, definition.name
                ))
            })?;
            let upcoming =
                crate::tasks::TaskManager::preview_schedule(schedule, (*count).clamp(1, 20))?;
            match format {
                OutputFormat::Json => {
                    print_json(&serde_json::json!({ "task": resolved, "upcomingMs": upcoming }))
                }
                OutputFormat::Table => {
                    println!("Upcoming runs for `{}`:", definition.name);
                    for at_ms in &upcoming {
                        println!("  {} ({at_ms})", fmt_relative(*at_ms));
                    }
                }
            }
            Ok(())
        }
        ScheduleCmd::Pause { task } => {
            schedule_op(ctx, task, "pause", Permission::TaskUpdate, |tasks, id| {
                tasks.pause_schedule(id)
            })
        }
        ScheduleCmd::Resume { task } => {
            schedule_op(ctx, task, "resume", Permission::TaskUpdate, |tasks, id| {
                tasks.resume_schedule(id)
            })
        }
        ScheduleCmd::Disable { task } => {
            schedule_op(ctx, task, "disable", Permission::TaskUpdate, |tasks, id| {
                tasks.disable_schedule(id)
            })
        }
        ScheduleCmd::Enable { task } => {
            schedule_op(ctx, task, "enable", Permission::TaskUpdate, |tasks, id| {
                tasks.enable_schedule(id)
            })
        }
        ScheduleCmd::Clear { task } => {
            schedule_op(ctx, task, "clear", Permission::TaskUpdate, |tasks, id| {
                tasks.clear_schedule(id)
            })
        }
    }
}

fn schedule_op(
    ctx: &Ctx,
    task: &str,
    verb: &str,
    permission: Permission,
    op: impl FnOnce(&crate::tasks::TaskManager, &str) -> Result<TaskDefinition, KeresError>,
) -> Result<(), CliError> {
    let resolved = resolve_task(ctx, task)?;
    let updated = ctx.core.enterprise.guarded(
        "cli.schedule.op",
        permission,
        Some(ResourceKind::Task),
        Some(&resolved),
        || op(&ctx.core.tasks, &resolved),
    )?;
    println!("Schedule for `{}` {verb}d.", updated.name);
    Ok(())
}

// --- providers -----------------------------------------------------------------

pub fn provider(ctx: &Ctx, action: &ProviderCmd) -> Result<(), CliError> {
    let format = ctx.format();
    match action {
        ProviderCmd::Status => {
            let statuses = ctx.core.agents.providers().status();
            match format {
                OutputFormat::Json => {
                    print_json(&serde_json::to_value(&statuses).unwrap_or(serde_json::Value::Null))
                }
                OutputFormat::Table => print_table(
                    &["PROVIDER", "READY", "MODELS", "NOTE"],
                    &statuses
                        .iter()
                        .map(|s| {
                            let v = val(s);
                            let ready = v
                                .get("configured")
                                .and_then(|c| c.as_bool())
                                .unwrap_or(false);
                            vec![
                                str_field(&v, &["kind", "provider", "id"]),
                                if ready {
                                    "yes".to_string()
                                } else {
                                    "no".to_string()
                                },
                                v.get("models")
                                    .and_then(|m| m.as_array())
                                    .map(|m| m.len().to_string())
                                    .unwrap_or_else(|| "-".to_string()),
                                str_field(&v, &["error"]),
                            ]
                        })
                        .collect::<Vec<_>>(),
                ),
            }
            Ok(())
        }
        ProviderCmd::Setup { id, key, base_url } => {
            let kind = parse_provider_kind(id)?;
            let api_key = match key.clone() {
                Some(explicit) => explicit,
                None => super::output::prompt_secret(&format!(
                    "API key for {} (stored in the OS keyring, never shown again)",
                    kind.as_str()
                ))?,
            };
            if api_key.trim().is_empty() {
                return Err(CliError::usage("the API key must not be empty"));
            }
            ctx.core
                .agents
                .providers()
                .set_credentials(kind, &api_key)?;
            if let Some(url) = base_url {
                ctx.core
                    .agents
                    .providers()
                    .set_base_url(kind, Some(url.clone()))?;
            }
            println!(
                "Provider {} is ready. Create an agent with `keres agent create NAME --provider {}`.",
                kind.as_str(),
                kind.as_str()
            );
            Ok(())
        }
        ProviderCmd::Test { id } => {
            let kind = parse_provider_kind(id)?;
            println!("Testing the {} connection…", kind.as_str());
            let notes = ctx.core.agents.providers().test(kind)?;
            print_success(
                format,
                "Provider test complete.",
                serde_json::json!({ "provider": kind.as_str(), "notes": notes }),
            );
            Ok(())
        }
        ProviderCmd::Disconnect { id } => {
            let kind = parse_provider_kind(id)?;
            if super::output::confirm(
                &format!("Remove the stored {} credentials?", kind.as_str()),
                ctx.global.yes,
            )? {
                ctx.core.agents.providers().clear_credentials(kind)?;
                println!("Provider {} disconnected.", kind.as_str());
            } else {
                println!("Kept the credentials.");
            }
            Ok(())
        }
    }
}
