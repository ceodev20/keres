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
        ActionStatus::Cancelled => Err(ToolError {
            code: crate::mcp::protocol::error_codes::INTERNAL_ERROR,
            message: "operation was cancelled".to_string(),
            data: Some(
                serde_json::to_value(
                    result
                        .error
                        .unwrap_or(KeresError::action_cancelled("the operation").to_dto()),
                )
                .unwrap_or_default(),
            ),
        }),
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
            "Click an element by ref or locator.",
            ToolTier::Standard,
            page_target_props(
                json!({ "clickCount": json!({"type":"integer","minimum":1,"maximum":3}) }),
                &["sessionId", "target"]
            ),
            handle_click,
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
            "browser_network_requests",
            "List observed network request metadata for a page. Chromium only; Gecko/Camoufox honestly report CAPABILITY_UNSUPPORTED.",
            ToolTier::Advanced,
            page_props(&["sessionId"]),
            handle_network_requests,
        ),
        // --- Privileged tier: profile process control -----------------------
        def(
            "profile_launch",
            "Start a profile's browser directly without binding a session. Privileged profile control.",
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
}
