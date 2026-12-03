//! Building the copilot's messages (pure). Content is never logged.

use crate::audio::speaker::Speaker;

/// How much recent transcript each request carries.
pub const TRANSCRIPT_WINDOW_SECONDS: f64 = 180.0;
/// Earlier answers re-sent when a session restarts or the model changes.
pub const RESENT_EXCHANGES: usize = 3;

/// The session's system prompt: the role and the output contract.
pub const SYSTEM_PROMPT: &str = "You are a live meeting copilot for one person, labelled \"Me\" in the transcript. \"Others\" are the other participants. \
Answer every request in exactly this shape: first one sentence the user can say out loud as is, then 2 to 4 short bullet points (\"- \") that support it. \
When the request is about code (writing, fixing or explaining it), use this shape instead: one sentence stating the approach, \
then one fenced code block opened with ```<language> that holds only the code needed (about 25 lines at most), \
then up to 3 short bullet points (\"- \") on complexity, edge cases or trade-offs. \
Use Markdown only for bullets, `inline code` and that code block: no preamble, no headings, no tables, no closing remarks. Base the answer on the profile and files provided first and on general knowledge after that. \
If the transcript is empty or unclear, answer from the files and the request alone. Never ask the user a question back.";

/// What the user typed for the Suggest hotkey.
pub const SUGGEST_REQUEST: &str = "What is my best next point to say right now?";

