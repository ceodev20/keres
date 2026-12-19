//! Agent tool registry (Stage 19).
//!
//! Every browser capability an agent may invoke is declared here exactly
//! once: a stable name, an honest description, a JSON-schema argument shape,
//! and — critically — the [`ToolTier`] it requires. Each tool builds ONE
//! [`AutomationOperation`]; execution happens exclusively through
//! `AutomationManager::execute`, which enforces the session permission
//! pipeline (ADR-019 D5). A pinned parity test in this module proves each
//! tool's tier matches `gateway::core::operation_tier` for its built
//! operation, so no agent naming can reach past what MCP presets allow.

use crate::automation::model::{
    AutomationOperation, BatchAction, ElementTarget, LoadState, Locator, SnapshotLimits,
};
use crate::errors::KeresError;
use crate::mcp::preset::ToolTier;

pub const FINISH_TOOL: &str = "finish";
/// Semantic grounding: describe a control in words, get back a stable ref.
pub const FIND_TOOL: &str = "find";
/// External-service discovery through the connected Composio account.
pub const COMPOSIO_LIST_TOOLS_TOOL: &str = "composio_list_tools";
/// External-service invocation through the connected Composio account.
/// Always High risk (see policy classification): sending effects outside
/// the browser asks under every preset except Autonomous.
pub const COMPOSIO_EXECUTE_TOOL: &str = "composio_execute";
/// One verified Rhai recipe authored by the agent (token-efficient compound work).
pub const RHAI_STEP_TOOL: &str = "rhai_step";

/// Declares one agent-invocable browser action.
#[derive(Debug, Clone)]
pub struct AgentTool {
    pub name: &'static str,
    pub description: &'static str,
    pub parameters: serde_json::Value,
    pub tier: ToolTier,
}

fn target_schema() -> serde_json::Value {
    // A flat target shape is accepted by every OpenAI-compatible provider.
    // The runtime still validates that ref or selector is present.
    serde_json::json!({
        "type": "object",
        "properties": {
            "ref": {"type": "string"},
            "selector": {"type": "string"}
        }
    })
}

