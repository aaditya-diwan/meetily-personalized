//! The `claude` command line for an isolated copilot session.

use serde::{Deserialize, Serialize};

/// The models the overlay offers. Sent as the CLI's aliases.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ModelChoice {
    #[default]
    Haiku,
    Sonnet,
    Opus,
}

impl ModelChoice {
    pub fn cli_alias(self) -> &'static str {
        match self {
            ModelChoice::Haiku => "haiku",
            ModelChoice::Sonnet => "sonnet",
            ModelChoice::Opus => "opus",
        }
    }
}

/// Arguments for one long-lived, isolated session (see the plan's decisions log):
/// no tools, no MCP servers, no settings, hooks, plugins' commands or CLAUDE.md from the
/// user's profile, a custom system prompt and no session saved to disk. The process must be
/// started in an empty working folder.
pub fn session_args(model: ModelChoice, system_prompt: &str) -> Vec<String> {
    [
        "-p",
        "--input-format",
        "stream-json",
        "--output-format",
        "stream-json",
        "--verbose",
        "--include-partial-messages",
        "--model",
        model.cli_alias(),
        "--tools",
        "",
        "--strict-mcp-config",
        "--mcp-config",
        r#"{"mcpServers":{}}"#,
        "--setting-sources",
        "",
        "--disable-slash-commands",
        "--system-prompt",
        system_prompt,
        "--no-session-persistence",
    ]
    .into_iter()
    .map(str::to_string)
    .collect()
}

/// One user message on the session's stdin (stream-JSON input), newline-terminated.
pub fn user_message_line(text: &str) -> String {
    let message = serde_json::json!({
        "type": "user",
        "message": { "role": "user", "content": text },
    });
    format!(
        "{message}
"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn value_after<'a>(args: &'a [String], flag: &str) -> Option<&'a str> {
        let at = args.iter().position(|a| a == flag)?;
        args.get(at + 1).map(String::as_str)
    }

    #[test]
    fn session_args_isolate_the_session() {
        let args = session_args(ModelChoice::Sonnet, "SYSTEM");
        for flag in [
            "-p",
            "--verbose",
            "--include-partial-messages",
            "--strict-mcp-config",
            "--disable-slash-commands",
            "--no-session-persistence",
        ] {
            assert!(args.iter().any(|a| a == flag), "missing {flag}");
        }
        assert_eq!(value_after(&args, "--input-format"), Some("stream-json"));
        assert_eq!(value_after(&args, "--output-format"), Some("stream-json"));
        assert_eq!(value_after(&args, "--model"), Some("sonnet"));
        assert_eq!(value_after(&args, "--tools"), Some(""));
        assert_eq!(value_after(&args, "--setting-sources"), Some(""));
        assert_eq!(value_after(&args, "--system-prompt"), Some("SYSTEM"));
        let mcp: serde_json::Value =
            serde_json::from_str(value_after(&args, "--mcp-config").unwrap()).unwrap();
        assert_eq!(mcp, serde_json::json!({ "mcpServers": {} }));
        // `--bare` would need an API key; the copilot uses the user's login.
        assert!(!args.iter().any(|a| a == "--bare"));
    }

    #[test]
    fn models_map_to_cli_aliases_and_settings_values() {
        assert_eq!(ModelChoice::Haiku.cli_alias(), "haiku");
        assert_eq!(ModelChoice::Sonnet.cli_alias(), "sonnet");
        assert_eq!(ModelChoice::Opus.cli_alias(), "opus");
        assert_eq!(ModelChoice::default(), ModelChoice::Haiku);
        assert_eq!(
            serde_json::to_string(&ModelChoice::Opus).unwrap(),
            "\"opus\""
        );
    }

    #[test]
    fn user_messages_are_one_json_line() {
        let line = user_message_line("Line one\nsays \"hi\"");
        assert!(line.ends_with('\n'));
        assert_eq!(line.matches('\n').count(), 1);
        let value: serde_json::Value = serde_json::from_str(line.trim_end()).unwrap();
        assert_eq!(value["type"], "user");
        assert_eq!(value["message"]["role"], "user");
        assert_eq!(value["message"]["content"], "Line one\nsays \"hi\"");
    }
}
