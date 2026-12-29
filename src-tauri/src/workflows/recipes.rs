//! Built-in workflow recipes. Recipes are code-defined templates instantiated
//! into the existing draft pipeline; no second workflow model or store.

use std::collections::BTreeMap;

use serde_json::{json, Map, Value};

use crate::errors::KeresError;
use crate::human::http::HttpRequestSpec;
use crate::human::recording::{HumanStep, HumanStepKind};
use crate::workflows::model::WorkflowVariable;

pub const RECIPE_CATALOG_VERSION: u32 = 1;

fn input(name: &str, description: &str, required: bool, secret: bool) -> Value {
    json!({
        "name": name,
        "description": description,
        "required": required,
        "secret": secret,
    })
}

pub fn catalog() -> Value {
    json!({
        "version": RECIPE_CATALOG_VERSION,
        "recipes": [
            {
                "id": "http_get_to_variable",
                "version": 1,
                "title": "HTTP GET to variable",
                "description": "Call a JSON/HTTP API with GET and store the bounded response envelope in a variable.",
                "requires": {"browser": false, "externalEffects": true},
                "inputs": [
                    input("url", "http(s) URL; {{variables}} allowed", true, false),
                    input("variable", "Result variable (default response)", false, false),
                ],
            },
            {
                "id": "http_api_request",
                "version": 1,
                "title": "HTTP API request",
                "description": "Call an API with method/url/body and optional Bearer token placeholder; stores bounded response envelope.",
                "requires": {"browser": false, "externalEffects": true},
                "inputs": [
                    input("method", "GET/POST/PUT/PATCH/DELETE/HEAD", false, false),
                    input("url", "http(s) URL; {{variables}} allowed", true, false),
                    input("body", "Optional request body (not for GET/HEAD)", false, false),
                    input("authorization", "Optional Bearer token; kept as a secret placeholder", false, true),
                    input("variable", "Result variable (default response)", false, false),
                ],
            },
            {
                "id": "notify_only",
                "version": 1,
                "title": "Send an alert",
                "description": "Send a deterministic Keres alert (title/message support {{variables}}).",
                "requires": {"browser": false, "externalEffects": true},
                "inputs": [
                    input("title", "Alert title", false, false),
                    input("message", "Alert message", true, false),
                ],
            },
        ],
    })
}

fn step_from_json(value: Value) -> Result<HumanStep, KeresError> {
    serde_json::from_value(value)
        .map_err(|error| KeresError::invalid_argument(format!("recipe step is invalid: {error}")))
}

fn string_value(values: &Map<String, Value>, key: &str, default: &str) -> String {
    values
        .get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| default.to_string())
}

pub struct BuiltRecipe {
    pub name: String,
    pub goal: String,
    pub steps: Vec<HumanStep>,
    pub variables: Vec<WorkflowVariable>,
    pub warnings: Vec<String>,
}

