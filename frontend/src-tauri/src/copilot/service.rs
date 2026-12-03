//! Tauri glue for the copilot: shared state, commands, events and the live transcript
//! buffer. Decisions live in the pure modules (`prompt`, `health`, `claude_cli::*`).
//!
//! Privacy: prompts, transcript text and replies go only to the `claude` process and the
//! overlay. They are never logged or written to disk here.

use super::claude_cli::args::{session_args, ModelChoice};
use super::claude_cli::session::{ping, Launcher, SessionManager};
use super::claude_cli::stream::ClaudeFailure;
use super::health::{failure_payload, health_after, ClaudeHealth, FailurePayload};
use super::prompt::{
    transcript_window, Request, TranscriptLine, SYSTEM_PROMPT, TRANSCRIPT_WINDOW_SECONDS,
};
use crate::audio::speaker::Speaker;
use crate::audio::transcription::TranscriptUpdate;
use serde::Serialize;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Mutex;
use tauri::{AppHandle, Emitter, Listener, Manager, Runtime};
use tauri_plugin_store::StoreExt;

/// Emitted to every window for each step of a request. Payload: [`ReplyEvent`].
pub const EVENT_REPLY: &str = "copilot-reply";
/// Emitted to every window when the model, health or busy state changes. Payload: [`CopilotStatus`].
pub const EVENT_STATUS: &str = "copilot-status";
/// Emitted to the overlay when the Ask box should open (focus already moved to the overlay).
pub const EVENT_OPEN_ASK: &str = "copilot-open-ask";

const STORE_FILE: &str = "copilot.json";
const WORKDIR_PREFIX: &str = "meetily-copilot-";
const STORE_KEY_MODEL: &str = "model";
/// Transcript kept in memory for prompts (longer than the prompt window).
const TRANSCRIPT_KEEP_SECONDS: f64 = 600.0;

#[derive(Debug, Clone, Serialize)]
pub struct ReplyEvent {
    pub id: u64,
    pub question: String,
    #[serde(flatten)]
    pub phase: ReplyPhase,
}

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "phase", rename_all = "snake_case")]
pub enum ReplyPhase {
    Started,
    Delta {
        text: String,
    },
    Done {
        text: String,
    },
    Failed {
        failure: FailurePayload,
    },
    /// Another request is still being answered; this one was not sent.
    Busy,
}

#[derive(Debug, Clone, Serialize)]
pub struct CopilotStatus {
    pub model: ModelChoice,
    pub health: ClaudeHealth,
    pub busy: bool,
    /// The current recording is a scratch session (nothing is saved).
    pub scratch: bool,
}

