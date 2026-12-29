//! MCP tool handlers (Stage 11).
//!
//! Every tool is a thin adapter over the [`ToolBackend`]: parse arguments,
//! authorize by tier (checked again in the server), build a typed
//! [`AutomationOperation`] or manager call, and shape the result into MCP
//! content blocks. No browser logic lives here — that belongs to the Stage 10
//! Automation API and below.

use serde::Deserialize;
use serde_json::{json, Value};

use crate::automation::model::{
    ActionResult, ActionStatus, AutomationOperation, AutomationRequest, CookieModel, ElementTarget,
    Locator, SnapshotLimits, StorageType, UrlPattern,
};
use crate::errors::{ErrorCategory, KeresError, KeresErrorDto};
use crate::human::mcp_replay::WorkflowReplayRequest;
use crate::mcp::preset::{self, ToolTier};
use crate::mcp::protocol::{ContentBlock, ToolCallResult};
use crate::mcp::registry::{target_schema, ToolContext, ToolDef, ToolError};
use crate::profile::model::ProfileState;
use crate::runtime::id::next_action_id;
use crate::session::model::{PageState, SessionDescriptor, SessionOwner};

// --- argument DTOs -----------------------------------------------------------
//
// Arguments are validated by deserializing into typed structs; unknown fields
// are ignored for client compatibility, but every field that participates in
// behavior is strictly typed.

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SessionArgs {
    session_id: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PageArgs {
    session_id: String,
    page_id: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct InspectArgs {
    session_id: String,
    page_id: Option<String>,
    #[serde(default)]
    include_html: Option<bool>,
    #[serde(default)]
    include_network: Option<bool>,
    #[serde(default)]
    include_cookies: Option<bool>,
    /// Optional response body: URL substring that identifies the API call.
    #[serde(default)]
    response_pattern: Option<String>,
    #[serde(default)]
    method: Option<String>,
    #[serde(default)]
    max_bytes: Option<usize>,
    #[serde(default)]
    include_existing: Option<bool>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct NavigateArgs {
    session_id: String,
    page_id: Option<String>,
    url: String,
    wait_until: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ClickArgs {
    session_id: String,
    page_id: Option<String>,
    target: ElementTarget,
    click_count: Option<u32>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct FillArgs {
    session_id: String,
    page_id: Option<String>,
    target: ElementTarget,
    value: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct TypeArgs {
    session_id: String,
    page_id: Option<String>,
    target: ElementTarget,
    text: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PressArgs {
    session_id: String,
    page_id: Option<String>,
    key: String,
    target: Option<ElementTarget>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SelectOptionArgs {
    session_id: String,
    page_id: Option<String>,
    target: ElementTarget,
    values: Vec<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ScrollArgs {
    session_id: String,
    page_id: Option<String>,
    x: i64,
    y: i64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct WaitArgs {
    session_id: String,
    page_id: Option<String>,
    selector: Option<Locator>,
    state: Option<String>,
    url_glob: Option<String>,
    url_contains: Option<String>,
    url_exact: Option<String>,
    load_state: Option<String>,
    function: Option<String>,
    ms: Option<u64>,
    timeout_ms: Option<u64>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SnapshotArgs {
    session_id: String,
    page_id: Option<String>,
    #[serde(default)]
    limits: Option<SnapshotLimits>,
    #[serde(default)]
    interactive_only: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ScreenshotArgs {
    session_id: String,
    page_id: Option<String>,
    mode: Option<String>,
    format: Option<String>,
    quality: Option<u8>,
    target: Option<ElementTarget>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct GetTextArgs {
    session_id: String,
    page_id: Option<String>,
    target: ElementTarget,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct GetAttributeArgs {
    session_id: String,
    page_id: Option<String>,
    target: ElementTarget,
    name: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct EvaluateArgs {
    session_id: String,
    page_id: Option<String>,
    script: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SetCookieArgs {
    session_id: String,
    page_id: Option<String>,
    cookie: CookieModel,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct DeleteCookieArgs {
    session_id: String,
    page_id: Option<String>,
    name: String,
    url: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct StorageArgs {
    session_id: String,
    page_id: Option<String>,
    storage_type: StorageType,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SetStorageArgs {
    session_id: String,
    page_id: Option<String>,
    storage_type: StorageType,
    key: String,
    value: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RemoveStorageArgs {
    session_id: String,
    page_id: Option<String>,
    storage_type: StorageType,
    key: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ProfileIdArgs {
    profile_id: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ClosePageArgs {
    session_id: String,
    page_id: String,
}

// --- helpers ------------------------------------------------------------------

fn parse_args<T: serde::de::DeserializeOwned>(value: Value) -> Result<T, ToolError> {
    serde_json::from_value(value)
        .map_err(|error| ToolError::invalid_params(format!("invalid arguments: {error}")))
}

/// Resolves the operation target page. When `page_id` is omitted the first
/// ready/active page of the session is used so agents do not need to track
/// page ids through single-page workflows.
fn resolve_page(
    ctx: &ToolContext<'_>,
    session_id: &str,
    page_id: Option<&str>,
) -> Result<String, ToolError> {
    if let Some(page_id) = page_id {
        return Ok(page_id.to_string());
    }
    let pages = ctx.backend.pages(session_id)?;
    pages
        .iter()
        .find(|page| matches!(page.state, PageState::Ready | PageState::Active))
        .or_else(|| pages.first())
        .map(|page| page.page_id.clone())
        .ok_or_else(|| {
            ToolError::from_keres(&KeresError::page_not_found("the session has no open pages"))
        })
}

/// Executes one automation operation and converts the outcome to MCP content.
/// Execution failures carry the structured Keres error as JSON-RPC `data`.
fn run_operation(
    ctx: &ToolContext<'_>,
    session_id: &str,
    operation: AutomationOperation,
) -> Result<Value, ToolError> {
    let action_id = ctx
        .action_slot
        .lock()
        .expect("action slot poisoned")
        .take()
        .unwrap_or_else(next_action_id);
    let request = AutomationRequest {
        session_id: session_id.to_string(),
        action_id: Some(action_id),
        operation,
    };
    let result = ctx
        .backend
        .execute_automation(request)
        .map_err(|error| ToolError::from_keres(&error))?;
    finish(result)
}

fn finish(result: ActionResult) -> Result<Value, ToolError> {
    match result.status {
        ActionStatus::Completed => Ok(result.data.unwrap_or(Value::Null)),
        ActionStatus::Cancelled => {
            let dto = result
                .error
                .unwrap_or(KeresError::action_cancelled("the operation").to_dto());
            Err(ToolError::from_dto(&dto))
        }
        ActionStatus::Failed | ActionStatus::Timeout => {
            let dto = result.error.unwrap_or(KeresErrorDto {
                code: "AUTOMATION_FAILED".to_string(),
                category: ErrorCategory::Automation,
                message: "the browser operation failed".to_string(),
                context: None,
                recoverable: true,
            });
            Err(ToolError::from_dto(&dto))
        }
    }
}

fn require_non_empty(value: &str, what: &str) -> Result<(), ToolError> {
    if value.trim().is_empty() {
        Err(ToolError::invalid_params(format!(
            "{what} must not be empty"
        )))
    } else {
        Ok(())
    }
}

/// Slim profile metadata for agents: never filesystem paths or network
/// configuration (AGENTS.md §15).
fn profile_summary(descriptor: &crate::profile::model::ProfileDescriptor) -> Value {
    json!({
        "id": descriptor.id,
        "name": descriptor.name,
        "engine": descriptor.engine.to_string(),
        "status": descriptor.status,
        "runtimeId": descriptor.runtime_id,
        "headless": descriptor.headless,
    })
}

fn session_summary(
    descriptor: &SessionDescriptor,
    preset: crate::config::McpAccessPreset,
) -> Value {
    let owned_by_mcp = matches!(&descriptor.owner, SessionOwner::ApiClient { .. });
    json!({
        "sessionId": descriptor.session_id,
        "profileId": descriptor.profile_id,
        "engine": descriptor.engine.to_string(),
        "state": descriptor.state,
        "ownerType": owner_label(&descriptor.owner),
        "controllableByMcp": owned_by_mcp && preset::allows_tier(preset, ToolTier::Standard),
        "webdriverValue": descriptor.capabilities.webdriver_value,
        "pageCount": descriptor.page_count,
    })
}

fn owner_label(owner: &SessionOwner) -> &'static str {
    match owner {
        SessionOwner::User { .. } => "user",
        SessionOwner::Agent { .. } => "agent",
        SessionOwner::Task { .. } => "task",
        SessionOwner::System => "system",
        SessionOwner::ApiClient { .. } => "api_client",
    }
}

fn page_summary(page: &crate::session::model::PageModel) -> Value {
    json!({
        "pageId": page.page_id,
        "url": page.url,
        "title": page.title,
        "state": page.state,
    })
}

// --- handlers -------------------------------------------------------------------

fn handle_sessions(ctx: &ToolContext<'_>, _args: Value) -> Result<ToolCallResult, ToolError> {
    let sessions = ctx
        .backend
        .list_sessions()
        .iter()
        .map(|descriptor| session_summary(descriptor, ctx.preset))
        .collect::<Vec<_>>();
    Ok(ToolCallResult::structured(&json!({ "sessions": sessions })))
}

fn handle_session(ctx: &ToolContext<'_>, args: Value) -> Result<ToolCallResult, ToolError> {
    let session_id = args
        .get("sessionId")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string);
    let profile_id = args
        .get("profileId")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string);
    let session = match (session_id, profile_id) {
        (Some(id), _) => ctx.backend.session(&id)?,
        (None, Some(profile)) => ctx
            .backend
            .list_sessions()
            .into_iter()
            .find(|session| session.profile_id.as_deref() == Some(profile.as_str()))
            .ok_or_else(|| {
                ToolError::from_keres(&KeresError::session_not_found(format!(
                    "no open session for profile {profile}"
                )))
            })?,
        (None, None) => {
            return Err(ToolError::invalid_params(
                "pass sessionId (from browser_open) or profileId",
            ))
        }
    };
    let pages = ctx.backend.pages(&session.session_id)?;
    Ok(ToolCallResult::structured(&json!({
        "session": session_summary(&session, ctx.preset),
        "pages": pages.iter().map(page_summary).collect::<Vec<_>>(),
    })))
}

fn handle_open(ctx: &ToolContext<'_>, args: Value) -> Result<ToolCallResult, ToolError> {
    let args: ProfileIdArgs = parse_args(args)?;
    let profile = ctx.backend.profile(&args.profile_id)?;

    // Attach semantics: an MCP-owned session on this runtime is reused.
    // Sessions owned by the desktop user are never adopted — their full
    // permissions would leak to the connection (privilege-escalation guard).
    if let Some(runtime_id) = &profile.runtime_id {
        let existing = ctx
            .backend
            .list_sessions()
            .into_iter()
            .find(|session| &session.runtime_id == runtime_id);
        if let Some(session) = existing {
            if !matches!(&session.owner, SessionOwner::ApiClient { .. }) {
                return Err(ToolError::from_keres(
                    &KeresError::session_permission_denied(
                        "desktop user",
                        "attach to this session; open it from the Keres UI instead",
                    ),
                ));
            }
            let pages = ctx.backend.pages(&session.session_id)?;
            return Ok(ToolCallResult::structured(&json!({
                "attached": true,
                "session": session_summary(&session, ctx.preset),
                "pages": pages.iter().map(page_summary).collect::<Vec<_>>(),
            })));
        }
    }

    // Launch when needed, then bind an MCP-owned session carrying exactly the
    // user-granted preset permissions.
    let runtime_id = match (&profile.runtime_id, profile.status) {
        (Some(runtime_id), ProfileState::Running | ProfileState::Starting) => runtime_id.clone(),
        _ => {
            let launched = ctx.backend.launch_profile(&profile.id)?;
            launched.runtime_id.ok_or_else(|| {
                ToolError::from_keres(&KeresError::runtime_unavailable(&profile.id))
            })?
        }
    };
    let permissions = preset::session_permissions(ctx.preset);
    let session = ctx.backend.create_session(
        &runtime_id,
        SessionOwner::ApiClient {
            id: ctx.connection_id.to_string(),
        },
        permissions,
    )?;
    let mut pages = ctx.backend.pages(&session.session_id)?;
    if pages.is_empty() {
        ctx.backend.create_page(&session.session_id)?;
        pages = ctx.backend.pages(&session.session_id)?;
    }
    Ok(ToolCallResult::structured(&json!({
        "attached": false,
        "session": session_summary(&session, ctx.preset),
        "pages": pages.iter().map(page_summary).collect::<Vec<_>>(),
    })))
}

fn handle_close(ctx: &ToolContext<'_>, args: Value) -> Result<ToolCallResult, ToolError> {
    let args: SessionArgs = parse_args(args)?;
    ctx.backend.close_session(&args.session_id)?;
    Ok(ToolCallResult::text("session closed"))
}

fn handle_pages(ctx: &ToolContext<'_>, args: Value) -> Result<ToolCallResult, ToolError> {
    let args: SessionArgs = parse_args(args)?;
    let pages = ctx.backend.pages(&args.session_id)?;
    Ok(ToolCallResult::structured(&json!({
        "pages": pages.iter().map(page_summary).collect::<Vec<_>>()
    })))
}

fn handle_new_page(ctx: &ToolContext<'_>, args: Value) -> Result<ToolCallResult, ToolError> {
    let args: SessionArgs = parse_args(args)?;
    let page = ctx.backend.create_page(&args.session_id)?;
    Ok(ToolCallResult::structured(&page_summary(&page)))
}

fn handle_close_page(ctx: &ToolContext<'_>, args: Value) -> Result<ToolCallResult, ToolError> {
    let args: ClosePageArgs = parse_args(args)?;
    ctx.backend.close_page(&args.session_id, &args.page_id)?;
    Ok(ToolCallResult::text("page closed"))
}

fn handle_navigate(ctx: &ToolContext<'_>, args: Value) -> Result<ToolCallResult, ToolError> {
    use crate::automation::model::NavigationWaitUntil;
    let args: NavigateArgs = parse_args(args)?;
    require_non_empty(&args.url, "url")?;
    let wait_until = match args.wait_until.as_deref() {
        None => None,
        Some(raw) => Some(parse_screaming_enum::<NavigationWaitUntil>(
            raw,
            "wait_until",
        )?),
    };
    let page_id = resolve_page(ctx, &args.session_id, args.page_id.as_deref())?;
    let data = run_operation(
        ctx,
        &args.session_id,
        AutomationOperation::Navigate {
            page_id,
            url: args.url.clone(),
            wait_until,
        },
    )?;
    Ok(ToolCallResult::structured(&data))
}

/// Parses enum arguments leniently. Tries the value as given first (covers
/// special-cased serde spellings such as `network_idle`), then uppercase
/// (covers SCREAMING_SNAKE_CASE representations like `DOM_CONTENT_LOADED`).
fn parse_screaming_enum<T: serde::de::DeserializeOwned>(
    raw: &str,
    what: &str,
) -> Result<T, ToolError> {
    let trimmed = raw.trim();
    for candidate in [trimmed.to_string(), trimmed.to_ascii_uppercase()] {
        if let Ok(parsed) = serde_json::from_value::<T>(Value::String(candidate)) {
            return Ok(parsed);
        }
    }
    Err(ToolError::invalid_params(format!(
        "unsupported {what} value: {raw}"
    )))
}

fn simple_op<F>(ctx: &ToolContext<'_>, args: Value, build: F) -> Result<ToolCallResult, ToolError>
where
    F: FnOnce(String) -> AutomationOperation,
{
    let args: PageArgs = parse_args(args)?;
    let page_id = resolve_page(ctx, &args.session_id, args.page_id.as_deref())?;
    run_operation(ctx, &args.session_id, build(page_id))?;
    Ok(ToolCallResult::text("completed"))
}

fn handle_click(ctx: &ToolContext<'_>, args: Value) -> Result<ToolCallResult, ToolError> {
    let args: ClickArgs = parse_args(args)?;
    let page_id = resolve_page(ctx, &args.session_id, args.page_id.as_deref())?;
    run_operation(
        ctx,
        &args.session_id,
        AutomationOperation::Click {
            page_id,
            target: args.target,
            click_count: args.click_count,
        },
    )?;
    Ok(ToolCallResult::text("clicked"))
}

fn handle_fill(ctx: &ToolContext<'_>, args: Value) -> Result<ToolCallResult, ToolError> {
    let args: FillArgs = parse_args(args)?;
    let page_id = resolve_page(ctx, &args.session_id, args.page_id.as_deref())?;
    run_operation(
        ctx,
        &args.session_id,
        AutomationOperation::Fill {
            page_id,
            target: args.target,
            value: args.value,
        },
    )?;
    Ok(ToolCallResult::text("filled"))
}

fn handle_type(ctx: &ToolContext<'_>, args: Value) -> Result<ToolCallResult, ToolError> {
    let args: TypeArgs = parse_args(args)?;
    let page_id = resolve_page(ctx, &args.session_id, args.page_id.as_deref())?;
    run_operation(
        ctx,
        &args.session_id,
        AutomationOperation::TypeText {
            page_id,
            target: args.target,
            text: args.text,
        },
    )?;
    Ok(ToolCallResult::text("typed"))
}

fn handle_press(ctx: &ToolContext<'_>, args: Value) -> Result<ToolCallResult, ToolError> {
    let args: PressArgs = parse_args(args)?;
    require_non_empty(&args.key, "key")?;
    let page_id = resolve_page(ctx, &args.session_id, args.page_id.as_deref())?;
    match args.target {
        Some(target) => {
            run_operation(
                ctx,
                &args.session_id,
                AutomationOperation::Press {
                    page_id,
                    target,
                    key: args.key,
                },
            )?;
        }
        None => {
            // A page-level key press is synthesized as down+up so no element
            // focus assumption is required.
            run_operation(
                ctx,
                &args.session_id,
                AutomationOperation::Batch {
                    actions: vec![
                        crate::automation::model::BatchAction {
                            action_id: None,
                            operation: Box::new(AutomationOperation::KeyDown {
                                page_id: page_id.clone(),
                                key: args.key.clone(),
                            }),
                        },
                        crate::automation::model::BatchAction {
                            action_id: None,
                            operation: Box::new(AutomationOperation::KeyUp {
                                page_id,
                                key: args.key,
                            }),
                        },
                    ],
                },
            )?;
        }
    }
    Ok(ToolCallResult::text("pressed"))
}

fn handle_hover(ctx: &ToolContext<'_>, args: Value) -> Result<ToolCallResult, ToolError> {
    let args: ClickArgs = parse_args(args)?;
    let page_id = resolve_page(ctx, &args.session_id, args.page_id.as_deref())?;
    run_operation(
        ctx,
        &args.session_id,
        AutomationOperation::Hover {
            page_id,
            target: args.target,
        },
    )?;
    Ok(ToolCallResult::text("hovered"))
}

fn handle_select_option(ctx: &ToolContext<'_>, args: Value) -> Result<ToolCallResult, ToolError> {
    let args: SelectOptionArgs = parse_args(args)?;
    let page_id = resolve_page(ctx, &args.session_id, args.page_id.as_deref())?;
    run_operation(
        ctx,
        &args.session_id,
        AutomationOperation::SelectOption {
            page_id,
            target: args.target,
            values: args.values,
        },
    )?;
    Ok(ToolCallResult::text("selected"))
}

fn handle_scroll(ctx: &ToolContext<'_>, args: Value) -> Result<ToolCallResult, ToolError> {
    let args: ScrollArgs = parse_args(args)?;
    let page_id = resolve_page(ctx, &args.session_id, args.page_id.as_deref())?;
    run_operation(
        ctx,
        &args.session_id,
        AutomationOperation::Scroll {
            page_id,
            x: args.x,
            y: args.y,
        },
    )?;
    Ok(ToolCallResult::text("scrolled"))
}

fn handle_wait(ctx: &ToolContext<'_>, args: Value) -> Result<ToolCallResult, ToolError> {
    use crate::automation::model::{LoadState, WaitForSelectorState};
    let args: WaitArgs = parse_args(args)?;
    let page_id = resolve_page(ctx, &args.session_id, args.page_id.as_deref())?;
    let timeout_ms = args.timeout_ms;
    let provided = [
        args.selector.is_some(),
        args.url_glob.is_some() || args.url_contains.is_some() || args.url_exact.is_some(),
        args.load_state.is_some(),
        args.function.is_some(),
        args.ms.is_some(),
    ];
    if provided.iter().filter(|flag| **flag).count() != 1 {
        return Err(ToolError::invalid_params(
            "provide exactly one of: selector, url_glob/url_contains/url_exact, load_state, function, ms",
        ));
    }
    let operation = if let Some(selector) = args.selector {
        let state = match args.state.as_deref() {
            None => WaitForSelectorState::Visible,
            Some(raw) => parse_screaming_enum::<WaitForSelectorState>(raw, "state")?,
        };
        AutomationOperation::WaitForSelector {
            page_id,
            locator: selector,
            state,
            timeout_ms,
        }
    } else if let Some(glob) = args.url_glob {
        AutomationOperation::WaitForUrl {
            page_id,
            pattern: UrlPattern::Glob { value: glob },
            timeout_ms,
        }
    } else if let Some(fragment) = args.url_contains {
        AutomationOperation::WaitForUrl {
            page_id,
            pattern: UrlPattern::Contains { value: fragment },
            timeout_ms,
        }
    } else if let Some(exact) = args.url_exact {
        AutomationOperation::WaitForUrl {
            page_id,
            pattern: UrlPattern::Exact { value: exact },
            timeout_ms,
        }
    } else if let Some(raw) = args.load_state {
        let state = parse_screaming_enum::<LoadState>(&raw, "load_state")?;
        AutomationOperation::WaitForLoadState {
            page_id,
            state,
            timeout_ms,
        }
    } else if let Some(script) = args.function {
        AutomationOperation::WaitForFunction {
            page_id,
            script,
            timeout_ms,
        }
    } else {
        AutomationOperation::WaitForTimeout {
            page_id,
            ms: args.ms.unwrap_or_default(),
        }
    };
    run_operation(ctx, &args.session_id, operation)?;
    Ok(ToolCallResult::text("condition met"))
}

fn handle_snapshot(ctx: &ToolContext<'_>, args: Value) -> Result<ToolCallResult, ToolError> {
    let args: SnapshotArgs = parse_args(args)?;
    let page_id = resolve_page(ctx, &args.session_id, args.page_id.as_deref())?;
    let mut limits = args.limits.unwrap_or_default();
    if args.interactive_only {
        limits.interactive_only = true;
    }
    let data = run_operation(
        ctx,
        &args.session_id,
        AutomationOperation::Snapshot {
            page_id,
            limits: Some(limits),
        },
    )?;
    Ok(ToolCallResult::structured(&data))
}

fn handle_screenshot(ctx: &ToolContext<'_>, args: Value) -> Result<ToolCallResult, ToolError> {
    use crate::automation::model::{ScreenshotFormat, ScreenshotMode, ScreenshotOptions};
    let args: ScreenshotArgs = parse_args(args)?;
    let page_id = resolve_page(ctx, &args.session_id, args.page_id.as_deref())?;
    let format = match args.format.as_deref() {
        None => ScreenshotFormat::Png,
        Some(raw) => parse_screaming_enum::<ScreenshotFormat>(raw, "format")?,
    };
    let quality = args.quality;
    let mode = match args.mode.as_deref() {
        None => ScreenshotMode::Viewport,
        Some(raw) => parse_screaming_enum::<ScreenshotMode>(raw, "mode")?,
    };
    let data = match mode {
        ScreenshotMode::Element => {
            let target = args
                .target
                .ok_or_else(|| ToolError::invalid_params("mode \"element\" requires a target"))?;
            run_operation(
                ctx,
                &args.session_id,
                AutomationOperation::ScreenshotElement {
                    page_id,
                    target,
                    format,
                    quality,
                },
            )?
        }
        other => {
            let options = ScreenshotOptions {
                mode: other,
                format,
                quality,
                full_page: matches!(other, ScreenshotMode::FullPage),
            };
            run_operation(
                ctx,
                &args.session_id,
                AutomationOperation::Screenshot { page_id, options },
            )?
        }
    };
    let payload: crate::automation::model::ScreenshotData =
        serde_json::from_value(data).map_err(|error| {
            ToolError::from_keres(&KeresError::internal(format!(
                "screenshot payload was malformed: {error}"
            )))
        })?;
    let format_label = if matches!(
        payload.format,
        crate::automation::model::ScreenshotFormat::Png
    ) {
        "png"
    } else {
        "jpeg"
    };
    Ok(ToolCallResult {
        content: vec![
            ContentBlock::image(payload.base64, payload.mime),
            ContentBlock::text(format!(
                "{}x{} {}",
                payload.width, payload.height, format_label
            )),
        ],
        is_error: false,
    })
}

fn handle_get_text(ctx: &ToolContext<'_>, args: Value) -> Result<ToolCallResult, ToolError> {
    let args: GetTextArgs = parse_args(args)?;
    let page_id = resolve_page(ctx, &args.session_id, args.page_id.as_deref())?;
    let data = run_operation(
        ctx,
        &args.session_id,
        AutomationOperation::GetText {
            page_id,
            target: args.target,
        },
    )?;
    Ok(text_result_from_value(data))
}

fn text_result_from_value(data: Value) -> ToolCallResult {
    match data {
        Value::Null => ToolCallResult::text("(none)"),
        Value::String(text) => ToolCallResult::text(text),
        other => ToolCallResult::structured(&other),
    }
}

fn handle_get_attribute(ctx: &ToolContext<'_>, args: Value) -> Result<ToolCallResult, ToolError> {
    let args: GetAttributeArgs = parse_args(args)?;
    require_non_empty(&args.name, "name")?;
    let page_id = resolve_page(ctx, &args.session_id, args.page_id.as_deref())?;
    let data = run_operation(
        ctx,
        &args.session_id,
        AutomationOperation::GetAttribute {
            page_id,
            target: args.target,
            name: args.name,
        },
    )?;
    Ok(text_result_from_value(data))
}

/// URL/title reads reuse a zero-element snapshot instead of script evaluation:
/// they stay available under observation-only permissions and avoid granting
/// JavaScript execution just to read location state.
fn read_page_state(
    ctx: &ToolContext<'_>,
    session_id: &str,
    page_id: Option<&str>,
) -> Result<(String, String), ToolError> {
    let page = resolve_page(ctx, session_id, page_id)?;
    let data = run_operation(
        ctx,
        session_id,
        AutomationOperation::Snapshot {
            page_id: page,
            limits: Some(SnapshotLimits {
                max_elements: 0,
                ..SnapshotLimits::default()
            }),
        },
    )?;
    let url = data["url"].as_str().unwrap_or_default().to_string();
    let title = data["title"].as_str().unwrap_or_default().to_string();
    Ok((url, title))
}

fn handle_get_url(ctx: &ToolContext<'_>, args: Value) -> Result<ToolCallResult, ToolError> {
    let args: PageArgs = parse_args(args)?;
    let (url, _) = read_page_state(ctx, &args.session_id, args.page_id.as_deref())?;
    Ok(ToolCallResult::text(url))
}

fn handle_get_title(ctx: &ToolContext<'_>, args: Value) -> Result<ToolCallResult, ToolError> {
    let args: PageArgs = parse_args(args)?;
    let (_, title) = read_page_state(ctx, &args.session_id, args.page_id.as_deref())?;
    Ok(ToolCallResult::text(title))
}

fn handle_evaluate(ctx: &ToolContext<'_>, args: Value) -> Result<ToolCallResult, ToolError> {
    let args: EvaluateArgs = parse_args(args)?;
    require_non_empty(&args.script, "script")?;
    let page_id = resolve_page(ctx, &args.session_id, args.page_id.as_deref())?;
    let data = run_operation(
        ctx,
        &args.session_id,
        AutomationOperation::Evaluate {
            page_id,
            script: args.script,
        },
    )?;
    Ok(ToolCallResult::structured(&data))
}

fn cookies_op(
    ctx: &ToolContext<'_>,
    session_id: &str,
    operation: AutomationOperation,
) -> Result<ToolCallResult, ToolError> {
    let data = run_operation(ctx, session_id, operation)?;
    Ok(match data {
        Value::Null => ToolCallResult::text("completed"),
        other => ToolCallResult::structured(&other),
    })
}

fn handle_get_cookies(ctx: &ToolContext<'_>, args: Value) -> Result<ToolCallResult, ToolError> {
    let args: PageArgs = parse_args(args)?;
    let page_id = resolve_page(ctx, &args.session_id, args.page_id.as_deref())?;
    cookies_op(
        ctx,
        &args.session_id,
        AutomationOperation::GetCookies { page_id },
    )
}

fn handle_set_cookie(ctx: &ToolContext<'_>, args: Value) -> Result<ToolCallResult, ToolError> {
    let args: SetCookieArgs = parse_args(args)?;
    let page_id = resolve_page(ctx, &args.session_id, args.page_id.as_deref())?;
    cookies_op(
        ctx,
        &args.session_id,
        AutomationOperation::SetCookie {
            page_id,
            cookie: args.cookie,
        },
    )
}

fn handle_delete_cookie(ctx: &ToolContext<'_>, args: Value) -> Result<ToolCallResult, ToolError> {
    let args: DeleteCookieArgs = parse_args(args)?;
    let page_id = resolve_page(ctx, &args.session_id, args.page_id.as_deref())?;
    cookies_op(
        ctx,
        &args.session_id,
        AutomationOperation::DeleteCookie {
            page_id,
            name: args.name,
            url: args.url,
        },
    )
}

fn handle_clear_cookies(ctx: &ToolContext<'_>, args: Value) -> Result<ToolCallResult, ToolError> {
    let args: PageArgs = parse_args(args)?;
    let page_id = resolve_page(ctx, &args.session_id, args.page_id.as_deref())?;
    cookies_op(
        ctx,
        &args.session_id,
        AutomationOperation::ClearCookies { page_id },
    )
}

fn handle_get_storage(ctx: &ToolContext<'_>, args: Value) -> Result<ToolCallResult, ToolError> {
    let args: StorageArgs = parse_args(args)?;
    let page_id = resolve_page(ctx, &args.session_id, args.page_id.as_deref())?;
    cookies_op(
        ctx,
        &args.session_id,
        AutomationOperation::GetStorage {
            page_id,
            storage_type: args.storage_type,
        },
    )
}

fn handle_set_storage(ctx: &ToolContext<'_>, args: Value) -> Result<ToolCallResult, ToolError> {
    let args: SetStorageArgs = parse_args(args)?;
    let page_id = resolve_page(ctx, &args.session_id, args.page_id.as_deref())?;
    cookies_op(
        ctx,
        &args.session_id,
        AutomationOperation::SetStorage {
            page_id,
            storage_type: args.storage_type,
            key: args.key,
            value: args.value,
        },
    )
}

fn handle_remove_storage(ctx: &ToolContext<'_>, args: Value) -> Result<ToolCallResult, ToolError> {
    let args: RemoveStorageArgs = parse_args(args)?;
    let page_id = resolve_page(ctx, &args.session_id, args.page_id.as_deref())?;
    cookies_op(
        ctx,
        &args.session_id,
        AutomationOperation::RemoveStorage {
            page_id,
            storage_type: args.storage_type,
            key: args.key,
        },
    )
}

fn handle_clear_storage(ctx: &ToolContext<'_>, args: Value) -> Result<ToolCallResult, ToolError> {
    let args: StorageArgs = parse_args(args)?;
    let page_id = resolve_page(ctx, &args.session_id, args.page_id.as_deref())?;
    cookies_op(
        ctx,
        &args.session_id,
        AutomationOperation::ClearStorage {
            page_id,
            storage_type: args.storage_type,
        },
    )
}

fn handle_network_requests(
    ctx: &ToolContext<'_>,
    args: Value,
) -> Result<ToolCallResult, ToolError> {
    let args: PageArgs = parse_args(args)?;
    let page_id = resolve_page(ctx, &args.session_id, args.page_id.as_deref())?;
    let data = run_operation(
        ctx,
        &args.session_id,
        AutomationOperation::ListNetworkRequests { page_id },
    )?;
    Ok(ToolCallResult::structured(&data))
}

/// One inspection call for a connected page: HTML/text, request metadata,
/// cookie metadata, and optionally one response body. Cookie VALUES are
/// deliberately excluded; use browser_fetch/browser_network_body when the
/// browser's authenticated context is needed without exposing secrets.
fn handle_inspect(ctx: &ToolContext<'_>, args: Value) -> Result<ToolCallResult, ToolError> {
    let args: InspectArgs = parse_args(args)?;
    let page_id = resolve_page(ctx, &args.session_id, args.page_id.as_deref())?;
    let include_html = args.include_html.unwrap_or(true);
    let include_network = args.include_network.unwrap_or(true);
    let include_cookies = args.include_cookies.unwrap_or(true);
    let mut out = json!({
        "pageId": page_id,
        "cookieValuesIncluded": false,
    });
    let page_script = format!(
        "(() => {{ const out = {{ url: location.href, title: document.title, text: ((document.body && document.body.innerText) || '').slice(0, 50000) }}; if ({include_html}) out.html = (document.documentElement.outerHTML || '').slice(0, 4194304); return out; }})()"
    );
    let page = run_operation(
        ctx,
        &args.session_id,
        AutomationOperation::Evaluate {
            page_id: page_id.clone(),
            script: page_script,
        },
    )?;
    if let Some(map) = out.as_object_mut() {
        if let Some(page) = page.as_object() {
            for key in ["url", "title", "text", "html"] {
                if let Some(value) = page.get(key) {
                    map.insert(key.to_string(), value.clone());
                }
            }
        }
    }
    if include_network {
        let requests = run_operation(
            ctx,
            &args.session_id,
            AutomationOperation::ListNetworkRequests {
                page_id: page_id.clone(),
            },
        )?;
        if let Some(map) = out.as_object_mut() {
            map.insert("network".to_string(), requests);
        }
    }
    if include_cookies {
        let cookies = run_operation(
            ctx,
            &args.session_id,
            AutomationOperation::GetCookies {
                page_id: page_id.clone(),
            },
        )?;
        let metadata: Vec<Value> = cookies
            .as_array()
            .map(|items| {
                items
                    .iter()
                    .take(500)
                    .map(|cookie| {
                        json!({
                            "name": cookie.get("name").cloned().unwrap_or(Value::Null),
                            "domain": cookie.get("domain").cloned().unwrap_or(Value::Null),
                            "path": cookie.get("path").cloned().unwrap_or(Value::Null),
                            "secure": cookie.get("secure").cloned().unwrap_or(Value::Null),
                            "httpOnly": cookie.get("httpOnly").cloned().unwrap_or(Value::Null),
                            "sameSite": cookie.get("sameSite").cloned().unwrap_or(Value::Null),
                            "expiresMs": cookie.get("expiresMs").cloned().unwrap_or(Value::Null),
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();
        if let Some(map) = out.as_object_mut() {
            map.insert("cookies".to_string(), Value::Array(metadata));
        }
    }
    if let Some(pattern) = args
        .response_pattern
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        let response = run_operation(
            ctx,
            &args.session_id,
            AutomationOperation::WaitForResponse {
                page_id: page_id.clone(),
                url_pattern: pattern.to_string(),
                method: args
                    .method
                    .as_deref()
                    .map(str::trim)
                    .filter(|value| !value.is_empty() && !value.eq_ignore_ascii_case("ANY"))
                    .map(str::to_ascii_uppercase),
                timeout_ms: Some(30_000),
                max_bytes: Some(
                    args.max_bytes
                        .unwrap_or(2 * 1024 * 1024)
                        .clamp(1, 8 * 1024 * 1024),
                ),
                include_existing: args.include_existing.unwrap_or(true),
            },
        )?;
        if let Some(map) = out.as_object_mut() {
            map.insert("response".to_string(), response);
        }
    }
    Ok(ToolCallResult::structured(&out))
}

fn handle_capabilities(ctx: &ToolContext<'_>, args: Value) -> Result<ToolCallResult, ToolError> {
    let args: SessionArgs = parse_args(args)?;
    let automation = ctx
        .backend
        .automation_capabilities(&args.session_id)
        .map_err(|error| ToolError::from_keres(&error))?;
    let session = ctx
        .backend
        .session(&args.session_id)
        .map_err(|error| ToolError::from_keres(&error))?;
    // Honest engine disclosure: Camoufox reports navigator.webdriver always
    // false; stock engines report true while automated (AGENTS.md §48).
    Ok(ToolCallResult::structured(&json!({
        "engine": session.engine.to_string(),
        "protocol": session.capabilities.protocol,
        "webdriverDisclosure": session.capabilities.webdriver_disclosure,
        "webdriverValue": session.capabilities.webdriver_value,
        "automation": serde_json::to_value(&automation).unwrap_or_default(),
    })))
}

fn handle_profile_list(ctx: &ToolContext<'_>, _args: Value) -> Result<ToolCallResult, ToolError> {
    let profiles = ctx
        .backend
        .profiles()
        .iter()
        .map(profile_summary)
        .collect::<Vec<_>>();
    Ok(ToolCallResult::structured(&json!({ "profiles": profiles })))
}

fn handle_profile_get(ctx: &ToolContext<'_>, args: Value) -> Result<ToolCallResult, ToolError> {
    let args: ProfileIdArgs = parse_args(args)?;
    let profile = ctx
        .backend
        .profile(&args.profile_id)
        .map_err(|error| ToolError::from_keres(&error))?;
    Ok(ToolCallResult::structured(&profile_summary(&profile)))
}

fn handle_profile_launch(ctx: &ToolContext<'_>, args: Value) -> Result<ToolCallResult, ToolError> {
    let args: ProfileIdArgs = parse_args(args)?;
    let profile = ctx
        .backend
        .launch_profile(&args.profile_id)
        .map_err(|error| ToolError::from_keres(&error))?;
    Ok(ToolCallResult::structured(&profile_summary(&profile)))
}

fn handle_profile_stop(ctx: &ToolContext<'_>, args: Value) -> Result<ToolCallResult, ToolError> {
    let args: ProfileIdArgs = parse_args(args)?;
    let profile = ctx
        .backend
        .stop_profile(&args.profile_id)
        .map_err(|error| ToolError::from_keres(&error))?;
    Ok(ToolCallResult::structured(&profile_summary(&profile)))
}

// --- workflow + parity handlers --------------------------------------------------
//
// Saved recordings as callable skills (boundaries in human::mcp_replay), plus
// parity tools the recorder supports but MCP lacked: real double-click,
// page activation, file upload, and OS clipboard access.

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct WorkflowGetArgs {
    recording_id: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct WorkflowReplayArgs {
    recording_id: String,
    session_id: String,
    page_id: Option<String>,
    #[serde(default)]
    variables: std::collections::HashMap<String, String>,
    #[serde(default)]
    return_variables: Vec<String>,
    #[serde(default)]
    allow_keres_ai: bool,
}

fn handle_workflow_list(ctx: &ToolContext<'_>, _args: Value) -> Result<ToolCallResult, ToolError> {
    if let Ok(value) = ctx.backend.authoring_call("workflow_list", json!({})) {
        if value.get("workflows").is_some() {
            return Ok(ToolCallResult::structured(&value));
        }
    }
    let workflows = ctx.backend.workflow_summaries().map_err(ToolError::from)?;
    Ok(ToolCallResult::structured(
        &json!({ "workflows": workflows }),
    ))
}

fn handle_workflow_get(ctx: &ToolContext<'_>, args: Value) -> Result<ToolCallResult, ToolError> {
    let raw = args.clone();
    let args: WorkflowGetArgs = parse_args(args)?;
    require_non_empty(&args.recording_id, "recordingId")?;
    if let Ok(value) = ctx.backend.authoring_call(
        "workflow_get",
        json!({ "workflowId": args.recording_id, "recordingId": args.recording_id }),
    ) {
        if let Some(workflow) = value.get("workflow") {
            return Ok(ToolCallResult::structured(workflow));
        }
        if value.get("steps").is_some() {
            return Ok(ToolCallResult::structured(&value));
        }
    }
    let _ = raw;
    let recording = ctx
        .backend
        .workflow_recording(&args.recording_id)
        .map_err(ToolError::from)?;
    let detail = serde_json::to_value(&recording)
        .map_err(|error| ToolError::invalid_params(format!("unserializable workflow: {error}")))?;
    Ok(ToolCallResult::structured(&detail))
}

fn handle_workflow_replay(ctx: &ToolContext<'_>, args: Value) -> Result<ToolCallResult, ToolError> {
    let args: WorkflowReplayArgs = parse_args(args)?;
    require_non_empty(&args.recording_id, "recordingId")?;
    require_non_empty(&args.session_id, "sessionId")?;
    if ctx.backend.workflow_authoring_enabled() {
        let value = ctx
            .backend
            .authoring_call(
                "workflow_replay",
                json!({
                    "workflowId": args.recording_id,
                    "recordingId": args.recording_id,
                    "sessionId": args.session_id,
                    "pageId": args.page_id,
                    "variables": args.variables,
                    "returnVariables": args.return_variables,
                    "allowKeresAi": args.allow_keres_ai,
                    "_connectionId": ctx.connection_id,
                    "_clientLabel": ctx.client_label,
                    "_preset": ctx.preset.as_str(),
                }),
            )
            .map_err(ToolError::from)?;
        return Ok(ToolCallResult::structured(&value));
    }
    let outcome = ctx
        .backend
        .workflow_replay(WorkflowReplayRequest {
            recording_id: args.recording_id,
            session_id: args.session_id,
            page_id: args.page_id,
            variables: args.variables,
            return_variables: args.return_variables,
        })
        .map_err(ToolError::from)?;
    let payload = serde_json::to_value(&outcome)
        .map_err(|error| ToolError::invalid_params(format!("unserializable outcome: {error}")))?;
    Ok(ToolCallResult::structured(&payload))
}

fn handle_double_click(ctx: &ToolContext<'_>, args: Value) -> Result<ToolCallResult, ToolError> {
    // A real double-click (dblclick event), unlike browser_click's clickCount
    // which is only a low-level count — and ignored entirely on some engines.
    let args: ClickArgs = parse_args(args)?;
    let page_id = resolve_page(ctx, &args.session_id, args.page_id.as_deref())?;
    run_operation(
        ctx,
        &args.session_id,
        AutomationOperation::DoubleClick {
            page_id,
            target: args.target,
        },
    )?;
    Ok(ToolCallResult::text("double-clicked"))
}

fn handle_activate_page(ctx: &ToolContext<'_>, args: Value) -> Result<ToolCallResult, ToolError> {
    let args: ClosePageArgs = parse_args(args)?;
    ctx.backend
        .activate_page(&args.session_id, &args.page_id)
        .map_err(ToolError::from)?;
    Ok(ToolCallResult::text("page activated"))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct UploadArgs {
    session_id: String,
    page_id: Option<String>,
    target: ElementTarget,
    files: Vec<String>,
}

fn handle_upload(ctx: &ToolContext<'_>, args: Value) -> Result<ToolCallResult, ToolError> {
    let args: UploadArgs = parse_args(args)?;
    if args.files.is_empty() {
        return Err(ToolError::invalid_params("files must not be empty"));
    }
    // MCP may only attach files already imported into the active workspace.
    // Host paths, absolute paths, `..`, links, and junctions are refused here;
    // the browser receives the canonical workspace path internally.
    let root = ctx.backend.workspace_files_root().ok_or_else(|| {
        ToolError::from_keres(&KeresError::mcp_permission_denied(
            "workspace uploads outside the active workspace",
        ))
    })?;
    let mut files = Vec::with_capacity(args.files.len());
    for file in &args.files {
        let resolved = crate::agent::workspace::resolve_existing_file(&root, file).map_err(|_| {
            ToolError::invalid_params(format!(
                "upload path '{file}' must be a file inside the workspace (call workspace_file_list first)"
            ))
        })?;
        files.push(resolved.to_string_lossy().to_string());
    }
    let page_id = resolve_page(ctx, &args.session_id, args.page_id.as_deref())?;
    let count = files.len();
    run_operation(
        ctx,
        &args.session_id,
        AutomationOperation::SetInputFiles {
            page_id,
            target: args.target,
            files,
        },
    )?;
    Ok(ToolCallResult::text(format!("uploaded {count} file(s)")))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct WaitForDownloadArgs {
    #[serde(default)]
    filename_contains: Option<String>,
    #[serde(default)]
    since_ms: Option<u64>,
    #[serde(default)]
    timeout_ms: Option<u64>,
}

fn handle_downloads(ctx: &ToolContext<'_>, _args: Value) -> Result<ToolCallResult, ToolError> {
    let root = ctx.backend.workspace_files_root().ok_or_else(|| {
        ToolError::from_keres(&KeresError::mcp_permission_denied(
            "downloads outside the active workspace",
        ))
    })?;
    let downloads = crate::agent::workspace::list_downloads(&root);
    Ok(ToolCallResult::structured(
        &json!({ "downloads": downloads }),
    ))
}

fn handle_wait_for_download(
    ctx: &ToolContext<'_>,
    args: Value,
) -> Result<ToolCallResult, ToolError> {
    let args: WaitForDownloadArgs = parse_args(args)?;
    let root = ctx.backend.workspace_files_root().ok_or_else(|| {
        ToolError::from_keres(&KeresError::mcp_permission_denied(
            "downloads outside the active workspace",
        ))
    })?;
    let timeout =
        std::time::Duration::from_millis(args.timeout_ms.unwrap_or(30_000).clamp(1_000, 120_000));
    let file = crate::agent::workspace::wait_for_download(
        &root,
        args.since_ms.unwrap_or(0),
        args.filename_contains.as_deref(),
        timeout,
    )
    .map_err(ToolError::invalid_params)?;
    let value = serde_json::to_value(&file)
        .map_err(|error| ToolError::invalid_params(format!("unserializable download: {error}")))?;
    Ok(ToolCallResult::structured(&value))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SystemLogsArgs {
    #[serde(default)]
    lines: Option<usize>,
    #[serde(default)]
    contains: Option<String>,
    #[serde(default)]
    task_id: Option<String>,
    #[serde(default)]
    workflow_id: Option<String>,
}

fn handle_system_status(ctx: &ToolContext<'_>, _args: Value) -> Result<ToolCallResult, ToolError> {
    let status = ctx.backend.system_status().map_err(ToolError::from)?;
    Ok(ToolCallResult::structured(&status))
}

fn handle_system_logs(ctx: &ToolContext<'_>, args: Value) -> Result<ToolCallResult, ToolError> {
    let args: SystemLogsArgs = parse_args(args)?;
    let limit = args.lines.unwrap_or(100).clamp(1, 500);
    let filters: Vec<String> = [args.contains, args.task_id, args.workflow_id]
        .into_iter()
        .flatten()
        .map(|value| value.trim().to_ascii_lowercase())
        .filter(|value| !value.is_empty())
        .collect();
    let mut logs = ctx
        .backend
        .system_logs(limit, filters.first().map(String::as_str))
        .map_err(ToolError::from)?;
    if filters.len() > 1 {
        if let Some(items) = logs.get_mut("lines").and_then(Value::as_array_mut) {
            items.retain(|line| {
                let text = line.as_str().unwrap_or_default().to_ascii_lowercase();
                filters.iter().all(|filter| text.contains(filter))
            });
            let returned = items.len();
            if let Some(object) = logs.as_object_mut() {
                object.insert("returned".to_string(), json!(returned));
                object.insert("filters".to_string(), json!(filters));
            }
        }
    }
    Ok(ToolCallResult::structured(&logs))
}

fn handle_system_help(ctx: &ToolContext<'_>, args: Value) -> Result<ToolCallResult, ToolError> {
    let topic = args
        .get("topic")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_ascii_lowercase);
    let authoring_enabled = ctx.backend.workflow_authoring_enabled();
    let tools: Vec<Value> = crate::mcp::registry::tool_definitions()
        .into_iter()
        .filter(|definition| definition.tier <= crate::mcp::preset::max_tool_tier(ctx.preset))
        .filter(|definition| {
            authoring_enabled
                || !crate::mcp::authoring_tools::tool_requires_workflow_authoring(definition.name)
        })
        .filter(|definition| {
            topic
                .as_deref()
                .map(|topic| {
                    definition.name.to_ascii_lowercase().contains(topic)
                        || definition.description.to_ascii_lowercase().contains(topic)
                        || definition.input_schema.to_string().to_ascii_lowercase().contains(topic)
                })
                .unwrap_or(true)
        })
        .map(|definition| {
            json!({
                "name": definition.name,
                "description": definition.description,
                "tier": format!("{:?}", definition.tier).to_ascii_lowercase(),
                "requiresWorkflowAuthoring": crate::mcp::authoring_tools::tool_requires_workflow_authoring(definition.name),
                "inputSchema": definition.input_schema,
            })
        })
        .collect();
    Ok(ToolCallResult::structured(&json!({
        "version": env!("CARGO_PKG_VERSION"),
        "cliIndependent": true,
        "note": "Use these MCP tools directly. Do not shell out to keres-cli.exe; status, logs, workflows, tasks, watches, workspace files, downloads, and browser control are all available here.",
        "guidance": {
            "status": "Call system_status (account, profiles, sessions, tasks, MCP/gateway settings).",
            "logs": "Call system_logs with lines/contains (or taskId/workflowId) to inspect bounded, redacted local logs.",
            "taskStudio": "Call task_studio_state for task + workflow + proofs + validation + attempts + watch + schedule.",
            "workflowChanges": "Use workflow_draft_* then workflow_draft_try/verify; save with workflow_draft_save.",
            "watchAndAlerts": "Create task/watch, close MCP sessions before watch_arm, and test with watch_test/task_run.",
            "cli": "CLI is not required. Never call keres-cli from an agent session."
        },
        "toolCount": tools.len(),
        "tools": tools,
    })))
}

fn handle_openapi_import(ctx: &ToolContext<'_>, args: Value) -> Result<ToolCallResult, ToolError> {
    let path = args
        .get("path")
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or("");
    if path.is_empty() {
        return Err(ToolError::invalid_params(
            "path is required (workspace-relative OpenAPI JSON)",
        ));
    }
    let root = ctx.backend.workspace_files_root().ok_or_else(|| {
        ToolError::from_keres(&KeresError::internal("workspace files are not available"))
    })?;
    let target = crate::agent::workspace::resolve_existing_file(&root, path)
        .map_err(|error| ToolError::from_keres(&error))?;
    let bytes = std::fs::read(&target)
        .map_err(|_| ToolError::from_keres(&KeresError::storage("unable to read OpenAPI file")))?;
    if bytes.len() > 2 * 1024 * 1024 {
        return Err(ToolError::invalid_params("OpenAPI file exceeds 2 MB"));
    }
    let spec: Value = serde_json::from_slice(&bytes)
        .map_err(|_| ToolError::invalid_params("OpenAPI file must be valid JSON"))?;
    let version = spec.get("openapi").and_then(Value::as_str).unwrap_or("");
    if !version.starts_with("3.") {
        return Err(ToolError::invalid_params(
            "only OpenAPI 3.x JSON is supported",
        ));
    }
    let servers: Vec<String> = spec
        .get("servers")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(|s| s.get("url").and_then(Value::as_str))
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();
    let mut operations = Vec::new();
    if let Some(paths) = spec.get("paths").and_then(Value::as_object) {
        for (route, item) in paths {
            if operations.len() >= 200 {
                break;
            }
            let Some(item) = item.as_object() else {
                continue;
            };
            for method in ["get", "post", "put", "patch", "delete", "head"] {
                let Some(op) = item.get(method) else {
                    continue;
                };
                let operation_id = op
                    .get("operationId")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                let summary = op
                    .get("summary")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .chars()
                    .take(240)
                    .collect::<String>();
                let header_names: Vec<String> = op
                    .get("parameters")
                    .and_then(Value::as_array)
                    .map(|params| {
                        params
                            .iter()
                            .filter_map(|p| {
                                let loc = p.get("in").and_then(Value::as_str)?;
                                (loc == "header")
                                    .then(|| {
                                        p.get("name").and_then(Value::as_str).map(str::to_string)
                                    })
                                    .flatten()
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                operations.push(json!({
                    "method": method.to_ascii_uppercase(),
                    "path": route,
                    "operationId": operation_id,
                    "summary": summary,
                    "headerParameters": header_names,
                    "hasRequestBody": op.get("requestBody").is_some(),
                }));
            }
        }
    }
    Ok(ToolCallResult::structured(&json!({
        "path": path,
        "title": spec.get("info").and_then(|i| i.get("title")).and_then(Value::as_str).unwrap_or(""),
        "servers": servers,
        "operations": operations,
        "count": operations.len(),
        "note": "Use http_request for each operation or author a Script step using http_request/http_get. No network was called during import.",
    })))
}

fn handle_http_request(_ctx: &ToolContext<'_>, args: Value) -> Result<ToolCallResult, ToolError> {
    use std::io::Read;
    let method = args
        .get("method")
        .and_then(Value::as_str)
        .unwrap_or("GET")
        .trim()
        .to_ascii_uppercase();
    if !["GET", "POST", "PUT", "PATCH", "DELETE", "HEAD"].contains(&method.as_str()) {
        return Err(ToolError::invalid_params(format!(
            "HTTP method '{method}' is not allowed"
        )));
    }
    let url = args
        .get("url")
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or("");
    let lower = url.to_ascii_lowercase();
    if !(lower.starts_with("http://") || lower.starts_with("https://")) {
        return Err(ToolError::invalid_params("url must be http(s)"));
    }
    let allow_private = args
        .get("allowPrivate")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    if !allow_private {
        let host = lower
            .split("://")
            .nth(1)
            .unwrap_or("")
            .split('/')
            .next()
            .unwrap_or("");
        let host = host.split(':').next().unwrap_or("");
        if host == "localhost"
            || host == "127.0.0.1"
            || host == "::1"
            || host.starts_with("10.")
            || host.starts_with("192.168.")
            || host.starts_with("169.254.")
        {
            return Err(ToolError::invalid_params(
                "refusing private/loopback URL unless allowPrivate=true",
            ));
        }
    }
    let headers = args
        .get("headers")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    if headers.len() > 40 {
        return Err(ToolError::invalid_params("at most 40 headers"));
    }
    let body = args.get("body").and_then(Value::as_str).map(str::to_string);
    if body.as_ref().is_some_and(|b| b.len() > 1_000_000) {
        return Err(ToolError::invalid_params("body exceeds 1 MB"));
    }
    let timeout_ms = args
        .get("timeoutMs")
        .and_then(Value::as_u64)
        .unwrap_or(15_000)
        .clamp(1_000, 60_000);
    let max_bytes = args
        .get("maxBytes")
        .and_then(Value::as_u64)
        .unwrap_or(256_000)
        .clamp(1, 1_048_576) as usize;
    let agent = ureq::AgentBuilder::new()
        .timeout(std::time::Duration::from_millis(timeout_ms))
        .build();
    let mut request = agent.request(&method, url);
    for (key, value) in &headers {
        if key.len() > 200 || key.chars().any(char::is_control) {
            return Err(ToolError::invalid_params("invalid header name"));
        }
        let value = value
            .as_str()
            .ok_or_else(|| ToolError::invalid_params("header values must be strings"))?;
        if value.chars().any(|c| c == '\r' || c == '\n') {
            return Err(ToolError::invalid_params("invalid header value"));
        }
        request = request.set(key, value);
    }
    let has_type = headers
        .keys()
        .any(|k| k.eq_ignore_ascii_case("content-type"));
    let response = if let Some(body) = body
        .as_deref()
        .filter(|b| !b.is_empty() && method != "GET" && method != "HEAD")
    {
        if !has_type {
            request = request.set("Content-Type", "application/json");
        }
        request.send_string(body)
    } else {
        request.call()
    };
    let (status, response) = match response {
        Ok(resp) => (resp.status(), resp),
        Err(ureq::Error::Status(code, resp)) => (code, resp),
        Err(ureq::Error::Transport(transport)) => {
            return Err(ToolError::from_keres(&KeresError::internal(format!(
                "HTTP transport failed: {transport}"
            ))))
        }
    };
    let mut response_headers = serde_json::Map::new();
    for name in response.headers_names().into_iter().take(40) {
        if let Some(value) = response.header(&name) {
            response_headers.insert(name, json!(value.chars().take(500).collect::<String>()));
        }
    }
    let mut buf = Vec::new();
    let _ = response
        .into_reader()
        .take((max_bytes + 1) as u64)
        .read_to_end(&mut buf);
    let truncated = buf.len() > max_bytes;
    if truncated {
        buf.truncate(max_bytes);
    }
    let text = String::from_utf8_lossy(&buf).to_string();
    Ok(ToolCallResult::structured(&json!({
        "status": status,
        "headers": response_headers,
        "body": text,
        "truncated": truncated,
        "url": url,
    })))
}

fn handle_mcp_whoami(ctx: &ToolContext<'_>, _args: Value) -> Result<ToolCallResult, ToolError> {
    let status = ctx.backend.system_status().map_err(ToolError::from)?;
    let authoring_enabled = ctx.backend.workflow_authoring_enabled();
    let max_tier = crate::mcp::preset::max_tool_tier(ctx.preset);
    let tool_count = crate::mcp::registry::tool_definitions()
        .into_iter()
        .filter(|definition| definition.tier <= max_tier)
        .filter(|definition| {
            authoring_enabled
                || !crate::mcp::authoring_tools::tool_requires_workflow_authoring(definition.name)
        })
        .count();
    Ok(ToolCallResult::structured(&json!({
        "version": env!("CARGO_PKG_VERSION"),
        "protocolVersion": crate::mcp::MCP_PROTOCOL_VERSION,
        "connectionId": ctx.connection_id,
        "clientLabel": ctx.client_label,
        "preset": ctx.preset.as_str(),
        "effectiveTier": format!("{max_tier:?}").to_ascii_lowercase(),
        "workflowAuthoringEnabled": authoring_enabled,
        "workspaceId": status.get("workspaceId").cloned().unwrap_or(Value::Null),
        "account": status.get("account").cloned().unwrap_or(Value::Null),
        "mcp": status.get("mcp").cloned().unwrap_or(Value::Null),
        "toolCount": tool_count,
        "stepSchemaVersion": crate::workflows::step_schema::STEP_SCHEMA_VERSION,
        "workflowSchemaVersion": crate::workflows::WORKFLOW_SCHEMA_VERSION,
        "scriptPrimitivesVersion": crate::human::script::SCRIPT_PRIMITIVES_VERSION,
        "status": status,
    })))
}

fn handle_script_help(ctx: &ToolContext<'_>, args: Value) -> Result<ToolCallResult, ToolError> {
    let query = args
        .get("query")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty());
    let needle = query.map(str::to_ascii_lowercase);
    let functions: Vec<&str> = crate::human::script::RESERVED_IDENTIFIERS
        .iter()
        .copied()
        .filter(|name| {
            needle
                .as_deref()
                .map(|needle| name.to_ascii_lowercase().contains(needle))
                .unwrap_or(true)
        })
        .collect();
    let guide = crate::human::script::SCRIPT_GENERATION_GUIDE;
    let mut lines: Vec<&str> = if let Some(needle) = needle.as_deref() {
        guide
            .lines()
            .filter(|line| line.to_ascii_lowercase().contains(needle))
            .collect()
    } else {
        guide.lines().collect()
    };
    let total_guide_lines = lines.len();
    lines.truncate(240);
    let excerpt: String = lines.join("\n").chars().take(18_000).collect();
    let destination = ctx.preset.as_str();
    Ok(ToolCallResult::structured(&json!({
        "version": crate::human::script::SCRIPT_PRIMITIVES_VERSION,
        "reservedIdentifiers": crate::human::script::RESERVED_IDENTIFIERS.len(),
        "functions": functions,
        "functionCount": functions.len(),
        "guideExcerpt": excerpt,
        "guideLinesMatched": total_guide_lines,
        "guideTruncated": total_guide_lines > 240 || excerpt.len() >= 18_000,
        "notes": [
            "Rhai scripts are dry-run proved before saving; use workflow_draft_verify or workflow_create for proof.",
            "Scripts run with run variables in scope and return the final expression or declared variable map.",
            "Privileged primitives (browser_, http_, file/network/media/integration helpers) require workflow authority allowPrivilegedScript true.",
            "Do not log cookies, tokens, passwords, or page secrets."
        ],
        "authorityPreset": destination,
        "workflowAuthoringEnabled": ctx.backend.workflow_authoring_enabled(),
    })))
}

fn handle_workflow_step_schema(
    _ctx: &ToolContext<'_>,
    args: Value,
) -> Result<ToolCallResult, ToolError> {
    let kind = args.get("kind").and_then(Value::as_str);
    Ok(ToolCallResult::structured(
        &crate::workflows::step_schema::payload(kind),
    ))
}

// --- schema helpers ----------------------------------------------------------

fn prop_string(description: &str) -> Value {
    json!({ "type": "string", "description": description })
}

fn object_schema(props: Value, required: &[&str]) -> Value {
    json!({
        "type": "object",
        "properties": props,
        "required": required,
        "additionalProperties": false
    })
}

fn object_schema_with_defs(props: Value, required: &[&str], defs: Value) -> Value {
    let mut schema = object_schema(props, required);
    if let (Some(object), Some(defs_object)) = (schema.as_object_mut(), defs.as_object()) {
        for (key, value) in defs_object {
            object.insert(key.clone(), value.clone());
        }
    }
    schema
}

fn def(
    name: &'static str,
    description: &'static str,
    tier: ToolTier,
    schema: Value,
    handler: crate::mcp::registry::ToolHandler,
) -> ToolDef {
    ToolDef {
        name,
        description,
        tier,
        input_schema: schema,
        handler,
    }
}

fn session_props(required: &[&str]) -> Value {
    object_schema(
        json!({
            "sessionId": prop_string("Session id from browser_sessions/browser_open."),
        }),
        required,
    )
}

fn page_props(required: &[&str]) -> Value {
    object_schema(
        json!({
            "sessionId": prop_string("Session id from browser_sessions/browser_open."),
            "pageId": prop_string("Optional page id; defaults to the first open page."),
        }),
        required,
    )
}

fn page_target_props(extra: Value, required: &[&str]) -> Value {
    let mut props = json!({
        "sessionId": prop_string("Session id from browser_sessions/browser_open."),
        "pageId": prop_string("Optional page id; defaults to the first open page."),
        "target": target_schema(),
    });
    if let (Some(map), Some(extra_map)) = (props.as_object_mut(), extra.as_object()) {
        for (key, value) in extra_map {
            map.insert(key.clone(), value.clone());
        }
    }
    object_schema_with_defs(props, required, target_schema())
}

// --- tool surface -------------------------------------------------------------

pub fn build_tools() -> Vec<ToolDef> {
    vec![
        // --- Safe tier: observation --------------------------------------
        def(
            "browser_sessions",
            "List active browser sessions with engine, state, ownership, and whether MCP may control them.",
            ToolTier::Safe,
            object_schema(json!({}), &[]),
            handle_sessions,
        ),
        def(
            "browser_session",
            "Get one active browser session and its pages. Pass sessionId from browser_open or profileId; use this instead of guessing a singular/plural tool name.",
            ToolTier::Safe,
            object_schema(
                json!({
                    "sessionId": prop_string("Session id from browser_open."),
                    "profileId": prop_string("Optional profile id to find its active session."),
                }),
                &[],
            ),
            handle_session,
        ),
        def(
            "browser_pages",
            "List the open pages (tabs) of a session.",
            ToolTier::Safe,
            session_props(&["sessionId"]),
            handle_pages,
        ),
        def(
            "browser_capabilities",
            "Report the automation capabilities of a session's engine, including honest navigator.webdriver disclosure.",
            ToolTier::Safe,
            session_props(&["sessionId"]),
            handle_capabilities,
        ),
        def(
            "browser_snapshot",
            "Capture a compact, machine-readable snapshot of a page. Elements carry stable refIds usable as click/fill targets. Prefer this over screenshots.",
            ToolTier::Safe,
            object_schema(
                json!({
                    "sessionId": prop_string("Session id."),
                    "pageId": prop_string("Optional page id; defaults to the first open page."),
                    "interactiveOnly": json!({"type":"boolean","default":false,"description":"Limit the snapshot to interactive elements."}),
                    "limits": json!({"type":"object","description":"Optional caps: maxElements, maxTextLength.","additionalProperties":true})
                }),
                &["sessionId"],
            ),
            handle_snapshot,
        ),
        def(
            "browser_screenshot",
            "Take a screenshot. Use sparingly; prefer browser_snapshot unless visual context is required.",
            ToolTier::Safe,
            object_schema(
                json!({
                    "sessionId": prop_string("Session id."),
                    "pageId": prop_string("Optional page id."),
                    "mode": json!({"type":"string","enum":["VIEWPORT","FULL_PAGE","ELEMENT"],"default":"VIEWPORT"}),
                    "format": json!({"type":"string","enum":["PNG","JPEG"],"default":"PNG"}),
                    "quality": json!({"type":"integer","minimum":1,"maximum":100}),
                    "target": target_schema()
                }),
                &["sessionId"],
            ),
            handle_screenshot,
        ),
        def(
            "browser_get_text",
            "Read the text content of one element.",
            ToolTier::Safe,
            page_target_props(json!({}), &["sessionId", "target"]),
            handle_get_text,
        ),
        def(
            "browser_get_attribute",
            "Read one attribute of an element.",
            ToolTier::Safe,
            page_target_props(
                json!({ "name": prop_string("Attribute name, e.g. href.") }),
                &["sessionId", "target", "name"]
            ),
            handle_get_attribute,
        ),
        def(
            "browser_get_url",
            "Read the current URL of a page.",
            ToolTier::Safe,
            page_props(&["sessionId"]),
            handle_get_url,
        ),
        def(
            "browser_get_title",
            "Read the document title of a page.",
            ToolTier::Safe,
            page_props(&["sessionId"]),
            handle_get_title,
        ),
        def(
            "profile_list",
            "List browser profiles (id, name, engine, status only).",
            ToolTier::Safe,
            object_schema(json!({}), &[]),
            handle_profile_list,
        ),
        def(
            "profile_get",
            "Get one profile's metadata.",
            ToolTier::Safe,
            object_schema(
                json!({ "profileId": prop_string("Profile id from profile_list.") }),
                &["profileId"]
            ),
            handle_profile_get,
        ),
        def(
            "workflow_list",
            "List saved browser workflows (recordings): id, name, profile, step count, produced variables, and fidelity warnings. Step values are never included.",
            ToolTier::Safe,
            object_schema(json!({}), &[]),
            handle_workflow_list,
        ),
        def(
            "workflow_get",
            "Get one saved workflow's step structure. Fill/type/upload values are redacted; replay executes server-side with the real values.",
            ToolTier::Safe,
            object_schema(
                json!({ "recordingId": prop_string("Workflow id from workflow_list.") }),
                &["recordingId"]
            ),
            handle_workflow_get,
        ),
        // --- Standard tier: interaction ----------------------------------
        def(
            "browser_open",
            "Open a profile for automation: launches its browser if needed, binds an MCP-owned session, and returns sessionId + pages. Refuses to adopt sessions owned by the desktop user.",
            ToolTier::Standard,
            object_schema(
                json!({ "profileId": prop_string("Profile id from profile_list.") }),
                &["profileId"]
            ),
            handle_open,
        ),
        def(
            "browser_close",
            "Close an MCP-controlled session (its browser stays managed by Keres).",
            ToolTier::Standard,
            session_props(&["sessionId"]),
            handle_close,
        ),
        def(
            "browser_new_page",
            "Open a new page (tab) in a session.",
            ToolTier::Standard,
            session_props(&["sessionId"]),
            handle_new_page,
        ),
        def(
            "browser_close_page",
            "Close one page of a session.",
            ToolTier::Standard,
            object_schema(
                json!({
                    "sessionId": prop_string("Session id."),
                    "pageId": prop_string("Page id to close.")
                }),
                &["sessionId", "pageId"]
            ),
            handle_close_page,
        ),
        def(
            "browser_activate_page",
            "Bring one page (tab) of a session to the front. This is what the recorder captures as tabSwitch.",
            ToolTier::Standard,
            object_schema(
                json!({
                    "sessionId": prop_string("Session id."),
                    "pageId": prop_string("Page id to activate.")
                }),
                &["sessionId", "pageId"]
            ),
            handle_activate_page,
        ),
        def(
            "workflow_replay",
            "Replay a saved workflow inside an MCP-owned session of the SAME profile (refused otherwise). Deterministic replay: per-step resilience, restarts and the workflow's authority envelope apply. `variables` seeds workflow inputs; only `returnVariables` names are returned. AI steps require `allowKeresAi: true`, a connected provider, and the workflow authoring grant.",
            ToolTier::Standard,
            object_schema(
                json!({
                    "recordingId": prop_string("Workflow id from workflow_list."),
                    "sessionId": prop_string("MCP-owned session id from browser_open."),
                    "pageId": prop_string("Optional page id; defaults to the session's active page."),
                    "variables": json!({"type":"object","additionalProperties":{"type":"string"},"description":"Seeded workflow inputs ({{name}} references)."}),
                    "returnVariables": json!({"type":"array","items":{"type":"string"},"description":"Produced variable names to return; everything else stays server-side."}),
                    "allowKeresAi": json!({"type":"boolean","description":"Allow Keres AI provider spend for AI steps in this replay."})
                }),
                &["recordingId", "sessionId"]
            ),
            handle_workflow_replay,
        ),
        def(
            "browser_navigate",
            "Navigate a page to a URL (http/https only). Returns navigation status.",
            ToolTier::Standard,
            object_schema(
                json!({
                    "sessionId": prop_string("Session id."),
                    "pageId": prop_string("Optional page id."),
                    "url": prop_string("Absolute http(s) URL."),
                    "waitUntil": json!({"type":"string","enum":["COMMIT","DOM_CONTENT_LOADED","LOAD","network_idle"],"default":"LOAD"})
                }),
                &["sessionId", "url"]
            ),
            handle_navigate,
        ),
        def(
            "browser_back",
            "Go back in history.",
            ToolTier::Standard,
            page_props(&["sessionId"]),
            |ctx, args| simple_op(ctx, args, |page_id| AutomationOperation::Back { page_id }),
        ),
        def(
            "browser_forward",
            "Go forward in history.",
            ToolTier::Standard,
            page_props(&["sessionId"]),
            |ctx, args| simple_op(ctx, args, |page_id| AutomationOperation::Forward { page_id }),
        ),
        def(
            "browser_reload",
            "Reload the current page.",
            ToolTier::Standard,
            page_props(&["sessionId"]),
            |ctx, args| simple_op(ctx, args, |page_id| AutomationOperation::Reload { page_id }),
        ),
        def(
            "browser_click",
            "Single click an element by ref or locator. clickCount is only a low-level count, NOT a real double-click on every engine — use browser_double_click for dblclick behavior.",
            ToolTier::Standard,
            page_target_props(
                json!({ "clickCount": json!({"type":"integer","minimum":1,"maximum":3}) }),
                &["sessionId", "target"]
            ),
            handle_click,
        ),
        def(
            "browser_double_click",
            "Double-click an element (real dblclick event, e.g. to open/rename). This is what the recorder captures as doubleClick.",
            ToolTier::Standard,
            page_target_props(json!({}), &["sessionId", "target"]),
            handle_double_click,
        ),
        def(
            "browser_fill",
            "Clear and set the value of a form field.",
            ToolTier::Standard,
            page_target_props(
                json!({ "value": prop_string("Value to set.") }),
                &["sessionId", "target", "value"]
            ),
            handle_fill,
        ),
        def(
            "browser_type",
            "Type text into an element like a keyboard (appends; use browser_fill to replace).",
            ToolTier::Standard,
            page_target_props(
                json!({ "text": prop_string("Text to type.") }),
                &["sessionId", "target", "text"]
            ),
            handle_type,
        ),
        def(
            "browser_press",
            "Press a key on an element, or page-level when target is omitted (e.g. Enter).",
            ToolTier::Standard,
            object_schema(
                json!({
                    "sessionId": prop_string("Session id."),
                    "pageId": prop_string("Optional page id."),
                    "key": prop_string("Key name, e.g. Enter, Tab, Control+a."),
                    "target": target_schema()
                }),
                &["sessionId", "key"]
            ),
            handle_press,
        ),
        def(
            "browser_hover",
            "Hover over an element.",
            ToolTier::Standard,
            page_target_props(json!({}), &["sessionId", "target"]),
            handle_hover,
        ),
        def(
            "browser_select_option",
            "Select options of a <select> element by value/label.",
            ToolTier::Standard,
            page_target_props(
                json!({ "values": json!({"type":"array","items":{"type":"string"},"minItems":1}) }),
                &["sessionId", "target", "values"]
            ),
            handle_select_option,
        ),
        def(
            "browser_scroll",
            "Scroll the page by pixels (positive y scrolls down).",
            ToolTier::Standard,
            object_schema(
                json!({
                    "sessionId": prop_string("Session id."),
                    "pageId": prop_string("Optional page id."),
                    "x": json!({"type":"integer","default":0}),
                    "y": json!({"type":"integer","default":0})
                }),
                &["sessionId"]
            ),
            handle_scroll,
        ),
        def(
            "browser_wait",
            "Wait until exactly one condition holds: selector+state, url pattern, load_state, function, or ms.",
            ToolTier::Standard,
            object_schema(
                json!({
                    "sessionId": prop_string("Session id."),
                    "pageId": prop_string("Optional page id."),
                    "selector": target_schema(),
                    "state": json!({"type":"string","enum":["VISIBLE","HIDDEN","ATTACHED","DETACHED"],"default":"VISIBLE"}),
                    "urlGlob": prop_string("URL glob, e.g. https://example.com/dashboard*"),
                    "urlContains": prop_string("URL substring."),
                    "urlExact": prop_string("Exact URL."),
                    "loadState": json!({"type":"string","enum":["DOM_CONTENT_LOADED","LOAD"]}),
                    "function": prop_string("JavaScript expression polled until truthy (requires evaluate permission)."),
                    "ms": json!({"type":"integer","minimum":1,"maximum":60000}),
                    "timeoutMs": json!({"type":"integer","minimum":1,"maximum":120000,"default":30000})
                }),
                &["sessionId"]
            ),
            handle_wait,
        ),
        // --- Advanced tier: privileged browser data / code -----------------
        def(
            "browser_evaluate",
            "Evaluate JavaScript in the page. Privileged: only available when the user granted full automation.",
            ToolTier::Advanced,
            object_schema(
                json!({
                    "sessionId": prop_string("Session id."),
                    "pageId": prop_string("Optional page id."),
                    "script": prop_string("JavaScript expression to evaluate.")
                }),
                &["sessionId", "script"]
            ),
            handle_evaluate,
        ),
        def(
            "browser_get_cookies",
            "Read cookies visible to the page. Privileged data.",
            ToolTier::Advanced,
            page_props(&["sessionId"]),
            handle_get_cookies,
        ),
        def(
            "browser_set_cookie",
            "Set a cookie. Privileged data.",
            ToolTier::Advanced,
            object_schema(
                json!({
                    "sessionId": prop_string("Session id."),
                    "pageId": prop_string("Optional page id."),
                    "cookie": json!({"type":"object","description":"{name,value,domain,path,secure,httpOnly,sameSite?,expiresMs?}"})
                }),
                &["sessionId", "cookie"]
            ),
            handle_set_cookie,
        ),
        def(
            "browser_delete_cookie",
            "Delete one cookie. Privileged data.",
            ToolTier::Advanced,
            object_schema(
                json!({
                    "sessionId": prop_string("Session id."),
                    "pageId": prop_string("Optional page id."),
                    "name": prop_string("Cookie name."),
                    "url": prop_string("URL whose scope defines the cookie.")
                }),
                &["sessionId", "name", "url"]
            ),
            handle_delete_cookie,
        ),
        def(
            "browser_clear_cookies",
            "Clear all cookies visible to the page. Privileged data.",
            ToolTier::Advanced,
            page_props(&["sessionId"]),
            handle_clear_cookies,
        ),
        def(
            "browser_get_storage",
            "Read localStorage or sessionStorage entries. Privileged data.",
            ToolTier::Advanced,
            object_schema(
                json!({
                    "sessionId": prop_string("Session id."),
                    "pageId": prop_string("Optional page id."),
                    "storageType": json!({"type":"string","enum":["LOCAL","SESSION"],"default":"LOCAL"})
                }),
                &["sessionId"]
            ),
            handle_get_storage,
        ),
        def(
            "browser_set_storage",
            "Write one localStorage/sessionStorage entry. Privileged data.",
            ToolTier::Advanced,
            object_schema(
                json!({
                    "sessionId": prop_string("Session id."),
                    "pageId": prop_string("Optional page id."),
                    "storageType": json!({"type":"string","enum":["LOCAL","SESSION"],"default":"LOCAL"}),
                    "key": prop_string("Storage key."),
                    "value": prop_string("Storage value.")
                }),
                &["sessionId", "key", "value"]
            ),
            handle_set_storage,
        ),
        def(
            "browser_remove_storage",
            "Remove one localStorage/sessionStorage entry. Privileged data.",
            ToolTier::Advanced,
            object_schema(
                json!({
                    "sessionId": prop_string("Session id."),
                    "pageId": prop_string("Optional page id."),
                    "storageType": json!({"type":"string","enum":["LOCAL","SESSION"],"default":"LOCAL"}),
                    "key": prop_string("Storage key.")
                }),
                &["sessionId", "key"]
            ),
            handle_remove_storage,
        ),
        def(
            "browser_clear_storage",
            "Clear localStorage or sessionStorage. Privileged data.",
            ToolTier::Advanced,
            object_schema(
                json!({
                    "sessionId": prop_string("Session id."),
                    "pageId": prop_string("Optional page id."),
                    "storageType": json!({"type":"string","enum":["LOCAL","SESSION"],"default":"LOCAL"})
                }),
                &["sessionId"]
            ),
            handle_clear_storage,
        ),
        def(
            "browser_inspect",
            "Inspect a connected page in one call: URL/title, HTML and visible text, observed API/network request metadata, cookie METADATA (values are never returned), and optionally one response body. Use responsePattern to capture the page's own authenticated JSON/HTML response. Read-only.",
            ToolTier::Advanced,
            object_schema(
                json!({
                    "sessionId": prop_string("Session id."),
                    "pageId": prop_string("Optional page id; defaults to the first open page."),
                    "includeHtml": json!({"type":"boolean","default":true,"description":"Include document.documentElement.outerHTML (capped 4 MB)."}),
                    "includeNetwork": json!({"type":"boolean","default":true,"description":"Include observed request metadata."}),
                    "includeCookies": json!({"type":"boolean","default":true,"description":"Include cookie metadata only; values are omitted."}),
                    "responsePattern": prop_string("Optional URL substring identifying a response body to capture."),
                    "method": prop_string("Optional HTTP method filter for responsePattern."),
                    "maxBytes": json!({"type":"integer","minimum":1,"maximum":8388608,"description":"Response body byte cap."}),
                    "includeExisting": json!({"type":"boolean","default":true,"description":"Allow a request that already completed."})
                }),
                &["sessionId"],
            ),
            handle_inspect,
        ),
        def(
            "browser_network_requests",
            "List observed network request metadata for a page. Chromium only; Gecko/Camoufox honestly report CAPABILITY_UNSUPPORTED.",
            ToolTier::Advanced,
            page_props(&["sessionId"]),
            handle_network_requests,
        ),
        def(
            "workflow_openapi_import",
            "Parse a workspace-relative OpenAPI 3.x JSON file into bounded operation descriptors (method, path, operationId, summary, header parameters, body presence). Read-only; no network calls; rejects >2 MB/invalid specs.",
            ToolTier::Standard,
            object_schema(json!({ "path": prop_string("Workspace-relative OpenAPI JSON path.") }), &["path"]),
            handle_openapi_import,
        ),
        def(
            "http_request",
            "Perform one bounded HTTP(S) API request (GET/POST/PUT/PATCH/DELETE/HEAD) with optional headers/body. Refuses loopback/private hosts unless allowPrivate=true; caps body/time/headers; returns status, bounded headers, bounded response body. Explicit network side effect.",
            ToolTier::Advanced,
            object_schema(
                json!({
                    "method": { "type": "string", "enum": ["GET", "POST", "PUT", "PATCH", "DELETE", "HEAD"] },
                    "url": prop_string("Full http(s) URL."),
                    "headers": { "type": "object", "additionalProperties": { "type": "string" } },
                    "body": prop_string("Optional request body (max 1 MB)."),
                    "timeoutMs": { "type": "integer", "minimum": 1000, "maximum": 60000 },
                    "maxBytes": { "type": "integer", "minimum": 1, "maximum": 1048576 },
                    "allowPrivate": { "type": "boolean", "description": "Allow loopback/private destinations (default false)." }
                }),
                &["url"],
            ),
            handle_http_request,
        ),
        def(
            "system_status",
            "Read-only Keres status: version, account sign-in/plan, workspace, profile/session/runtime/task/watch counts, and MCP/gateway settings. Use instead of keres-cli status.",
            ToolTier::Safe,
            object_schema(json!({}), &[]),
            handle_system_status,
        ),
        def(
            "system_logs",
            "Read a bounded recent tail of local Keres app logs (lines 1-500, optional contains/taskId/workflowId). Use instead of keres-cli logs; output is redacted/sanitized.",
            ToolTier::Standard,
            object_schema(
                json!({
                    "lines": json!({"type":"integer","minimum":1,"maximum":500,"default":100}),
                    "contains": prop_string("Optional case-insensitive substring filter."),
                    "taskId": prop_string("Optional task id to filter log lines."),
                    "workflowId": prop_string("Optional workflow id to filter log lines.")
                }),
                &[]
            ),
            handle_system_logs,
        ),
        def(
            "system_help",
            "List Keres MCP capabilities with input schemas, tiers, grants and error guidance. Optional topic filter. Use instead of inspecting app files.",
            ToolTier::Safe,
            object_schema(
                json!({ "topic": prop_string("Optional name/topic filter (e.g. task, watch, gmail, logs).") }),
                &[]
            ),
            handle_system_help,
        ),
        def(
            "mcp_whoami",
            "Return the effective MCP context: connection id, client label, access preset/tier, workflow-authoring grant, workspace, account and contract versions. Read-only.",
            ToolTier::Safe,
            object_schema(json!({}), &[]),
            handle_mcp_whoami,
        ),
        def(
            "script_help",
            "Searchable Rhai scripting reference: primitive names, generation guide excerpt, dry-run/proof and authority rules. Optional query filter.",
            ToolTier::Safe,
            object_schema(
                json!({ "query": prop_string("Optional function/topic filter (e.g. read_json, browser_click, file, regex).") }),
                &[]
            ),
            handle_script_help,
        ),
        def(
            "workflow_step_schema",
            "Machine-readable JSON Schema for workflow steps. Call without kind for all kinds; pass kind (canonical or alias) for one schema. Includes required fields, enums, aliases, templates and examples.",
            ToolTier::Safe,
            object_schema(
                json!({ "kind": prop_string("Optional step kind or alias (e.g. click, loopEnd, notify).") }),
                &[]
            ),
            handle_workflow_step_schema,
        ),
        def(
            "browser_upload",
            "Set the files of an <input type=file> element. Files must already be imported into the active workspace (workspace-relative paths such as 'Reports/invoice.pdf', see workspace_file_list). Host/OS paths are refused.",
            ToolTier::Advanced,
            page_target_props(
                json!({ "files": json!({"type":"array","items":{"type":"string"},"minItems":1,"description":"Workspace-relative file paths. Host paths are refused."}) }),
                &["sessionId", "target", "files"]
            ),
            handle_upload,
        ),
        def(
            "browser_downloads",
            "List completed browser downloads inside the active workspace's Downloads folder (workspace-relative paths, newest first). Partial files are hidden.",
            ToolTier::Safe,
            object_schema(json!({}), &[]),
            handle_downloads,
        ),
        def(
            "browser_wait_for_download",
            "Wait (bounded, default 30s, max 120s) until a new completed file appears in the active workspace's Downloads folder. Optional filenameContains filter; sinceMs defaults to any existing matching file. Returns its workspace-relative path, ready for workspace_file_read.",
            ToolTier::Standard,
            object_schema(
                json!({
                    "filenameContains": prop_string("Optional case-insensitive filename substring."),
                    "sinceMs": json!({"type":"integer","minimum":0,"description":"Unix millisecond timestamp; only files modified at/after it match. Omit to accept the newest existing match."}),
                    "timeoutMs": json!({"type":"integer","minimum":1000,"maximum":120000,"default":30000})
                }),
                &[]
            ),
            handle_wait_for_download,
        ),
        // --- Privileged tier: profile process control -----------------------
        def(
            "profile_launch",
            "PRIVILEGED desktop-only browser start. Do NOT use this for automation: it creates no MCP-owned session. Always use browser_open{profileId} for browser tasks.",
            ToolTier::Privileged,
            object_schema(
                json!({ "profileId": prop_string("Profile id.") }),
                &["profileId"]
            ),
            handle_profile_launch,
        ),
        def(
            "profile_stop",
            "Stop a profile's browser. Privileged profile control.",
            ToolTier::Privileged,
            object_schema(
                json!({ "profileId": prop_string("Profile id.") }),
                &["profileId"]
            ),
            handle_profile_stop,
        ),
    ]
    .into_iter()
    .chain(crate::mcp::authoring_tools::tools())
    .collect()
}

/// Whether an MCP tool needs the user's workflow-authoring grant (ADR-100).
pub fn tool_requires_workflow_authoring(name: &str) -> bool {
    crate::mcp::authoring_tools::tool_requires_workflow_authoring(name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::McpAccessPreset;
    use crate::human::recording::{HumanRecording, HumanStep, HumanStepKind};
    use crate::mcp::protocol::error_codes;
    use std::collections::BTreeMap;
    use std::sync::Mutex;

    fn ctx_for<'a>(
        backend: &'a crate::mcp::test_support::FakeBackend,
        slot: &'a Mutex<Option<String>>,
    ) -> ToolContext<'a> {
        ToolContext {
            backend,
            connection_id: "test-connection",
            client_label: "test-client",
            preset: McpAccessPreset::FullyAutomate,
            action_slot: slot,
        }
    }

    fn target_args(target_selector: &str) -> Value {
        json!({
            "sessionId": "s1",
            "target": { "type": "locator", "locator": { "type": "css", "selector": target_selector } }
        })
    }

    #[test]
    fn double_click_uses_the_dedicated_op_not_click_count() {
        let backend = crate::mcp::test_support::FakeBackend::default();
        let slot = Mutex::new(None);
        let ctx = ctx_for(&backend, &slot);
        let result = handle_double_click(&ctx, target_args("#ok"));
        assert!(result.is_ok());
        let executed = backend.executed.lock().expect("executed poisoned");
        assert_eq!(executed.len(), 1);
        assert!(matches!(
            &executed[0],
            AutomationOperation::DoubleClick { target, .. }
                if matches!(target, ElementTarget::Locator { locator: Locator::Css { selector } } if selector == "#ok")
        ));
    }

    #[test]
    fn activate_page_delegates_to_the_backend() {
        let backend = crate::mcp::test_support::FakeBackend::default();
        let slot = Mutex::new(None);
        let ctx = ctx_for(&backend, &slot);
        let result =
            handle_activate_page(&ctx, json!({ "sessionId": "s1", "pageId": "s1_page_1" }));
        assert!(result.is_ok());
    }

    #[test]
    fn upload_accepts_only_workspace_files_and_rejects_host_paths() {
        let backend = crate::mcp::test_support::FakeBackend::default();
        let workspace = tempfile::tempdir().expect("workspace");
        std::fs::create_dir_all(workspace.path().join("Reports")).unwrap();
        std::fs::write(workspace.path().join("Reports/invoice.pdf"), "%PDF").unwrap();
        *backend.workspace_root.lock().unwrap() = Some(workspace.path().to_path_buf());
        let slot = Mutex::new(None);
        let ctx = ctx_for(&backend, &slot);
        let result = handle_upload(
            &ctx,
            json!({
                "sessionId": "s1",
                "target": { "type": "locator", "locator": { "type": "css", "selector": "input" } },
                "files": ["Reports/invoice.pdf"]
            }),
        );
        assert!(result.is_ok());
        let canonical = workspace
            .path()
            .join("Reports/invoice.pdf")
            .canonicalize()
            .unwrap()
            .to_string_lossy()
            .to_string();
        let executed = backend.executed.lock().expect("executed poisoned");
        assert!(matches!(
            &executed[0],
            AutomationOperation::SetInputFiles { files, .. } if files == &vec![canonical]
        ));
        drop(executed);

        let outside = tempfile::NamedTempFile::new().expect("outside file");
        for bad in [
            outside.path().to_string_lossy().to_string(),
            "../outside.pdf".to_string(),
            "missing.pdf".to_string(),
        ] {
            let refused = handle_upload(
                &ctx,
                json!({
                    "sessionId": "s1",
                    "target": { "type": "locator", "locator": { "type": "css", "selector": "input" } },
                    "files": [bad]
                }),
            );
            assert_eq!(
                refused.expect_err("host path must refuse").code,
                error_codes::INVALID_PARAMS
            );
        }
        let empty = handle_upload(
            &ctx,
            json!({
                "sessionId": "s1",
                "target": { "type": "locator", "locator": { "type": "css", "selector": "input" } },
                "files": []
            }),
        );
        assert_eq!(
            empty.expect_err("empty files").code,
            error_codes::INVALID_PARAMS
        );
    }

    #[test]
    fn downloads_are_workspace_scoped_and_hide_partial_files() {
        let backend = crate::mcp::test_support::FakeBackend::default();
        let workspace = tempfile::tempdir().expect("workspace");
        let downloads = workspace.path().join("Downloads");
        std::fs::create_dir_all(&downloads).unwrap();
        std::fs::write(downloads.join("invoice.pdf"), "%PDF").unwrap();
        std::fs::write(downloads.join("receipt.pdf.crdownload"), "partial").unwrap();
        *backend.workspace_root.lock().unwrap() = Some(workspace.path().to_path_buf());
        let slot = Mutex::new(None);
        let ctx = ctx_for(&backend, &slot);
        let listed = handle_downloads(&ctx, json!({})).expect("list").content;
        let payload = serde_json::to_value(&listed).unwrap();
        assert!(payload[0]["text"].as_str().unwrap().contains("invoice.pdf"));
        assert!(!payload[0]["text"].as_str().unwrap().contains("receipt.pdf"));
        let waited = handle_wait_for_download(
            &ctx,
            json!({ "filenameContains": "invoice", "timeoutMs": 1000 }),
        );
        assert!(
            waited.is_ok(),
            "existing completed download returns immediately"
        );
        let missing = handle_downloads(
            &ctx_for(
                &crate::mcp::test_support::FakeBackend::default(),
                &Mutex::new(None),
            ),
            json!({}),
        );
        assert_eq!(
            missing.expect_err("no workspace").code,
            error_codes::PERMISSION_DENIED
        );
    }

    fn canned_workflow() -> HumanRecording {
        HumanRecording {
            schema_version: 2,
            recording_id: "hrec_tools".to_string(),
            name: "Tools".to_string(),
            profile_id: "profile_demo".to_string(),
            engine: None,
            status: "completed".to_string(),
            created_at_ms: 1,
            updated_at_ms: 2,
            duration_ms: 3,
            steps: vec![HumanStep {
                dynamic: None,
                alert: None,
                seq: 1,
                kind: HumanStepKind::Fill,
                label: None,
                selector: Some("#pw".to_string()),
                locator: None,
                tag: None,
                role: None,
                name: None,
                text: None,
                value: Some("s3cret".to_string()),
                url: None,
                variable: None,
                attribute: None,
                key: None,
                condition: None,
                resilience: None,
                page_url: None,
                frame_selector: None,
                meta: BTreeMap::new(),
                transform: None,
                script: None,
                run_recording: None,
            }],
            ai_fix_budget: None,
            warnings: Vec::new(),
        }
    }

    #[test]
    fn workflow_list_and_get_serve_canned_recordings() {
        let backend = crate::mcp::test_support::FakeBackend::default();
        backend
            .workflows
            .lock()
            .expect("workflows poisoned")
            .push(canned_workflow());
        let slot = Mutex::new(None);
        let ctx = ctx_for(&backend, &slot);
        let listed = handle_workflow_list(&ctx, json!({})).expect("list");
        let text = structured_text(&listed);
        assert!(text.contains("hrec_tools"));
        assert!(!text.contains("s3cret"));
        let detail =
            handle_workflow_get(&ctx, json!({ "recordingId": "hrec_tools" })).expect("get");
        let detail_text = structured_text(&detail);
        assert!(detail_text.contains("[redacted]"));
        assert!(!detail_text.contains("s3cret"));
        let missing = handle_workflow_get(&ctx, json!({ "recordingId": "hrec_nope" }))
            .expect_err("unknown id");
        assert_eq!(missing.code, error_codes::RESOURCE_NOT_FOUND);
        assert_eq!(
            missing.data.as_ref().expect("structured error")["code"],
            "HUMAN_RECORDING_NOT_FOUND"
        );
    }

    #[test]
    fn workflow_replay_maps_backend_errors_onto_json_rpc() {
        let backend = crate::mcp::test_support::FakeBackend::default();
        let slot = Mutex::new(None);
        let ctx = ctx_for(&backend, &slot);
        let error = handle_workflow_replay(
            &ctx,
            json!({ "recordingId": "hrec_tools", "sessionId": "s1" }),
        )
        .expect_err("fake backend cannot replay");
        assert_eq!(error.code, error_codes::INTERNAL_ERROR);
    }

    fn structured_text(result: &ToolCallResult) -> String {
        result
            .content
            .iter()
            .filter_map(|block| block.text.clone())
            .collect::<Vec<_>>()
            .join("")
    }

    #[test]
    fn new_tools_carry_the_documented_tiers() {
        let tiers: std::collections::HashMap<&str, ToolTier> = build_tools()
            .into_iter()
            .map(|tool| (tool.name, tool.tier))
            .collect();
        for (name, tier) in [
            ("workflow_list", ToolTier::Safe),
            ("workflow_get", ToolTier::Safe),
            ("workflow_replay", ToolTier::Standard),
            ("browser_double_click", ToolTier::Standard),
            ("browser_activate_page", ToolTier::Standard),
            ("browser_upload", ToolTier::Advanced),
            ("browser_inspect", ToolTier::Advanced),
        ] {
            assert_eq!(tiers.get(name), Some(&tier), "{name}");
        }
        assert_eq!(tiers.len(), 150);
    }
}