/// The complete Stage 19 catalog. Ordered by sensitivity.
pub fn catalog() -> Vec<AgentTool> {
    vec![
        AgentTool {
            name: "snapshot",
            description: "Read the current page: URL, title, and interactive elements with ref ids you can pass as targets.",
            parameters: serde_json::json!({"type": "object", "properties": {}}),
            tier: ToolTier::Safe,
        },
        AgentTool {
            name: "screenshot",
            description: "Capture a PNG screenshot. Pass target {ref/selector} to capture only that element (smaller context, token saver); omit it for the viewport.",
            parameters: serde_json::json!({"type": "object", "properties": {"target": {"type": "object", "description": "Optional element target: {ref: el_..} or {selector: ...}"}}}),
            tier: ToolTier::Safe,
        },
        AgentTool {
            name: "navigate",
            description: "Open a URL in the current page. http/https only.",
            parameters: serde_json::json!({
                "type": "object",
                "properties": {"url": {"type": "string"}},
                "required": ["url"]
            }),
            tier: ToolTier::Standard,
        },
        AgentTool {
            name: "wait_for_load",
            description: "Wait until the page finishes loading.",
            parameters: serde_json::json!({"type": "object", "properties": {}}),
            tier: ToolTier::Standard,
        },
        AgentTool {
            name: "wait",
            description: "Pause this run for N seconds (1-60) so an expected arrival (email, code, confirmation message) has time to appear. Prefer polling: wait, re-observe, re-check — up to ~5 rounds — before declaring something missing.",
            parameters: serde_json::json!({
                "type": "object",
                "properties": {"seconds": {"type": "number", "description": "Seconds to pause, 1 to 60"}},
                "required": ["seconds"]
            }),
            tier: ToolTier::Safe,
        },
        AgentTool {
            name: "open_tab",
            description: "Open a new browser tab in this session (optionally at a URL) and make it the active page. Returns the new page id. Use this for multi-site workflows instead of window.open (popups are blocked).",
            parameters: serde_json::json!({
                "type": "object",
                "properties": {"url": {"type": "string", "description": "Optional http/https URL to load in the new tab"}},
            }),
            tier: ToolTier::Standard,
        },
        AgentTool {
            name: "switch_tab",
            description: "Make an existing tab the active page. Subsequent actions target it. Get page ids from list_tabs.",
            parameters: serde_json::json!({
                "type": "object",
                "properties": {"pageId": {"type": "string", "description": "Keres page id (from list_tabs)"}},
                "required": ["pageId"]
            }),
            tier: ToolTier::Standard,
        },
        AgentTool {
            name: "list_tabs",
            description: "List every open tab in this session: page id, url, title. Use before switch_tab/close_tab.",
            parameters: serde_json::json!({"type": "object", "properties": {}}),
            tier: ToolTier::Standard,
        },
        AgentTool {
            name: "close_tab",
            description: "Close a tab by page id. If it is the active page, focus moves to the first remaining tab.",
            parameters: serde_json::json!({
                "type": "object",
                "properties": {"pageId": {"type": "string", "description": "Keres page id (from list_tabs)"}},
                "required": ["pageId"]
            }),
            tier: ToolTier::Standard,
        },
        AgentTool {
            name: "click",
            description: "Click an element identified by a snapshot ref or CSS selector.",
            parameters: serde_json::json!({
                "type": "object",
                "properties": {"target": target_schema()},
                "required": ["target"]
            }),
            tier: ToolTier::Standard,
        },
        AgentTool {
            name: "fill",
            description: "Clear and set the value of a form field.",
            parameters: serde_json::json!({
                "type": "object",
                "properties": {"target": target_schema(), "value": {"type": "string"}},
                "required": ["target", "value"]
            }),
            tier: ToolTier::Standard,
        },
        AgentTool {
            name: "press_key",
            description: "Press a keyboard key (e.g. Enter, Tab). Pass the field's ref as target so the key lands in the right form — bare Enter goes to whatever has focus, which may be a site search box instead of your form.",
            parameters: serde_json::json!({
                "type": "object",
                "properties": {"key": {"type": "string"}, "target": target_schema()},
                "required": ["key"]
            }),
            tier: ToolTier::Standard,
        },
        AgentTool {
            name: "scroll",
            description: "Scroll the page by pixels (positive y scrolls down).",
            parameters: serde_json::json!({
                "type": "object",
                "properties": {"x": {"type": "integer"}, "y": {"type": "integer"}},
                "required": []
            }),
            tier: ToolTier::Standard,
        },
        AgentTool {
            name: FIND_TOOL,
            description: "Find ONE control by describing it in words (e.g. 'the third post's Comment button', 'the email field'). Returns its stable ref for click/fill/press_key — use this instead of guessing DOM selectors in evaluate. Needs a snapshot first.",
            parameters: serde_json::json!({
                "type": "object",
                "properties": {"description": {"type": "string", "description": "Plain-words description: role + visible text + ordinal (first/second/third)"}},
                "required": ["description"]
            }),
            tier: ToolTier::Safe,
        },
        AgentTool {
            name: "evaluate",
            description: "Run JavaScript in the page and return the result (JSON-safe). Best scraper for bulk extraction: e.g. Array.from(document.querySelectorAll('a')).slice(0,10).map(a=>({text:a.innerText.trim(),href:a.href})). Write an EXPRESSION whose value is the result — never a bare `return` (use an IIFE when you need statements: (() => { const x = 1; return x; })()). Powerful; granted only by the fully-automate permission level.",
            parameters: serde_json::json!({
                "type": "object",
                "properties": {"script": {"type": "string", "description": "JavaScript expression; return value must be JSON-serializable"}},
                "required": ["script"]
            }),
            tier: ToolTier::Advanced,
        },
        AgentTool {
            name: "get_text",
            description: "Read the visible text of one element (by snapshot ref or CSS selector). Use for scraping names, titles, posters, prices — no script permission needed.",
            parameters: serde_json::json!({
                "type": "object",
                "properties": {"target": target_schema()},
                "required": ["target"]
            }),
            tier: ToolTier::Safe,
        },
        AgentTool {
            name: "get_attribute",
            description: "Read one attribute of an element (href, src, title, alt, value, ...). Use for scraping links/URLs: get_attribute href on a link ref returns its URL. No script permission needed.",
            parameters: serde_json::json!({
                "type": "object",
                "properties": {"target": target_schema(), "name": {"type": "string", "description": "Attribute name, e.g. href, src, title"}},
                "required": ["target", "name"]
            }),
            tier: ToolTier::Safe,
        },
        AgentTool {
            name: "get_html",
            description: "Read the outerHTML of one element (by ref or selector). Use for scraping structured content (lists, tables, cards) when text alone loses structure. No script permission needed.",
            parameters: serde_json::json!({
                "type": "object",
                "properties": {"target": target_schema()},
                "required": ["target"]
            }),
            tier: ToolTier::Safe,
        },
        AgentTool {
            name: "hover",
            description: "Move mouse pointer over an element to trigger hover states, tooltips, or dropdowns.",
            parameters: serde_json::json!({"type": "object", "properties": {"target": target_schema()}}),
            tier: ToolTier::Standard,
        },
        AgentTool {
            name: "right_click",
            description: "Open context menu on an element (right-click).",
            parameters: serde_json::json!({"type": "object", "properties": {"target": target_schema()}}),
            tier: ToolTier::Standard,
        },
        AgentTool {
            name: "double_click",
            description: "Double-click an element (triggers double-click handlers).",
            parameters: serde_json::json!({"type": "object", "properties": {"target": target_schema()}}),
            tier: ToolTier::Standard,
        },
        AgentTool {
            name: "drag_and_drop",
            description: "Drag source element to target element or coordinates (useful for sliders, reCAPTCHA puzzles).",
            parameters: serde_json::json!({"type": "object", "properties": {"source": target_schema(), "destination": target_schema()}}),
            tier: ToolTier::Standard,
        },
        AgentTool {
            name: "select_option",
            description: "Select dropdown option by label, value, or index. Works on native <select> and custom dropdowns.",
            parameters: serde_json::json!({"type": "object", "properties": {"target": target_schema(), "value": {"type": "string"}, "label": {"type": "string"}}}),
            tier: ToolTier::Standard,
        },
        AgentTool {
            name: "upload_file",
            description: "Attach a file to an <input type=\"file\">. Pass a workspace file name from list_files (e.g. {\"target\": {\"ref\": \"el_1\"}, \"path\": \"resume.pdf\"}) — it resolves inside the Files workspace. Never invent paths.",
            parameters: serde_json::json!({"type": "object", "properties": {"target": target_schema(), "path": {"type": "string", "description": "Workspace file name from list_files"}}}),
            tier: ToolTier::Advanced,
        },
        AgentTool {
            name: "focus",
            description: "Focus an element (useful before typing or pressing keys).",
            parameters: serde_json::json!({"type": "object", "properties": {"target": target_schema()}}),
            tier: ToolTier::Standard,
        },
        AgentTool {
            name: "blur",
            description: "Remove focus from an element.",
            parameters: serde_json::json!({"type": "object", "properties": {"target": target_schema()}}),
            tier: ToolTier::Standard,
        },
        AgentTool {
            name: "scroll_into_view",
            description: "Scroll an element into viewport visibility.",
            parameters: serde_json::json!({"type": "object", "properties": {"target": target_schema()}}),
            tier: ToolTier::Standard,
        },
        AgentTool {
            name: "get_cookies",
            description: "Retrieve all cookies for the current page.",
            parameters: serde_json::json!({"type": "object", "properties": {}}),
            tier: ToolTier::Advanced,
        },
        AgentTool {
            name: "clear_cookies",
            description: "Clear all cookies for the current page.",
            parameters: serde_json::json!({"type": "object", "properties": {}}),
            tier: ToolTier::Advanced,
        },
        AgentTool {
            name: "handle_dialog",
            description: "Accept, dismiss, or provide input for native browser dialogs.",
            parameters: serde_json::json!({"type": "object", "properties": {"action": {"type": "string", "enum": ["accept", "dismiss", "input"], "description": "Dialog action"}, "text": {"type": "string", "description": "Text to input (for prompt dialogs)"}}}),
            tier: ToolTier::Standard,
        },
        AgentTool {
            name: crate::agent::memory::MEMORY_SEARCH_TOOL,
            description: "Search your own persistent memory (facts, preferences, procedures from earlier runs). Returns ranked matches or an empty list.",
            parameters: serde_json::json!({
                "type": "object",
                "properties": {"query": {"type": "string"}},
                "required": ["query"]
            }),
            tier: ToolTier::Safe,
        },
        AgentTool {
            name: crate::agent::memory::MEMORY_SAVE_TOOL,
            description: "Propose saving ONE durable fact, preference, or reusable procedure for your future runs. Never save page content, temporary data, or anything that looks like a credential. Rejected when memory is disabled for this agent.",
            parameters: serde_json::json!({
                "type": "object",
                "properties": {
                    "content": {"type": "string"},
                    "kind": {"type": "string", "enum": ["preference", "fact", "procedure", "episode"]},
                    "importance": {"type": "string", "enum": ["low", "normal", "high", "critical"]}
                },
                "required": ["content"]
            }),
            tier: ToolTier::Safe,
        },
        AgentTool {
            name: "list_files",
            description: "List files in the user Files workspace. Returns names, sizes and types.",
            parameters: serde_json::json!({
                "type": "object",
                "properties": {"subdir": {"type": "string", "description": "optional subdirectory inside the workspace"}},
                "required": []
            }),
            tier: ToolTier::Safe,
        },
        AgentTool {
            name: "read_file",
            description: "Read a UTF-8 text file from the Files workspace. Binary formats are refused; use read_table for csv/xlsx.",
            parameters: serde_json::json!({
                "type": "object",
                "properties": {"path": {"type": "string"}},
                "required": ["path"]
            }),
            tier: ToolTier::Safe,
        },
        AgentTool {
            name: "write_file",
            description: "Create or overwrite a UTF-8 text file inside the Files workspace (never outside it).",
            parameters: serde_json::json!({
                "type": "object",
                "properties": {"path": {"type": "string"}, "content": {"type": "string"}},
                "required": ["path", "content"]
            }),
            tier: ToolTier::Standard,
        },
        AgentTool {
            name: "read_table",
            description: "Parse a CSV or XLSX file from the Files workspace into columns and rows (capped; totals included).",
            parameters: serde_json::json!({
                "type": "object",
                "properties": {
                    "path": {"type": "string"},
                    "sheet": {"type": "string", "description": "XLSX sheet name; defaults to the first sheet"},
                    "max_rows": {"type": "integer", "description": "cap data rows returned (max 200)"}
                },
                "required": ["path"]
            }),
            tier: ToolTier::Safe,
        },
        AgentTool {
            name: "write_table",
            description: "Write rows to a CSV or XLSX file in the Files workspace. Rows are arrays of strings/numbers/booleans.",
            parameters: serde_json::json!({
                "type": "object",
                "properties": {
                    "path": {"type": "string"},
                    "columns": {"type": "array", "items": {"type": "string"}},
                    "rows": {"type": "array", "items": {"type": "array"}}
                },
                "required": ["path", "rows"]
            }),
            tier: ToolTier::Standard,
        },
        AgentTool {
            name: "clipboard_write",
            description: "Copy text to the system clipboard (so a user can paste it anywhere).",
            parameters: serde_json::json!({
                "type": "object",
                "properties": {"text": {"type": "string"}},
                "required": ["text"]
            }),
            tier: ToolTier::Standard,
        },
        AgentTool {
            name: "clipboard_read",
            description: "Read TEXT currently on the system clipboard. Sensitive: users often copy passwords. Requires approval by default.",
            parameters: serde_json::json!({"type": "object", "properties": {}}),
            tier: ToolTier::Standard,
        },
        AgentTool {
            name: "os_click",
            description: "Click at absolute screen coordinates OUTSIDE the browser (for native file pickers or OS dialogs the page cannot reach). Always requires user approval unless explicitly allowed.",
            parameters: serde_json::json!({
                "type": "object",
                "properties": {"x": {"type": "integer"}, "y": {"type": "integer"}},
                "required": ["x", "y"]
            }),
            tier: ToolTier::Standard,
        },
        AgentTool {
            name: "os_type",
            description: "Type literal text through the OS keyboard outside the browser. Always requires user approval unless explicitly allowed.",
            parameters: serde_json::json!({
                "type": "object",
                "properties": {"text": {"type": "string"}},
                "required": ["text"]
            }),
            tier: ToolTier::Standard,
        },
        AgentTool {
            name: "os_key",
            description: "Press one named key (enter, tab, f4, single characters) with optional modifiers ('ctrl', 'alt', 'shift', comma-separated) outside the browser. Always requires approval unless explicitly allowed.",
            parameters: serde_json::json!({
                "type": "object",
                "properties": {"key": {"type": "string"}, "modifiers": {"type": "string"}},
                "required": ["key"]
            }),
            tier: ToolTier::Standard,
        },
        AgentTool {
            name: COMPOSIO_LIST_TOOLS_TOOL,
            description: "List external services and actions available through Keres integrations (Slack, email, CRM, …). Read-only discovery: use it to find the right action before calling composio_execute.",
            parameters: serde_json::json!({
                "type": "object",
                "properties": {
                    "toolkit": {"type": "string", "description": "Optional service filter, e.g. 'slack' or 'gmail'"},
                    "limit": {"type": "integer", "description": "Max actions to list (1-50, default 20)"}
                }
            }),
            tier: ToolTier::Safe,
        },
        AgentTool {
            name: COMPOSIO_EXECUTE_TOOL,
            description: "Perform ONE action in an external service through Keres integrations (e.g. send a Slack message, create a CRM record). External side effect: requires user approval unless explicitly allowed.",
            parameters: serde_json::json!({
                "type": "object",
                "properties": {
                    "tool_slug": {"type": "string", "description": "Action slug from composio_list_tools, e.g. 'SLACK_SEND_MESSAGE'"},
                    "arguments": {"type": "object", "description": "Action inputs as a JSON object"},
                    "connected_account_id": {"type": "string", "description": "Optional specific connected account; omit to use the default"}
                },
                "required": ["tool_slug", "arguments"]
            }),
            // Standard tier (visible to Helper agents) with the approval
            // policy as the real gate: High-risk execution asks under every
            // preset except Autonomous (policy.rs). The ceiling decides
            // visibility; the Permission Engine decides authorization.
            tier: ToolTier::Standard,
        },
        AgentTool {
            name: RHAI_STEP_TOOL,
            description: "Run ONE verified Rhai recipe with the full Keres browser/data primitive set. Use this instead of many click/fill/evaluate calls for compound work (wait for text, then click a matching link; parse and clean a page; file transforms). Source must be Rhai, not JavaScript. Browser primitives include browser_wait_text, browser_wait_selector, browser_click, browser_click_text, browser_fill, browser_press, browser_get_text, browser_get_attr, browser_visit, browser_page_source. Return the final value; it is stored as a deterministic Script step that replays with zero model calls.",
            parameters: serde_json::json!({
                "type": "object",
                "properties": {
                    "source": {"type": "string", "description": "Complete Rhai recipe. Use the registered Keres primitives."},
                    "variable": {"type": "string", "description": "Optional workflow variable name for the result."},
                    "variables": {"type": "object", "description": "Optional input values visible by name inside the recipe."},
                    "expected": {"type": "string", "description": "Optional expected output for proof."}
                },
                "required": ["source"]
            }),
            tier: ToolTier::Advanced,
        },        AgentTool {
            name: FINISH_TOOL,
            description: "Declare the goal finished and report the final answer to the user.",
            parameters: serde_json::json!({
                "type": "object",
                "properties": {"summary": {"type": "string"}, "success": {"type": "boolean"}},
                "required": ["summary"]
            }),
            // Control-plane tool: never touches a page, so it carries the
            // observation floor tier and is gated by the runtime itself.
            tier: ToolTier::Safe,
        },
    ]
}

