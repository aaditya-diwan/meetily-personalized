//! Parsing `claude -p --output-format stream-json` output and classifying failures.
//!
//! Pure: no process handling here. Reply text is returned to the caller but never logged.

use serde_json::Value;

/// One line of stream-JSON output, reduced to what the copilot needs.
#[derive(Debug, Clone, PartialEq)]
pub enum StreamEvent {
    /// The session (re)started a turn; carries the resolved model id.
    Init { model: Option<String> },
    /// A piece of reply text (`--include-partial-messages`).
    TextDelta(String),
    /// A complete assistant message's text (always sent, after its deltas).
    AssistantText(String),
    /// Subscription rate-limit status. `rejected` means the request was refused.
    RateLimit {
        rejected: bool,
        resets_at: Option<i64>,
    },
    /// The end of a turn.
    TurnDone(TurnResult),
    /// Anything else (status lines, block start/stop, unparsable lines).
    Ignored,
}

#[derive(Debug, Clone, PartialEq)]
pub enum TurnResult {
    Success { text: String },
    Failed(ClaudeFailure),
}

/// Why a request failed. Carries no reply or prompt text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClaudeFailure {
    /// The subscription's usage or rate limit was hit. `resets_at` is a Unix time in seconds.
    UsageLimit { resets_at: Option<i64> },
    /// The `claude` executable could not be started (not installed or not on PATH).
    NotInstalled,
    /// The CLI is not logged in.
    NotLoggedIn,
    /// The process ended without finishing the turn.
    Crashed,
    /// Any other error, with the CLI's short error code when it gave one.
    Other(String),
}

pub fn parse_line(line: &str) -> StreamEvent {
    let Ok(value) = serde_json::from_str::<Value>(line.trim()) else {
        return StreamEvent::Ignored;
    };
    let text = |v: &Value| v.as_str().map(str::to_string);
    match value["type"].as_str() {
        Some("system") if value["subtype"] == "init" => StreamEvent::Init {
            model: text(&value["model"]),
        },
        Some("stream_event") => {
            let event = &value["event"];
            match (event["type"].as_str(), event["delta"]["type"].as_str()) {
                (Some("content_block_delta"), Some("text_delta")) => text(&event["delta"]["text"])
                    .map(StreamEvent::TextDelta)
                    .unwrap_or(StreamEvent::Ignored),
                _ => StreamEvent::Ignored,
            }
        }
        Some("assistant") => {
            let parts: Vec<&str> = value["message"]["content"]
                .as_array()
                .map(|blocks| {
                    blocks
                        .iter()
                        .filter(|b| b["type"] == "text")
                        .filter_map(|b| b["text"].as_str())
                        .collect()
                })
                .unwrap_or_default();
            if parts.is_empty() {
                StreamEvent::Ignored
            } else {
                StreamEvent::AssistantText(parts.concat())
            }
        }
        Some("rate_limit_event") => {
            let info = &value["rate_limit_info"];
            StreamEvent::RateLimit {
                rejected: info["status"] == "rejected",
                resets_at: info["resetsAt"].as_i64(),
            }
        }
        Some("result") => StreamEvent::TurnDone(classify_result(&value)),
        _ => StreamEvent::Ignored,
    }
}

fn classify_result(value: &Value) -> TurnResult {
    let result = value["result"].as_str().unwrap_or_default();
    if value["is_error"] != true {
        return TurnResult::Success {
            text: result.to_string(),
        };
    }
    let code = value["api_error"]
        .as_str()
        .or_else(|| value["subtype"].as_str())
        .unwrap_or("error");
    let lower = result.to_lowercase();
    let failure = if code == "no_credential" || lower.contains("not logged in") {
        ClaudeFailure::NotLoggedIn
    } else if code.contains("rate_limit")
        || lower.contains("usage limit")
        || lower.contains("hit your limit")
        || lower.contains("rate limit")
    {
        ClaudeFailure::UsageLimit { resets_at: None }
    } else {
        ClaudeFailure::Other(code.to_string())
    };
    TurnResult::Failed(failure)
}

