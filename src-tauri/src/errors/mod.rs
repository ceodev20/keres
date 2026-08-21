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
    Ipc,
    Platform,
    Security,
    Internal,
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