/// Resolves a tool by name.
pub fn find(name: &str) -> Option<AgentTool> {
    catalog().into_iter().find(|tool| tool.name == name)
}

/// Connector tools call external services (no browser session needed) but
/// still pass through the Permission Engine. Intercepted by the runtime
/// before `build_operation`, exactly like workspace tools.
pub fn is_connector_tool(name: &str) -> bool {
    matches!(name, COMPOSIO_EXECUTE_TOOL | COMPOSIO_LIST_TOOLS_TOOL)
}

/// Workspace tools execute locally (no browser session needed) but still
/// pass through the Permission Engine. Intercepted by the runtime before
/// `build_operation`.
pub fn is_workspace_tool(name: &str) -> bool {
    matches!(
        name,
        "list_files"
            | "read_file"
            | "write_file"
            | "read_table"
            | "write_table"
            | "clipboard_write"
            | "clipboard_read"
            | "os_click"
            | "os_type"
            | "os_key"
    )
}

/// Tab-management tools are session-level (they create/close pages and move
/// the active page), not browser-operation tools. The runtime routes them to
/// the session manager before the automation pipeline.
pub fn is_tab_tool(name: &str) -> bool {
    matches!(name, "open_tab" | "switch_tab" | "list_tabs" | "close_tab")
}

