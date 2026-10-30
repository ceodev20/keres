//! Hermetic tests for the Playwright protocol server (Stage 12B).
//!
//! The tests drive the dispatcher over the same message shapes a stock
//! Playwright client sends, and assert the two things that actually matter:
//! the channel tree is built in an order the client can accept, and every
//! command maps onto a governed Keres automation operation.

#![cfg(test)]

use std::sync::Arc;

use serde_json::json;

use crate::automation::capabilities::AutomationCapabilities;
use crate::automation::model::{ActionResult, AutomationOperation, AutomationRequest};
use crate::config::McpAccessPreset;
use crate::errors::KeresError;
use crate::gateway::test_support::GatewayFakeBackend;
use crate::human::mcp_replay::{WorkflowReplayOutcome, WorkflowReplayRequest, WorkflowSummary};
use crate::human::recording::HumanRecording;
use crate::mcp::backend::ToolBackend;
use crate::playwright_protocol::dispatch::Dispatcher;
use crate::playwright_protocol::envelope::{ClientMessage, ServerMessage};
use crate::profile::model::{CreateProfileRequest, ProfileDescriptor, UpdateProfileRequest};
use crate::session::model::{PageModel, SessionDescriptor};

/// A backend that reports a configurable number of matches, so strict mode
/// can be exercised, and forwards everything else to the shared gateway fake.
struct CountingBackend {
    inner: GatewayFakeBackend,
    matches: u32,
}

impl CountingBackend {
    fn new(matches: u32) -> Self {
        Self {
            inner: GatewayFakeBackend::new(),
            matches,
        }
    }
}

impl ToolBackend for CountingBackend {
    fn list_sessions(&self) -> Vec<SessionDescriptor> {
        self.inner.list_sessions()
    }
    fn session(&self, session_id: &str) -> Result<SessionDescriptor, KeresError> {
        self.inner.session(session_id)
    }
    fn create_session(
        &self,
        runtime_id: &str,
        owner: crate::session::model::SessionOwner,
        permissions: crate::session::model::SessionPermissions,
    ) -> Result<SessionDescriptor, KeresError> {
        self.inner.create_session(runtime_id, owner, permissions)
    }
    fn close_session(&self, session_id: &str) -> Result<(), KeresError> {
        self.inner.close_session(session_id)
    }
    fn pages(&self, session_id: &str) -> Result<Vec<PageModel>, KeresError> {
        self.inner.pages(session_id)
    }
    fn create_page(&self, session_id: &str) -> Result<PageModel, KeresError> {
        self.inner.create_page(session_id)
    }
    fn close_page(&self, session_id: &str, page_id: &str) -> Result<(), KeresError> {
        self.inner.close_page(session_id, page_id)
    }
    fn activate_page(&self, session_id: &str, page_id: &str) -> Result<(), KeresError> {
        self.inner.activate_page(session_id, page_id)
    }
    fn cancel_action(&self, action_id: &str) -> Result<(), KeresError> {
        self.inner.cancel_action(action_id)
    }
    fn profiles(&self) -> Vec<ProfileDescriptor> {
        self.inner.profiles()
    }
    fn profile(&self, profile_id: &str) -> Result<ProfileDescriptor, KeresError> {
        self.inner.profile(profile_id)
    }
    fn launch_profile(&self, profile_id: &str) -> Result<ProfileDescriptor, KeresError> {
        self.inner.launch_profile(profile_id)
    }
    fn stop_profile(&self, profile_id: &str) -> Result<ProfileDescriptor, KeresError> {
        self.inner.stop_profile(profile_id)
    }
    fn create_profile(
        &self,
        request: CreateProfileRequest,
    ) -> Result<ProfileDescriptor, KeresError> {
        self.inner.create_profile(request)
    }
    fn update_profile(
        &self,
        profile_id: &str,
        request: UpdateProfileRequest,
    ) -> Result<ProfileDescriptor, KeresError> {
        self.inner.update_profile(profile_id, request)
    }
    fn delete_profile(&self, profile_id: &str, force: bool) -> Result<(), KeresError> {
        self.inner.delete_profile(profile_id, force)
    }
    fn workflow_summaries(&self) -> Result<Vec<WorkflowSummary>, KeresError> {
        self.inner.workflow_summaries()
    }
    fn workflow_recording(&self, recording_id: &str) -> Result<HumanRecording, KeresError> {
        self.inner.workflow_recording(recording_id)
    }
    fn workflow_replay(
        &self,
        request: WorkflowReplayRequest,
    ) -> Result<WorkflowReplayOutcome, KeresError> {
        self.inner.workflow_replay(request)
    }
    fn execute_automation(&self, request: AutomationRequest) -> Result<ActionResult, KeresError> {
        if matches!(request.operation, AutomationOperation::CountMatches { .. }) {
            return Ok(ActionResult::completed(
                request.action_id.unwrap_or_default(),
                0,
                Some(json!(self.matches)),
            ));
        }
        self.inner.execute_automation(request)
    }
    fn automation_capabilities(
        &self,
        session_id: &str,
    ) -> Result<AutomationCapabilities, KeresError> {
        self.inner.automation_capabilities(session_id)
    }
}

