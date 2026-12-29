//! Machine-readable workflow step schemas (ADR-104 input contract).
//!
//! One canonical descriptor table is exposed to MCP clients and agents so a
//! valid step can be authored from schema discovery alone. Field names mirror
//! `HumanStep` and its nested serde structures.

use serde_json::{json, Value};

pub const STEP_SCHEMA_VERSION: u32 = 1;

const KINDS: &[&str] = &[
    "navigate",
    "click",
    "double_click",
    "fill",
    "type",
    "press",
    "select",
    "scroll",
    "hover",
    "extract",
    "wait",
    "if",
    "tab_open",
    "tab_switch",
    "tab_close",
    "clipboard_copy",
    "clipboard_paste",
    "upload",
    "screenshot",
    "ai",
    "app",
    "read",
    "write",
    "delete",
    "set_variable",
    "restart",
    "loop",
    "loop_end",
    "transform",
    "script",
    "run_recording",
    "notify",
    "http",
];

const ALIASES: &[(&str, &str)] = &[
    ("doubleClick", "double_click"),
    ("tabOpen", "tab_open"),
    ("tabSwitch", "tab_switch"),
    ("tabClose", "tab_close"),
    ("clipboardCopy", "clipboard_copy"),
    ("clipboardPaste", "clipboard_paste"),
    ("setVariable", "set_variable"),
    ("restart", "restart"),
    ("loopEnd", "loop_end"),
    ("transform", "transform"),
    ("script", "script"),
    ("runRecording", "run_recording"),
    ("alert", "notify"),
    ("httpRequest", "http"),
];

fn common_properties() -> Value {
    json!({
        "seq": {"type": "integer", "minimum": 1, "description": "1-based step position; normalized on save."},
        "kind": {"type": "string", "enum": KINDS, "description": "Canonical snake_case step kind."},
        "label": {"type": "string", "description": "Human-readable step label."},
        "selector": {"type": "string", "description": "CSS selector (supports >>> open-shadow piercing)."},
        "locator": {"type": "object", "description": "Structured locator (role/text/testId/label); preferred over raw CSS when available."},
        "tag": {"type": "string", "description": "Semantic identity snapshot: element tag name."},
        "role": {"type": "string", "description": "Semantic identity snapshot: ARIA role."},
        "name": {"type": "string", "description": "Semantic identity snapshot: accessible name."},
        "text": {"type": "string", "description": "Semantic identity snapshot: visible text or typed text."},
        "attribute": {"type": "string", "description": "Extract attribute (text default, value, href, etc.)."},
        "value": {"type": "string", "description": "Step input/value; supports {{variable}} templates where the field allows templates."},
        "url": {"type": "string", "description": "Navigation/tab URL; supports {{variable}} templates.", "x-template": true},
        "variable": {"type": "string", "description": "Output variable name or comma-separated names for script outputs."},
        "key": {"type": "string", "description": "Keyboard key or tab switch key."},
        "frameSelector": {"type": "string", "description": "Top-document CSS selector of the iframe holding the target; optional."},
        "pageUrl": {"type": "string", "description": "Diagnostic page URL at record time."},
        "meta": {"type": "object", "description": "Kind-specific metadata (times, toolSlug, arguments, format, etc.). Values are stored as strings; unknown fields should be reported as warnings."},
        "condition": {"type": "object", "description": "Branch/loop/while condition. Supports pageUrl, pageTitle, variable, exists, contains, notContains, equals, matches, and thenDo (JSON-encoded array of nested steps for If)."},
        "resilience": {"type": "object", "description": "onStuck: auto|repair|fail|skip; skipIfMissing; settleBeforeMs; waitMs; timeoutMs; retries.", "properties": {
            "onStuck": {"type": "string", "enum": ["auto", "repair", "fail", "skip"]},
            "skipIfMissing": {"type": "boolean"},
            "settleBeforeMs": {"type": "integer", "minimum": 0},
            "waitMs": {"type": "integer", "minimum": 0},
            "timeoutMs": {"type": "integer", "minimum": 0}
        }},
        "dynamic": {"type": "object", "description": "Watch-item dynamic target; value may contain {{event_key}}; actionSelector selects within the matched item."},
        "alert": {"type": "object", "description": "Notify payload: title, message, remote, targets, actions, metadata."},
        "script": {"type": "object", "required": ["source"], "properties": {"source": {"type": "string"}, "version": {"type": "integer", "minimum": 1}, "verifiedOutputHash": {"type": "string"}, "batch": {"type": "boolean"}}},
        "transform": {"type": "object", "description": "Cached pure ValueTransform definition."},
        "runRecording": {"type": "object", "description": "Inline recording/workflow reference for run_recording."}
    })
}

