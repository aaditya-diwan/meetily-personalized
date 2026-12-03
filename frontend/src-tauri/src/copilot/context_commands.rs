//! Tauri glue for profiles and the meeting's context (Meeting Copilot Phase 5). Logic is in
//! `context.rs`. File contents are never logged.

use super::context::{
    self, after_profile_deleted, check_size, display_name, normalize, selection_for_new_meeting,
    ContextError, ProfileSettings, Selection, MAX_CONTEXT_BYTES, PROFILES_DIR,
};
use super::prompt::{Document, SessionContext};
use crate::script::library::{self, ScriptEntry};
use serde::Serialize;
use std::path::PathBuf;
use tauri::{AppHandle, Emitter, Runtime};
use tauri_plugin_store::StoreExt;

/// Emitted to every window when profiles, the default or the selection change.
/// Payload: [`ContextOverview`].
pub const EVENT_CONTEXT_CHANGED: &str = "copilot-context-changed";

const STORE_FILE: &str = "copilot.json";
const STORE_KEY_SELECTION: &str = "selection";
const STORE_KEY_PROFILES: &str = "profile_settings";

#[derive(Debug, Clone, Serialize)]
pub struct ProfileEntry {
    /// File name, used to refer to the profile.
    pub name: String,
    /// Shown in the app.
    pub title: String,
    pub size_bytes: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct ContextOverview {
    pub profiles: Vec<ProfileEntry>,
    /// Library files that can be picked as context.
    pub files: Vec<ScriptEntry>,
    pub default_profile: Option<String>,
    pub selection: Selection,
    pub total_bytes: u64,
    pub limit_bytes: u64,
}

fn library_dir<R: Runtime>(app: &AppHandle<R>) -> Result<PathBuf, String> {
    crate::script::commands::library_dir(app)
}

fn profiles_dir<R: Runtime>(app: &AppHandle<R>) -> Result<PathBuf, String> {
    library_dir(app).map(|dir| dir.join(PROFILES_DIR))
}

fn load<T: serde::de::DeserializeOwned + Default, R: Runtime>(app: &AppHandle<R>, key: &str) -> T {
    app.store(STORE_FILE)
        .ok()
        .and_then(|store| store.get(key))
        .and_then(|value| serde_json::from_value::<T>(value).ok())
        .unwrap_or_default()
}

fn save<T: Serialize, R: Runtime>(app: &AppHandle<R>, key: &str, value: &T) {
    match (app.store(STORE_FILE), serde_json::to_value(value)) {
        (Ok(store), Ok(value)) => store.set(key, value),
        _ => log::warn!("Copilot context settings could not be saved"),
    }
}

struct Library {
    profiles: Vec<ScriptEntry>,
    files: Vec<ScriptEntry>,
}

fn library_listing<R: Runtime>(app: &AppHandle<R>) -> Library {
    Library {
        profiles: profiles_dir(app)
            .map(|dir| context::list_profiles(&dir))
            .unwrap_or_default(),
        files: library_dir(app)
            .map(|dir| library::list(&dir))
            .unwrap_or_default(),
    }
}

fn names(entries: &[ScriptEntry]) -> Vec<String> {
    entries.iter().map(|entry| entry.name.clone()).collect()
}

/// The saved selection, without profiles or files that no longer exist. Before anything was
/// ever chosen, the default profile.
fn current_selection<R: Runtime>(app: &AppHandle<R>, listing: &Library) -> Selection {
    let saved = load::<Option<Selection>, R>(app, STORE_KEY_SELECTION).unwrap_or_else(|| {
        selection_for_new_meeting(
            &load::<ProfileSettings, R>(app, STORE_KEY_PROFILES),
            &names(&listing.profiles),
        )
    });
    normalize(saved, &names(&listing.profiles), &names(&listing.files))
}

fn overview<R: Runtime>(app: &AppHandle<R>) -> ContextOverview {
    let listing = library_listing(app);
    let selection = current_selection(app, &listing);
    let settings = load::<ProfileSettings, R>(app, STORE_KEY_PROFILES);
    let total_bytes = match check_size(&selection, &listing.profiles, &listing.files) {
        Ok(bytes) | Err(ContextError::TooLarge { bytes, .. }) => bytes,
        Err(_) => 0,
    };
    ContextOverview {
        profiles: listing
            .profiles
            .iter()
            .map(|entry| ProfileEntry {
                name: entry.name.clone(),
                title: display_name(&entry.name).to_string(),
                size_bytes: entry.size_bytes,
            })
            .collect(),
        files: listing.files,
        default_profile: settings
            .default_profile
            .filter(|p| listing.profiles.iter().any(|e| &e.name == p)),
        selection,
        total_bytes,
        limit_bytes: MAX_CONTEXT_BYTES,
    }
}

fn announce<R: Runtime>(app: &AppHandle<R>) -> ContextOverview {
    let overview = overview(app);
    let _ = app.emit(EVENT_CONTEXT_CHANGED, &overview);
    overview
}

/// What the copilot sends for the current selection. Files that can't be read are skipped.
pub fn session_context<R: Runtime>(app: &AppHandle<R>) -> SessionContext {
    let listing = library_listing(app);
    let selection = current_selection(app, &listing);
    let profile = selection.profile.as_deref().and_then(|name| {
        let dir = profiles_dir(app).ok()?;
        let content = library::read(&dir, name).ok()?;
        Some(Document {
            name: display_name(name).to_string(),
            content,
        })
    });
    let files = match library_dir(app) {
        Ok(dir) => selection
            .files
            .iter()
            .filter_map(|name| {
                Some(Document {
                    name: name.clone(),
                    content: library::read(&dir, name).ok()?,
                })
            })
            .collect(),
        Err(_) => Vec::new(),
    };
    SessionContext { profile, files }
}

/// Title of the selected profile, for the overlay.
pub fn selected_profile_title<R: Runtime>(app: &AppHandle<R>) -> Option<String> {
    let listing = library_listing(app);
    current_selection(app, &listing)
        .profile
        .map(|name| display_name(&name).to_string())
}

/// After a meeting: back to the default profile and no files.
pub fn reset_for_next_meeting<R: Runtime>(app: &AppHandle<R>) {
    let listing = library_listing(app);
    let settings = load::<ProfileSettings, R>(app, STORE_KEY_PROFILES);
    let selection = selection_for_new_meeting(&settings, &names(&listing.profiles));
    save(app, STORE_KEY_SELECTION, &selection);
    announce(app);
}

#[tauri::command]
pub async fn copilot_context_get<R: Runtime>(app: AppHandle<R>) -> ContextOverview {
    overview(&app)
}

/// Choose the profile and files. Refused if they are over the size limit.
#[tauri::command]
pub async fn copilot_context_select<R: Runtime>(
    app: AppHandle<R>,
    selection: Selection,
) -> Result<ContextOverview, String> {
    let listing = library_listing(&app);
    let selection = normalize(selection, &names(&listing.profiles), &names(&listing.files));
    check_size(&selection, &listing.profiles, &listing.files).map_err(|e| e.message())?;
    save(&app, STORE_KEY_SELECTION, &selection);
    log::info!(
        "Copilot context selected: profile={}, files={}",
        selection.profile.is_some(),
        selection.files.len()
    );
    Ok(announce(&app))
}

#[tauri::command]
pub async fn copilot_profile_read<R: Runtime>(
    app: AppHandle<R>,
    name: String,
) -> Result<String, String> {
    library::read(&profiles_dir(&app)?, &name).map_err(|_| ContextError::NotFound.message())
}

#[tauri::command]
pub async fn copilot_profile_create<R: Runtime>(
    app: AppHandle<R>,
    name: String,
    content: String,
) -> Result<ContextOverview, String> {
    context::create_profile(&profiles_dir(&app)?, &name, &content).map_err(|e| e.message())?;
    Ok(announce(&app))
}

/// Save a profile's text. Refused if it is selected and the selection would go over the limit.
#[tauri::command]
pub async fn copilot_profile_save<R: Runtime>(
    app: AppHandle<R>,
    name: String,
    content: String,
) -> Result<ContextOverview, String> {
    let listing = library_listing(&app);
    let selection = current_selection(&app, &listing);
    if selection.profile.as_deref() == Some(name.as_str()) {
        let mut profiles = listing.profiles.clone();
        for entry in profiles.iter_mut().filter(|e| e.name == name) {
            entry.size_bytes = content.len() as u64;
        }
        check_size(&selection, &profiles, &listing.files).map_err(|e| e.message())?;
    }
    context::save_profile(&profiles_dir(&app)?, &name, &content).map_err(|e| e.message())?;
    Ok(announce(&app))
}

#[tauri::command]
pub async fn copilot_profile_delete<R: Runtime>(
    app: AppHandle<R>,
    name: String,
) -> Result<ContextOverview, String> {
    library::delete(&profiles_dir(&app)?, &name).map_err(|_| ContextError::NotFound.message())?;
    let listing = library_listing(&app);
    let (settings, selection) = after_profile_deleted(
        load::<ProfileSettings, R>(&app, STORE_KEY_PROFILES),
        current_selection(&app, &listing),
        &name,
    );
    save(&app, STORE_KEY_PROFILES, &settings);
    save(&app, STORE_KEY_SELECTION, &selection);
    Ok(announce(&app))
}

/// Make `name` the default profile (or clear the default with `None`).
#[tauri::command]
pub async fn copilot_profile_set_default<R: Runtime>(
    app: AppHandle<R>,
    name: Option<String>,
) -> Result<ContextOverview, String> {
    let listing = library_listing(&app);
    if let Some(name) = &name {
        if !listing.profiles.iter().any(|e| &e.name == name) {
            return Err(ContextError::NotFound.message());
        }
    }
    // With no profile chosen yet, the new default is used straight away.
    let mut selection = current_selection(&app, &listing);
    if selection.profile.is_none() {
        selection.profile = name.clone();
        save(&app, STORE_KEY_SELECTION, &selection);
    }
    save(
        &app,
        STORE_KEY_PROFILES,
        &ProfileSettings {
            default_profile: name,
        },
    );
    Ok(announce(&app))
}
