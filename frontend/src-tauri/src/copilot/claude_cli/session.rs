//! One long-lived `claude` process per meeting: send a message, stream the reply, restart
//! the process when it has died. Independent of Tauri so it can be tested with fakes.

use super::args::{user_message_line, ModelChoice};
use super::stream::{parse_line, ClaudeFailure, TurnAccumulator, TurnProgress};
use crate::copilot::prompt::{build_message, Exchange, Request, SessionContext, TranscriptLine};
use std::path::PathBuf;
use std::process::Stdio;
use tokio::io::{AsyncBufRead, AsyncBufReadExt, AsyncWrite, AsyncWriteExt, BufReader};
use tokio::process::{Child, ChildStdin, ChildStdout, Command};

/// Exchanges kept for re-sending after a restart (the UI keeps its own list).
const KEPT_EXCHANGES: usize = 20;

/// Send one message and read the session's output until that turn ends.
pub async fn run_turn<W, R>(
    stdin: &mut W,
    stdout: &mut R,
    message: &str,
    mut on_delta: impl FnMut(&str),
) -> Result<String, ClaudeFailure>
where
    W: AsyncWrite + Unpin,
    R: AsyncBufRead + Unpin,
{
    let line = user_message_line(message);
    if stdin.write_all(line.as_bytes()).await.is_err() || stdin.flush().await.is_err() {
        return Err(ClaudeFailure::Crashed);
    }
    let mut turn = TurnAccumulator::default();
    let mut buffer = String::new();
    loop {
        buffer.clear();
        match stdout.read_line(&mut buffer).await {
            Ok(0) | Err(_) => return turn.finish_at_eof(),
            Ok(_) => {}
        }
        match turn.apply(parse_line(&buffer)) {
            TurnProgress::Pending => {}
            TurnProgress::Delta(text) => on_delta(&text),
            TurnProgress::Done(outcome) => return outcome,
        }
    }
}

/// How to start the CLI: the program, its arguments for a model, and an empty folder to
/// run it in.
pub struct Launcher {
    pub program: PathBuf,
    pub args_for: Box<dyn Fn(ModelChoice) -> Vec<String> + Send + Sync>,
    pub workdir: PathBuf,
}

struct Live {
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
    sent_first: bool,
}

pub struct SessionManager {
    launcher: Launcher,
    model: ModelChoice,
    live: Option<Live>,
    exchanges: Vec<Exchange>,
    context: SessionContext,
}

impl SessionManager {
    pub fn new(launcher: Launcher, model: ModelChoice) -> Self {
        Self {
            launcher,
            model,
            live: None,
            exchanges: Vec::new(),
            context: SessionContext::default(),
        }
    }

    pub fn model(&self) -> ModelChoice {
        self.model
    }

    /// A new model takes effect on the next request, in a new process.
    pub fn set_model(&mut self, model: ModelChoice) {
        if model != self.model {
            self.model = model;
            self.live = None;
        }
    }

    /// Use `context` from the next request. Only a changed context restarts the process, so it
    /// can be re-applied before every request.
    pub fn set_context(&mut self, context: SessionContext) {
        if context != self.context {
            self.context = context;
            self.live = None;
        }
    }

    /// Forget the meeting: the process, the earlier answers and the context.
    pub fn reset(&mut self) {
        self.live = None;
        self.exchanges.clear();
        self.context = SessionContext::default();
    }

    /// Start the process now so the first request doesn't wait for start-up.
    pub fn warm_up(&mut self) -> Result<(), ClaudeFailure> {
        self.ensure_live().map(|_| ())
    }

    /// The live process, started if there is none or the last one has exited.
    fn ensure_live(&mut self) -> Result<&mut Live, ClaudeFailure> {
        let exited = match self.live.as_mut() {
            Some(live) => !matches!(live.child.try_wait(), Ok(None)),
            None => true,
        };
        if exited {
            self.live = Some(spawn(&self.launcher, self.model)?);
        }
        Ok(self.live.as_mut().expect("just started"))
    }