pub fn build(recipe_id: &str, values: &Map<String, Value>) -> Result<BuiltRecipe, KeresError> {
    match recipe_id {
        "http_get_to_variable" => {
            let url = string_value(values, "url", "");
            if url.is_empty() {
                return Err(KeresError::invalid_argument(
                    "recipe input 'url' is required",
                ));
            }
            let variable = string_value(values, "variable", "response");
            let spec = HttpRequestSpec {
                method: "GET".to_string(),
                url: "{{url}}".to_string(),
                headers: BTreeMap::new(),
                body: None,
                timeout_ms: 15_000,
                max_bytes: 256_000,
                allow_private: false,
            };
            let step = step_from_json(json!({
                "seq": 1,
                "kind": "http",
                "label": "HTTP GET",
                "variable": variable,
                "meta": { "http": serde_json::to_string(&spec).map_err(|e| KeresError::invalid_argument(e.to_string()))? },
            }))?;
            Ok(BuiltRecipe {
                name: format!("HTTP GET {}", url.chars().take(60).collect::<String>()),
                goal: "Call an HTTP API and store the response envelope".to_string(),
                steps: vec![step],
                variables: vec![
                    WorkflowVariable {
                        name: "url".into(),
                        description: "Request URL".into(),
                        secret: false,
                        default: Some(url),
                    },
                    WorkflowVariable {
                        name: "response".into(),
                        description: "Bounded HTTP response envelope".into(),
                        secret: false,
                        default: None,
                    },
                ],
                warnings: vec![
                    "HTTP step is declared at authoring; replay/task run sends the request"
                        .to_string(),
                ],
            })
        }
        "http_api_request" => {
            let url = string_value(values, "url", "");
            if url.is_empty() {
                return Err(KeresError::invalid_argument(
                    "recipe input 'url' is required",
                ));
            }
            let method = string_value(values, "method", "GET").to_ascii_uppercase();
            let body = values
                .get("body")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|v| !v.is_empty())
                .map(str::to_string);
            if (method == "GET" || method == "HEAD") && body.is_some() {
                return Err(KeresError::invalid_argument(
                    "GET/HEAD recipes cannot carry a body",
                ));
            }
            let authorization = values
                .get("authorization")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|v| !v.is_empty());
            let variable = string_value(values, "variable", "response");
            let mut headers = BTreeMap::new();
            if authorization.is_some() {
                headers.insert(
                    "Authorization".to_string(),
                    "Bearer {{authorization}}".to_string(),
                );
            }
            let spec = HttpRequestSpec {
                method,
                url: "{{url}}".to_string(),
                headers,
                body: body.as_ref().map(|_| "{{body}}".to_string()),
                timeout_ms: 15_000,
                max_bytes: 256_000,
                allow_private: false,
            };
            let mut step_vars = vec![
                WorkflowVariable {
                    name: "url".into(),
                    description: "Request URL".into(),
                    secret: false,
                    default: Some(url.clone()),
                },
                WorkflowVariable {
                    name: "response".into(),
                    description: "Bounded HTTP response envelope".into(),
                    secret: false,
                    default: None,
                },
            ];
            if let Some(body) = body {
                step_vars.push(WorkflowVariable {
                    name: "body".into(),
                    description: "Request body".into(),
                    secret: false,
                    default: Some(body),
                });
            }
            if authorization.is_some() {
                step_vars.push(WorkflowVariable {
                    name: "authorization".into(),
                    description: "Bearer token (secret)".into(),
                    secret: true,
                    default: None,
                });
            }
            let step = step_from_json(json!({
                "seq": 1,
                "kind": "http",
                "label": format!("HTTP {}", spec.method),
                "variable": variable,
                "meta": { "http": serde_json::to_string(&spec).map_err(|e| KeresError::invalid_argument(e.to_string()))? },
            }))?;
            Ok(BuiltRecipe {
                name: format!("HTTP {}", url.chars().take(60).collect::<String>()),
                goal: "Call an API with optional auth/body and store the response envelope"
                    .to_string(),
                steps: vec![step],
                variables: step_vars,
                warnings: vec![
                    "HTTP step is declared at authoring; replay/task run sends the request"
                        .to_string(),
                ],
            })
        }
        "notify_only" => {
            let title = string_value(values, "title", "Keres alert");
            let message = string_value(values, "message", "");
            if message.is_empty() {
                return Err(KeresError::invalid_argument(
                    "recipe input 'message' is required",
                ));
            }
            let step = step_from_json(json!({
                "seq": 1,
                "kind": "notify",
                "label": "Send alert",
                "alert": { "title": "{{title}}", "message": "{{message}}", "remote": true },
            }))?;
            Ok(BuiltRecipe {
                name: title.clone(),
                goal: "Send a deterministic Keres alert".to_string(),
                steps: vec![step],
                variables: vec![
                    WorkflowVariable {
                        name: "title".into(),
                        description: "Alert title".into(),
                        secret: false,
                        default: Some(title),
                    },
                    WorkflowVariable {
                        name: "message".into(),
                        description: "Alert message".into(),
                        secret: false,
                        default: Some(message),
                    },
                ],
                warnings: Vec::new(),
            })
        }
        other => Err(KeresError::invalid_argument(format!(
            "unknown workflow recipe '{other}'"
        ))),
    }
}
