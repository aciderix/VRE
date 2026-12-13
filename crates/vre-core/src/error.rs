//! Structured errors shared by every VRE interface.
//!
//! Agents branch on [`ErrorCode`]; `message` explains the cause in plain
//! language; `target` names the part, parameter, material, recipe, tool or
//! file at fault when one is known. The CLI prints `{"error": ...}` on stderr
//! and the MCP server returns the same object as the text of an error result.
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::fmt;

/// Stable, machine-readable categories. New variants may be added later:
/// treat an unknown code like `invalid_input`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ErrorCode {
    /// The request is malformed or breaks its documented contract. Correct the arguments.
    InvalidInput,
    /// The VCL document does not validate or compile. `target` names the node when known.
    InvalidDocument,
    /// A referenced part, parameter, material, recipe, tool, resource or file does not exist.
    NotFound,
    /// The destination path or identifier is already in use.
    AlreadyExists,
    /// A value lies outside its declared or documented range.
    OutOfRange,
    /// A size, geometry or work budget would be exceeded. Reduce the request.
    LimitExceeded,
    /// The edit was prepared against an older revision. Read the project again and replan.
    StaleRevision,
    /// The project changed on disk after it was read. Reload it and repeat the change.
    Conflict,
    /// Another writer holds the project lock. Retry shortly.
    Busy,
    /// The current state does not allow the operation, for example nothing to undo
    /// or an occluded target. Change the approach rather than the arguments.
    Precondition,
    /// The data uses a schema or format version this build cannot read.
    UnsupportedVersion,
    /// Stored evidence failed a digest or consistency check.
    Integrity,
    /// A filesystem operation failed.
    Io,
    /// An unexpected internal failure. Report it with the request that caused it.
    Internal,
    /// The caller cancelled the operation. Nothing was written; run it again for a result.
    Cancelled,
}

impl ErrorCode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::InvalidInput => "invalid_input",
            Self::InvalidDocument => "invalid_document",
            Self::NotFound => "not_found",
            Self::AlreadyExists => "already_exists",
            Self::OutOfRange => "out_of_range",
            Self::LimitExceeded => "limit_exceeded",
            Self::StaleRevision => "stale_revision",
            Self::Conflict => "conflict",
            Self::Busy => "busy",
            Self::Precondition => "precondition",
            Self::UnsupportedVersion => "unsupported_version",
            Self::Integrity => "integrity",
            Self::Io => "io",
            Self::Internal => "internal",
            Self::Cancelled => "cancelled",
        }
    }
}

impl fmt::Display for ErrorCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// One failure with its category, explanation and optional context.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Error {
    pub code: ErrorCode,
    pub message: String,
    /// Identifier of the part, parameter, material, recipe, tool or path at fault.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<String>,
    /// A suggested next step when one is known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hint: Option<String>,
    /// Structured facts such as the current revision or a declared range.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub details: Option<Value>,
}

/// `Result` with [`Error`] as the default error type.
pub type Result<T, E = Error> = std::result::Result<T, E>;

impl Error {
    pub fn new(code: ErrorCode, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            target: None,
            hint: None,
            details: None,
        }
    }
    pub fn invalid(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::InvalidInput, message)
    }
    pub fn document(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::InvalidDocument, message)
    }
    /// `unknown {kind} {id}`, with the identifier as target.
    pub fn not_found(kind: &str, id: &str) -> Self {
        Self::new(ErrorCode::NotFound, format!("unknown {kind} {id}")).with_target(id)
    }
    pub fn exists(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::AlreadyExists, message)
    }
    pub fn range(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::OutOfRange, message)
    }
    pub fn limit(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::LimitExceeded, message)
    }
    pub fn precondition(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::Precondition, message)
    }
    pub fn integrity(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::Integrity, message)
    }
    pub fn unsupported(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::UnsupportedVersion, message)
    }
    pub fn internal(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::Internal, message)
    }
    /// An edit planned at `expected` while the project is at `current`.
    pub fn stale(expected: u64, current: u64) -> Self {
        Self::new(
            ErrorCode::StaleRevision,
            format!("stale revision {expected}, current {current}"),
        )
        .with_hint("read the project summary, then plan the edit again at the current revision")
        .with_details(serde_json::json!({"expected": expected, "current": current}))
    }
    /// A filesystem failure on `path`. A missing file becomes `not_found`.
    pub fn io(path: &std::path::Path, error: &std::io::Error) -> Self {
        let code = if error.kind() == std::io::ErrorKind::NotFound {
            ErrorCode::NotFound
        } else {
            ErrorCode::Io
        };
        Self::new(code, format!("{}: {error}", path.display()))
            .with_target(path.display().to_string())
    }

    pub fn with_code(mut self, code: ErrorCode) -> Self {
        self.code = code;
        self
    }
    pub fn with_target(mut self, target: impl Into<String>) -> Self {
        self.target = Some(target.into());
        self
    }
    /// Set the target only if none is known yet, keeping the most specific one.
    pub fn or_target(mut self, target: impl Into<String>) -> Self {
        if self.target.is_none() {
            self.target = Some(target.into());
        }
        self
    }
    pub fn with_hint(mut self, hint: impl Into<String>) -> Self {
        self.hint = Some(hint.into());
        self
    }
    pub fn with_details(mut self, details: Value) -> Self {
        self.details = Some(details);
        self
    }
    /// Prefix the message with context, keeping code, target and hint.
    pub fn context(mut self, prefix: impl fmt::Display) -> Self {
        self.message = format!("{prefix}: {}", self.message);
        self
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for Error {}

/// Untyped messages default to `invalid_input`, the usual meaning of a
/// failed validation. Sites that know better set a precise code.
impl From<String> for Error {
    fn from(message: String) -> Self {
        Self::invalid(message)
    }
}

impl From<&str> for Error {
    fn from(message: &str) -> Self {
        Self::invalid(message)
    }
}

impl From<serde_json::Error> for Error {
    fn from(error: serde_json::Error) -> Self {
        Self::invalid(error.to_string())
    }
}

/// Build an [`Error`] with the default code from `format!` arguments.
#[macro_export]
macro_rules! err {
    ($($arg:tt)*) => {
        $crate::Error::from(format!($($arg)*))
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serializes_codes_in_snake_case_and_omits_empty_context() {
        let error = Error::stale(3, 5);
        let value = serde_json::to_value(&error).unwrap();
        assert_eq!(value["code"], "stale_revision");
        assert_eq!(value["details"]["current"], 5);
        let plain = serde_json::to_value(Error::invalid("bad")).unwrap();
        assert_eq!(
            plain,
            serde_json::json!({"code":"invalid_input","message":"bad"})
        );
        assert_eq!(ErrorCode::LimitExceeded.as_str(), "limit_exceeded");
        assert_eq!(
            serde_json::to_value(ErrorCode::LimitExceeded).unwrap(),
            "limit_exceeded"
        );
    }

    #[test]
    fn context_and_targets_keep_the_most_specific_information() {
        let error = Error::not_found("part", "keystone")
            .context("change 2")
            .or_target("ignored");
        assert_eq!(error.code, ErrorCode::NotFound);
        assert_eq!(error.target.as_deref(), Some("keystone"));
        assert_eq!(error.to_string(), "change 2: unknown part keystone");
        let missing = Error::io(
            std::path::Path::new("absent.vre"),
            &std::io::Error::from(std::io::ErrorKind::NotFound),
        );
        assert_eq!(missing.code, ErrorCode::NotFound);
    }
}