#[derive(Default)]
pub struct CopilotState {
    manager: tokio::sync::Mutex<Option<SessionManager>>,
    model: Mutex<ModelChoice>,
    health: Mutex<Option<ClaudeHealth>>,
    busy: AtomicBool,
    next_id: AtomicU64,
    transcript: Mutex<Vec<TranscriptLine>>,
    workdir: Mutex<Option<PathBuf>>,
    ask_previous_window: Mutex<Option<isize>>,
    scratch: AtomicBool,
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn status<R: Runtime>(app: &AppHandle<R>) -> CopilotStatus {
    let state = app.state::<CopilotState>();
    let health = lock(&state.health).clone().unwrap_or(ClaudeHealth::Unknown);
    let model = *lock(&state.model);
    CopilotStatus {
        model,
        health,
        busy: state.busy.load(Ordering::SeqCst),
        scratch: state.scratch.load(Ordering::SeqCst),
    }
}

fn announce_status<R: Runtime>(app: &AppHandle<R>) {
    let _ = app.emit(EVENT_STATUS, status(app));
}

fn set_health<R: Runtime>(app: &AppHandle<R>, health: ClaudeHealth) {
    *lock(&app.state::<CopilotState>().health) = Some(health);
    announce_status(app);
}

/// An empty folder the CLI runs in, so no project files or CLAUDE.md are near it.
fn workdir<R: Runtime>(app: &AppHandle<R>) -> PathBuf {
    let state = app.state::<CopilotState>();
    let mut guard = lock(&state.workdir);
    if let Some(dir) = guard.as_ref().filter(|dir| dir.is_dir()) {
        return dir.clone();
    }
    let base = app
        .path()
        .temp_dir()
        .unwrap_or_else(|_| std::env::temp_dir());
    // Folders left by a run that was killed. `remove_dir` only removes empty folders.
    if let Ok(entries) = std::fs::read_dir(&base) {
        for entry in entries.flatten() {
            if entry
                .file_name()
                .to_string_lossy()
                .starts_with(WORKDIR_PREFIX)
            {
                let _ = std::fs::remove_dir(entry.path());
            }
        }
    }
    let dir = base.join(format!("{WORKDIR_PREFIX}{}", uuid::Uuid::new_v4()));
    if std::fs::create_dir_all(&dir).is_err() {
        log::warn!("Copilot working folder could not be created");
    }
    *guard = Some(dir.clone());
    dir
}

/// The `claude` executable. Debug builds accept `MEETILY_COPILOT_CLAUDE` (a fake CLI for
/// manual checks such as the usage-limit notice); release builds always use `claude`.
fn claude_program() -> PathBuf {
    #[cfg(debug_assertions)]
    if let Some(fake) = std::env::var_os("MEETILY_COPILOT_CLAUDE") {
        return PathBuf::from(fake);
    }
    PathBuf::from("claude")
}

fn launcher<R: Runtime>(app: &AppHandle<R>) -> Launcher {
    Launcher {
        program: claude_program(),
        args_for: Box::new(|model| session_args(model, SYSTEM_PROMPT)),
        workdir: workdir(app),
    }
}

/// Wire the copilot into the app: state, saved model, transcript listeners, first check.
pub fn setup<R: Runtime>(app: &AppHandle<R>) {
    app.manage(CopilotState::default());
    let saved = app
        .store(STORE_FILE)
        .ok()
        .and_then(|store| store.get(STORE_KEY_MODEL))
        .and_then(|value| serde_json::from_value::<ModelChoice>(value).ok())
        .unwrap_or_default();
    *lock(&app.state::<CopilotState>().model) = saved;

    let handle = app.clone();
    app.listen("transcript-update", move |event| {
        let Ok(update) = serde_json::from_str::<TranscriptUpdate>(event.payload()) else {
            return;
        };
        let state = handle.state::<CopilotState>();
        let mut lines = lock(&state.transcript);
        lines.retain(|line| line.start_s != update.audio_start_time || line.text != update.text);
        lines.push(TranscriptLine {
            start_s: update.audio_start_time,
            speaker: update.speaker.as_deref().and_then(Speaker::from_column),
            text: update.text,
        });
        lines.sort_by(|a, b| a.start_s.total_cmp(&b.start_s));
        let keep_from = lines.len() - transcript_window(&lines, TRANSCRIPT_KEEP_SECONDS).len();
        lines.drain(..keep_from);
    });

    // A new meeting: new session, no earlier answers, fresh health check, warm process.
    let handle = app.clone();
    app.listen("recording-started", move |event| {
        let scratch = serde_json::from_str::<serde_json::Value>(event.payload())
            .ok()
            .and_then(|payload| payload.get("scratch").and_then(|v| v.as_bool()))
            .unwrap_or(false);
        let state = handle.state::<CopilotState>();
        lock(&state.transcript).clear();
        state.scratch.store(scratch, Ordering::SeqCst);
        announce_status(&handle);
        let handle = handle.clone();
        tauri::async_runtime::spawn(async move {
            if let Some(manager) = handle.state::<CopilotState>().manager.lock().await.as_mut() {
                manager.reset();
            }
            check_health(&handle).await;
            warm_up(&handle).await;
        });
    });

    // The meeting ended: stop the process and go back to the default profile. The transcript
    // stays for questions until the next meeting, except after a scratch session.
    let handle = app.clone();
    app.listen("recording-stopped", move |_| {
        let state = handle.state::<CopilotState>();
        if state.scratch.swap(false, Ordering::SeqCst) {
            lock(&state.transcript).clear();
        }
        announce_status(&handle);
        super::context_commands::reset_for_next_meeting(&handle);
        let handle = handle.clone();
        tauri::async_runtime::spawn(async move {
            if let Some(manager) = handle.state::<CopilotState>().manager.lock().await.as_mut() {
                manager.reset();
            }
        });
    });

    let handle = app.clone();
    tauri::async_runtime::spawn(async move { check_installed(&handle).await });
}

/// Remove the working folder (called on exit).
pub fn cleanup<R: Runtime>(app: &AppHandle<R>) {
    if let Some(state) = app.try_state::<CopilotState>() {
        if let Some(dir) = lock(&state.workdir).take() {
            let _ = std::fs::remove_dir_all(dir);
        }
    }
}

/// App start: only see whether `claude` runs, without using the subscription.
async fn check_installed<R: Runtime>(app: &AppHandle<R>) {
    let mut command = tokio::process::Command::new(claude_program());
    command
        .arg("--version")
        .current_dir(workdir(app))
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    #[cfg(windows)]
    command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    let installed = matches!(command.status().await, Ok(status) if status.success());
    let current = lock(&app.state::<CopilotState>().health).clone();
    if current.is_none() || current == Some(ClaudeHealth::Unknown) {
        set_health(
            app,
            if installed {
                ClaudeHealth::Installed
            } else {
                ClaudeHealth::NotInstalled
            },
        );
    }
}

/// Installed, logged in and answering: one short request in a separate session.
async fn check_health<R: Runtime>(app: &AppHandle<R>) -> ClaudeHealth {
    set_health(app, ClaudeHealth::Checking);
    let outcome = ping(&launcher(app)).await;
    let health = health_after(&outcome);
    log::info!("Claude CLI health check: {:?}", health);
    set_health(app, health.clone());
    health
}

async fn warm_up<R: Runtime>(app: &AppHandle<R>) {
    let state = app.state::<CopilotState>();
    if state.busy.load(Ordering::SeqCst) {
        return;
    }
    let model = *lock(&state.model);
    let mut guard = state.manager.lock().await;
    let manager = guard.get_or_insert_with(|| SessionManager::new(launcher(app), model));
    manager.set_context(super::context_commands::session_context(app));
    manager.set_model(model);
    if let Err(failure) = manager.warm_up() {
        set_health(app, health_after(&Err(failure)));
    }
}

/// Answer one request, streaming it to the overlay. Only one request runs at a time.
pub async fn run_request<R: Runtime>(app: AppHandle<R>, request: Request) {
    let state = app.state::<CopilotState>();
    let id = state.next_id.fetch_add(1, Ordering::SeqCst);
    let question = request.question().to_string();
    let emit = |phase: ReplyPhase| {
        let _ = app.emit(
            EVENT_REPLY,
            ReplyEvent {
                id,
                question: question.clone(),
                phase,
            },
        );
    };
    if state.busy.swap(true, Ordering::SeqCst) {
        emit(ReplyPhase::Busy);
        return;
    }
    announce_status(&app);
    emit(ReplyPhase::Started);

    let window: Vec<TranscriptLine> = {
        let lines = lock(&state.transcript);
        transcript_window(&lines, TRANSCRIPT_WINDOW_SECONDS).to_vec()
    };
    let model = *lock(&state.model);
    let started = std::time::Instant::now();
    let mut first_text_ms: Option<u128> = None;
    let outcome = {
        let mut guard = state.manager.lock().await;
        let manager = guard.get_or_insert_with(|| SessionManager::new(launcher(&app), model));
        // Re-applied every time; only a changed profile or file list restarts the session.
        manager.set_context(super::context_commands::session_context(&app));
        manager.set_model(model);
        manager
            .request(&request, &window, |delta| {
                first_text_ms.get_or_insert_with(|| started.elapsed().as_millis());
                emit(ReplyPhase::Delta {
                    text: delta.to_string(),
                })
            })
            .await
    };
    // Timings only; never the prompt or the reply.
    log::info!(
        "Copilot request finished: ok={}, model={:?}, first_text_ms={:?}, total_ms={}, transcript_lines={}",
        outcome.is_ok(),
        model,
        first_text_ms,
        started.elapsed().as_millis(),
        window.len()
    );

    match &outcome {
        Ok(text) => emit(ReplyPhase::Done { text: text.clone() }),
        Err(failure) => {
            log::warn!("Copilot request failed: {:?}", failure_payload(failure));
            emit(ReplyPhase::Failed {
                failure: failure_payload(failure),
            })
        }
    }
    // A crash is recovered on the next request; it doesn't make the CLI unhealthy.
    if !matches!(outcome, Err(ClaudeFailure::Crashed)) {
        *lock(&state.health) = Some(health_after(&outcome));
    }
    state.busy.store(false, Ordering::SeqCst);
    announce_status(&app);
}

/// The Ask hotkey: let the overlay take focus and open the box.
pub fn open_ask<R: Runtime>(app: &AppHandle<R>) -> Result<(), String> {
    let previous = crate::overlay::window::begin_text_input(app)?;
    let state = app.state::<CopilotState>();
    let mut stored = lock(&state.ask_previous_window);
    // A second press while open keeps the original window to return to.
    if stored.is_none() {
        *stored = previous;
    }
    drop(stored);
    app.emit_to(crate::overlay::window::OVERLAY_LABEL, EVENT_OPEN_ASK, ())
        .map_err(|e| e.to_string())
}

/// Make the overlay non-activating again; give focus back to the window the user was in
/// unless they already clicked somewhere else.
fn close_ask<R: Runtime>(app: &AppHandle<R>, restore_focus: bool) {
    let previous = lock(&app.state::<CopilotState>().ask_previous_window).take();
    crate::overlay::window::end_text_input(app, previous.filter(|_| restore_focus));
}

#[tauri::command]
pub async fn copilot_get_status<R: Runtime>(app: AppHandle<R>) -> CopilotStatus {
    status(&app)
}

#[tauri::command]
pub async fn copilot_set_model<R: Runtime>(app: AppHandle<R>, model: ModelChoice) -> CopilotStatus {
    *lock(&app.state::<CopilotState>().model) = model;
    match (app.store(STORE_FILE), serde_json::to_value(model)) {
        (Ok(store), Ok(value)) => store.set(STORE_KEY_MODEL, value),
        _ => log::warn!("Copilot model could not be saved"),
    }
    announce_status(&app);
    status(&app)
}

#[tauri::command]
pub async fn copilot_suggest<R: Runtime>(app: AppHandle<R>) {
    run_request(app, Request::Suggest).await;
}

/// Send a typed question; closes the Ask box and gives focus back first.
#[tauri::command]
pub async fn copilot_ask<R: Runtime>(app: AppHandle<R>, question: String) -> Result<(), String> {
    close_ask(&app, true);
    let question = question.trim().to_string();
    if question.is_empty() {
        return Ok(());
    }
    tauri::async_runtime::spawn(run_request(app, Request::Ask(question)));
    Ok(())
}

/// Esc in the Ask box (`restore_focus: true`), or the box lost focus or the overlay was
/// hidden (`false`).
#[tauri::command]
pub async fn copilot_close_ask<R: Runtime>(app: AppHandle<R>, restore_focus: bool) {
    close_ask(&app, restore_focus);
}

#[tauri::command]
pub async fn copilot_check_health<R: Runtime>(app: AppHandle<R>) -> CopilotStatus {
    check_health(&app).await;
    status(&app)
}
