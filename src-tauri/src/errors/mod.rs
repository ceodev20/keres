use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ErrorCategory {
    Configuration,
    Storage,
    Runtime,
    Process,
    Profile,
    Engine,
    Fingerprint,
    Network,
    Session,
    Automation,
    Mcp,
    Gateway,
    Lab,
    Updates,
    Ipc,
    Platform,
    Security,
    Internal,
}

impl std::fmt::Display for ErrorCategory {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let name = match self {
            ErrorCategory::Configuration => "CONFIGURATION",
            ErrorCategory::Storage => "STORAGE",
            ErrorCategory::Runtime => "RUNTIME",
            ErrorCategory::Process => "PROCESS",
            ErrorCategory::Profile => "PROFILE",
            ErrorCategory::Engine => "ENGINE",
            ErrorCategory::Fingerprint => "FINGERPRINT",
            ErrorCategory::Network => "NETWORK",
            ErrorCategory::Session => "SESSION",
            ErrorCategory::Automation => "AUTOMATION",
            ErrorCategory::Mcp => "MCP",
            ErrorCategory::Gateway => "GATEWAY",
            ErrorCategory::Lab => "LAB",
            ErrorCategory::Updates => "UPDATES",
            ErrorCategory::Ipc => "IPC",
            ErrorCategory::Platform => "PLATFORM",
            ErrorCategory::Security => "SECURITY",
            ErrorCategory::Internal => "INTERNAL",
        };
        write!(f, "{name}")
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Recoverability {
    Recoverable,
    Fatal,
}

#[derive(Debug, Clone)]
pub struct KeresError {
    pub code: &'static str,
    pub category: ErrorCategory,
    pub message: String,
    pub context: Option<String>,
    pub recoverability: Recoverability,
}

impl KeresError {
    pub fn new(code: &'static str, category: ErrorCategory, message: impl Into<String>) -> Self {
        Self {
            code,
            category,
            message: message.into(),
            context: None,
            recoverability: Recoverability::Recoverable,
        }
    }

    // The following constructors are part of the Keres error taxonomy defined
    // in ERROR_HANDLING.md. They are exercised starting from Stage 2 but are
    // established here so the error model is stable from the foundation.
    #[allow(dead_code)]
    pub fn fatal(mut self) -> Self {
        self.recoverability = Recoverability::Fatal;
        self
    }

    pub fn with_context(mut self, context: impl Into<String>) -> Self {
        self.context = Some(context.into());
        self
    }

    pub fn configuration(message: impl Into<String>) -> Self {
        Self::new(
            "INVALID_CONFIGURATION",
            ErrorCategory::Configuration,
            message,
        )
    }

    pub fn storage(message: impl Into<String>) -> Self {
        Self::new("STORAGE_ERROR", ErrorCategory::Storage, message)
    }

    pub fn io(context: impl Into<String>, source: impl std::fmt::Display) -> Self {
        Self::storage(source.to_string()).with_context(context)
    }

    pub fn invalid_argument(message: impl Into<String>) -> Self {
        Self::new("IPC_INVALID_ARGUMENT", ErrorCategory::Ipc, message)
    }

    #[allow(dead_code)]
    pub fn platform(message: impl Into<String>) -> Self {
        Self::new("PLATFORM_UNSUPPORTED", ErrorCategory::Platform, message)
    }

    #[allow(dead_code)]
    pub fn security(message: impl Into<String>) -> Self {
        Self::new("PERMISSION_DENIED", ErrorCategory::Security, message)
    }

    pub fn internal(message: impl Into<String>) -> Self {
        Self::new("INTERNAL_ERROR", ErrorCategory::Internal, message)
    }

    /// An MCP tool argument failed schema or semantic validation. Never
    /// includes the raw argument payload (it may contain page content).
    /// Forward contract: handlers currently surface argument problems as
    /// JSON-RPC invalid-params; this code is reserved for typed surfaces.
    #[allow(dead_code)]
    pub fn mcp_invalid_argument(message: impl Into<String>) -> Self {
        Self::new("MCP_INVALID_ARGUMENT", ErrorCategory::Mcp, message)
    }

    /// The MCP connection is not authorized to invoke the requested tool.
    pub fn mcp_permission_denied(tool: impl std::fmt::Display) -> Self {
        Self::new(
            "MCP_PERMISSION_DENIED",
            ErrorCategory::Mcp,
            format!("tool {tool} requires an access level not granted to this connection"),
        )
    }

