//! Wire protocol constants, fixed error bodies and redaction-safe helpers for
//! the `smsbridge-test/1` control surface.

use serde_json::{Map, Value};

pub const PROTOCOL: &str = "smsbridge-test/1";

/// Stable protocol errors. HTTP status, `error.code` and `error.message` are
/// fixed; nothing from the request or from internal exceptions is echoed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ErrorCode {
    Unauthorized,
    BadRequest,
    UnknownAction,
    NotFound,
    MethodNotAllowed,
    PayloadTooLarge,
    UnsupportedMediaType,
    InternalError,
    Busy,
    AppTimeout,
}

impl ErrorCode {
    pub fn status(self) -> u16 {
        match self {
            ErrorCode::Unauthorized => 401,
            ErrorCode::BadRequest => 400,
            ErrorCode::UnknownAction => 400,
            ErrorCode::NotFound => 404,
            ErrorCode::MethodNotAllowed => 405,
            ErrorCode::PayloadTooLarge => 413,
            ErrorCode::UnsupportedMediaType => 415,
            ErrorCode::InternalError => 500,
            ErrorCode::Busy => 503,
            ErrorCode::AppTimeout => 504,
        }
    }

    pub fn code(self) -> &'static str {
        match self {
            ErrorCode::Unauthorized => "unauthorized",
            ErrorCode::BadRequest => "bad_request",
            ErrorCode::UnknownAction => "unknown_action",
            ErrorCode::NotFound => "not_found",
            ErrorCode::MethodNotAllowed => "method_not_allowed",
            ErrorCode::PayloadTooLarge => "payload_too_large",
            ErrorCode::UnsupportedMediaType => "unsupported_media_type",
            ErrorCode::InternalError => "internal_error",
            ErrorCode::Busy => "busy",
            ErrorCode::AppTimeout => "app_timeout",
        }
    }

    pub fn message(self) -> &'static str {
        match self {
            ErrorCode::Unauthorized => "missing or invalid test token",
            ErrorCode::BadRequest => "invalid request",
            ErrorCode::UnknownAction => "unknown action",
            ErrorCode::NotFound => "not found",
            ErrorCode::MethodNotAllowed => "method not allowed",
            ErrorCode::PayloadTooLarge => "payload too large",
            ErrorCode::UnsupportedMediaType => "content type must be application/json",
            ErrorCode::InternalError => "internal error",
            ErrorCode::Busy => "busy",
            ErrorCode::AppTimeout => "application did not respond in time",
        }
    }
}

/// An action failure carrying only a fixed error code.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ActionError {
    pub status: u16,
    pub code: &'static str,
    pub message: &'static str,
}

impl ActionError {
    pub fn from_code(code: ErrorCode) -> Self {
        Self {
            status: code.status(),
            code: code.code(),
            message: code.message(),
        }
    }

    pub fn bad_request() -> Self {
        Self::from_code(ErrorCode::BadRequest)
    }

    pub fn unknown_action() -> Self {
        Self::from_code(ErrorCode::UnknownAction)
    }

    pub fn internal() -> Self {
        Self::from_code(ErrorCode::InternalError)
    }

    pub fn app_timeout() -> Self {
        Self::from_code(ErrorCode::AppTimeout)
    }
}

/// Successful action outcome: the sequence number assigned on the UI thread
/// and the action-specific result object.
#[derive(Clone, Debug, PartialEq)]
pub struct ActionOk {
    pub action_seq: u64,
    pub result: Value,
}

/// Insert `ok: true` and `protocol` at the front of `fields`.
pub fn ok_body(fields: Map<String, Value>) -> Value {
    let mut out = Map::new();
    out.insert("ok".to_string(), Value::Bool(true));
    out.insert("protocol".to_string(), Value::String(PROTOCOL.to_string()));
    for (k, v) in fields {
        out.insert(k, v);
    }
    Value::Object(out)
}

pub fn error_body(code: &str, message: &str) -> Value {
    let mut err = Map::new();
    err.insert("code".to_string(), Value::String(code.to_string()));
    err.insert("message".to_string(), Value::String(message.to_string()));
    let mut out = Map::new();
    out.insert("ok".to_string(), Value::Bool(false));
    out.insert("protocol".to_string(), Value::String(PROTOCOL.to_string()));
    out.insert("error".to_string(), Value::Object(err));
    Value::Object(out)
}

pub fn error_body_for(code: ErrorCode) -> Value {
    error_body(code.code(), code.message())
}

pub fn action_error_body(err: &ActionError) -> Value {
    error_body(err.code, err.message)
}

/// Lifecycle log lines are fixed text plus at most the port number. Nothing
/// from a request (token, body, query, SMS, phone numbers) may pass through.
pub fn log_listening(port: u16) {
    eprintln!("smsbridge: test_control_listening port={port}");
}

pub fn log_stopped() {
    eprintln!("smsbridge: test_control_stopped");
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn error_status_and_codes_are_stable() {
        let table = [
            (ErrorCode::Unauthorized, 401, "unauthorized"),
            (ErrorCode::BadRequest, 400, "bad_request"),
            (ErrorCode::UnknownAction, 400, "unknown_action"),
            (ErrorCode::NotFound, 404, "not_found"),
            (ErrorCode::MethodNotAllowed, 405, "method_not_allowed"),
            (ErrorCode::PayloadTooLarge, 413, "payload_too_large"),
            (ErrorCode::UnsupportedMediaType, 415, "unsupported_media_type"),
            (ErrorCode::InternalError, 500, "internal_error"),
            (ErrorCode::Busy, 503, "busy"),
            (ErrorCode::AppTimeout, 504, "app_timeout"),
        ];
        for (code, status, name) in table {
            assert_eq!(code.status(), status);
            assert_eq!(code.code(), name);
            let body = error_body_for(code);
            assert_eq!(body["ok"], json!(false));
            assert_eq!(body["protocol"], json!(PROTOCOL));
            assert_eq!(body["error"]["code"], json!(name));
            assert_eq!(body["error"]["message"], json!(code.message()));
        }
    }

    #[test]
    fn ok_body_puts_protocol_fields_first() {
        let mut fields = Map::new();
        fields.insert("pid".into(), json!(7));
        let body = ok_body(fields);
        let text = body.to_string();
        assert!(text.starts_with(r#"{"ok":true,"protocol":"smsbridge-test/1","pid":7}"#), "{text}");
    }
}