/// The `wait` tool is run-level, not a browser operation: it pauses the loop
/// (cancellation-responsive) so arrivals have time to appear. Like tab tools
/// it never becomes an [`AutomationOperation`].
pub fn is_wait_tool(name: &str) -> bool {
    name == "wait"
}

/// The `find` tool is context-level, not a browser operation: it resolves a
/// plain-words description against the last snapshot into a stable ref.
/// Like `wait` it never becomes an [`AutomationOperation`].
pub fn is_find_tool(name: &str) -> bool {
    name == FIND_TOOL
}

/// Declared context windows at or below this threshold run in LITE mode:
/// compressed tool specs, compact system prompt, short completions
/// (small-model round; ADR-023 models qualify at 16384).
pub const LITE_WINDOW_MAX_TOKENS: u64 = 16_384;

/// First sentence of a description (lite mode): enough for a small model to
/// pick the right tool without burning context.
pub fn lite_description(description: &str) -> String {
    let trimmed = description.trim();
    match trimmed.find(". ") {
        Some(index) => {
            let cut = &trimmed[..index + 1];
            if cut.chars().count() >= 12 {
                cut.to_string()
            } else {
                trimmed.to_string()
            }
        }
        None => trimmed.to_string(),
    }
}

/// Recursively strips "description" keys from a JSON schema, keeping types,
/// required lists and enums intact.
pub fn lite_parameters(value: &serde_json::Value) -> serde_json::Value {
    match value {
        serde_json::Value::Object(map) => serde_json::Value::Object(
            map.iter()
                .filter(|(key, _)| key.as_str() != "description")
                .map(|(key, value)| (key.clone(), lite_parameters(value)))
                .collect(),
        ),
        serde_json::Value::Array(items) => {
            serde_json::Value::Array(items.iter().map(lite_parameters).collect())
        }
        other => other.clone(),
    }
}