    /// The requested MCP tool does not exist.
    #[allow(dead_code)]
    pub fn mcp_tool_not_found(tool: impl std::fmt::Display) -> Self {
        Self::new(
            "MCP_TOOL_NOT_FOUND",
            ErrorCategory::Mcp,
            format!("unknown tool: {tool}"),
        )
    }

    /// Transport-level MCP failure (listener, framing, discovery).
    #[allow(dead_code)]
    pub fn mcp_transport(message: impl Into<String>) -> Self {
        Self::new("MCP_TRANSPORT_ERROR", ErrorCategory::Mcp, message)
    }

    /// Reserved for the Human-in-the-Loop architecture (Stage 23). Returned
    /// when a policy classifies an action as requiring human approval; the
    /// approval flow itself does not exist yet.
    #[allow(dead_code)]
    pub fn mcp_approval_required(action: impl Into<String>) -> Self {
        Self::new(
            "APPROVAL_REQUIRED",
            ErrorCategory::Mcp,
            format!("{} requires explicit user approval", action.into()),
        )
    }

    /// Gateway (Stage 12): a connection attempted an operation above its
    /// authorized tier or on a session it may not touch. The Automation
    /// Manager's own permission pipeline stays authoritative underneath; this
    /// is the surface-level defense-in-depth check.
    pub fn gateway_permission_denied(reason: impl std::fmt::Display) -> Self {
        Self::new(
            "GATEWAY_PERMISSION_DENIED",
            ErrorCategory::Gateway,
            format!("gateway permission denied: {reason}"),
        )
    }

    pub fn gateway_invalid_request(message: impl Into<String>) -> Self {
        Self::new("GATEWAY_INVALID_REQUEST", ErrorCategory::Gateway, message)
    }

    pub fn gateway_server_busy(limit: usize) -> Self {
        Self::new(
            "GATEWAY_SERVER_BUSY",
            ErrorCategory::Gateway,
            format!("too many concurrent operations; the limit is {limit}"),
        )
    }

    pub fn gateway_transport(message: impl Into<String>) -> Self {
        Self::new("GATEWAY_TRANSPORT_ERROR", ErrorCategory::Gateway, message)
    }

    pub fn to_dto(&self) -> KeresErrorDto {
        KeresErrorDto {
            code: self.code.to_string(),
            category: self.category,
            message: self.message.clone(),
            context: self.context.clone(),
            recoverable: self.recoverability == Recoverability::Recoverable,
        }
    }
}

impl std::fmt::Display for KeresError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match &self.context {
            Some(context) => write!(f, "{}: {}", self.message, context),
            None => write!(f, "{}", self.message),
        }
    }
}

impl std::error::Error for KeresError {}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KeresErrorDto {
    pub code: String,
    pub category: ErrorCategory,
    pub message: String,
    pub context: Option<String>,
    pub recoverable: bool,
}

impl From<KeresError> for KeresErrorDto {
    fn from(error: KeresError) -> Self {
        error.to_dto()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn display_includes_context() {
        let error = KeresError::configuration("config file is not valid JSON")
            .with_context("C:\\data\\config\\config.json");
        assert_eq!(
            error.to_string(),
            "config file is not valid JSON: C:\\data\\config\\config.json"
        );
    }

    #[test]
    fn dto_serializes_with_expected_field_names() {
        let error = KeresError::invalid_argument("name is required");
        let json = serde_json::to_value(error.to_dto()).unwrap();
        assert_eq!(json["code"], "IPC_INVALID_ARGUMENT");
        assert_eq!(json["category"], "IPC");
        assert_eq!(json["message"], "name is required");
        assert_eq!(json["context"], serde_json::Value::Null);
        assert_eq!(json["recoverable"], true);
    }

    #[test]
    #[allow(clippy::bool_assert_comparison)]
    fn fatal_errors_are_not_recoverable() {
        let error = KeresError::internal("boom").fatal();
        assert_eq!(error.to_dto().recoverable, false);
    }

    #[test]
    #[allow(clippy::bool_assert_comparison)]
    fn storage_error_is_recoverable_by_default() {
        let error = KeresError::storage("disk full");
        assert_eq!(error.to_dto().recoverable, true);
    }
}