    pub async fn request(
        &mut self,
        request: &Request,
        window: &[TranscriptLine],
        mut on_delta: impl FnMut(&str),
    ) -> Result<String, ClaudeFailure> {
        // One retry: a process that died between requests fails before any output.
        for attempt in 0..2 {
            let live = self.ensure_live()?;
            let first = !live.sent_first;
            let message = build_message(request, window, first, &self.context, &self.exchanges);
            let live = self.live.as_mut().expect("ensured above");
            live.sent_first = true;
            let mut produced = false;
            let outcome = run_turn(&mut live.stdin, &mut live.stdout, &message, |delta| {
                produced = true;
                on_delta(delta);
            })
            .await;
            match outcome {
                Ok(answer) => {
                    self.exchanges.push(Exchange {
                        question: request.question().to_string(),
                        answer: answer.clone(),
                    });
                    let excess = self.exchanges.len().saturating_sub(KEPT_EXCHANGES);
                    self.exchanges.drain(..excess);
                    return Ok(answer);
                }
                Err(ClaudeFailure::Crashed) => {
                    self.live = None;
                    if produced || attempt == 1 {
                        return Err(ClaudeFailure::Crashed);
                    }
                }
                Err(failure) => return Err(failure),
            }
        }
        Err(ClaudeFailure::Crashed)
    }
}

/// The health check: start a separate short-lived session and ask for a one-word reply.
pub async fn ping(launcher: &Launcher) -> Result<String, ClaudeFailure> {
    let mut live = spawn(launcher, ModelChoice::Haiku)?;
    let reply = run_turn(
        &mut live.stdin,
        &mut live.stdout,
        "Health check. Reply with the single word OK.",
        |_| {},
    )
    .await;
    let _ = live.child.start_kill();
    reply
}

