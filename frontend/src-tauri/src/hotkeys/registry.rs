//! Registers overlay hotkeys with the OS and runs their actions (glue; logic is in `mod.rs`).
//!
//! Threading: the global-shortcut plugin calls our handler on the main thread while holding
//! its own lock, and `register`/`unregister` need the main thread. So the handler only copies
//! the shortcut and spawns a task, and everything that re-registers runs off the main thread
//! (async commands, spawned tasks). Startup registration runs once in `setup`.

use super::{
    classify_registration_error, duplicate_bindings, effective_bindings, parse_accelerator,
    registration_plan, HotkeyAction, HotkeyProblem, HotkeyScope, PlannedHotkey,
};
use crate::overlay::window as overlay;
use serde::Serialize;
use std::collections::BTreeMap;
use std::str::FromStr;
use std::sync::Mutex;
use tauri::{AppHandle, Emitter, Manager, Runtime};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};
use tauri_plugin_store::StoreExt;

const STORE_FILE: &str = "hotkeys.json";
const STORE_KEY: &str = "bindings";

/// Emitted to the overlay when one of its hotkeys is pressed. Payload: the action (snake_case).
pub const EVENT_OVERLAY_HOTKEY: &str = "overlay-hotkey";

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum HotkeyStatus {
    Active,
    /// Registered only while the overlay is visible.
    Inactive,
    Problem {
        message: String,
    },
}

#[derive(Default)]
pub struct HotkeyRegistry {
    registered: BTreeMap<HotkeyAction, Shortcut>,
    status: BTreeMap<HotkeyAction, HotkeyStatus>,
}

pub type HotkeyRegistryState = Mutex<HotkeyRegistry>;

#[derive(Debug, Clone, Serialize)]
pub struct HotkeyInfo {
    pub action: HotkeyAction,
    pub label: &'static str,
    pub scope: HotkeyScope,
    pub accelerator: String,
    pub default_accelerator: &'static str,
    pub status: HotkeyStatus,
}

fn load_saved<R: Runtime>(app: &AppHandle<R>) -> BTreeMap<HotkeyAction, String> {
    app.store(STORE_FILE)
        .ok()
        .and_then(|store| store.get(STORE_KEY))
        .and_then(|value| serde_json::from_value(value).ok())
        .unwrap_or_default()
}

fn save<R: Runtime>(app: &AppHandle<R>, saved: &BTreeMap<HotkeyAction, String>) {
    match (app.store(STORE_FILE), serde_json::to_value(saved)) {
        (Ok(store), Ok(value)) => store.set(STORE_KEY, value),
        _ => log::warn!("Hotkey settings could not be saved"),
    }
}

/// Bring OS registrations in line with the saved bindings and the overlay's visibility.
pub fn apply<R: Runtime>(app: &AppHandle<R>, overlay_visible: bool) {
    let Some(state) = app.try_state::<HotkeyRegistryState>() else {
        return;
    };
    let plan = registration_plan(&effective_bindings(&load_saved(app)), overlay_visible);
    let manager = app.global_shortcut();
    let mut registry = state
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());

    // Drop registrations that are no longer wanted, or whose accelerator changed.
    let stale: Vec<HotkeyAction> = registry
        .registered
        .iter()
        .filter(|(action, shortcut)| match plan.get(action) {
            Some(PlannedHotkey::Register(text)) => {
                Shortcut::from_str(text).ok() != Some(**shortcut)
            }
            _ => true,
        })
        .map(|(action, _)| *action)
        .collect();
    for action in stale {
        if let Some(shortcut) = registry.registered.remove(&action) {
            if let Err(error) = manager.unregister(shortcut) {
                log::warn!("Hotkey {:?} could not be unregistered: {}", action, error);
            }
        }
    }

    for (action, planned) in plan {
        let status = match planned {
            PlannedHotkey::Inactive => HotkeyStatus::Inactive,
            PlannedHotkey::Problem(problem) => HotkeyStatus::Problem {
                message: problem.message(),
            },
            PlannedHotkey::Register(_) if registry.registered.contains_key(&action) => {
                HotkeyStatus::Active
            }
            PlannedHotkey::Register(text) => match Shortcut::from_str(&text) {
                Err(error) => HotkeyStatus::Problem {
                    message: HotkeyProblem::Invalid(error.to_string()).message(),
                },
                Ok(shortcut) => match manager.register(shortcut) {
                    Ok(()) => {
                        registry.registered.insert(action, shortcut);
                        HotkeyStatus::Active
                    }
                    Err(error) => {
                        let problem = classify_registration_error(&error.to_string());
                        log::warn!(
                            "Hotkey {:?} ({}) not registered: {:?}",
                            action,
                            text,
                            problem
                        );
                        HotkeyStatus::Problem {
                            message: problem.message(),
                        }
                    }
                },
            },
        };
        registry.status.insert(action, status);
    }
}