/// Builds the single AutomationOperation behind a tool call.
///
/// `page_id` is always the execution's tracked page; agents cannot address
/// pages outside their own session this stage.
pub fn build_operation(
    name: &str,
    page_id: &str,
    args: &serde_json::Value,
) -> Result<AutomationOperation, KeresError> {
    let obj = args
        .as_object()
        .ok_or_else(|| KeresError::invalid_argument("tool arguments must be a JSON object"))?;
    let get_str = |key: &str| -> Result<String, KeresError> {
        obj.get(key)
            .and_then(|value| value.as_str())
            .map(str::to_string)
            .ok_or_else(|| {
                KeresError::invalid_argument(format!(
                    "tool '{name}' needs a string argument '{key}'"
                ))
            })
    };

    let page = page_id.to_string();
    let operation = match name {
        "snapshot" => AutomationOperation::Snapshot {
            page_id: page,
            limits: Some(SnapshotLimits {
                max_elements: 200,
                max_text_length: 120,
                // Capture the full tree: backend visibility/interactive
                // filtering returns ZERO elements in headless runs, which
                // starves both the model refs and the deterministic click
                // executor (observed live). The RENDERER already prioritizes
                // controls for the model.
                interactive_only: false,
                visible_only: false,
            }),
        },
        "screenshot" => {
            if obj.contains_key("target") {
                AutomationOperation::ScreenshotElement {
                    page_id: page,
                    target: parse_target(obj)?,
                    format: crate::automation::model::ScreenshotFormat::Png,
                    quality: None,
                }
            } else {
                AutomationOperation::Screenshot {
                    page_id: page,
                    options: crate::automation::model::ScreenshotOptions::default(),
                }
            }
        }
        "navigate" => AutomationOperation::Navigate {
            page_id: page,
            url: normalize_navigate_url(&get_str("url")?),
            // Replay and agents only need a usable DOM. Waiting for every ad
            // and tracker to finish (`Load`) made ordinary news pages time out.
            // Callers that truly need a full load can call `wait_for_load`.
            wait_until: Some(crate::automation::model::NavigationWaitUntil::DomContentLoaded),
        },
        "wait_for_load" => AutomationOperation::WaitForLoadState {
            page_id: page,
            state: LoadState::Load,
            timeout_ms: None,
        },
        "click" | "fill" => {
            let target = parse_target(obj)?;
            match name {
                "click" => AutomationOperation::Click {
                    page_id: page,
                    target,
                    click_count: Some(1),
                },
                _ => AutomationOperation::Fill {
                    page_id: page,
                    target,
                    value: get_str("value")?,
                },
            }
        }
        "press_key" => AutomationOperation::Press {
            page_id: page,
            // An explicit target focuses that element first (so Enter submits
            // the intended form, not whatever happens to have focus, e.g. a
            // site-wide search box). Without one, press on the always-present
            // `body`: the focus lands on whatever was last interacted with,
            // the standard Enter/Submit/Escape semantics.
            target: if obj.contains_key("target")
                || REF_ALIAS_KEYS.iter().any(|key| obj.contains_key(*key))
                || SELECTOR_ALIAS_KEYS.iter().any(|key| obj.contains_key(*key))
            {
                parse_target(obj)?
            } else {
                ElementTarget::Locator {
                    locator: Locator::Css {
                        selector: "body".to_string(),
                    },
                }
            },
            key: get_str("key")?,
        },
        "scroll" => {
            let x = obj.get("x").and_then(|v| v.as_i64()).unwrap_or(0);
            let y = obj.get("y").and_then(|v| v.as_i64()).unwrap_or(0);
            AutomationOperation::Scroll {
                page_id: page,
                x,
                y,
            }
        }
        "evaluate" => AutomationOperation::Evaluate {
            page_id: page,
            script: get_str("script")?,
        },
        "get_text" => AutomationOperation::GetText {
            page_id: page,
            target: parse_target(obj)?,
        },
        "get_attribute" => AutomationOperation::GetAttribute {
            page_id: page,
            target: parse_target(obj)?,
            name: get_str("name")?,
        },
        "get_html" => AutomationOperation::GetHtml {
            page_id: page,
            target: parse_target(obj)?,
        },
        "hover" => AutomationOperation::Hover {
            page_id: page,
            target: parse_target(obj)?,
        },
        "right_click" => AutomationOperation::MouseClick {
            page_id: page,
            x: 0.0,
            y: 0.0,
            click_count: 1,
        },
        "double_click" => AutomationOperation::Click {
            page_id: page,
            target: parse_target(obj)?,
            click_count: Some(2),
        },
        "drag_and_drop" => AutomationOperation::Batch {
            actions: vec![
                BatchAction {
                    action_id: None,
                    operation: Box::new(AutomationOperation::MouseMove {
                        page_id: page.clone(),
                        x: 0.0,
                        y: 0.0,
                    }),
                },
                BatchAction {
                    action_id: None,
                    operation: Box::new(AutomationOperation::MouseDown {
                        page_id: page.clone(),
                    }),
                },
                BatchAction {
                    action_id: None,
                    operation: Box::new(AutomationOperation::MouseMove {
                        page_id: page.clone(),
                        x: 0.0,
                        y: 0.0,
                    }),
                },
                BatchAction {
                    action_id: None,
                    operation: Box::new(AutomationOperation::MouseUp { page_id: page }),
                },
            ],
        },
        "select_option" => AutomationOperation::SelectOption {
            page_id: page,
            target: parse_target(obj)?,
            values: vec![get_string_value(obj, &["value", "label", "index"])?],
        },
        "upload_file" => AutomationOperation::SetInputFiles {
            page_id: page,
            target: parse_target(obj)?,
            // Tolerate every shape models send (`path`, `files[0]`, `file`,
            // `filename`, `value`); the runtime resolves workspace names to
            // absolute browser-readable paths before this builds.
            files: vec![upload_path_arg(obj)?],
        },
        "focus" => AutomationOperation::Focus {
            page_id: page,
            target: parse_target(obj)?,
        },
        "blur" => AutomationOperation::Blur {
            page_id: page,
            target: parse_target(obj)?,
        },
        "scroll_into_view" => AutomationOperation::ScrollIntoView {
            page_id: page,
            target: parse_target(obj)?,
        },
        "get_cookies" => AutomationOperation::GetCookies { page_id: page },
        "clear_cookies" => AutomationOperation::ClearCookies { page_id: page },
        "handle_dialog" => AutomationOperation::DialogAccept { page_id: page },
        FINISH_TOOL
        | crate::agent::memory::MEMORY_SEARCH_TOOL
        | crate::agent::memory::MEMORY_SAVE_TOOL => {
            return Err(KeresError::invalid_argument(format!(
                "'{name}' is a control-plane tool, not a browser operation"
            )))
        }
        unknown if is_workspace_tool(unknown) => {
            return Err(KeresError::invalid_argument(format!(
                "'{unknown}' is a workspace tool, not a browser operation"
            )))
        }
        unknown if is_connector_tool(unknown) => {
            return Err(KeresError::invalid_argument(format!(
                "'{unknown}' is a connector tool, not a browser operation"
            )))
        }
        unknown if is_tab_tool(unknown) => {
            return Err(KeresError::invalid_argument(format!(
                "'{unknown}' is a session-level tab tool, not a browser operation"
            )))
        }
        unknown if is_wait_tool(unknown) => {
            return Err(KeresError::invalid_argument(format!(
                "'{unknown}' is a run-level wait tool, not a browser operation"
            )))
        }
        unknown => {
            return Err(KeresError::new(
                "AGENT_INVALID",
                crate::errors::ErrorCategory::Agent,
                format!("unknown tool '{unknown}'"),
            ))
        }
    };
    Ok(operation)
}

/// Tolerates schemeless URLs from small models ("google.com") by assuming
/// https. Anything with a scheme, whitespace, or empty passes through to the
/// URL policy untouched (which fails closed on genuinely bad input).
pub fn normalize_navigate_url(raw: &str) -> String {
    crate::automation::waits::normalize_navigation_url(raw)
}

/// Keys a small model may use to mean "a snapshot ref id".
pub(crate) const REF_ALIAS_KEYS: &[&str] = &[
    "ref",
    "ref_id",
    "refId",
    "element_id",
    "elementId",
    "element",
];
/// Keys a small model may use to mean "a CSS selector".
const SELECTOR_ALIAS_KEYS: &[&str] = &["selector", "css", "css_selector"];

/// Accepts either a snapshot ref (`{"ref": "el_1"}`) or a CSS selector.
/// Gemma/small models hallucinate shapes — tolerate all of:
/// `{"target":{"ref":"el_1"}}`, `{"target":{"ref_id":"el_1"}}`,
/// `{"target":"el_1"}`, `{"ref":"el_1"}`, `{"ref_id":"el_1"}`,
/// `{"target":{"selector":"..."}}`, `{"selector":"..."}`, `{"css":"..."}`.
fn parse_target(
    args: &serde_json::Map<String, serde_json::Value>,
) -> Result<ElementTarget, KeresError> {
    // 1) Canonical: {"target": {"ref"|"ref_id"|"selector"|...}}
    if let Some(target) = args.get("target") {
        if let Some(obj) = target.as_object() {
            if let Some(reference) = ref_string(obj, REF_ALIAS_KEYS) {
                return Ok(ElementTarget::Ref { ref_id: reference });
            }
            if let Some(selector) = ref_string(obj, SELECTOR_ALIAS_KEYS) {
                return Ok(ElementTarget::Locator {
                    locator: Locator::Css { selector },
                });
            }
        }
        if let Some(s) = target.as_str() {
            let trimmed = strip_bracketed_ref(s.trim());
            if !trimmed.is_empty() {
                if trimmed.starts_with("el_") {
                    return Ok(ElementTarget::Ref {
                        ref_id: trimmed.to_string(),
                    });
                }
                // Models sometimes JSON-stringify the whole target object
                // ({"target": "{\"ref\": \"el_1\"}"}); unquote it so the same
                // shape rules apply.
                if trimmed.starts_with('{') {
                    if let Ok(value) = serde_json::from_str::<serde_json::Value>(trimmed) {
                        if let Some(obj) = value.as_object() {
                            if let Some(reference) = ref_string(obj, REF_ALIAS_KEYS) {
                                return Ok(ElementTarget::Ref { ref_id: reference });
                            }
                            if let Some(selector) = ref_string(obj, SELECTOR_ALIAS_KEYS) {
                                return Ok(ElementTarget::Locator {
                                    locator: Locator::Css { selector },
                                });
                            }
                        }
                    }
                }
                return Ok(ElementTarget::Locator {
                    locator: Locator::Css {
                        selector: trimmed.to_string(),
                    },
                });
            }
        }
    }
    // 2) Flattened: {"ref":"el_1"} / {"ref_id":"el_1"} / {"selector":"..."}
    // at top level (gemma hallucination).
    if let Some(reference) = ref_string(args, REF_ALIAS_KEYS) {
        return Ok(ElementTarget::Ref { ref_id: reference });
    }
    if let Some(selector) = ref_string(args, SELECTOR_ALIAS_KEYS) {
        return Ok(ElementTarget::Locator {
            locator: Locator::Css { selector },
        });
    }
    Err(KeresError::invalid_argument(
        "target must carry a non-empty 'ref' (e.g. {\"target\":{\"ref\":\"el_1\"}}) or a CSS \
         'selector' — copy the ref id exactly as it appears in the observation",
    ))
}