/// What one more event means for the turn in progress.
#[derive(Debug, Clone, PartialEq)]
pub enum TurnProgress {
    Pending,
    Delta(String),
    Done(Result<String, ClaudeFailure>),
}

/// Collects one turn's events into its reply or failure.
#[derive(Debug, Default)]
pub struct TurnAccumulator {
    text: String,
    saw_delta: bool,
    limit: Option<Option<i64>>,
}

impl TurnAccumulator {
    pub fn apply(&mut self, event: StreamEvent) -> TurnProgress {
        match event {
            StreamEvent::TextDelta(text) => {
                self.saw_delta = true;
                self.text.push_str(&text);
                TurnProgress::Delta(text)
            }
            // The full message repeats the deltas; use it only when there were none.
            StreamEvent::AssistantText(text) if !self.saw_delta => {
                self.saw_delta = true;
                self.text.push_str(&text);
                TurnProgress::Delta(text)
            }
            StreamEvent::RateLimit {
                rejected: true,
                resets_at,
            } => {
                self.limit = Some(resets_at);
                TurnProgress::Pending
            }
            StreamEvent::TurnDone(TurnResult::Success { text }) => {
                let reply = if self.text.is_empty() {
                    text
                } else {
                    std::mem::take(&mut self.text)
                };
                TurnProgress::Done(Ok(reply))
            }
            StreamEvent::TurnDone(TurnResult::Failed(failure)) => {
                let failure = match (failure, self.limit) {
                    (ClaudeFailure::UsageLimit { resets_at: None }, Some(resets_at)) => {
                        ClaudeFailure::UsageLimit { resets_at }
                    }
                    (ClaudeFailure::Other(_), Some(resets_at)) => {
                        ClaudeFailure::UsageLimit { resets_at }
                    }
                    (failure, _) => failure,
                };
                TurnProgress::Done(Err(failure))
            }
            _ => TurnProgress::Pending,
        }
    }

