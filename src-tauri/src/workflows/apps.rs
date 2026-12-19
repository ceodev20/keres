//! Bounded Composio catalog for Build with AI external-app planning.

use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};

use crate::integrations::composio::ComposioManager;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlanTarget {
    Auto,
    Browser,
    Apps,
}

impl PlanTarget {
    pub fn from_request(value: Option<&str>) -> Self {
        match value {
            Some("apps") | Some("app") | Some("external_app") => Self::Apps,
            Some("browser") => Self::Browser,
            _ => Self::Auto,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Browser => "browser",
            Self::Apps => "apps",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlanApp {
    pub toolkit: String,
    pub name: String,
    #[serde(default)]
    pub actions: Vec<String>,
    pub connected: bool,
    #[serde(default)]
    pub setup: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct CatalogApp {
    pub toolkit: String,
    pub name: String,
    pub connected: bool,
    pub setup: Vec<String>,
}

#[derive(Debug, Clone, Default)]
pub struct AppCatalog {
    pub prompt: String,
    pub slugs: HashMap<String, String>,
    pub apps: HashMap<String, CatalogApp>,
}

impl AppCatalog {
    pub fn unavailable(note: impl Into<String>) -> Self {
        Self {
            prompt: format!(
                "EXTERNAL APP CATALOG UNAVAILABLE: {}. Do not invent app actions; describe required services in warnings and keep browser steps out of the workflow.",
                note.into()
            ),
            slugs: HashMap::new(),
            apps: HashMap::new(),
        }
    }

    pub fn plan_app(&self, toolkit: &str, actions: Vec<String>) -> Option<PlanApp> {
        let app = self.apps.get(toolkit)?;
        Some(PlanApp {
            toolkit: app.toolkit.clone(),
            name: app.name.clone(),
            actions,
            connected: app.connected,
            setup: app.setup.clone(),
        })
    }
}

fn tokens(text: &str) -> HashSet<String> {
    text.to_ascii_lowercase()
        .split(|ch: char| !ch.is_ascii_alphanumeric())
        .filter(|token| token.len() > 2)
        .map(str::to_string)
        .collect()
}

fn score(text: &str, tokens: &HashSet<String>) -> usize {
    let lower = text.to_ascii_lowercase();
    tokens
        .iter()
        .filter(|token| lower.contains(token.as_str()))
        .count()
}

fn input_names(schema: &serde_json::Value) -> String {
    let required: HashSet<&str> = schema
        .get("required")
        .and_then(|value| value.as_array())
        .map(|items| items.iter().filter_map(|item| item.as_str()).collect())
        .unwrap_or_default();
    let names = schema
        .get("properties")
        .and_then(|value| value.as_object())
        .map(|properties| {
            properties
                .keys()
                .take(8)
                .map(|name| {
                    if required.contains(name.as_str()) {
                        format!("{name}*")
                    } else {
                        name.clone()
                    }
                })
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    if names.is_empty() {
        "none".to_string()
    } else {
        names.join(",")
    }
}

/// Builds a bounded catalog of connected and available apps. No credentials,
/// account ids, or tokens are included. External failures degrade into an
/// explicit unavailable note rather than failing the whole plan.
pub fn build_catalog(composio: &ComposioManager, prompt: &str) -> AppCatalog {
    let status = composio.status();
    if !status.configured {
        return AppCatalog::unavailable(
            "external integrations are not configured in Settings. Ask the user to set them up before running app steps.",
        );
    }
    let accounts = composio.list_accounts().unwrap_or_default();
    let connected: HashSet<String> = accounts
        .iter()
        .filter(|account| account.is_usable())
        .map(|account| account.toolkit.clone())
        .collect();
    let mut toolkits = match composio.list_toolkits() {
        Ok(items) => items,
        Err(error) => return AppCatalog::unavailable(error.message),
    };
    let prompt_tokens = tokens(prompt);
    toolkits.sort_by_key(|toolkit| {
        let is_connected = connected.contains(&toolkit.slug);
        let popularity = score(
            &format!("{} {}", toolkit.name, toolkit.slug),
            &prompt_tokens,
        );
        std::cmp::Reverse((is_connected, popularity, toolkit.name.clone()))
    });

    let mut selected = Vec::new();
    for toolkit in &toolkits {
        if selected.len() >= 16 {
            break;
        }
        if connected.contains(&toolkit.slug)
            || score(
                &format!("{} {}", toolkit.name, toolkit.slug),
                &prompt_tokens,
            ) > 0
            || selected.len() < 8
        {
            selected.push(toolkit.clone());
        }
    }

    let mut catalog = AppCatalog::default();
    for toolkit in &toolkits {
        let is_connected = connected.contains(&toolkit.slug);
        catalog.apps.insert(
            toolkit.slug.clone(),
            CatalogApp {
                toolkit: toolkit.slug.clone(),
                name: toolkit.name.clone(),
                connected: is_connected,
                setup: if is_connected {
                    vec!["Connected.".to_string()]
                } else {
                    vec![
                        format!(
                            "Connect {} under Settings -> External integrations.",
                            toolkit.name
                        ),
                        "Then run this plan without planning again.".to_string(),
                    ]
                },
            },
        );
    }
    let mut lines = vec![
        "EXTERNAL APP CATALOG (use app steps ONLY with these exact slugs):".to_string(),
        "Format: TOOLKIT [connected|needs connection]: ACTION (read|write|destructive; inputs: a*,b)".to_string(),
    ];
    let mut tool_budget = 120usize;
    for toolkit in &selected {
        let is_connected = connected.contains(&toolkit.slug);
        let setup = if is_connected {
            vec!["Connected.".to_string()]
        } else {
            vec![
                format!(
                    "Connect {} under Settings -> External integrations.",
                    toolkit.name
                ),
                "Then run this plan without planning again.".to_string(),
            ]
        };
        catalog.apps.insert(
            toolkit.slug.clone(),
            CatalogApp {
                toolkit: toolkit.slug.clone(),
                name: toolkit.name.clone(),
                connected: is_connected,
                setup: setup.clone(),
            },
        );
        let mut tools = composio
            .list_tools(Some(&toolkit.slug), 40)
            .unwrap_or_default();
        tools.sort_by_key(|tool| {
            std::cmp::Reverse(score(
                &format!("{} {} {}", tool.name, tool.slug, tool.description),
                &prompt_tokens,
            ))
        });
        let mut shown = 0usize;
        for tool in tools {
            if tool_budget == 0 || shown >= 10 {
                break;
            }
            catalog
                .slugs
                .insert(tool.slug.clone(), toolkit.slug.clone());
            lines.push(format!(
                "- {} [{}]: {} ({}{}; inputs: {}) {}",
                toolkit.name,
                if is_connected {
                    "connected"
                } else {
                    "needs connection"
                },
                tool.slug,
                tool.action_class.as_str(),
                if tool.action_class.as_str() == "read" {
                    ""
                } else {
                    ", changes state"
                },
                input_names(&tool.input_schema),
                tool.description
                    .chars()
                    .take(100)
                    .collect::<String>()
                    .replace(['\n', '\r'], " ")
            ));
            shown += 1;
            tool_budget -= 1;
        }
    }
    let names = toolkits
        .iter()
        .map(|toolkit| toolkit.name.as_str())
        .take(80)
        .collect::<Vec<_>>()
        .join(", ");
    lines.push(format!("AVAILABLE APP NAMES: {names}"));
    lines.push(
        "If a service is not listed above, do not invent it. Add it to warnings instead."
            .to_string(),
    );
    catalog.prompt = lines.join("\n");
    catalog
}