/// The plugin's handler. Runs on the main thread inside the plugin's lock: only hand off.
pub fn on_shortcut<R: Runtime>(app: &AppHandle<R>, shortcut: &Shortcut, state: ShortcutState) {
    if state != ShortcutState::Pressed {
        return;
    }
    let app = app.clone();
    let shortcut = *shortcut;
    tauri::async_runtime::spawn(async move {
        let action = app.try_state::<HotkeyRegistryState>().and_then(|state| {
            let registry = state
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            registry
                .registered
                .iter()
                .find(|(_, registered)| **registered == shortcut)
                .map(|(action, _)| *action)
        });
        if let Some(action) = action {
            run_action(&app, action);
        }
    });
}

fn run_action<R: Runtime>(app: &AppHandle<R>, action: HotkeyAction) {
    let result = match action {
        HotkeyAction::ToggleOverlay => overlay::toggle_overlay(app),
        HotkeyAction::PanicHide => overlay::hide_overlay(app),
        HotkeyAction::ToggleTranscript => {
            crate::tray::toggle_recording(app);
            Ok(())
        }
        // The overlay also switches to the Suggestions tab for these (see `tabAfterHotkey`).
        HotkeyAction::Suggest => {
            tauri::async_runtime::spawn(crate::copilot::service::run_request(
                app.clone(),
                crate::copilot::prompt::Request::Suggest,
            ));
            notify_overlay(app, action)
        }
        HotkeyAction::OpenAsk => {
            crate::copilot::service::open_ask(app).and_then(|_| notify_overlay(app, action))
        }
        other => notify_overlay(app, other),
    };
    if let Err(error) = result {
        log::warn!("Hotkey action {:?} failed: {}", action, error);
    }
}

fn notify_overlay<R: Runtime>(app: &AppHandle<R>, action: HotkeyAction) -> Result<(), String> {
    app.emit_to(overlay::OVERLAY_LABEL, EVENT_OVERLAY_HOTKEY, action)
        .map_err(|e| e.to_string())
}

fn list<R: Runtime>(app: &AppHandle<R>) -> Vec<HotkeyInfo> {
    let bindings = effective_bindings(&load_saved(app));
    let status = app
        .try_state::<HotkeyRegistryState>()
        .map(|state| {
            state
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .status
                .clone()
        })
        .unwrap_or_default();
    HotkeyAction::ALL
        .iter()
        .map(|&action| HotkeyInfo {
            action,
            label: action.label(),
            scope: action.scope(),
            accelerator: bindings[&action].clone(),
            default_accelerator: action.default_accelerator(),
            status: status
                .get(&action)
                .cloned()
                .unwrap_or(HotkeyStatus::Inactive),
        })
        .collect()
}

#[tauri::command]
pub async fn hotkeys_list<R: Runtime>(app: AppHandle<R>) -> Vec<HotkeyInfo> {
    list(&app)
}

/// Change one binding. Rejects text that isn't a valid shortcut, or one another action uses.
#[tauri::command]
pub async fn hotkeys_set<R: Runtime>(
    app: AppHandle<R>,
    action: HotkeyAction,
    accelerator: String,
) -> Result<Vec<HotkeyInfo>, String> {
    let canonical = parse_accelerator(&accelerator)
        .map_err(|reason| HotkeyProblem::Invalid(reason).message())?
        .canonical();
    let mut saved = load_saved(&app);
    saved.insert(action, canonical);
    let clash = duplicate_bindings(&effective_bindings(&saved))
        .into_iter()
        .find(|(a, b)| *a == action || *b == action);
    if let Some((a, b)) = clash {
        let other = if a == action { b } else { a };
        return Err(HotkeyProblem::DuplicateOf(other).message());
    }
    save(&app, &saved);
    apply(&app, overlay::is_overlay_visible(&app));
    Ok(list(&app))
}

/// Reset one binding, or all of them when `action` is omitted, to the approved defaults.
#[tauri::command]
pub async fn hotkeys_reset<R: Runtime>(
    app: AppHandle<R>,
    action: Option<HotkeyAction>,
) -> Vec<HotkeyInfo> {
    let mut saved = load_saved(&app);
    match action {
        Some(action) => {
            saved.remove(&action);
        }
        None => saved.clear(),
    }
    save(&app, &saved);
    apply(&app, overlay::is_overlay_visible(&app));
    list(&app)
}