    /// The process's output ended before the turn finished.
    pub fn finish_at_eof(&self) -> Result<String, ClaudeFailure> {
        Err(ClaudeFailure::Crashed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const INIT: &str = r#"{"type":"system","subtype":"init","cwd":"C:\\tmp\\x","tools":[],"mcp_servers":[],"model":"claude-haiku-5-5","session_id":"s"}"#;
    const STATUS: &str = r#"{"type":"system","subtype":"status","status":"requesting"}"#;
    const START: &str = r#"{"type":"stream_event","event":{"type":"message_start","message":{"model":"claude-haiku-5-5","content":[]}}}"#;
    const BLOCK_START: &str = r#"{"type":"stream_event","event":{"type":"content_block_start","index":0,"content_block":{"type":"text","text":""}}}"#;
    const DELTA_1: &str = r#"{"type":"stream_event","event":{"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"Say that "}}}"#;
    const DELTA_2: &str = r#"{"type":"stream_event","event":{"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"we ship Friday."}}}"#;
    const ASSISTANT: &str = r#"{"type":"assistant","message":{"role":"assistant","content":[{"type":"text","text":"Say that we ship Friday."}]}}"#;
    const ALLOWED: &str = r#"{"type":"rate_limit_event","rate_limit_info":{"status":"allowed","resetsAt":1796336400,"rateLimitType":"five_hour"}}"#;
    const REJECTED: &str = r#"{"type":"rate_limit_event","rate_limit_info":{"status":"rejected","resetsAt":1796340000,"rateLimitType":"five_hour"}}"#;
    const SUCCESS: &str = r#"{"type":"result","subtype":"success","is_error":false,"result":"Say that we ship Friday.","terminal_reason":"completed"}"#;
    const NOT_LOGGED_IN: &str = r#"{"type":"result","subtype":"success","is_error":true,"api_error":"no_credential","terminal_reason":"api_error","result":"Not logged in · Please run /login"}"#;
    const LIMIT_RESULT: &str = r#"{"type":"result","subtype":"success","is_error":true,"api_error":"rate_limit","terminal_reason":"api_error","result":"You've hit your limit · resets 5pm"}"#;
    const OTHER_ERROR: &str = r#"{"type":"result","subtype":"error_during_execution","is_error":true,"api_error":"overloaded","result":"API Error: 529"}"#;

    fn run(lines: &[&str]) -> (Vec<String>, Option<Result<String, ClaudeFailure>>) {
        let mut turn = TurnAccumulator::default();
        let mut deltas = Vec::new();
        for line in lines {
            match turn.apply(parse_line(line)) {
                TurnProgress::Pending => {}
                TurnProgress::Delta(text) => deltas.push(text),
                TurnProgress::Done(outcome) => return (deltas, Some(outcome)),
            }
        }
        (deltas, None)
    }

    #[test]
    fn lines_parse_into_events() {
        assert_eq!(
            parse_line(INIT),
            StreamEvent::Init {
                model: Some("claude-haiku-5-5".into())
            }
        );
        assert_eq!(
            parse_line(DELTA_1),
            StreamEvent::TextDelta("Say that ".into())
        );
        assert_eq!(
            parse_line(ASSISTANT),
            StreamEvent::AssistantText("Say that we ship Friday.".into())
        );
        assert_eq!(
            parse_line(ALLOWED),
            StreamEvent::RateLimit {
                rejected: false,
                resets_at: Some(1796336400)
            }
        );
        assert_eq!(
            parse_line(REJECTED),
            StreamEvent::RateLimit {
                rejected: true,
                resets_at: Some(1796340000)
            }
        );
        assert_eq!(
            parse_line(SUCCESS),
            StreamEvent::TurnDone(TurnResult::Success {
                text: "Say that we ship Friday.".into()
            })
        );
        for ignored in [
            STATUS,
            START,
            BLOCK_START,
            "",
            "not json",
            "{\"type\":\"user\"}",
        ] {
            assert_eq!(parse_line(ignored), StreamEvent::Ignored, "{ignored}");
        }
    }

    #[test]
    fn a_streamed_turn_yields_its_deltas_then_the_reply_once() {
        let (deltas, outcome) = run(&[
            INIT,
            STATUS,
            START,
            BLOCK_START,
            DELTA_1,
            DELTA_2,
            ASSISTANT,
            ALLOWED,
            SUCCESS,
        ]);
        assert_eq!(deltas, vec!["Say that ", "we ship Friday."]);
        assert_eq!(outcome, Some(Ok("Say that we ship Friday.".into())));
    }

    #[test]
    fn without_partial_messages_the_full_text_is_the_delta() {
        let (deltas, outcome) = run(&[INIT, ASSISTANT, SUCCESS]);
        assert_eq!(deltas, vec!["Say that we ship Friday."]);
        assert_eq!(outcome, Some(Ok("Say that we ship Friday.".into())));
    }

    #[test]
    fn failures_are_classified() {
        assert_eq!(
            run(&[INIT, NOT_LOGGED_IN]).1,
            Some(Err(ClaudeFailure::NotLoggedIn))
        );
        assert_eq!(
            run(&[INIT, LIMIT_RESULT]).1,
            Some(Err(ClaudeFailure::UsageLimit { resets_at: None }))
        );
        // A rejected rate-limit event before the error gives the reset time.
        assert_eq!(
            run(&[INIT, REJECTED, OTHER_ERROR]).1,
            Some(Err(ClaudeFailure::UsageLimit {
                resets_at: Some(1796340000)
            }))
        );
        assert_eq!(
            run(&[INIT, OTHER_ERROR]).1,
            Some(Err(ClaudeFailure::Other("overloaded".into())))
        );
    }

    #[test]
    fn output_ending_mid_turn_is_a_crash() {
        let mut turn = TurnAccumulator::default();
        turn.apply(parse_line(INIT));
        turn.apply(parse_line(DELTA_1));
        assert_eq!(turn.finish_at_eof(), Err(ClaudeFailure::Crashed));
    }
}