#[allow(clippy::needless_late_init)]
fn kind_schema(kind: &str) -> Value {
    let mut schema = json!({
        "type": "object",
        "additionalProperties": true,
        "required": ["seq", "kind"],
        "properties": common_properties(),
        "kind": {"const": kind},
    });
    let mut required: Vec<&str> = vec!["seq", "kind"];
    let note: &str;
    match kind {
        "navigate" => {
            required.push("url");
            note = "Requires url; template variables are allowed.";
        }
        "click" | "double_click" | "fill" | "type" | "press" | "select" | "scroll" | "hover"
        | "upload" => {
            required.push("selector");
            if matches!(kind, "fill" | "type" | "press" | "select" | "upload") {
                required.push("value");
            }
            note = "Requires selector (or structured locator via patch). Dynamic watch steps may use dynamic.actionSelector and {{event_key}}.";
        }
        "extract" => {
            required.push("selector");
            required.push("variable");
            note = "Extracts text/attribute into variable; extra fields live in meta.";
        }
        "wait" => {
            required.push("condition");
            note = "Wait condition: pageUrl/pageTitle/variable/selector/text/timeoutMs.";
        }
        "if" => {
            required.push("condition");
            note = "Conditional branch; nested steps are JSON-encoded in condition.thenDo (string), mirrored by condition.then_do for legacy readers.";
        }
        "loop" => {
            note = "Count mode uses meta.times (1-1000). While mode uses condition. DOM collection mode uses meta.loopMode=dom with meta.containerSelector + meta.itemSelector (+ optional rowVar/maxItems), binding item, item_text/item_html/item_href/item_value/item_id/item_class, loop_index/first/last/count. Must be paired with loop_end.";
        }
        "loop_end" => {
            note = "Closes the nearest open loop; unmatched ends fail honestly.";
        }
        "set_variable" => {
            required.push("variable");
            note = "Sets variable to value; value supports {{otherVar}} templates.";
        }
        "script" => {
            required.push("script");
            note = "Rhai source; requires script.source. Scripts are dry-run proved and require authority for privileged primitives.";
        }
        "notify" => {
            required.push("alert");
            note =
                "Sends a deterministic alert; alert.title/message support {{variable}} templates.";
        }
        "http" => {
            note = "Direct deterministic HTTP request. Spec is JSON in meta.http: method, url, headers, body, timeoutMs, maxBytes, allowPrivate. Templates {{var}} allowed in url/header values/body; result JSON envelope stored in variable (default http_response). Declared only during authoring (no network); live trial/replay sends it. No browser cookies/proxy.";
        }
        "ai" => {
            note = "Calls an AI provider; requires authority and allowKeresAi on MCP. Explicit cost surface.";
        }
        "app" => {
            note = "Deterministic connected-app action; configuration in meta.toolSlug, meta.arguments, optional allowDestructive/connectedAccountId.";
        }
        "run_recording" => {
            note = "Inline saved recording/workflow; cycle-guarded and depth-capped; nested control flow is refused.";
        }
        "tab_open" | "tab_switch" | "tab_close" => {
            note =
                "Tab management; tab_open uses url, tab_switch/close use value/key as appropriate.";
        }
        "read" | "write" | "delete" | "screenshot" | "restart" | "transform" | "clipboard_copy"
        | "clipboard_paste" => {
            note = "See workflow_capabilities and script_help for detailed behavior and authority requirements.";
        }
        _ => note = "Unknown step kind.",
    }
    schema["required"] = json!(required);
    schema["description"] = json!(note);
    schema
}

fn schema_root() -> Value {
    json!({
        "$schema": "https://json-schema.org/draft/2020-12/schema",
        "$id": "https://keres.local/schemas/workflow-step/v1",
        "$defs": {
            "step": {
                "type": "object",
                "required": ["seq", "kind"],
                "properties": common_properties()
            }
        }
    })
}

/// Full descriptor payload for `workflow_step_schema(kind?)`.
pub fn payload(kind: Option<&str>) -> Value {
    let aliases: serde_json::Map<String, Value> = ALIASES
        .iter()
        .map(|(from, to)| (from.to_string(), Value::String(to.to_string())))
        .collect();
    if let Some(requested) = kind.map(str::trim).filter(|value| !value.is_empty()) {
        let canonical = ALIASES
            .iter()
            .find(|(from, _)| from.eq_ignore_ascii_case(requested))
            .map(|(_, to)| *to)
            .unwrap_or(requested);
        if let Some(canonical) = KINDS.iter().copied().find(|known| *known == canonical) {
            return json!({
                "schemaVersion": STEP_SCHEMA_VERSION,
                "canonicalKind": canonical,
                "schema": kind_schema(canonical),
                "aliases": aliases,
                "schemaDefinition": schema_root(),
            });
        }
        return json!({
            "schemaVersion": STEP_SCHEMA_VERSION,
            "error": format!("unknown step kind '{requested}'"),
            "availableKinds": KINDS,
            "aliases": aliases,
        });
    }
    let kinds: serde_json::Map<String, Value> = KINDS
        .iter()
        .map(|kind| (kind.to_string(), kind_schema(kind)))
        .collect();
    json!({
        "schemaVersion": STEP_SCHEMA_VERSION,
        "aliases": aliases,
        "common": {
            "description": "Every step is a HumanStep JSON object. Additional known properties are accepted; unknown keys should be reported as warnings.",
            "properties": common_properties(),
        },
        "kinds": kinds,
        "schemaDefinition": schema_root(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_kind_has_a_schema_and_aliases_canonicalize() {
        let all = payload(None);
        let kinds = all["kinds"].as_object().expect("kinds");
        assert_eq!(kinds.len(), KINDS.len());
        for kind in KINDS {
            assert!(kinds.contains_key(*kind), "missing {kind}");
        }
        let alias = payload(Some("loopEnd"));
        assert_eq!(alias["canonicalKind"], "loop_end");
        let unknown = payload(Some("nope"));
        assert!(unknown["error"].as_str().unwrap().contains("nope"));
    }
}