/// Unwraps a snapshot-rendered ref id (`[el_12_3]` → `el_12_3`).
/// Observations show refs in brackets and models copy them verbatim, but the
/// brackets are never part of the id — and `[el_…]` is never meaningful CSS
/// either, so unwrapping only fires when the inside looks like a ref id
/// (`el_…`); real selectors (`[type="text"]`) pass through untouched.
/// Pure, unit-tested.
fn strip_bracketed_ref(trimmed: &str) -> &str {
    if let Some(inner) = trimmed
        .strip_prefix('[')
        .and_then(|rest| rest.strip_suffix(']'))
        .map(str::trim)
        .filter(|inner| inner.starts_with("el_"))
    {
        return inner;
    }
    trimmed
}

/// Returns the first non-empty string value among `keys` in `obj`, trimmed.
fn ref_string(obj: &serde_json::Map<String, serde_json::Value>, keys: &[&str]) -> Option<String> {
    for key in keys {
        if let Some(value) = obj.get(*key).and_then(|v| v.as_str()) {
            let trimmed = value.trim();
            if !trimmed.is_empty() {
                return Some(strip_bracketed_ref(trimmed).to_string());
            }
        }
    }
    None
}

/// Reads the file argument of an `upload_file` call in every shape models
/// send: `path`, `files[0]`, `file`, `filename`, or `value`. Pure,
/// unit-tested.
fn upload_path_arg(obj: &serde_json::Map<String, serde_json::Value>) -> Result<String, KeresError> {
    if let Some(path) = obj
        .get("path")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        return Ok(path.to_string());
    }
    for key in ["filename", "file", "value"] {
        if let Some(path) = obj
            .get(key)
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            return Ok(path.to_string());
        }
    }
    if let Some(files) = obj.get("files").and_then(|v| v.as_array()) {
        for entry in files {
            if let Some(path) = entry.as_str().map(str::trim).filter(|s| !s.is_empty()) {
                return Ok(path.to_string());
            }
        }
    }
    Err(KeresError::invalid_argument(
        "tool 'upload_file' needs a file argument 'path' (a workspace file name from list_files)",
    ))
}