fn spawn(launcher: &Launcher, model: ModelChoice) -> Result<Live, ClaudeFailure> {
    let mut command = Command::new(&launcher.program);
    command
        .args((launcher.args_for)(model))
        .current_dir(&launcher.workdir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true);
    #[cfg(windows)]
    command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW: no console flash, no focus steal
    let mut child = command.spawn().map_err(|_| ClaudeFailure::NotInstalled)?;
    let stdin = child.stdin.take().ok_or(ClaudeFailure::Crashed)?;
    let stdout = child.stdout.take().ok_or(ClaudeFailure::Crashed)?;
    Ok(Live {
        child,
        stdin,
        stdout: BufReader::new(stdout),
        sent_first: false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::copilot::prompt::Document;
    use tokio::io::{duplex, AsyncReadExt};

    const TURN: &str = concat!(
        r#"{"type":"system","subtype":"init","model":"claude-haiku-5-5"}"#,
        "\n",
        r#"{"type":"stream_event","event":{"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"Ship "}}}"#,
        "\n",
        r#"{"type":"stream_event","event":{"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"Friday."}}}"#,
        "\n",
        r#"{"type":"result","subtype":"success","is_error":false,"result":"Ship Friday."}"#,
        "\n",
    );

    #[tokio::test]
    async fn a_turn_sends_one_message_and_streams_the_reply() {
        let (mut ours, mut theirs) = duplex(64 * 1024);
        let fake = tokio::spawn(async move {
            // Read the request line, then answer.
            let mut received = Vec::new();
            let mut byte = [0u8; 1];
            while theirs.read_exact(&mut byte).await.is_ok() && byte[0] != b'\n' {
                received.push(byte[0]);
            }
            theirs.write_all(TURN.as_bytes()).await.unwrap();
            String::from_utf8(received).unwrap()
        });
        let (read_half, mut write_half) = tokio::io::split(&mut ours);
        let mut reader = BufReader::new(read_half);
        let mut deltas = Vec::new();
        let reply = run_turn(&mut write_half, &mut reader, "hello", |d| {
            deltas.push(d.to_string())
        })
        .await;
        assert_eq!(reply, Ok("Ship Friday.".to_string()));
        assert_eq!(deltas, vec!["Ship ", "Friday."]);
        let request: serde_json::Value = serde_json::from_str(&fake.await.unwrap()).unwrap();
        assert_eq!(request["message"]["content"], "hello");
    }

    #[tokio::test]
    async fn output_ending_mid_turn_is_a_crash() {
        let partial = TURN.lines().take(2).collect::<Vec<_>>().join("\n") + "\n";
        let mut reader = BufReader::new(partial.as_bytes());
        let mut sink = Vec::new();
        let reply = run_turn(&mut sink, &mut reader, "hello", |_| {}).await;
        assert_eq!(reply, Err(ClaudeFailure::Crashed));
        assert!(!sink.is_empty());
    }

    /// A stand-in for `claude`: reads one line of stdin, prints a recorded turn, exits.
    fn fake_launcher(dir: &std::path::Path) -> Launcher {
        let fixture = dir.join("turn.jsonl");
        std::fs::write(&fixture, TURN).unwrap();
        let fixture = fixture.to_string_lossy().into_owned();
        #[cfg(windows)]
        let (program, args) = (
            "cmd",
            vec![
                "/C".to_string(),
                "set".into(),
                "/p".into(),
                "x=".into(),
                "&".into(),
                "type".into(),
                fixture,
            ],
        );
        #[cfg(not(windows))]
        let (program, args) = (
            "sh",
            vec![
                "-c".to_string(),
                format!("head -n 1 > /dev/null; cat '{fixture}'"),
            ],
        );
        Launcher {
            program: program.into(),
            args_for: Box::new(move |_| args.clone()),
            workdir: dir.to_path_buf(),
        }
    }

    #[tokio::test]
    async fn a_dead_process_is_restarted_on_the_next_request() {
        let dir = tempfile::tempdir().unwrap();
        let mut manager = SessionManager::new(fake_launcher(dir.path()), ModelChoice::Haiku);
        for _ in 0..3 {
            // The fake exits after every answer, like a killed `claude`.
            let reply = manager.request(&Request::Suggest, &[], |_| {}).await;
            assert_eq!(reply, Ok("Ship Friday.".to_string()));
        }
    }

    #[tokio::test]
    async fn a_missing_executable_is_reported_as_not_installed() {
        let dir = tempfile::tempdir().unwrap();
        let launcher = Launcher {
            program: dir.path().join("no-such-claude-executable"),
            args_for: Box::new(|_| Vec::new()),
            workdir: dir.path().to_path_buf(),
        };
        let mut manager = SessionManager::new(launcher, ModelChoice::Haiku);
        assert_eq!(manager.warm_up(), Err(ClaudeFailure::NotInstalled));
        assert_eq!(
            manager.request(&Request::Suggest, &[], |_| {}).await,
            Err(ClaudeFailure::NotInstalled)
        );
    }

    #[tokio::test]
    async fn ping_runs_one_turn_in_a_fresh_process() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(
            ping(&fake_launcher(dir.path())).await,
            Ok("Ship Friday.".to_string())
        );
        let missing = Launcher {
            program: dir.path().join("no-such-claude-executable"),
            args_for: Box::new(|_| Vec::new()),
            workdir: dir.path().to_path_buf(),
        };
        assert_eq!(ping(&missing).await, Err(ClaudeFailure::NotInstalled));
    }

    #[tokio::test]
    async fn only_a_changed_context_restarts_the_session() {
        let dir = tempfile::tempdir().unwrap();
        let mut manager = SessionManager::new(fake_launcher(dir.path()), ModelChoice::Haiku);
        let context = SessionContext {
            profile: Some(Document {
                name: "Sales".to_string(),
                content: "Sell the plan.".to_string(),
            }),
            files: Vec::new(),
        };
        manager.set_context(context.clone());
        manager.warm_up().unwrap();
        // Same context again (re-applied before every request): the process keeps running.
        manager.set_context(context.clone());
        assert!(manager.live.is_some());
        // A different profile: the next request starts a new process that gets the new context.
        manager.set_context(SessionContext::default());
        assert!(manager.live.is_none());
    }

    #[test]
    fn changing_the_model_is_remembered_for_the_next_request() {
        let dir = tempfile::tempdir().unwrap();
        let mut manager = SessionManager::new(fake_launcher(dir.path()), ModelChoice::Haiku);
        manager.set_model(ModelChoice::Opus);
        assert_eq!(manager.model(), ModelChoice::Opus);
    }
}
