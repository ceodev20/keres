//! Gateway wire protocol (Stage 12).
//!
//! A minimal, versioned JSON envelope over the WebSocket. Deliberately NOT
//! JSON-RPC: the surface is small, request/response correlation is by string
//! id, and events are first-class frames. `AutomationRequest` passes through
//! verbatim (the same serde shape the Tauri IPC and MCP layers use), so there
//! is exactly one operation schema in Keres.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::errors::KeresErrorDto;
use crate::human::mcp_replay::WorkflowReplayRequest;
use crate::profile::model::{CreateProfileRequest, UpdateProfileRequest};

/// A frame sent by a client: either a request or a cancellation.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum ClientFrame {
    /// Bearer-token authentication for transports that cannot carry an
    /// Authorization header at the upgrade (WHATWG WebSocket clients, e.g.
    /// Node's built-in `WebSocket`). Must be the first frame on connections
    /// that did not authenticate at the handshake; never logged.
    Auth { token: String },
    Request {
        id: String,
        method: String,
        #[serde(default)]
        params: Value,
    },
    /// Cooperative cancellation of an in-flight action. Acknowledged with a
    /// response frame carrying `{"cancelled": <actionId>}`.
    Cancel { action_id: String },
}

/// Structured error carried inside a failed response frame. The full
/// [`KeresErrorDto`] is preserved so clients can branch on stable codes.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct GatewayError {
    pub code: String,
    pub message: String,
    pub category: String,
    pub recoverable: bool,
}

impl GatewayError {
    pub fn from_dto(dto: &KeresErrorDto) -> Self {
        Self {
            code: dto.code.clone(),
            message: dto.message.clone(),
            category: dto.category.to_string(),
            recoverable: dto.recoverable,
        }
    }
}

/// A frame sent by the server: a correlated response or a pushed event.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum ServerFrame {
    Response {
        id: String,
        ok: bool,
        #[serde(skip_serializing_if = "Option::is_none")]
        result: Option<Value>,
        #[serde(skip_serializing_if = "Option::is_none")]
        error: Option<GatewayError>,
    },
    Event {
        channel: EventChannel,
        payload: Value,
    },
}

impl ServerFrame {
    pub fn success(id: &str, result: Value) -> Self {
        ServerFrame::Response {
            id: id.to_string(),
            ok: true,
            result: Some(result),
            error: None,
        }
    }

    pub fn failure(id: &str, error: GatewayError) -> Self {
        ServerFrame::Response {
            id: id.to_string(),
            ok: false,
            result: None,
            error: Some(error),
        }
    }
}

/// Event channels a connection can receive. Events are filtered to sessions
/// owned by the receiving connection.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EventChannel {
    Automation,
    Session,
}

/// Parameters for the `connect` method. Profile selection is explicit and
/// required — a connection must never implicitly attach to whatever happens
/// to be running (stage12.md §10).
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ConnectParams {
    pub profile_id: String,
}

/// Parameters for `automation.execute`. The whole Stage 10 request passes
/// through; validation and permission checks happen in the managers.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ExecuteParams {
    pub request: crate::automation::model::AutomationRequest,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SessionParams {
    pub session_id: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ClosePageParams {
    pub session_id: String,
    pub page_id: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PageCreateParams {
    pub session_id: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProfileParams {
    pub profile_id: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProfileUpdateParams {
    pub profile_id: String,
    #[serde(flatten)]
    pub request: UpdateProfileRequest,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProfileDeleteParams {
    pub profile_id: String,
    #[serde(default)]
    pub force: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CancelParams {
    pub action_id: String,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::automation::model::{AutomationOperation, AutomationRequest};

    #[test]
    fn request_frame_round_trips() {
        let frame: ClientFrame = serde_json::from_str(
            r#"{"type":"request","id":"1","method":"connect","params":{"profileId":"p_1"}}"#,
        )
        .unwrap();
        match &frame {
            ClientFrame::Request { id, method, params } => {
                assert_eq!(id, "1");
                assert_eq!(method, "connect");
                assert_eq!(params["profileId"], "p_1");
            }
            _ => panic!("expected request frame"),
        }
        let json = serde_json::to_value(&frame).unwrap();
        assert_eq!(json["type"], "request");
        assert_eq!(json["id"], "1");
    }

    #[test]
    fn cancel_frame_round_trips() {
        let frame: ClientFrame =
            serde_json::from_str(r#"{"type":"cancel","actionId":"action_1"}"#).unwrap();
        assert_eq!(
            frame,
            ClientFrame::Cancel {
                action_id: "action_1".to_string()
            }
        );
    }

    #[test]
    fn response_frames_serialize_compactly() {
        let ok = ServerFrame::success("7", serde_json::json!({"sessionId": "s_1"}));
        let json = serde_json::to_value(&ok).unwrap();
        assert_eq!(json["type"], "response");
        assert_eq!(json["ok"], true);
        assert!(json.get("error").is_none());

        let dto =
            crate::errors::KeresErrorDto::from(crate::errors::KeresError::invalid_argument("nope"));
        let err = ServerFrame::failure("8", GatewayError::from_dto(&dto));
        let json = serde_json::to_value(&err).unwrap();
        assert_eq!(json["ok"], false);
        assert_eq!(json["error"]["code"], "IPC_INVALID_ARGUMENT");
        assert!(json.get("result").is_none());
    }

    #[test]
    fn execute_params_deserialize_operations_verbatim() {
        let operation = AutomationOperation::Navigate {
            page_id: "page_1".to_string(),
            url: "https://example.com".to_string(),
            wait_until: None,
        };
        let request = AutomationRequest {
            session_id: "s_1".to_string(),
            action_id: Some("action_9".to_string()),
            operation,
        };
        // The wire shape is what a client sends inside `params.request`.
        let json = serde_json::to_string(&request).unwrap();
        let parsed: AutomationRequest = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed.session_id, "s_1");
        assert_eq!(parsed.action_id.as_deref(), Some("action_9"));

        // And it parses back through the gateway params envelope.
        let params = serde_json::json!({ "request": serde_json::to_value(&request).unwrap() });
        let parsed_params: ExecuteParams = serde_json::from_value(params).unwrap();
        assert_eq!(parsed_params.request.session_id, "s_1");
    }

    #[test]
    fn connect_params_reject_unknown_fields() {
        let raw = r#"{"profileId":"p_1","extra":true}"#;
        assert!(serde_json::from_str::<ConnectParams>(raw).is_err());
    }

    #[test]
    fn event_channel_serializes_snake_case() {
        assert_eq!(
            serde_json::to_value(EventChannel::Automation).unwrap(),
            "automation"
        );
        assert_eq!(
            serde_json::to_value(EventChannel::Session).unwrap(),
            "session"
        );
    }
}
