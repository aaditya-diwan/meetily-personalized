//! Tauri commands for the script library (glue; logic is in `library.rs`).

use super::library::{self, ScriptEntry, ScriptSettings};
use serde::Serialize;
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Emitter, Manager, Runtime};
use tauri_plugin_store::StoreExt;

const STORE_FILE: &str = "script.json";
const STORE_KEY: &str = "settings";

/// Emitted to every window when the library or the script settings change.
/// Payload: `ScriptSettings`.
pub const EVENT_SCRIPT_CHANGED: &str = "script-changed";

#[derive(Debug, Clone, Serialize)]
pub struct ImportFailure {
    /// File name only (never the full path).
    pub file: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct ImportReport {
    pub imported: Vec<String>,
    pub failed: Vec<ImportFailure>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ActiveScript {
    pub name: String,
    pub content: String,
}

pub(crate) fn library_dir<R: Runtime>(app: &AppHandle<R>) -> Result<PathBuf, String> {
    app.path()
        .app_data_dir()
        .map(|dir| dir.join("library"))
        .map_err(|_| "The app data folder is not available".to_string())
}

fn load_settings<R: Runtime>(app: &AppHandle<R>) -> ScriptSettings {
    app.store(STORE_FILE)
        .ok()
        .and_then(|store| store.get(STORE_KEY))
        .and_then(|value| serde_json::from_value::<ScriptSettings>(value).ok())
        .unwrap_or_default()
        .normalized()
}

fn save_and_announce<R: Runtime>(app: &AppHandle<R>, settings: ScriptSettings) -> ScriptSettings {
    let settings = settings.normalized();
    match (app.store(STORE_FILE), serde_json::to_value(&settings)) {
        (Ok(store), Ok(value)) => store.set(STORE_KEY, value),
        _ => log::warn!("Script settings could not be saved"),
    }
    let _ = app.emit(EVENT_SCRIPT_CHANGED, &settings);
    settings
}

fn import_files<R: Runtime>(
    app: &AppHandle<R>,
    paths: Vec<PathBuf>,
) -> Result<ImportReport, String> {
    let dir = library_dir(app)?;
    let mut report = ImportReport::default();
    for path in paths {
        let file = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        match library::import_into(&dir, &path) {
            Ok(name) => report.imported.push(name),
            Err(error) => report.failed.push(ImportFailure {
                file,
                message: error.message(),
            }),
        }
    }
    log::info!(
        "Script import: {} imported, {} failed",
        report.imported.len(),
        report.failed.len()
    );
    let mut settings = load_settings(app);
    if settings.active.is_none() {
        settings.active = report.imported.first().cloned();
    }
    save_and_announce(app, settings);
    Ok(report)
}

#[tauri::command]
pub async fn script_list<R: Runtime>(app: AppHandle<R>) -> Result<Vec<ScriptEntry>, String> {
    Ok(library::list(&library_dir(&app)?))
}

#[tauri::command]
pub async fn script_get_settings<R: Runtime>(app: AppHandle<R>) -> ScriptSettings {
    load_settings(&app)
}

/// Open a file picker and import the chosen Markdown files.
#[tauri::command]
pub async fn script_import_pick<R: Runtime>(app: AppHandle<R>) -> Result<ImportReport, String> {
    use tauri_plugin_dialog::DialogExt;

    let dialog_app = app.clone();
    let picked = tauri::async_runtime::spawn_blocking(move || {
        dialog_app
            .dialog()
            .file()
            .add_filter("Markdown", &["md", "markdown"])
            .blocking_pick_files()
    })
    .await
    .map_err(|_| "The file picker could not be opened".to_string())?;

    let paths = picked
        .unwrap_or_default()
        .into_iter()
        .filter_map(|file| file.into_path().ok())
        .collect();
    import_files(&app, paths)
}

/// Import files dropped on the main window.
#[tauri::command]
pub async fn script_import_paths<R: Runtime>(
    app: AppHandle<R>,
    paths: Vec<String>,
) -> Result<ImportReport, String> {
    import_files(&app, paths.into_iter().map(PathBuf::from).collect())
}

#[tauri::command]
pub async fn script_delete<R: Runtime>(app: AppHandle<R>, name: String) -> Result<(), String> {
    library::delete(&library_dir(&app)?, &name)?;
    let mut settings = load_settings(&app);
    if settings.active.as_deref() == Some(name.as_str()) {
        settings.active = None;
    }
    save_and_announce(&app, settings);
    Ok(())
}

#[tauri::command]
pub async fn script_set_active<R: Runtime>(
    app: AppHandle<R>,
    name: Option<String>,
) -> Result<ScriptSettings, String> {
    if let Some(name) = &name {
        let dir = library_dir(&app)?;
        if !library::list(&dir).iter().any(|entry| &entry.name == name) {
            return Err("Not a script in the library.".to_string());
        }
    }
    let mut settings = load_settings(&app);
    settings.active = name;
    Ok(save_and_announce(&app, settings))
}

#[tauri::command]
pub async fn script_set_font_px<R: Runtime>(app: AppHandle<R>, font_px: u32) -> ScriptSettings {
    let mut settings = load_settings(&app);
    settings.font_px = font_px;
    save_and_announce(&app, settings)
}

#[tauri::command]
pub async fn script_set_speed<R: Runtime>(
    app: AppHandle<R>,
    speed_px_per_sec: u32,
) -> ScriptSettings {
    let mut settings = load_settings(&app);
    settings.speed_px_per_sec = speed_px_per_sec;
    save_and_announce(&app, settings)
}

/// The active script's name and Markdown, or `None` when no script is chosen.
#[tauri::command]
pub async fn script_get_active<R: Runtime>(
    app: AppHandle<R>,
) -> Result<Option<ActiveScript>, String> {
    let Some(name) = load_settings(&app).active else {
        return Ok(None);
    };
    let dir = library_dir(&app)?;
    read_active(&dir, name).map(Some)
}

fn read_active(dir: &Path, name: String) -> Result<ActiveScript, String> {
    let content = library::read(dir, &name)?;
    Ok(ActiveScript { name, content })
}