/// Builds a dispatcher over a fake backend with one running profile.
fn dispatcher(matches: u32) -> (Dispatcher, Arc<CountingBackend>) {
    let backend = Arc::new(CountingBackend::new(matches));
    backend
        .inner
        .set_profiles(vec![GatewayFakeBackend::running_profile("profile_demo")]);
    let dispatcher = Dispatcher::new(
        Arc::clone(&backend) as Arc<dyn ToolBackend>,
        McpAccessPreset::FullyAutomate,
        "pw-test".to_string(),
        Some("profile_demo".to_string()),
    );
    (dispatcher, backend)
}

/// Sends `initialize` and returns every message the server produced.
fn initialize(dispatcher: &Dispatcher) -> Vec<ServerMessage> {
    let message = ClientMessage {
        id: Some("call@1".to_string()),
        guid: String::new(),
        method: "initialize".to_string(),
        params: json!({ "sdkLanguage": "javascript" }),
        metadata: None,
    };
    dispatcher.handle(message)
}

/// The guid of the first created channel of the given type.
fn guid_of(messages: &[ServerMessage], channel_type: &str) -> String {
    messages
        .iter()
        .find_map(|message| match message {
            ServerMessage::Create {
                channel_type: kind,
                guid,
                ..
            } if kind == channel_type => Some(guid.clone()),
            _ => None,
        })
        .unwrap_or_else(|| panic!("no {channel_type} channel was created"))
}

/// The index of the first created channel of the given type.
fn index_of(messages: &[ServerMessage], channel_type: &str) -> usize {
    messages
        .iter()
        .position(|message| {
            matches!(message, ServerMessage::Create { channel_type: kind, .. } if kind == channel_type)
        })
        .unwrap_or_else(|| panic!("no {channel_type} channel was created"))
}

#[test]
fn initialize_creates_the_channel_tree_in_the_order_the_client_needs() {
    let (dispatcher, _backend) = dispatcher(0);
    let messages = initialize(&dispatcher);

    // The client validates a parent's initializer against the channels it
    // already knows, so a child must exist before its parent is created.
    assert!(
        index_of(&messages, "Frame") < index_of(&messages, "Page"),
        "the frame must be created before the page that adopts it"
    );
    assert!(
        index_of(&messages, "BrowserContext") < index_of(&messages, "Page"),
        "the context must exist before its pages"
    );
    assert!(
        index_of(&messages, "Browser") < index_of(&messages, "BrowserContext"),
        "the browser must exist before its context"
    );
    assert!(
        index_of(&messages, "Playwright") > index_of(&messages, "Browser"),
        "the Playwright object references the browser, so it comes last"
    );

    // The adopted channels are re-parented explicitly.
    assert!(
        messages
            .iter()
            .any(|message| matches!(message, ServerMessage::Adopt { .. })),
        "children must be adopted into their real parent"
    );
}

#[test]
fn initialize_answers_with_the_playwright_channel() {
    let (dispatcher, _backend) = dispatcher(0);
    let messages = initialize(&dispatcher);
    let response = messages
        .iter()
        .find_map(|message| match message {
            ServerMessage::Response { id, result } if id == "call@1" => Some(result.clone()),
            _ => None,
        })
        .expect("initialize must be answered");
    let guid = response["playwright"]["guid"]
        .as_str()
        .expect("the response must name the Playwright channel");
    assert!(guid_of(&messages, "Playwright").contains(guid));
}

#[test]
fn initialize_announces_the_session_pages_through_the_page_event() {
    let (dispatcher, _backend) = dispatcher(0);
    let messages = initialize(&dispatcher);
    let event = messages
        .iter()
        .find(|message| matches!(message, ServerMessage::Event { method, .. } if method == "page"))
        .expect("the client learns about pages through the page event");
    if let ServerMessage::Event { params, .. } = event {
        assert!(params["page"]["guid"].is_string());
    }
}

#[test]
fn initialize_without_a_profile_is_refused_with_a_usable_message() {
    let backend = Arc::new(CountingBackend::new(0));
    let dispatcher = Dispatcher::new(
        backend,
        McpAccessPreset::FullyAutomate,
        "pw-test".to_string(),
        None,
    );
    let messages = initialize(&dispatcher);
    let error = messages
        .iter()
        .find_map(|message| match message {
            ServerMessage::Error { error, .. } => Some(error.clone()),
            _ => None,
        })
        .expect("initialize without a profile must fail");
    assert!(
        error.error.message.contains("profile="),
        "the refusal must show how to connect: {}",
        error.error.message
    );
}

