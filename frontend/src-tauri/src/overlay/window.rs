//! Overlay window lifecycle and Tauri commands (glue).

use super::geometry::{place_overlay, MonitorArea, Rect};
use super::native;
use super::settings::OverlaySettings;
use super::{protection_status_from_affinity, ProtectionStatus};
use serde::Serialize;
use tauri::{
    AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, Runtime, WebviewUrl,
    WebviewWindow, WebviewWindowBuilder, WindowEvent,
};
use tauri_plugin_store::StoreExt;

pub const OVERLAY_LABEL: &str = "overlay";
const STORE_FILE: &str = "overlay.json";
const STORE_KEY: &str = "settings";

/// Emitted to every window when the overlay is shown or hidden. Payload: `bool` (visible).
pub const EVENT_VISIBILITY: &str = "overlay-visibility-changed";
/// Emitted to the overlay when opacity or font size change. Payload: `OverlaySettings`.
pub const EVENT_SETTINGS: &str = "overlay-settings-changed";

#[derive(Debug, Clone, Serialize)]
pub struct OverlayState {
    pub visible: bool,
    pub protection: ProtectionStatus,
    pub settings: OverlaySettings,
}

pub fn load_settings<R: Runtime>(app: &AppHandle<R>) -> OverlaySettings {
    app.store(STORE_FILE)
        .ok()
        .and_then(|store| store.get(STORE_KEY))
        .and_then(|value| serde_json::from_value::<OverlaySettings>(value).ok())
        .unwrap_or_default()
        .normalized()
}

fn save_settings<R: Runtime>(app: &AppHandle<R>, settings: &OverlaySettings) {
    match (app.store(STORE_FILE), serde_json::to_value(settings)) {
        // The store saves itself shortly after `set` (100 ms debounce).
        (Ok(store), Ok(value)) => store.set(STORE_KEY, value),
        _ => log::warn!("Overlay settings could not be saved"),
    }
}

fn current_monitors<R: Runtime>(app: &AppHandle<R>) -> (Vec<MonitorArea>, usize, f64) {
    let monitors = app.available_monitors().unwrap_or_default();
    let primary = app.primary_monitor().ok().flatten();
    let primary_index = primary
        .as_ref()
        .and_then(|p| monitors.iter().position(|m| m.position() == p.position()))
        .unwrap_or(0);
    let scale = primary.as_ref().map(|p| p.scale_factor()).unwrap_or(1.0);
    let areas = monitors
        .iter()
        .map(|m| {
            let area = m.work_area();
            MonitorArea {
                x: area.position.x,
                y: area.position.y,
                width: area.size.width,
                height: area.size.height,
            }
        })
        .collect();
    (areas, primary_index, scale)
}

/// Move the overlay to its saved place, clamped to the monitors that exist now.
fn restore_geometry<R: Runtime>(app: &AppHandle<R>, window: &WebviewWindow<R>) {
    let (monitors, primary, scale) = current_monitors(app);
    let rect = place_overlay(load_settings(app).rect, &monitors, primary, scale);
    let _ = window.set_size(PhysicalSize::new(rect.width, rect.height));
    let _ = window.set_position(PhysicalPosition::new(rect.x, rect.y));
}

fn remember_geometry<R: Runtime>(window: &tauri::Window<R>) {
    let (Ok(position), Ok(size)) = (window.outer_position(), window.outer_size()) else {
        return;
    };
    let app = window.app_handle();
    let mut settings = load_settings(app);
    let rect = Rect {
        x: position.x,
        y: position.y,
        width: size.width,
        height: size.height,
    };
    if settings.rect != Some(rect) {
        settings.rect = Some(rect);
        save_settings(app, &settings);
    }
}

/// Create the overlay window, hidden. Called once at startup.
pub fn create_overlay<R: Runtime>(app: &AppHandle<R>) -> tauri::Result<WebviewWindow<R>> {
    if let Some(window) = app.get_webview_window(OVERLAY_LABEL) {
        return Ok(window);
    }
    let window = WebviewWindowBuilder::new(app, OVERLAY_LABEL, WebviewUrl::App("overlay".into()))
        .title("Copilot overlay")
        .visible(false)
        .focused(false)
        .focusable(false)
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .content_protected(true)
        .resizable(true)
        .build()?;

    if let Err(error) = native::apply_overlay_styles(&window) {
        log::warn!("Overlay window styles not applied: {}", error);
    }
    restore_geometry(app, &window);

    window.on_window_event({
        let window = window.as_ref().window();
        move |event| {
            if matches!(event, WindowEvent::Moved(_) | WindowEvent::Resized(_)) {
                remember_geometry(&window);
            }
        }
    });
    Ok(window)
}

