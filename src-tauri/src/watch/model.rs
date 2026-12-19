//! Event-driven watch triggers attached to workflow tasks.

use std::collections::HashMap;

use chrono::TimeZone;
use serde::{Deserialize, Serialize};

use crate::automation::model::Locator;
use crate::errors::KeresError;

pub const MAX_SELECTOR_CHARS: usize = 2_000;
pub const MAX_FILTER_CHARS: usize = 200;
pub const MAX_EVENT_TEXT_CHARS: usize = 2_000;
pub const MAX_MATCH_CHARS: usize = 500;
pub const MAX_EVENT_AGE_MS: u64 = 60 * 60 * 1000;
pub const MIN_COOLDOWN_MS: u64 = 300;
pub const MAX_COOLDOWN_MS: u64 = 60_000;
pub const MAX_WATCH_FIELDS: usize = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WatchEventKind {
    ChildAdded,
    ChildRemoved,
    TextChanged,
    TextMatched,
    AttributeChanged,
    ElementAppeared,
    ElementHidden,
}

impl WatchEventKind {
    pub fn as_str(self) -> &'static str {
        match self {
            WatchEventKind::ChildAdded => "child_added",
            WatchEventKind::ChildRemoved => "child_removed",
            WatchEventKind::TextChanged => "text_changed",
            WatchEventKind::TextMatched => "text_matched",
            WatchEventKind::AttributeChanged => "attribute_changed",
            WatchEventKind::ElementAppeared => "element_appeared",
            WatchEventKind::ElementHidden => "element_hidden",
        }
    }

    pub fn needs_filter(self) -> bool {
        matches!(self, WatchEventKind::TextMatched)
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum WatchListEdge {
    #[default]
    Any,
    Top,
    Bottom,
}

fn default_ignore_scroll_ms() -> u64 {
    0
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WatchTarget {
    pub selector: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub locator: Option<Locator>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frame_selector: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WatchFilter {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub contains: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub regex: Option<String>,
    #[serde(default)]
    pub case_sensitive: bool,
}

/// One user-chosen detail read from the item that triggered a watch. The
/// selector is evaluated inside the item, so the same field works for every
/// new row/comment/card without recording each item.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WatchField {
    /// Stable variable suffix: `item_<name>`.
    pub name: String,
    #[serde(default)]
    pub label: String,
    pub selector: String,
    /// `text`, `href`, `value`, or any DOM attribute name.
    #[serde(default = "default_field_attribute")]
    pub attribute: String,
    /// `item` reads from each new item; `page` reads from the current page.
    #[serde(default = "default_field_scope")]
    pub scope: String,
}

fn default_field_scope() -> String {
    "item".to_string()
}

fn default_field_attribute() -> String {
    "text".to_string()
}

impl WatchField {
    pub fn validate(&self) -> Result<(), KeresError> {
        let name = self.name.trim();
        if name.is_empty() {
            return Err(KeresError::task_invalid("a captured value needs a name"));
        }
        if !name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
        {
            return Err(KeresError::task_invalid(
                "captured value names can use letters, numbers, underscores, and dashes",
            ));
        }
        if self.selector.trim().is_empty() {
            return Err(KeresError::task_invalid(
                "a captured value needs something to read",
            ));
        }
        if self.selector.chars().count() > MAX_SELECTOR_CHARS {
            return Err(KeresError::task_invalid(
                "a captured value selector is too long",
            ));
        }
        if self.scope != "item" && self.scope != "page" {
            return Err(KeresError::task_invalid(
                "captured values can come from an item or the page",
            ));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WatchHealth {
    #[serde(default)]
    pub reload_after_minutes: u64,
    #[serde(default)]
    pub watchdog_minutes: u64,
}

impl Default for WatchHealth {
    fn default() -> Self {
        Self {
            reload_after_minutes: 0,
            watchdog_minutes: 0,
        }
    }
}

fn default_cooldown() -> u64 {
    1_500
}

fn default_alert_text() -> bool {
    true
}

fn default_attribute() -> String {
    "class".to_string()
}

fn default_item_key_attribute() -> String {
    "href".to_string()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum WatchOpenMode {
    /// Run the workflow on the watched page (existing behavior).
    #[default]
    SameTab,
    /// Open the item URL in a child tab and run the workflow there.
    NewTab,
    /// Open the item URL in a child tab, run the workflow, then close it.
    NewTabCloseAfter,
}

fn default_open_mode() -> WatchOpenMode {
    WatchOpenMode::SameTab
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WatchTrigger {
    #[serde(default)]
    pub watcher_id: String,
    pub profile_id: String,
    pub page_url: String,
    pub target: WatchTarget,
    pub event: WatchEventKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub filter: Option<WatchFilter>,
    #[serde(default = "default_cooldown")]
    pub cooldown_ms: u64,
    #[serde(default = "default_alert_text")]
    pub alert_include_text: bool,
    #[serde(default)]
    pub health: WatchHealth,
    #[serde(default = "default_attribute")]
    pub attribute: String,
    #[serde(default = "default_item_key_attribute")]
    pub item_key_attribute: String,
    /// Where a new item is opened. Defaults to the watched tab.
    #[serde(default = "default_open_mode")]
    pub open_mode: WatchOpenMode,
    /// Repeated item selector inside the container (nested comments/replies).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub item_selector: Option<String>,
    /// Which edge is expected to receive new items.
    #[serde(default)]
    pub list_edge: WatchListEdge,
    /// Suppress key-poll emissions this long after a user scroll.
    #[serde(default = "default_ignore_scroll_ms")]
    pub ignore_scroll_ms: u64,
    /// Details read from each new item and exposed as `{{item_<name>}}`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fields: Vec<WatchField>,
}

impl WatchTrigger {
    pub fn validate(&self) -> Result<(), KeresError> {
        if self.profile_id.trim().is_empty() {
            return Err(KeresError::task_invalid(
                "a live watch needs a browser profile",
            ));
        }
        let url = self.page_url.trim();
        if url.is_empty() {
            return Err(KeresError::task_invalid(
                "a live watch needs the page it should watch",
            ));
        }
        if !(url.starts_with("http://") || url.starts_with("https://")) {
            return Err(KeresError::task_invalid(
                "the watched page must be an http or https address",
            ));
        }
        let selector = self.target.selector.trim();
        if selector.is_empty() {
            return Err(KeresError::task_invalid(
                "pick the area on the page that Keres should watch",
            ));
        }
        if selector.chars().count() > MAX_SELECTOR_CHARS {
            return Err(KeresError::task_invalid(
                "the watched area selector is too long",
            ));
        }
        if self
            .target
            .frame_selector
            .as_ref()
            .is_some_and(|frame| frame.chars().count() > MAX_SELECTOR_CHARS)
        {
            return Err(KeresError::task_invalid("the frame selector is too long"));
        }
        if !(MIN_COOLDOWN_MS..=MAX_COOLDOWN_MS).contains(&self.cooldown_ms) {
            return Err(KeresError::task_invalid(format!(
                "the watch cooldown must be between {} and {} ms",
                MIN_COOLDOWN_MS, MAX_COOLDOWN_MS
            )));
        }
        if self.health.reload_after_minutes > 24 * 60 || self.health.watchdog_minutes > 24 * 60 {
            return Err(KeresError::task_invalid(
                "watch health intervals cannot exceed 24 hours",
            ));
        }
        if let Some(filter) = self.filter.as_ref() {
            if let Some(contains) = filter.contains.as_ref() {
                if contains.chars().count() > MAX_FILTER_CHARS {
                    return Err(KeresError::task_invalid("the text filter is too long"));
                }
            }
            if let Some(pattern) = filter.regex.as_ref() {
                if pattern.chars().count() > MAX_FILTER_CHARS {
                    return Err(KeresError::task_invalid("the text filter is too long"));
                }
                regex::Regex::new(pattern).map_err(|_| {
                    KeresError::task_invalid("the text filter is not a valid regular expression")
                })?;
            }
        }
        if self.event.needs_filter()
            && self
                .filter
                .as_ref()
                .is_none_or(|filter| filter.contains.is_none() && filter.regex.is_none())
        {
            return Err(KeresError::task_invalid(
                "add a word or pattern for this watch to match",
            ));
        }
        if self.event == WatchEventKind::AttributeChanged && self.attribute.trim().is_empty() {
            return Err(KeresError::task_invalid(
                "choose which attribute the watch should follow",
            ));
        }
        if self.fields.len() > MAX_WATCH_FIELDS {
            return Err(KeresError::task_invalid(format!(
                "at most {MAX_WATCH_FIELDS} captured values per watch"
            )));
        }
        let mut names = std::collections::HashSet::new();
        for field in &self.fields {
            field.validate()?;
            if !names.insert(field.name.trim().to_ascii_lowercase()) {
                return Err(KeresError::task_invalid(
                    "captured values must have unique names",
                ));
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WatchEvent {
    pub watcher_id: String,
    pub event: WatchEventKind,
    #[serde(default)]
    pub key: String,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub match_group: String,
    /// Sanitized URL of the item that changed, when the container has one.
    /// Used by new-tab container mode; never logged with query secrets.
    #[serde(default)]
    pub href: String,
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub ts_ms: u64,
    /// Values read from the item for this event (`item_<name>` variables).
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    pub fields: HashMap<String, String>,
    /// Values read from the page for this event (`{{name}}` variables).
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    pub page_fields: HashMap<String, String>,
}

impl WatchEvent {
    pub fn sanitized(mut self) -> Self {
        self.text = self.text.chars().take(MAX_EVENT_TEXT_CHARS).collect();
        self.match_group = self.match_group.chars().take(MAX_MATCH_CHARS).collect();
        self.key = self.key.chars().take(MAX_FILTER_CHARS).collect();
        self.href = self.href.chars().take(MAX_SELECTOR_CHARS).collect();
        self.url = self.url.chars().take(MAX_SELECTOR_CHARS).collect();
        self.title = self.title.chars().take(MAX_FILTER_CHARS).collect();
        self.fields = self
            .fields
            .into_iter()
            .take(MAX_WATCH_FIELDS)
            .map(|(key, value)| {
                (
                    key.chars().take(80).collect(),
                    value.chars().take(MAX_EVENT_TEXT_CHARS).collect(),
                )
            })
            .collect();
        self.page_fields = self
            .page_fields
            .into_iter()
            .take(MAX_WATCH_FIELDS)
            .map(|(key, value)| {
                (
                    key.chars().take(80).collect(),
                    value.chars().take(MAX_EVENT_TEXT_CHARS).collect(),
                )
            })
            .collect();
        if self.ts_ms == 0 {
            self.ts_ms = crate::runtime::model::now_millis();
        }
        self
    }

    pub fn summary(&self) -> String {
        let text = self.text.trim();
        if text.is_empty() {
            format!("{} detected", self.event.as_str())
        } else {
            let preview: String = text.chars().take(280).collect();
            format!("{}: {preview}", self.event.as_str())
        }
    }

    pub fn seed_vars(&self) -> HashMap<String, String> {
        let mut vars = HashMap::new();
        vars.insert("event_type".to_string(), self.event.as_str().to_string());
        vars.insert("event_text".to_string(), self.text.clone());
        vars.insert("event_match".to_string(), self.match_group.clone());
        vars.insert("event_key".to_string(), self.key.clone());
        vars.insert("event_href".to_string(), self.href.clone());
        vars.insert("event_url".to_string(), self.url.clone());
        vars.insert("event_title".to_string(), self.title.clone());
        vars.insert(
            "event_time".to_string(),
            chrono::Local
                .timestamp_millis_opt(self.ts_ms as i64)
                .single()
                .map(|stamp| stamp.format("%Y-%m-%d %H:%M:%S").to_string())
                .unwrap_or_default(),
        );
        for (key, value) in &self.fields {
            let flat = format!("item_{key}");
            vars.insert(flat, value.clone());
            vars.insert(format!("item.{key}"), value.clone());
        }
        for (key, value) in &self.page_fields {
            vars.insert(key.clone(), value.clone());
            vars.insert(format!("page.{key}"), value.clone());
        }
        vars.insert(
            "event_json".to_string(),
            serde_json::to_string(self).unwrap_or_default(),
        );
        vars.insert("event.type".to_string(), self.event.as_str().to_string());
        vars.insert("event.text".to_string(), self.text.clone());
        vars.insert("event.match".to_string(), self.match_group.clone());
        vars.insert("event.key".to_string(), self.key.clone());
        vars.insert("event.href".to_string(), self.href.clone());
        vars.insert("event.url".to_string(), self.url.clone());
        vars
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WatchPhase {
    Stopped,
    Arming,
    Armed,
    Paused,
    Running,
    NeedsAttention,
}

impl WatchPhase {
    #[allow(dead_code)]
    pub fn as_str(self) -> &'static str {
        match self {
            WatchPhase::Stopped => "stopped",
            WatchPhase::Arming => "arming",
            WatchPhase::Armed => "armed",
            WatchPhase::Paused => "paused",
            WatchPhase::Running => "running",
            WatchPhase::NeedsAttention => "needs_attention",
        }
    }

    #[allow(dead_code)]
    pub fn is_active(self) -> bool {
        !matches!(self, WatchPhase::Stopped | WatchPhase::NeedsAttention)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WatchState {
    pub task_id: String,
    pub watcher_id: String,
    pub phase: WatchPhase,
    pub armed: bool,
    pub paused: bool,
    pub profile_id: String,
    #[serde(default)]
    pub session_id: String,
    #[serde(default)]
    pub page_id: String,
    #[serde(default)]
    pub last_event_at_ms: u64,
    #[serde(default)]
    pub last_error: String,
    #[serde(default)]
    pub event_count: u64,
    #[serde(default)]
    pub item_count: u64,
    #[serde(default)]
    pub last_diff_count: u64,
    #[serde(default)]
    pub last_check_at_ms: u64,
    #[serde(default)]
    pub last_reload_at_ms: u64,
    #[serde(default)]
    pub updated_at_ms: u64,
}

impl WatchState {
    pub fn new(task_id: &str, watch: &WatchTrigger) -> Self {
        let now = crate::runtime::model::now_millis();
        Self {
            task_id: task_id.to_string(),
            watcher_id: watcher_id_for(task_id, watch),
            phase: WatchPhase::Stopped,
            armed: false,
            paused: false,
            profile_id: watch.profile_id.clone(),
            session_id: String::new(),
            page_id: String::new(),
            last_event_at_ms: 0,
            last_error: String::new(),
            event_count: 0,
            item_count: 0,
            last_diff_count: 0,
            last_check_at_ms: 0,
            last_reload_at_ms: 0,
            updated_at_ms: now,
        }
    }
}

pub fn watcher_id_for(task_id: &str, watch: &WatchTrigger) -> String {
    let raw = watch.watcher_id.trim();
    if raw.is_empty() {
        format!("watch_{task_id}")
    } else {
        raw.to_string()
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WatchStatus {
    pub task_id: String,
    pub watcher_id: String,
    pub task_name: String,
    pub profile_id: String,
    pub page_url: String,
    pub selector: String,
    pub event: WatchEventKind,
    pub phase: WatchPhase,
    pub armed: bool,
    pub paused: bool,
    pub session_id: String,
    pub page_id: String,
    pub last_event_at_ms: u64,
    pub last_error: String,
    pub event_count: u64,
    pub item_count: u64,
    pub last_diff_count: u64,
    pub last_check_at_ms: u64,
    pub last_reload_at_ms: u64,
    pub pending: usize,
    pub updated_at_ms: u64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PickedTarget {
    pub selector: String,
    pub tag: String,
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub href: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page_mode: Option<String>,
    #[serde(default)]
    pub item_count: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub item_selector: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub item_tag: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key_attribute: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sample_key: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub samples: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attribute: Option<String>,
}

/// A live browser/page kept open while the user chooses an area.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WatchPreview {
    pub profile_id: String,
    pub session_id: String,
    pub page_id: String,
    pub page_url: String,
}

/// A safe, user-facing description of the page's meaningful areas. Raw
/// selectors stay internal; the UI shows labels, descriptions, item counts,
/// and stability hints instead.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PageOutline {
    pub page_url: String,
    pub page_title: String,
    #[serde(default = "default_page_mode")]
    pub page_mode: String,
    pub suggestions: Vec<String>,
    pub nodes: Vec<PageOutlineNode>,
}

fn default_page_mode() -> String {
    "static".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PageOutlineNode {
    pub id: String,
    pub label: String,
    pub description: String,
    pub selector: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub item_selector: Option<String>,
    pub item_count: u64,
    pub stability: String,
    pub role: String,
    pub tag: String,
    pub sample: String,
    pub depth: u32,
    pub suggested: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WatchEventSummary {
    pub at_ms: u64,
    pub event: WatchEventKind,
    pub key: String,
    pub summary: String,
    pub url: String,
    pub attempt_id: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WatchEventResult {
    pub event: WatchEvent,
    pub queued: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn trigger() -> WatchTrigger {
        WatchTrigger {
            watcher_id: String::new(),
            profile_id: "profile_1".into(),
            page_url: "https://example.com/inbox".into(),
            target: WatchTarget {
                selector: "#pane-side".into(),
                locator: None,
                frame_selector: None,
            },
            event: WatchEventKind::ChildAdded,
            filter: None,
            cooldown_ms: 1_500,
            alert_include_text: true,
            health: WatchHealth::default(),
            attribute: "class".into(),
            item_key_attribute: "href".into(),
            open_mode: crate::watch::model::WatchOpenMode::SameTab,
            item_selector: None,
            list_edge: crate::watch::model::WatchListEdge::Any,
            ignore_scroll_ms: 0,
            fields: Vec::new(),
        }
    }

    #[test]
    fn valid_watch_trigger_passes() {
        trigger().validate().unwrap();
        assert_eq!(watcher_id_for("task_1", &trigger()), "watch_task_1");
    }

    #[test]
    fn text_match_needs_a_filter() {
        let mut watch = trigger();
        watch.event = WatchEventKind::TextMatched;
        assert!(watch.validate().is_err());
        watch.filter = Some(WatchFilter {
            contains: Some("price".into()),
            regex: None,
            case_sensitive: false,
        });
        watch.validate().unwrap();
    }

    #[test]
    fn invalid_regex_is_refused() {
        let mut watch = trigger();
        watch.filter = Some(WatchFilter {
            contains: None,
            regex: Some("[unterminated".into()),
            case_sensitive: false,
        });
        assert!(watch.validate().is_err());
    }

    #[test]
    fn event_variables_are_flat_and_dotted() {
        let event = WatchEvent {
            watcher_id: "watch_task_1".into(),
            event: WatchEventKind::TextChanged,
            key: "k".into(),
            text: "hello".into(),
            match_group: "hi".into(),
            href: "https://example.com/item".into(),
            url: "https://example.com".into(),
            title: "Example".into(),
            ts_ms: 1,
            fields: HashMap::new(),
            page_fields: HashMap::new(),
        };
        let vars = event.seed_vars();
        assert_eq!(vars.get("event_text").unwrap(), "hello");
        assert_eq!(vars.get("event.text").unwrap(), "hello");
        assert_eq!(vars.get("event_href").unwrap(), "https://example.com/item");
        assert_eq!(vars.get("event.href").unwrap(), "https://example.com/item");
    }

    #[test]
    fn captured_item_fields_seed_flat_and_dotted_variables() {
        let mut event = WatchEvent {
            watcher_id: "watch_task_1".into(),
            event: WatchEventKind::ChildAdded,
            key: "k".into(),
            text: String::new(),
            match_group: String::new(),
            href: String::new(),
            url: "https://example.com".into(),
            title: "Example".into(),
            ts_ms: 1_700_000_000_000,
            fields: HashMap::from([("title".to_string(), "Listing".to_string())]),
            page_fields: HashMap::from([("source".to_string(), "Front page".to_string())]),
        };
        let vars = event.clone().seed_vars();
        assert_eq!(vars.get("item_title").unwrap(), "Listing");
        assert_eq!(vars.get("item.title").unwrap(), "Listing");
        assert_eq!(vars.get("source").unwrap(), "Front page");
        assert!(!vars.get("event_time").unwrap().is_empty());
        event.fields.clear();
    }

    #[test]
    fn trigger_defaults_to_same_tab_and_round_trips_open_mode() {
        let trigger = trigger();
        assert_eq!(trigger.open_mode, WatchOpenMode::SameTab);
        let mut hit = trigger;
        hit.open_mode = WatchOpenMode::NewTabCloseAfter;
        let json = serde_json::to_value(&hit).unwrap();
        assert_eq!(json["openMode"], "new_tab_close_after");
        let back: WatchTrigger = serde_json::from_value(json).unwrap();
        assert_eq!(back.open_mode, WatchOpenMode::NewTabCloseAfter);
    }
}
