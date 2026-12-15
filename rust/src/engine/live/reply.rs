//! What a run answers the monitor with: JSON, bytes, or an error.

use serde_json::Value;

/// What a body is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// A JSON value.
    Json,
    /// Bytes of records.
    Bytes,
}

/// A replica's answer to one request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reply {
    /// 200, or why not, as HTTP numbers it.
    pub status: u16,
    /// What `body` is.
    pub kind: Kind,
    /// The answer.
    pub body: Vec<u8>,
}

impl Reply {
    /// A JSON answer.
    #[must_use]
    pub fn json(status: u16, value: &Value) -> Reply {
        Reply {
            status,
            kind: Kind::Json,
            body: value.to_string().into_bytes(),
        }
    }

    /// A refusal with its reason, in the shape the monitor gives errors in.
    #[must_use]
    pub fn error(status: u16, message: &str) -> Reply {
        Reply::json(status, &serde_json::json!({ "error": message }))
    }

    /// Bytes of records.
    #[must_use]
    pub fn bytes(body: Vec<u8>) -> Reply {
        Reply {
            status: 200,
            kind: Kind::Bytes,
            body,
        }
    }
}
