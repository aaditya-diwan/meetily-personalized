//! Tauri glue for Google Calendar (Meeting Copilot Phase 6): sign-in over a loopback port,
//! the refresh token and client secret in Windows Credential Manager, fetching events, and
//! picking an event as the next meeting. Logic is in `oauth.rs` and `events.rs`.
//!
//! Privacy: tokens, the client secret, event titles and attendees are never logged.

use super::events::{
    classify_api_error, events_url, parse_events, planned_meeting, query_window, ApiError,
    CalendarEvent,
};
use super::oauth::{
    auth_url, code_exchange_form, parse_callback, parse_token_response, pkce_challenge,
    random_token, refresh_form, request_target, CallbackError, TokenError, REVOKE_URL, TOKEN_URL,
};
use crate::database::repositories::meeting::MeetingsRepository;
use crate::state::AppState;
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager, Runtime};
use tauri_plugin_store::StoreExt;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

/// Emitted to every window when the connection, the client or the next meeting change.
/// Payload: [`CalendarStatus`].
pub const EVENT_CALENDAR_CHANGED: &str = "calendar-changed";

const STORE_FILE: &str = "calendar.json";
const KEY_CLIENT_ID: &str = "client_id";
const KEY_NEEDS_RECONNECT: &str = "needs_reconnect";
const KEY_NEXT_MEETING: &str = "next_meeting";
/// Credential Manager entries ("service" / "user").
const SECRET_SERVICE: &str = "meetily-copilot";
const SECRET_REFRESH_TOKEN: &str = "google-calendar-refresh-token";
const SECRET_CLIENT_SECRET: &str = "google-calendar-client-secret";
/// How long the sign-in page may take.
const SIGN_IN_TIMEOUT: Duration = Duration::from_secs(300);
const MAX_PAGES: usize = 4;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct NextMeeting {
    pub meeting_id: String,
    pub title: String,
    /// RFC 3339.
    pub start: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct CalendarStatus {
    /// A client ID was entered.
    pub configured: bool,
    pub client_id: Option<String>,
    pub has_client_secret: bool,
    /// A refresh token is stored.
    pub connected: bool,
    /// Google refused the stored token: the user must sign in again.
    pub needs_reconnect: bool,
    pub signing_in: bool,
    pub next_meeting: Option<NextMeeting>,
}

/// What the frontend gets when a calendar command fails.
#[derive(Debug, Clone, Serialize)]
pub struct CalendarError {
    /// `not_configured`, `not_connected`, `reconnect`, `api_disabled`, `denied`, `timeout`,
    /// `network`, `google` or `storage`.
    pub kind: &'static str,
    pub message: String,
}

impl CalendarError {
    fn new(kind: &'static str, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
        }
    }

    fn reconnect() -> Self {
        Self::new(
            "reconnect",
            "Google Calendar access was removed. Reconnect to see your events.",
        )
    }
}

#[derive(Default)]
pub struct CalendarState {
    access_token: tokio::sync::Mutex<Option<(String, Instant)>>,
    events: Mutex<Vec<CalendarEvent>>,
    signing_in: AtomicBool,
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

pub fn setup<R: Runtime>(app: &AppHandle<R>) {
    app.manage(CalendarState::default());
}

// ---- storage -------------------------------------------------------------------------------

fn store_get<T: serde::de::DeserializeOwned, R: Runtime>(
    app: &AppHandle<R>,
    key: &str,
) -> Option<T> {
    app.store(STORE_FILE)
        .ok()
        .and_then(|store| store.get(key))
        .and_then(|value| serde_json::from_value(value).ok())
}

fn store_set<R: Runtime>(app: &AppHandle<R>, key: &str, value: serde_json::Value) {
    match app.store(STORE_FILE) {
        Ok(store) => store.set(key, value),
        Err(_) => log::warn!("Calendar settings could not be saved"),
    }
}

fn store_delete<R: Runtime>(app: &AppHandle<R>, key: &str) {
    if let Ok(store) = app.store(STORE_FILE) {
        store.delete(key);
    }
}

#[cfg(windows)]
mod secrets {
    use super::SECRET_SERVICE;

