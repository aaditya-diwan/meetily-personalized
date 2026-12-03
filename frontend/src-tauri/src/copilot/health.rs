//! What the overlay shows about the `claude` CLI, and what a failed request means for it.

use crate::copilot::claude_cli::stream::ClaudeFailure;
use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum ClaudeHealth {
    /// Not checked yet.
    Unknown,
    Checking,
    /// `claude --version` works; login not checked yet.
    Installed,
    /// Logged in and answering.
    Ready,
    NotInstalled,
    NotLoggedIn,
    /// Usage limit reached; `resets_at` is a Unix time in seconds.
    UsageLimit {
        resets_at: Option<i64>,
    },
    /// The last request failed for another reason (short code, no content).
    Error {
        code: String,
    },
}

/// The failure as sent to the overlay (no reply or prompt text).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum FailurePayload {
    UsageLimit { resets_at: Option<i64> },
    NotInstalled,
    NotLoggedIn,
    Crashed,
    Other { code: String },
}

pub fn failure_payload(failure: &ClaudeFailure) -> FailurePayload {
    match failure {
        ClaudeFailure::UsageLimit { resets_at } => FailurePayload::UsageLimit {
            resets_at: *resets_at,
        },
        ClaudeFailure::NotInstalled => FailurePayload::NotInstalled,
        ClaudeFailure::NotLoggedIn => FailurePayload::NotLoggedIn,
        ClaudeFailure::Crashed => FailurePayload::Crashed,
        ClaudeFailure::Other(code) => FailurePayload::Other { code: code.clone() },
    }
}

/// Health after a ping or a real request.
pub fn health_after(outcome: &Result<String, ClaudeFailure>) -> ClaudeHealth {
    match outcome {
        Ok(_) => ClaudeHealth::Ready,
        Err(ClaudeFailure::NotInstalled) => ClaudeHealth::NotInstalled,
        Err(ClaudeFailure::NotLoggedIn) => ClaudeHealth::NotLoggedIn,
        Err(ClaudeFailure::UsageLimit { resets_at }) => ClaudeHealth::UsageLimit {
            resets_at: *resets_at,
        },
        Err(ClaudeFailure::Crashed) => ClaudeHealth::Error {
            code: "crashed".into(),
        },
        Err(ClaudeFailure::Other(code)) => ClaudeHealth::Error { code: code.clone() },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn outcomes_map_to_health() {
        assert_eq!(health_after(&Ok("OK".into())), ClaudeHealth::Ready);
        assert_eq!(
            health_after(&Err(ClaudeFailure::NotInstalled)),
            ClaudeHealth::NotInstalled
        );
        assert_eq!(
            health_after(&Err(ClaudeFailure::NotLoggedIn)),
            ClaudeHealth::NotLoggedIn
        );
        assert_eq!(
            health_after(&Err(ClaudeFailure::UsageLimit { resets_at: Some(5) })),
            ClaudeHealth::UsageLimit { resets_at: Some(5) }
        );
        assert_eq!(
            health_after(&Err(ClaudeFailure::Crashed)),
            ClaudeHealth::Error {
                code: "crashed".into()
            }
        );
        assert_eq!(
            health_after(&Err(ClaudeFailure::Other("overloaded".into()))),
            ClaudeHealth::Error {
                code: "overloaded".into()
            }
        );
    }

    #[test]
    fn payloads_serialize_for_the_overlay() {
        let json = |f: ClaudeFailure| serde_json::to_value(failure_payload(&f)).unwrap();
        assert_eq!(
            json(ClaudeFailure::UsageLimit {
                resets_at: Some(1796340000)
            }),
            serde_json::json!({ "kind": "usage_limit", "resets_at": 1796340000 })
        );
        assert_eq!(
            json(ClaudeFailure::NotLoggedIn),
            serde_json::json!({ "kind": "not_logged_in" })
        );
        assert_eq!(
            json(ClaudeFailure::Other("overloaded".into())),
            serde_json::json!({ "kind": "other", "code": "overloaded" })
        );
        assert_eq!(
            serde_json::to_value(ClaudeHealth::UsageLimit { resets_at: None }).unwrap(),
            serde_json::json!({ "state": "usage_limit", "resets_at": null })
        );
    }
}