/// Reads a non-empty string value from the first present key among `keys`
/// (used by `select_option` to accept `value`, `label`, or `index`).
fn get_string_value(
    obj: &serde_json::Map<String, serde_json::Value>,
    keys: &[&str],
) -> Result<String, KeresError> {
    for key in keys {
        if let Some(value) = obj.get(*key).and_then(|value| value.as_str()) {
            if !value.trim().is_empty() {
                return Ok(value.to_string());
            }
        }
    }
    Err(KeresError::invalid_argument(
        "tool needs a non-empty string among the given fields",
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::automation::model::AutomationRequest;

    #[test]
    fn every_catalog_tool_builds_an_operation_with_matching_tier() {
        for tool in catalog() {
            if is_control_plane(tool.name)
                || is_workspace_tool(tool.name)
                || is_connector_tool(tool.name)
                || is_tab_tool(tool.name)
                || is_wait_tool(tool.name)
                || is_find_tool(tool.name)
                // rhai_step is an agent-level compound tool; it is handled
                // by the agent loop, not build_operation.
                || tool.name == RHAI_STEP_TOOL
            {
                continue;
            }
            let args = sample_arguments(tool.name);
            let operation = build_operation(tool.name, "page_1", &args)
                .unwrap_or_else(|error| panic!("{} failed to build: {error}", tool.name));
            assert_eq!(
                crate::gateway::core::operation_tier(&operation),
                tool.tier,
                "tier drift for tool {}",
                tool.name
            );
        }
    }

    #[test]
    fn press_key_targets_the_body_element_not_a_stale_ref() {
        let operation =
            build_operation("press_key", "p", &serde_json::json!({"key": "Enter"})).unwrap();
        let AutomationOperation::Press { target, key, .. } = operation else {
            panic!("expected a Press operation");
        };
        assert_eq!(key, "Enter");
        // The old `__body__` ref was never registered with the session ref
        // registry, so press_key always died with ELEMENT_STALE. It must now
        // target the always-present body element instead.
        assert!(
            matches!(
                target,
                ElementTarget::Locator {
                    locator: Locator::Css { .. }
                }
            ),
            "press_key must target the body via a locator, got {target:?}"
        );
    }

    #[test]
    fn press_key_accepts_an_explicit_target_for_focused_submit() {
        // An explicit ref target survives parsing so the runtime can focus
        // the field before pressing (Enter submits the intended form, not a
        // site search box that happens to have focus).
        for args in [
            serde_json::json!({"key": "Enter", "target": {"ref": "el_9"}}),
            serde_json::json!({"key": "Enter", "target": {"ref_id": "el_9"}}),
            serde_json::json!({"key": "Enter", "ref": "el_9"}),
        ] {
            let operation = build_operation("press_key", "p", &args).unwrap();
            let AutomationOperation::Press { target, key, .. } = operation else {
                panic!("expected a Press operation for {args}");
            };
            assert_eq!(key, "Enter");
            assert!(
                matches!(&target, ElementTarget::Ref { ref_id } if ref_id == "el_9"),
                "press_key must keep the explicit target, got {target:?} for {args}"
            );
        }
    }

    /// Control-plane tools are intercepted by the loop before the automation
    /// pipeline; they build no operation (pinned below).
    fn is_control_plane(name: &str) -> bool {
        matches!(
            name,
            FINISH_TOOL
                | crate::agent::memory::MEMORY_SEARCH_TOOL
                | crate::agent::memory::MEMORY_SAVE_TOOL
        )
    }

    /// Workspace tools run locally through the Permission Engine — they also
    /// never become browser operations (pinned below).
    fn local_tools_refuse_browser_operations() {
        for name in [
            "list_files",
            "read_file",
            "write_file",
            "read_table",
            "write_table",
            "clipboard_write",
            "clipboard_read",
            "os_click",
            "os_type",
            "os_key",
        ] {
            let error = build_operation(name, "page_1", &serde_json::json!({})).unwrap_err();
            assert_eq!(error.code, "IPC_INVALID_ARGUMENT", "{name}");
        }
    }

    #[test]
    fn tab_tools_are_session_level_and_never_browser_operations() {
        for name in ["open_tab", "switch_tab", "list_tabs", "close_tab"] {
            assert!(is_tab_tool(name), "{name}");
            let error = build_operation(name, "page_1", &serde_json::json!({})).unwrap_err();
            assert_eq!(error.code, "IPC_INVALID_ARGUMENT", "{name}");
            let tool = find(name).expect("tab tool in catalog");
            assert_eq!(tool.tier, ToolTier::Standard, "{name}");
        }
        assert!(!is_tab_tool("navigate"));
    }

    #[test]
    fn wait_tool_is_run_level_and_never_a_browser_operation() {
        assert!(is_wait_tool("wait"));
        assert!(!is_wait_tool("navigate"));
        assert!(!is_tab_tool("wait"));
        let error =
            build_operation("wait", "page_1", &serde_json::json!({"seconds": 5})).unwrap_err();
        assert_eq!(error.code, "IPC_INVALID_ARGUMENT");
        let tool = find("wait").expect("wait in catalog");
        assert_eq!(tool.tier, ToolTier::Safe);
    }

    #[test]
    fn control_plane_tools_never_become_browser_operations() {
        for name in [
            FINISH_TOOL,
            crate::agent::memory::MEMORY_SEARCH_TOOL,
            crate::agent::memory::MEMORY_SAVE_TOOL,
        ] {
            let error = build_operation(name, "page_1", &serde_json::json!({})).unwrap_err();
            assert_eq!(error.code, "IPC_INVALID_ARGUMENT");
            assert_eq!(find(name).unwrap().tier, ToolTier::Safe);
        }
        local_tools_refuse_browser_operations();
    }

    #[test]
    fn upload_accepts_every_path_shape() {
        for args in [
            serde_json::json!({"target": {"ref": "el_1"}, "path": "a.pdf"}),
            serde_json::json!({"target": {"ref": "el_1"}, "filename": "b.pdf"}),
            serde_json::json!({"target": {"ref": "el_1"}, "file": "c.pdf"}),
            serde_json::json!({"target": {"ref": "el_1"}, "value": "d.pdf"}),
            serde_json::json!({"target": {"ref": "el_1"}, "files": ["e.pdf"]}),
        ] {
            let op = build_operation("upload_file", "p", &args).unwrap();
            let AutomationOperation::SetInputFiles { files, .. } = op else {
                panic!("expected SetInputFiles for {args}");
            };
            assert_eq!(files.len(), 1);
            assert!(!files[0].is_empty());
        }
        let err = build_operation(
            "upload_file",
            "p",
            &serde_json::json!({"target": {"ref": "el_1"}}),
        )
        .unwrap_err();
        assert_eq!(err.code, "IPC_INVALID_ARGUMENT");
    }

    #[test]
    fn workspace_tool_tiers_bound_access_levels() {
        // Reads ride the observation floor…
        for read in ["list_files", "read_file", "read_table"] {
            assert_eq!(find(read).unwrap().tier, ToolTier::Safe, "{read}");
        }
        // …writes and host-side actions need at least browse-and-interact.
        for act in [
            "write_file",
            "write_table",
            "clipboard_write",
            "clipboard_read",
            "os_click",
            "os_type",
            "os_key",
        ] {
            assert_eq!(find(act).unwrap().tier, ToolTier::Standard, "{act}");
        }
    }

    fn sample_arguments(name: &str) -> serde_json::Value {
        let target = || serde_json::json!({"target": {"ref": "el_1"}});
        match name {
            "navigate" => serde_json::json!({"url": "https://example.com"}),
            "click" | "hover" | "double_click" | "focus" | "blur" | "scroll_into_view" => target(),
            // Batch operations build coordinates; only the source/target refs
            // matter for construction, so refs satisfy the schema shape.
            "drag_and_drop" => serde_json::json!({
                "source": {"ref": "el_1"},
                "destination": {"ref": "el_2"}
            }),
            "select_option" => serde_json::json!({
                "target": {"ref": "el_1"},
                "value": "option-value",
                "label": "Option Label"
            }),
            "upload_file" => serde_json::json!({
                "target": {"ref": "el_1"},
                "path": "C:\\tmp\\file.txt"
            }),
            "fill" => serde_json::json!({"target": {"selector": "#q"}, "value": "x"}),
            "press_key" => serde_json::json!({"key": "Enter"}),
            "scroll" => serde_json::json!({"y": 400}),
            "evaluate" => serde_json::json!({"script": "1+1"}),
            "get_text" | "get_html" => target(),
            "get_attribute" => serde_json::json!({"target": {"ref": "el_1"}, "name": "href"}),
            _ => serde_json::json!({}),
        }
    }

    #[test]
    fn evaluate_is_advanced_and_observation_is_safe() {
        assert_eq!(find("snapshot").unwrap().tier, ToolTier::Safe);
        assert_eq!(find("evaluate").unwrap().tier, ToolTier::Advanced);
        assert_eq!(find("navigate").unwrap().tier, ToolTier::Standard);
        for read in ["get_text", "get_attribute", "get_html"] {
            assert_eq!(find(read).unwrap().tier, ToolTier::Safe, "{read}");
            let args = sample_arguments(read);
            let op = build_operation(read, "p", &args).unwrap();
            assert_eq!(
                crate::gateway::core::operation_tier(&op),
                ToolTier::Safe,
                "{read}"
            );
        }
    }

    #[test]
    fn snapshot_captures_the_full_tree() {
        let op = build_operation("snapshot", "p", &serde_json::json!({})).unwrap();
        let AutomationOperation::Snapshot { limits, .. } = op else {
            panic!("expected snapshot");
        };
        let limits = limits.expect("static limits");
        // Backend interactive/visible pre-filtering returns zero elements in
        // headless runs; capture the tree and let the renderer prioritize.
        assert!(!limits.interactive_only, "no backend pre-filter");
        assert!(!limits.visible_only, "no backend pre-filter");
        assert_eq!(limits.max_elements, 200);
    }

    #[test]
    fn lite_compression_keeps_contract_drops_prose() {
        let navigate = find("navigate").unwrap();
        let short = lite_description(navigate.description);
        assert!(short.len() < navigate.description.len());
        assert!(short.ends_with('.'));
        // Degenerate input passes through.
        assert_eq!(lite_description("Act."), "Act.");

        let stripped = lite_parameters(&navigate.parameters);
        assert_eq!(
            stripped["required"],
            serde_json::json!(["url"]),
            "required survives"
        );
        assert!(stripped["properties"]["url"].get("description").is_none());
        assert_eq!(stripped["properties"]["url"]["type"], "string");

        // target_schema oneOf branches survive structurally (ref/selector).
        let click = find("click").unwrap();
        let click_stripped = lite_parameters(&click.parameters);
        assert_eq!(click_stripped["properties"]["target"]["type"], "object");
        assert!(click_stripped["properties"]["target"]["properties"]["ref"].is_object());
    }

    #[test]
    fn finish_is_not_a_browser_operation() {
        let error = build_operation(FINISH_TOOL, "p", &serde_json::json!({})).unwrap_err();
        assert_eq!(error.code, "IPC_INVALID_ARGUMENT");
    }

    #[test]
    fn unknown_tools_are_rejected() {
        let error = build_operation("delete_account", "p", &serde_json::json!({})).unwrap_err();
        assert_eq!(error.code, "AGENT_INVALID");
    }

    #[test]
    fn navigate_auto_prefixes_schemeless_urls() {
        let build = |url: &str| {
            build_operation("navigate", "p", &serde_json::json!({ "url": url })).unwrap()
        };
        let AutomationOperation::Navigate {
            url, wait_until, ..
        } = build("google.com")
        else {
            panic!("navigate");
        };
        assert_eq!(url, "https://google.com");
        assert_eq!(
            wait_until,
            Some(crate::automation::model::NavigationWaitUntil::DomContentLoaded),
            "replay needs the DOM, not every ad/tracker"
        );
        let AutomationOperation::Navigate { url, .. } = build("https://example.test/x") else {
            panic!("navigate");
        };
        assert_eq!(url, "https://example.test/x");
        // Bad shapes pass through so the URL policy fails them honestly.
        let AutomationOperation::Navigate { url, .. } = build("not a url") else {
            panic!("navigate");
        };
        assert_eq!(url, "not a url");
    }

    #[test]
    fn targets_accept_ref_or_selector_only() {
        let click = build_operation(
            "click",
            "p",
            &serde_json::json!({"target": {"ref": "el_9"}}),
        )
        .unwrap();
        assert!(matches!(
            click,
            AutomationOperation::Click {
                target: ElementTarget::Ref { .. },
                ..
            }
        ));
        let bad = build_operation(
            "click",
            "p",
            &serde_json::json!({"target": {"xpath": "//div"}}),
        );
        assert_eq!(bad.unwrap_err().code, "IPC_INVALID_ARGUMENT");
    }

    #[test]
    fn small_model_ref_alias_shapes_parse() {
        // Gemma observed in production sending {"target":{"ref_id":"el_..."}} —
        // every alias shape must resolve to a Ref, never IPC_INVALID_ARGUMENT.
        for args in [
            serde_json::json!({"target": {"ref_id": "el_1787941903310_246"}}),
            serde_json::json!({"target": {"refId": "el_1"}}),
            serde_json::json!({"target": {"element_id": "el_1"}}),
            serde_json::json!({"target": {"elementId": "el_1"}}),
            serde_json::json!({"ref_id": "el_1"}),
            serde_json::json!({"refId": "el_1"}),
            serde_json::json!({"element_id": "el_1"}),
            serde_json::json!({"target": "el_1"}),
        ] {
            let click = build_operation("click", "p", &args)
                .unwrap_or_else(|error| panic!("{args} failed to build: {error}"));
            assert!(
                matches!(
                    click,
                    AutomationOperation::Click {
                        target: ElementTarget::Ref { .. },
                        ..
                    }
                ),
                "{args} should be a Ref"
            );
        }
        // Selector aliases likewise.
        for args in [
            serde_json::json!({"target": {"selector": "#btn"}}),
            serde_json::json!({"target": {"css": "#btn"}}),
            serde_json::json!({"selector": "#btn"}),
            serde_json::json!({"css": "#btn"}),
            serde_json::json!({"target": "#btn"}),
        ] {
            let click = build_operation("click", "p", &args)
                .unwrap_or_else(|error| panic!("{args} failed to build: {error}"));
            assert!(
                matches!(
                    click,
                    AutomationOperation::Click {
                        target: ElementTarget::Locator { .. },
                        ..
                    }
                ),
                "{args} should be a Locator"
            );
        }
        // Stringified JSON targets (a model quoting the whole object) unquote.
        for args in [
            serde_json::json!({"target": "{\"ref\": \"el_1787992353041_4442\"}"}),
            serde_json::json!({"target": "{\"selector\": \"input[placeholder=\\\"Paste your custom email here\\\"]\"}"}),
        ] {
            let click = build_operation("click", "p", &args)
                .unwrap_or_else(|error| panic!("{args} failed to build: {error}"));
            assert!(
                matches!(
                    click,
                    AutomationOperation::Click {
                        target: ElementTarget::Ref { .. } | ElementTarget::Locator { .. },
                        ..
                    }
                ),
                "{args} should unquote to a real target"
            );
        }
        // Bracket-wrapped refs (copied verbatim from snapshots) unwrap.
        for args in [
            serde_json::json!({"target": {"ref": "[el_1787941903310_246]"}}),
            serde_json::json!({"target": "[el_1]"}),
            serde_json::json!({"ref": "[el_1]"}),
        ] {
            let click = build_operation("click", "p", &args)
                .unwrap_or_else(|error| panic!("{args} failed to build: {error}"));
            assert!(
                matches!(
                    click,
                    AutomationOperation::Click {
                        target: ElementTarget::Ref { ref_id },
                        ..
                    } if ref_id == "el_1787941903310_246" || ref_id == "el_1"
                ),
                "{args} should unwrap to a Ref"
            );
        }
        // Real CSS in brackets is NOT a ref and passes through untouched.
        let css = build_operation(
            "click",
            "p",
            &serde_json::json!({"target": "[type=\"text\"]"}),
        )
        .unwrap();
        assert!(
            matches!(
                css,
                AutomationOperation::Click {
                    target: ElementTarget::Locator { .. },
                    ..
                }
            ),
            "bracketed CSS must stay a Locator"
        );
        // Empty / missing targets still fail loudly.
        for args in [
            serde_json::json!({"target": {}}),
            serde_json::json!({"target": {"ref": ""}}),
            serde_json::json!({"xpath": "//div"}),
            serde_json::json!({}),
        ] {
            let error = build_operation("click", "p", &args).unwrap_err();
            assert_eq!(error.code, "IPC_INVALID_ARGUMENT", "{args}");
        }
    }

    #[test]
    fn operations_carry_the_execution_page_id() {
        let operation = build_operation("snapshot", "page_7", &serde_json::json!({})).unwrap();
        let request = AutomationRequest {
            session_id: "s".to_string(),
            action_id: None,
            operation,
        };
        assert!(matches!(
            request.operation,
            AutomationOperation::Snapshot { ref page_id, .. } if page_id == "page_7"
        ));
    }
}