    fn entry(name: &str) -> Result<keyring::Entry, String> {
        keyring::Entry::new(SECRET_SERVICE, name)
            .map_err(|_| "Windows Credential Manager is not available.".to_string())
    }

    pub fn get(name: &str) -> Option<String> {
        entry(name).ok()?.get_password().ok()
    }

    pub fn set(name: &str, value: &str) -> Result<(), String> {
        entry(name)?
            .set_password(value)
            .map_err(|_| "Couldn't save to Windows Credential Manager.".to_string())
    }

    pub fn delete(name: &str) {
        if let Ok(entry) = entry(name) {
            let _ = entry.delete_credential();
        }
    }
}

#[cfg(not(windows))]
mod secrets {
    pub fn get(_name: &str) -> Option<String> {
        None
    }
    pub fn set(_name: &str, _value: &str) -> Result<(), String> {
        Err("Google Calendar is only supported on Windows.".to_string())
    }
    pub fn delete(_name: &str) {}
}

fn client_id<R: Runtime>(app: &AppHandle<R>) -> Result<String, CalendarError> {
    store_get::<String, R>(app, KEY_CLIENT_ID)
        .filter(|id| !id.trim().is_empty())
        .ok_or_else(|| {
            CalendarError::new(
                "not_configured",
                "Add your Google OAuth client ID in Settings → Calendar first.",
            )
        })
}

fn status<R: Runtime>(app: &AppHandle<R>) -> CalendarStatus {
    let client_id = store_get::<String, R>(app, KEY_CLIENT_ID).filter(|id| !id.is_empty());
    CalendarStatus {
        configured: client_id.is_some(),
        client_id,
        has_client_secret: secrets::get(SECRET_CLIENT_SECRET).is_some(),
        connected: secrets::get(SECRET_REFRESH_TOKEN).is_some(),
        needs_reconnect: store_get::<bool, R>(app, KEY_NEEDS_RECONNECT).unwrap_or(false),
        signing_in: app
            .state::<CalendarState>()
            .signing_in
            .load(Ordering::SeqCst),
        next_meeting: store_get::<NextMeeting, R>(app, KEY_NEXT_MEETING),
    }
}

fn announce<R: Runtime>(app: &AppHandle<R>) -> CalendarStatus {
    let status = status(app);
    let _ = app.emit(EVENT_CALENDAR_CHANGED, &status);
    status
}

/// Google refused the refresh token: forget it and ask the user to reconnect.
async fn forget_revoked_token<R: Runtime>(app: &AppHandle<R>) -> CalendarError {
    log::warn!("Google Calendar refresh token was refused; reconnect needed");
    secrets::delete(SECRET_REFRESH_TOKEN);
    *app.state::<CalendarState>().access_token.lock().await = None;
    lock(&app.state::<CalendarState>().events).clear();
    store_set(app, KEY_NEEDS_RECONNECT, serde_json::Value::Bool(true));
    announce(app);
    CalendarError::reconnect()
}

// ---- HTTP ----------------------------------------------------------------------------------

fn http() -> reqwest::Client {
    reqwest::Client::builder()
        .timeout(Duration::from_secs(20))
        .build()
        .unwrap_or_default()
}

fn network_error() -> CalendarError {
    CalendarError::new(
        "network",
        "Couldn't reach Google. Check your internet connection.",
    )
}

fn token_error(error: TokenError) -> CalendarError {
    match error {
        TokenError::Revoked => CalendarError::reconnect(),
        TokenError::ScopeNotGranted => CalendarError::new(
            "denied",
            "Calendar access wasn't granted. Connect again and allow access to your calendar.",
        ),
        TokenError::Rejected(code) => CalendarError::new(
            "google",
            format!("Google refused the sign-in ({code}). Check the client ID and secret."),
        ),
        TokenError::Malformed => {
            CalendarError::new("google", "Google sent an unexpected reply. Try again.")
        }
    }
}

async fn post_token(
    form: &[(&'static str, String)],
) -> Result<super::oauth::Tokens, CalendarError> {
    let response = http()
        .post(TOKEN_URL)
        .form(form)
        .send()
        .await
        .map_err(|_| network_error())?;
    let status = response.status().as_u16();
    let body = response.text().await.map_err(|_| network_error())?;
    parse_token_response(status, &body).map_err(token_error)
}

/// A valid access token, refreshed when it is about to expire.
async fn access_token<R: Runtime>(
    app: &AppHandle<R>,
    force_refresh: bool,
) -> Result<String, CalendarError> {
    let state = app.state::<CalendarState>();
    let mut cached = state.access_token.lock().await;
    if !force_refresh {
        if let Some((token, expires)) = cached.as_ref() {
            if Instant::now() + Duration::from_secs(60) < *expires {
                return Ok(token.clone());
            }
        }
    }
    let client_id = client_id(app)?;
    let refresh_token = secrets::get(SECRET_REFRESH_TOKEN).ok_or_else(|| {
        CalendarError::new(
            "not_connected",
            "Connect Google Calendar in Settings → Calendar.",
        )
    })?;
    let secret = secrets::get(SECRET_CLIENT_SECRET);
    match post_token(&refresh_form(&client_id, secret.as_deref(), &refresh_token)).await {
        Ok(tokens) => {
            let expires = Instant::now() + Duration::from_secs(tokens.expires_in.max(60));
            *cached = Some((tokens.access_token.clone(), expires));
            Ok(tokens.access_token)
        }
        Err(error) if error.kind == "reconnect" => {
            drop(cached);
            Err(forget_revoked_token(app).await)
        }
        Err(error) => Err(error),
    }
}

// ---- sign-in -------------------------------------------------------------------------------

#[cfg(windows)]
fn open_in_browser(url: &str) -> Result<(), String> {
    use windows::core::HSTRING;
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    let result = unsafe {
        ShellExecuteW(
            None,
            &HSTRING::from("open"),
            &HSTRING::from(url),
            None,
            None,
            SW_SHOWNORMAL,
        )
    };
    // ShellExecute returns a value above 32 on success.
    if result.0 as isize > 32 {
        Ok(())
    } else {
        Err("Couldn't open the browser.".to_string())
    }
}

#[cfg(not(windows))]
fn open_in_browser(_url: &str) -> Result<(), String> {
    Err("Google Calendar is only supported on Windows.".to_string())
}

const PAGE_DONE: &str = "<!doctype html><meta charset=utf-8><title>Meetily</title><body style=\"font-family:sans-serif;margin:3em\"><h2>Google Calendar is connected.</h2><p>You can close this tab and go back to Meetily.</p>";
const PAGE_FAILED: &str = "<!doctype html><meta charset=utf-8><title>Meetily</title><body style=\"font-family:sans-serif;margin:3em\"><h2>Google Calendar was not connected.</h2><p>You can close this tab. Meetily shows what went wrong.</p>";

async fn respond(stream: &mut tokio::net::TcpStream, status: &str, body: &str) {
    let response = format!(
        "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    let _ = stream.write_all(response.as_bytes()).await;
    let _ = stream.shutdown().await;
}

/// Wait on the loopback listener for Google's redirect and return the authorization code.
async fn wait_for_code(
    listener: tokio::net::TcpListener,
    state: &str,
) -> Result<String, CalendarError> {
    loop {
        let (mut stream, _) = listener.accept().await.map_err(|_| network_error())?;
        let mut buffer = vec![0u8; 8192];
        let read =
            match tokio::time::timeout(Duration::from_secs(10), stream.read(&mut buffer)).await {
                Ok(Ok(read)) => read,
                _ => continue,
            };
        let head = String::from_utf8_lossy(&buffer[..read]).to_string();
        let Some(target) = request_target(&head) else {
            respond(&mut stream, "400 Bad Request", "").await;
            continue;
        };
        match parse_callback(target, state) {
            Err(CallbackError::NotCallback) => {
                respond(&mut stream, "404 Not Found", "").await;
            }
            Err(CallbackError::StateMismatch) => {
                // Not our request; keep waiting for the real one.
                respond(&mut stream, "400 Bad Request", PAGE_FAILED).await;
            }
            Err(CallbackError::Denied) => {
                respond(&mut stream, "200 OK", PAGE_FAILED).await;
                return Err(CalendarError::new(
                    "denied",
                    "You cancelled the Google sign-in.",
                ));
            }
            Err(CallbackError::Failed(code)) => {
                respond(&mut stream, "200 OK", PAGE_FAILED).await;
                return Err(CalendarError::new(
                    "google",
                    format!("Google refused the sign-in ({code})."),
                ));
            }
            Ok(code) => {
                respond(&mut stream, "200 OK", PAGE_DONE).await;
                return Ok(code);
            }
        }
    }
}

async fn sign_in<R: Runtime>(app: &AppHandle<R>) -> Result<(), CalendarError> {
    let client_id = client_id(app)?;
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0))
        .await
        .map_err(|_| {
            CalendarError::new("network", "Couldn't open a local port for the sign-in.")
        })?;
    let port = listener.local_addr().map_err(|_| network_error())?.port();
    let redirect_uri = format!("http://127.0.0.1:{port}");
    let verifier = random_token(true);
    let state = random_token(false);
    open_in_browser(&auth_url(
        &client_id,
        &redirect_uri,
        &pkce_challenge(&verifier),
        &state,
    ))
    .map_err(|message| CalendarError::new("network", message))?;
    log::info!("Google Calendar sign-in started");

    let code = tokio::time::timeout(SIGN_IN_TIMEOUT, wait_for_code(listener, &state))
        .await
        .map_err(|_| {
            CalendarError::new("timeout", "The Google sign-in took too long. Try again.")
        })??;
    let secret = secrets::get(SECRET_CLIENT_SECRET);
    let tokens = post_token(&code_exchange_form(
        &client_id,
        secret.as_deref(),
        &code,
        &verifier,
        &redirect_uri,
    ))
    .await?;
    let refresh_token = tokens.refresh_token.clone().ok_or_else(|| {
        CalendarError::new("google", "Google didn't return a refresh token. Try again.")
    })?;
    secrets::set(SECRET_REFRESH_TOKEN, &refresh_token)
        .map_err(|message| CalendarError::new("storage", message))?;
    let expires = Instant::now() + Duration::from_secs(tokens.expires_in.max(60));
    *app.state::<CalendarState>().access_token.lock().await = Some((tokens.access_token, expires));
    store_delete(app, KEY_NEEDS_RECONNECT);
    log::info!("Google Calendar connected");
    Ok(())
}

// ---- commands ------------------------------------------------------------------------------

#[tauri::command]
pub async fn calendar_get_status<R: Runtime>(app: AppHandle<R>) -> CalendarStatus {
    status(&app)
}

/// Save the OAuth client from the user's Google Cloud project. An empty secret removes it.
#[tauri::command]
pub async fn calendar_save_client<R: Runtime>(
    app: AppHandle<R>,
    client_id: String,
    client_secret: Option<String>,
) -> Result<CalendarStatus, CalendarError> {
    let client_id = client_id.trim().to_string();
    let changed =
        store_get::<String, R>(&app, KEY_CLIENT_ID).as_deref() != Some(client_id.as_str());
    store_set(&app, KEY_CLIENT_ID, serde_json::Value::String(client_id));
    match client_secret.map(|s| s.trim().to_string()) {
        Some(secret) if !secret.is_empty() => secrets::set(SECRET_CLIENT_SECRET, &secret)
            .map_err(|message| CalendarError::new("storage", message))?,
        Some(_) => secrets::delete(SECRET_CLIENT_SECRET),
        None => {}
    }
    if changed {
        // A token from another client can't be refreshed with this one.
        secrets::delete(SECRET_REFRESH_TOKEN);
        *app.state::<CalendarState>().access_token.lock().await = None;
    }
    Ok(announce(&app))
}

/// Sign in with Google in the browser (one account, read-only calendar access).
#[tauri::command]
pub async fn calendar_connect<R: Runtime>(
    app: AppHandle<R>,
) -> Result<CalendarStatus, CalendarError> {
    let state = app.state::<CalendarState>();
    if state.signing_in.swap(true, Ordering::SeqCst) {
        return Err(CalendarError::new(
            "busy",
            "The Google sign-in is already open in your browser.",
        ));
    }
    announce(&app);
    let result = sign_in(&app).await;
    state.signing_in.store(false, Ordering::SeqCst);
    let status = announce(&app);
    if let Err(error) = &result {
        log::warn!("Google Calendar sign-in failed: {}", error.kind);
    }
    result.map(|_| status)
}

/// Forget the Google account: revoke the token at Google (best effort) and delete it here.
#[tauri::command]
pub async fn calendar_disconnect<R: Runtime>(app: AppHandle<R>) -> CalendarStatus {
    if let Some(token) = secrets::get(SECRET_REFRESH_TOKEN) {
        let _ = http()
            .post(REVOKE_URL)
            .form(&[("token", token)])
            .send()
            .await;
    }
    secrets::delete(SECRET_REFRESH_TOKEN);
    *app.state::<CalendarState>().access_token.lock().await = None;
    lock(&app.state::<CalendarState>().events).clear();
    store_delete(&app, KEY_NEEDS_RECONNECT);
    log::info!("Google Calendar disconnected");
    announce(&app)
}

async fn fetch_page<R: Runtime>(
    app: &AppHandle<R>,
    url: &str,
) -> Result<super::events::EventsPage, CalendarError> {
    let mut force_refresh = false;
    loop {
        let token = access_token(app, force_refresh).await?;
        let response = http()
            .get(url)
            .bearer_auth(token)
            .send()
            .await
            .map_err(|_| network_error())?;
        let status = response.status().as_u16();
        let body = response.text().await.map_err(|_| network_error())?;
        if (200..300).contains(&status) {
            return parse_events(&body).map_err(|message| CalendarError::new("google", message));
        }
        match classify_api_error(status, &body) {
            ApiError::Unauthorized if !force_refresh => force_refresh = true,
            ApiError::Unauthorized => return Err(forget_revoked_token(app).await),
            ApiError::ApiDisabled => {
                return Err(CalendarError::new(
                    "api_disabled",
                    "The Google Calendar API isn't enabled in your Cloud project. Enable it, then refresh.",
                ))
            }
            ApiError::Refused(reason) => {
                log::warn!("Google Calendar refused the events request: {reason}");
                return Err(CalendarError::new(
                    "google",
                    format!("Google Calendar refused the request ({reason})."),
                ));
            }
        }
    }
}

/// Events from today to the end of the next 7 days, from the primary calendar.
#[tauri::command]
pub async fn calendar_list_events<R: Runtime>(
    app: AppHandle<R>,
) -> Result<Vec<CalendarEvent>, CalendarError> {
    let (time_min, time_max) = query_window(chrono::Local::now().fixed_offset());
    let mut events = Vec::new();
    let mut page_token: Option<String> = None;
    for _ in 0..MAX_PAGES {
        let page = fetch_page(&app, &events_url(time_min, time_max, page_token.as_deref())).await?;
        events.extend(page.events);
        page_token = page.next_page_token;
        if page_token.is_none() {
            break;
        }
    }
    log::info!("Google Calendar events fetched: {}", events.len());
    *lock(&app.state::<CalendarState>().events) = events.clone();
    Ok(events)
}

/// Make an event (from the last list) the next meeting: its meeting record is created or reused.
#[tauri::command]
pub async fn calendar_pick_event<R: Runtime>(
    app: AppHandle<R>,
    state: tauri::State<'_, AppState>,
    event_id: String,
) -> Result<CalendarStatus, CalendarError> {
    let event = lock(&app.state::<CalendarState>().events)
        .iter()
        .find(|event| event.id == event_id)
        .cloned()
        .ok_or_else(|| CalendarError::new("google", "That event is no longer listed. Refresh."))?;
    let planned = planned_meeting(&event);
    let meeting_id = MeetingsRepository::upsert_planned_meeting(state.db_manager.pool(), &planned)
        .await
        .map_err(|_| CalendarError::new("storage", "Couldn't save the meeting."))?;
    let next = NextMeeting {
        meeting_id,
        title: planned.title,
        start: planned.scheduled_start,
    };
    store_set(
        &app,
        KEY_NEXT_MEETING,
        serde_json::to_value(&next).unwrap_or_default(),
    );
    log::info!("Calendar event picked as the next meeting");
    Ok(announce(&app))
}

/// No next meeting (after it was recorded, or when the user clears it).
#[tauri::command]
pub async fn calendar_clear_next_meeting<R: Runtime>(app: AppHandle<R>) -> CalendarStatus {
    store_delete(&app, KEY_NEXT_MEETING);
    announce(&app)
}