#[derive(Debug, Clone, PartialEq)]
pub struct TranscriptLine {
    /// Seconds from the start of the recording.
    pub start_s: f64,
    pub speaker: Option<Speaker>,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Request {
    Suggest,
    Ask(String),
}

impl Request {
    /// The text shown above the answer and kept with it.
    pub fn question(&self) -> &str {
        match self {
            Request::Suggest => SUGGEST_REQUEST,
            Request::Ask(question) => question,
        }
    }
}

/// A named Markdown document sent once per session (profile or meeting file; Phase 5).
#[derive(Debug, Clone, PartialEq)]
pub struct Document {
    pub name: String,
    pub content: String,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct SessionContext {
    pub profile: Option<Document>,
    pub files: Vec<Document>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Exchange {
    pub question: String,
    pub answer: String,
}

/// Lines from the last `window_s` seconds, measured back from the newest line.
pub fn transcript_window(lines: &[TranscriptLine], window_s: f64) -> &[TranscriptLine] {
    let Some(newest) = lines.iter().map(|l| l.start_s).reduce(f64::max) else {
        return lines;
    };
    let from = lines
        .iter()
        .position(|l| l.start_s >= newest - window_s)
        .unwrap_or(lines.len());
    &lines[from..]
}

/// `Me: …` / `Others: …` lines; unlabelled lines are `Unknown: …`.
pub fn format_transcript(lines: &[TranscriptLine]) -> String {
    lines
        .iter()
        .filter(|l| !l.text.trim().is_empty())
        .map(|l| {
            let who = match l.speaker {
                Some(Speaker::Me) => "Me",
                Some(Speaker::Others) => "Others",
                None => "Unknown",
            };
            format!("{who}: {}", l.text.trim())
        })
        .collect::<Vec<_>>()
        .join(
            "
",
        )
}

/// The user message for one request. The first message of a session also carries the
/// context documents and the last few earlier exchanges.
pub fn build_message(
    request: &Request,
    window: &[TranscriptLine],
    first_in_session: bool,
    context: &SessionContext,
    earlier: &[Exchange],
) -> String {
    let mut parts: Vec<String> = Vec::new();
    if first_in_session {
        if let Some(profile) = &context.profile {
            parts.push(format!(
                "<profile name=\"{}\">
{}
</profile>",
                profile.name,
                profile.content.trim()
            ));
        }
        for file in &context.files {
            parts.push(format!(
                "<file name=\"{}\">
{}
</file>",
                file.name,
                file.content.trim()
            ));
        }
        let recent = &earlier[earlier.len().saturating_sub(RESENT_EXCHANGES)..];
        if !recent.is_empty() {
            let pairs: Vec<String> = recent
                .iter()
                .map(|e| {
                    format!(
                        "Question: {}
Answer: {}",
                        e.question,
                        e.answer.trim()
                    )
                })
                .collect();
            parts.push(format!(
                "<earlier_answers>
{}
</earlier_answers>",
                pairs.join(
                    "

"
                )
            ));
        }
    }
    let transcript = format_transcript(window);
    let transcript = if transcript.is_empty() {
        "(nothing said yet)".to_string()
    } else {
        transcript
    };
    parts.push(format!(
        "<transcript>
{transcript}
</transcript>"
    ));
    parts.push(match request {
        Request::Suggest => SUGGEST_REQUEST.to_string(),
        Request::Ask(question) => format!("Question: {}", question.trim()),
    });
    parts.join(
        "

",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(start_s: f64, speaker: Option<Speaker>, text: &str) -> TranscriptLine {
        TranscriptLine {
            start_s,
            speaker,
            text: text.to_string(),
        }
    }

    fn exchange(n: usize) -> Exchange {
        Exchange {
            question: format!("q{n}"),
            answer: format!("a{n}"),
        }
    }

    #[test]
    fn the_window_is_the_last_three_minutes_before_the_newest_line() {
        let lines = vec![
            line(10.0, Some(Speaker::Me), "old"),
            line(100.0, Some(Speaker::Others), "edge"),
            line(200.0, Some(Speaker::Me), "recent"),
            line(280.0, None, "newest"),
        ];
        let window = transcript_window(&lines, TRANSCRIPT_WINDOW_SECONDS);
        let texts: Vec<&str> = window.iter().map(|l| l.text.as_str()).collect();
        assert_eq!(texts, vec!["edge", "recent", "newest"]);
        assert!(transcript_window(&[], TRANSCRIPT_WINDOW_SECONDS).is_empty());
    }

    #[test]
    fn transcript_lines_carry_their_labels() {
        let lines = vec![
            line(1.0, Some(Speaker::Me), " Hello. "),
            line(2.0, Some(Speaker::Others), "Hi there."),
            line(3.0, None, "Who said this?"),
            line(4.0, Some(Speaker::Me), "   "),
        ];
        assert_eq!(
            format_transcript(&lines),
            "Me: Hello.\nOthers: Hi there.\nUnknown: Who said this?"
        );
    }

    #[test]
    fn the_first_message_carries_context_and_earlier_exchanges() {
        let context = SessionContext {
            profile: Some(Document {
                name: "Sales".into(),
                content: "I sell widgets.".into(),
            }),
            files: vec![Document {
                name: "pricing.md".into(),
                content: "Widgets cost 5.".into(),
            }],
        };
        let earlier: Vec<Exchange> = (1..=5).map(exchange).collect();
        let window = vec![line(1.0, Some(Speaker::Others), "What do they cost?")];
        let message = build_message(&Request::Suggest, &window, true, &context, &earlier);

        assert!(message.contains("<profile name=\"Sales\">\nI sell widgets.\n</profile>"));
        assert!(message.contains("<file name=\"pricing.md\">\nWidgets cost 5.\n</file>"));
        // Only the last three exchanges, oldest first.
        assert!(!message.contains("q2"));
        let (q3, q5) = (message.find("q3").unwrap(), message.find("q5").unwrap());
        assert!(q3 < q5);
        assert!(message.contains("Answer: a4"));
        assert!(message.contains("<transcript>\nOthers: What do they cost?\n</transcript>"));
        assert!(message.trim_end().ends_with(SUGGEST_REQUEST));
        // Context comes before the transcript, the request last.
        assert!(message.find("<profile").unwrap() < message.find("<transcript>").unwrap());
    }

    #[test]
    fn later_messages_send_only_the_window_and_the_request() {
        let context = SessionContext {
            profile: Some(Document {
                name: "Sales".into(),
                content: "I sell widgets.".into(),
            }),
            files: vec![],
        };
        let window = vec![line(1.0, Some(Speaker::Me), "Next topic.")];
        let ask = Request::Ask("How do I close?".into());
        let message = build_message(&ask, &window, false, &context, &[exchange(1)]);
        assert!(!message.contains("<profile"));
        assert!(!message.contains("q1"));
        assert!(message.contains("<transcript>\nMe: Next topic.\n</transcript>"));
        assert!(message.trim_end().ends_with("Question: How do I close?"));
        assert_eq!(ask.question(), "How do I close?");
    }

    #[test]
    fn an_empty_transcript_says_so() {
        let message = build_message(
            &Request::Suggest,
            &[],
            true,
            &SessionContext::default(),
            &[],
        );
        assert!(message.contains("<transcript>\n(nothing said yet)\n</transcript>"));
        assert!(!message.contains("<profile"));
        assert!(!message.contains("<earlier_answers>"));
    }

    #[test]
    fn the_system_prompt_sets_both_answer_shapes() {
        // Every other request: a ready-to-say sentence, then 2-4 bullets.
        assert!(SYSTEM_PROMPT.contains("one sentence the user can say out loud"));
        assert!(SYSTEM_PROMPT.contains("2 to 4 short bullet points"));
        // Code requests: the approach, one fenced block tagged with its language, then up to 3 bullets.
        assert!(SYSTEM_PROMPT.contains("about code"));
        assert!(SYSTEM_PROMPT.contains("one fenced code block"));
        assert!(SYSTEM_PROMPT.contains("```<language>"));
        assert!(SYSTEM_PROMPT.contains("up to 3 short bullet points"));
        // The overlay renders CommonMark without GitHub extensions: no tables.
        assert!(SYSTEM_PROMPT.contains("no tables"));
    }
}