#[test]
fn launching_a_browser_is_refused_because_keres_owns_the_lifecycle() {
    let (dispatcher, _backend) = dispatcher(0);
    let messages = initialize(&dispatcher);
    let browser_type = guid_of(&messages, "BrowserType");
    let message = ClientMessage {
        id: Some("call@2".to_string()),
        guid: browser_type,
        method: "launch".to_string(),
        params: json!({}),
        metadata: None,
    };
    let answers = dispatcher.handle(message);
    let error = answers
        .iter()
        .find_map(|answer| match answer {
            ServerMessage::Error { error, .. } => Some(error.clone()),
            _ => None,
        })
        .expect("launching must be refused");
    assert!(error.error.message.contains("owns the browser lifecycle"));
}

#[test]
fn a_frame_goto_becomes_a_navigate_operation() {
    let (dispatcher, backend) = dispatcher(0);
    let messages = initialize(&dispatcher);
    let frame = guid_of(&messages, "Frame");
    let message = ClientMessage {
        id: Some("call@3".to_string()),
        guid: frame,
        method: "goto".to_string(),
        params: json!({ "url": "https://example.com/", "waitUntil": "load" }),
        metadata: None,
    };
    let answers = dispatcher.handle(message);
    assert!(
        answers
            .iter()
            .any(|answer| matches!(answer, ServerMessage::Response { .. })),
        "goto must be answered"
    );
    let executed_requests = backend.inner.executed();
    let executed = executed_requests
        .iter()
        .find(|request| matches!(request.operation, AutomationOperation::Navigate { .. }))
        .expect("goto must issue a navigate operation");
    if let AutomationOperation::Navigate { url, .. } = &executed.operation {
        assert_eq!(url, "https://example.com/");
    }
}

#[test]
fn strict_mode_refuses_an_ambiguous_selector() {
    let (dispatcher, _backend) = dispatcher(3);
    let messages = initialize(&dispatcher);
    let frame = guid_of(&messages, "Frame");
    let message = ClientMessage {
        id: Some("call@4".to_string()),
        guid: frame,
        method: "click".to_string(),
        params: json!({ "selector": "css=button" }),
        metadata: None,
    };
    let answers = dispatcher.handle(message);
    let error = answers
        .iter()
        .find_map(|answer| match answer {
            ServerMessage::Error { error, .. } => Some(error.clone()),
            _ => None,
        })
        .expect("an ambiguous selector must be refused");
    assert!(
        error.error.message.contains("strict mode violation"),
        "the refusal must name strict mode: {}",
        error.error.message
    );
}

#[test]
fn an_unusable_selector_is_refused_with_the_construct_named() {
    let (dispatcher, _backend) = dispatcher(0);
    let messages = initialize(&dispatcher);
    let frame = guid_of(&messages, "Frame");
    let message = ClientMessage {
        id: Some("call@5".to_string()),
        guid: frame,
        method: "click".to_string(),
        params: json!({ "selector": "internal:has-text=\"Save\"" }),
        metadata: None,
    };
    let answers = dispatcher.handle(message);
    let error = answers
        .iter()
        .find_map(|answer| match answer {
            ServerMessage::Error { error, .. } => Some(error.clone()),
            _ => None,
        })
        .expect("an unsupported selector must be refused");
    assert!(
        error.error.message.contains("internal:has-text"),
        "the refusal must name the construct: {}",
        error.error.message
    );
}

#[test]
fn a_query_count_answers_with_the_number_of_matches() {
    let (dispatcher, _backend) = dispatcher(7);
    let messages = initialize(&dispatcher);
    let frame = guid_of(&messages, "Frame");
    let message = ClientMessage {
        id: Some("call@6".to_string()),
        guid: frame,
        method: "queryCount".to_string(),
        params: json!({ "selector": "css=li" }),
        metadata: None,
    };
    let answers = dispatcher.handle(message);
    let result = answers
        .iter()
        .find_map(|answer| match answer {
            ServerMessage::Response { id, result } if id == "call@6" => Some(result.clone()),
            _ => None,
        })
        .expect("queryCount must be answered");
    assert_eq!(result["value"], 7);
}

#[test]
fn an_unknown_channel_is_refused() {
    let (dispatcher, _backend) = dispatcher(0);
    let message = ClientMessage {
        id: Some("call@7".to_string()),
        guid: "nope".to_string(),
        method: "click".to_string(),
        params: json!({}),
        metadata: None,
    };
    let answers = dispatcher.handle(message);
    assert!(
        answers
            .iter()
            .any(|answer| matches!(answer, ServerMessage::Error { .. })),
        "an unknown channel must be refused"
    );
}

#[test]
fn a_value_error_carries_the_keres_code_in_the_error_details() {
    let (dispatcher, _backend) = dispatcher(0);
    let messages = initialize(&dispatcher);
    let browser = guid_of(&messages, "Browser");
    let message = ClientMessage {
        id: Some("call@8".to_string()),
        guid: browser,
        method: "close".to_string(),
        params: json!({}),
        metadata: None,
    };
    let answers = dispatcher.handle(message);
    let details = answers
        .iter()
        .find_map(|answer| match answer {
            ServerMessage::Error {
                error_details: Some(details),
                ..
            } => Some(details.clone()),
            _ => None,
        })
        .expect("closing the browser must be refused");
    assert!(details["code"].is_string());
}