fn overlay<R: Runtime>(app: &AppHandle<R>) -> Result<WebviewWindow<R>, String> {
    app.get_webview_window(OVERLAY_LABEL)
        .ok_or_else(|| "The overlay window is not available".to_string())
}

pub fn is_overlay_visible<R: Runtime>(app: &AppHandle<R>) -> bool {
    app.get_webview_window(OVERLAY_LABEL)
        .map(|window| native::is_visible(&window))
        .unwrap_or(false)
}

fn after_visibility_change<R: Runtime>(app: &AppHandle<R>, visible: bool) {
    crate::hotkeys::registry::apply(app, visible);
    let _ = app.emit(EVENT_VISIBILITY, visible);
}

pub fn show_overlay<R: Runtime>(app: &AppHandle<R>) -> Result<(), String> {
    let window = overlay(app)?;
    // Monitors may have changed while it was hidden.
    restore_geometry(app, &window);
    native::show_without_focus(&window)?;
    after_visibility_change(app, true);
    Ok(())
}

pub fn hide_overlay<R: Runtime>(app: &AppHandle<R>) -> Result<(), String> {
    let window = overlay(app)?;
    native::hide(&window)?;
    after_visibility_change(app, false);
    Ok(())
}

/// Show the overlay and let it take keyboard focus for typing (the Ask box). Returns the
/// window that had focus before.
pub fn begin_text_input<R: Runtime>(app: &AppHandle<R>) -> Result<Option<isize>, String> {
    if !is_overlay_visible(app) {
        show_overlay(app)?;
    }
    let window = overlay(app)?;
    let previous = native::begin_text_input(&window);
    let _ = window.set_focus();
    Ok(previous)
}

/// Make the overlay non-activating again and give focus back to `previous`.
pub fn end_text_input<R: Runtime>(app: &AppHandle<R>, previous: Option<isize>) {
    if let Ok(window) = overlay(app) {
        native::end_text_input(&window, previous);
    }
}

pub fn toggle_overlay<R: Runtime>(app: &AppHandle<R>) -> Result<(), String> {
    if is_overlay_visible(app) {
        hide_overlay(app)
    } else {
        show_overlay(app)
    }
}

fn protection<R: Runtime>(app: &AppHandle<R>) -> ProtectionStatus {
    app.get_webview_window(OVERLAY_LABEL)
        .and_then(|window| native::display_affinity(&window))
        .map(protection_status_from_affinity)
        .unwrap_or(ProtectionStatus::Unknown)
}

// Async: these re-register hotkeys, which must not run on the main thread (see hotkeys::registry).
#[tauri::command]
pub async fn overlay_show<R: Runtime>(app: AppHandle<R>) -> Result<(), String> {
    show_overlay(&app)
}

#[tauri::command]
pub async fn overlay_hide<R: Runtime>(app: AppHandle<R>) -> Result<(), String> {
    hide_overlay(&app)
}

#[tauri::command]
pub async fn overlay_toggle<R: Runtime>(app: AppHandle<R>) -> Result<(), String> {
    toggle_overlay(&app)
}

#[tauri::command]
pub fn overlay_get_state<R: Runtime>(app: AppHandle<R>) -> OverlayState {
    OverlayState {
        visible: is_overlay_visible(&app),
        protection: protection(&app),
        settings: load_settings(&app),
    }
}

fn update_settings<R: Runtime>(
    app: &AppHandle<R>,
    change: impl FnOnce(&mut OverlaySettings),
) -> OverlaySettings {
    let mut settings = load_settings(app);
    change(&mut settings);
    let settings = settings.normalized();
    save_settings(app, &settings);
    let _ = app.emit_to(OVERLAY_LABEL, EVENT_SETTINGS, &settings);
    settings
}

#[tauri::command]
pub fn overlay_set_opacity<R: Runtime>(app: AppHandle<R>, opacity: f64) -> OverlaySettings {
    update_settings(&app, |s| s.opacity = opacity)
}

#[tauri::command]
pub fn overlay_set_font_px<R: Runtime>(app: AppHandle<R>, font_px: u32) -> OverlaySettings {
    update_settings(&app, |s| s.font_px = font_px)
}

/// Forget the saved position and size and go back to the default top-right placement.
#[tauri::command]
pub fn overlay_reset_position<R: Runtime>(app: AppHandle<R>) -> Result<(), String> {
    update_settings(&app, |s| s.rect = None);
    let window = overlay(&app)?;
    restore_geometry(&app, &window);
    Ok(())
}
