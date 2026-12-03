//! Overlay hotkeys: actions, approved defaults, accelerator parsing and conflict reporting.
//!
//! Pure logic only. Registration with the OS lives in `registry.rs`.

pub mod registry;

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Something a hotkey does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HotkeyAction {
    ToggleOverlay,
    PanicHide,
    TabSuggestions,
    TabScript,
    TabTranscript,
    NextTab,
    PreviousTab,
    ToggleTranscript,
    Suggest,
    OpenAsk,
    ScriptAutoScroll,
    ScriptSpeedUp,
    ScriptSpeedDown,
    ScriptScrollUp,
    ScriptScrollDown,
    ScriptNextHeading,
    ScriptPreviousHeading,
}

/// When a hotkey is registered with the OS.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum HotkeyScope {
    /// Always registered.
    Always,
    /// Registered only while the overlay is visible, so the keys work normally elsewhere.
    OverlayVisible,
}

impl HotkeyAction {
    pub const ALL: [HotkeyAction; 17] = [
        HotkeyAction::ToggleOverlay,
        HotkeyAction::PanicHide,
        HotkeyAction::TabSuggestions,
        HotkeyAction::TabScript,
        HotkeyAction::TabTranscript,
        HotkeyAction::NextTab,
        HotkeyAction::PreviousTab,
        HotkeyAction::ToggleTranscript,
        HotkeyAction::Suggest,
        HotkeyAction::OpenAsk,
        HotkeyAction::ScriptAutoScroll,
        HotkeyAction::ScriptSpeedUp,
        HotkeyAction::ScriptSpeedDown,
        HotkeyAction::ScriptScrollUp,
        HotkeyAction::ScriptScrollDown,
        HotkeyAction::ScriptNextHeading,
        HotkeyAction::ScriptPreviousHeading,
    ];

    pub fn scope(self) -> HotkeyScope {
        match self {
            HotkeyAction::ToggleOverlay | HotkeyAction::PanicHide => HotkeyScope::Always,
            _ => HotkeyScope::OverlayVisible,
        }
    }

    /// The approved default accelerator (Phase 1 decisions log).
    pub fn default_accelerator(self) -> &'static str {
        match self {
            HotkeyAction::ToggleOverlay => "Ctrl+Alt+O",
            HotkeyAction::PanicHide => "Ctrl+Alt+X",
            HotkeyAction::TabSuggestions => "Ctrl+Alt+1",
            HotkeyAction::TabScript => "Ctrl+Alt+2",
            HotkeyAction::TabTranscript => "Ctrl+Alt+3",
            HotkeyAction::NextTab => "Ctrl+Alt+Right",
            HotkeyAction::PreviousTab => "Ctrl+Alt+Left",
            HotkeyAction::ToggleTranscript => "Ctrl+Alt+R",
            HotkeyAction::Suggest => "Ctrl+Alt+S",
            HotkeyAction::OpenAsk => "Ctrl+Alt+A",
            HotkeyAction::ScriptAutoScroll => "Ctrl+Alt+P",
            HotkeyAction::ScriptSpeedUp => "Ctrl+Alt+=",
            HotkeyAction::ScriptSpeedDown => "Ctrl+Alt+-",
            HotkeyAction::ScriptScrollUp => "Ctrl+Alt+Up",
            HotkeyAction::ScriptScrollDown => "Ctrl+Alt+Down",
            HotkeyAction::ScriptNextHeading => "Ctrl+Alt+PageDown",
            HotkeyAction::ScriptPreviousHeading => "Ctrl+Alt+PageUp",
        }
    }

    /// The name shown in settings.
    pub fn label(self) -> &'static str {
        match self {
            HotkeyAction::ToggleOverlay => "Show / hide overlay",
            HotkeyAction::PanicHide => "Panic-hide",
            HotkeyAction::TabSuggestions => "Suggestions tab",
            HotkeyAction::TabScript => "Script tab",
            HotkeyAction::TabTranscript => "Transcript tab",
            HotkeyAction::NextTab => "Next tab",
            HotkeyAction::PreviousTab => "Previous tab",
            HotkeyAction::ToggleTranscript => "Start / stop transcript",
            HotkeyAction::Suggest => "Suggest",
            HotkeyAction::OpenAsk => "Open ask box",
            HotkeyAction::ScriptAutoScroll => "Script: auto-scroll on/off",
            HotkeyAction::ScriptSpeedUp => "Script: speed up",
            HotkeyAction::ScriptSpeedDown => "Script: speed down",
            HotkeyAction::ScriptScrollUp => "Script: scroll up",
            HotkeyAction::ScriptScrollDown => "Script: scroll down",
            HotkeyAction::ScriptNextHeading => "Script: next heading",
            HotkeyAction::ScriptPreviousHeading => "Script: previous heading",
        }
    }
}

/// A parsed, canonical accelerator: modifiers in a fixed order, then one key.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Accelerator {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub super_key: bool,
    pub key: String,
}

impl Accelerator {
    /// Canonical text, e.g. `Ctrl+Alt+PageDown`. This is also the format the
    /// global-shortcut plugin parses.
    pub fn canonical(&self) -> String {
        let mut parts = Vec::with_capacity(5);
        if self.ctrl {
            parts.push("Ctrl");
        }
        if self.alt {
            parts.push("Alt");
        }
        if self.shift {
            parts.push("Shift");
        }
        if self.super_key {
            parts.push("Super");
        }
        parts.push(&self.key);
        parts.join("+")
    }
}

/// Parse user text such as `ctrl + alt + o` or `Alt+Control+PgDn`.
///
/// Requires at least one modifier and exactly one main key, so a binding can't swallow a
/// plain letter that people type in other apps.
pub fn parse_accelerator(text: &str) -> Result<Accelerator, String> {
    let mut accelerator = Accelerator {
        ctrl: false,
        alt: false,
        shift: false,
        super_key: false,
        key: String::new(),
    };
    if text.trim().is_empty() {
        return Err("it is empty".to_string());
    }
    for token in text.split('+').map(str::trim) {
        if token.is_empty() {
            return Err("it has an empty part".to_string());
        }
        let flag = match token.to_ascii_lowercase().as_str() {
            "ctrl" | "control" => &mut accelerator.ctrl,
            "alt" | "option" => &mut accelerator.alt,
            "shift" => &mut accelerator.shift,
            "win" | "super" | "meta" | "cmd" | "command" => &mut accelerator.super_key,
            _ => {
                if !accelerator.key.is_empty() {
                    return Err("it has more than one main key".to_string());
                }
                accelerator.key = canonical_key(token)
                    .ok_or_else(|| format!("\"{token}\" is not a supported key"))?;
                continue;
            }
        };
        *flag = true;
    }
    if accelerator.key.is_empty() {
        return Err("it has no main key".to_string());
    }
    if !(accelerator.ctrl || accelerator.alt || accelerator.super_key) {
        return Err("it needs Ctrl, Alt or Win, so it doesn't block normal typing".to_string());
    }
    Ok(accelerator)
}

/// Canonical name for a main key, or `None` if it isn't supported.
fn canonical_key(token: &str) -> Option<String> {
    let lower = token.to_ascii_lowercase();
    let named = match lower.as_str() {
        "up" | "arrowup" => "Up",
        "down" | "arrowdown" => "Down",
        "left" | "arrowleft" => "Left",
        "right" | "arrowright" => "Right",
        "pageup" | "pgup" => "PageUp",
        "pagedown" | "pgdn" => "PageDown",
        "home" => "Home",
        "end" => "End",
        "insert" | "ins" => "Insert",
        "delete" | "del" => "Delete",
        "space" => "Space",
        "=" | "equal" | "plus" => "=",
        "-" | "minus" => "-",
        _ => "",
    };
    if !named.is_empty() {
        return Some(named.to_string());
    }
    let mut chars = token.chars();
    if let (Some(c), None) = (chars.next(), chars.next()) {
        if c.is_ascii_alphanumeric() {
            return Some(c.to_ascii_uppercase().to_string());
        }
        return None;
    }
    if let Some(number) = lower.strip_prefix('f') {
        if let Ok(n) = number.parse::<u8>() {
            if (1..=24).contains(&n) {
                return Some(format!("F{n}"));
            }
        }
    }
    None
}

/// The bindings in effect: the user's saved bindings, with defaults for anything missing or
/// unreadable.
pub fn effective_bindings(
    saved: &BTreeMap<HotkeyAction, String>,
) -> BTreeMap<HotkeyAction, String> {
    HotkeyAction::ALL
        .iter()
        .map(|&action| {
            let accelerator = saved
                .get(&action)
                .and_then(|text| parse_accelerator(text).ok())
                .map(|a| a.canonical())
                .unwrap_or_else(|| action.default_accelerator().to_string());
            (action, accelerator)
        })
        .collect()
}

/// Actions whose accelerator is also bound to an earlier action, paired with that action.
pub fn duplicate_bindings(
    bindings: &BTreeMap<HotkeyAction, String>,
) -> Vec<(HotkeyAction, HotkeyAction)> {
    let mut first_owner: BTreeMap<&str, HotkeyAction> = BTreeMap::new();
    let mut duplicates = Vec::new();
    // Walk in `ALL` order so "earlier" means the order shown in settings.
    for action in HotkeyAction::ALL {
        let Some(accelerator) = bindings.get(&action) else {
            continue;
        };
        match first_owner.get(accelerator.as_str()) {
            Some(&owner) => duplicates.push((action, owner)),
            None => {
                first_owner.insert(accelerator, action);
            }
        }
    }
    duplicates
}

/// Why a hotkey isn't active, in words for the settings page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", content = "detail", rename_all = "snake_case")]
pub enum HotkeyProblem {
    Invalid(String),
    DuplicateOf(HotkeyAction),
    TakenByAnotherApp,
    Os(String),
}

impl HotkeyProblem {
    pub fn message(&self) -> String {
        match self {
            HotkeyProblem::Invalid(reason) => format!("Not a valid shortcut: {reason}."),
            HotkeyProblem::DuplicateOf(action) => {
                format!("Already used by \"{}\".", action.label())
            }
            HotkeyProblem::TakenByAnotherApp => {
                "Another app is already using this shortcut. Pick a different one.".to_string()
            }
            HotkeyProblem::Os(reason) => format!("Windows refused the shortcut: {reason}."),
        }
    }
}

/// What to do with one binding right now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlannedHotkey {
    /// Register this accelerator with the OS.
    Register(String),
    /// Valid, but not registered now (its scope says the overlay must be visible).
    Inactive,
    /// Can't be registered; settings shows why.
    Problem(HotkeyProblem),
}

/// Decide, for every action, whether to register it given the overlay's visibility.
/// A duplicate is never registered; the earlier action keeps the accelerator.
pub fn registration_plan(
    bindings: &BTreeMap<HotkeyAction, String>,
    overlay_visible: bool,
) -> BTreeMap<HotkeyAction, PlannedHotkey> {
    let duplicates: BTreeMap<HotkeyAction, HotkeyAction> =
        duplicate_bindings(bindings).into_iter().collect();
    bindings
        .iter()
        .map(|(&action, accelerator)| {
            let plan = if let Some(&owner) = duplicates.get(&action) {
                PlannedHotkey::Problem(HotkeyProblem::DuplicateOf(owner))
            } else if let Err(reason) = parse_accelerator(accelerator) {
                PlannedHotkey::Problem(HotkeyProblem::Invalid(reason))
            } else if overlay_visible || action.scope() == HotkeyScope::Always {
                PlannedHotkey::Register(accelerator.clone())
            } else {
                PlannedHotkey::Inactive
            };
            (action, plan)
        })
        .collect()
}

/// Turn the global-shortcut plugin's error text into a problem settings can explain.
pub fn classify_registration_error(message: &str) -> HotkeyProblem {
    // global-hotkey maps ERROR_HOTKEY_ALREADY_REGISTERED to this text.
    if message.starts_with("HotKey already registered") {
        HotkeyProblem::TakenByAnotherApp
    } else {
        HotkeyProblem::Os(message.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hidden_overlay_registers_only_the_always_scope() {
        let bindings = effective_bindings(&BTreeMap::new());
        let hidden = registration_plan(&bindings, false);
        assert_eq!(hidden.len(), HotkeyAction::ALL.len());
        assert_eq!(
            hidden[&HotkeyAction::ToggleOverlay],
            PlannedHotkey::Register("Ctrl+Alt+O".into())
        );
        assert_eq!(
            hidden[&HotkeyAction::PanicHide],
            PlannedHotkey::Register("Ctrl+Alt+X".into())
        );
        assert_eq!(hidden[&HotkeyAction::Suggest], PlannedHotkey::Inactive);

        let visible = registration_plan(&bindings, true);
        assert!(visible
            .values()
            .all(|plan| matches!(plan, PlannedHotkey::Register(_))));
    }

    #[test]
    fn a_duplicate_binding_is_not_registered() {
        let mut saved = BTreeMap::new();
        saved.insert(HotkeyAction::Suggest, "Ctrl+Alt+X".to_string());
        let plan = registration_plan(&effective_bindings(&saved), true);
        assert_eq!(
            plan[&HotkeyAction::Suggest],
            PlannedHotkey::Problem(HotkeyProblem::DuplicateOf(HotkeyAction::PanicHide))
        );
        assert_eq!(
            plan[&HotkeyAction::PanicHide],
            PlannedHotkey::Register("Ctrl+Alt+X".into())
        );
        // Even while hidden the duplicate is reported, so settings always shows it.
        let hidden = registration_plan(&effective_bindings(&saved), false);
        assert_eq!(
            hidden[&HotkeyAction::Suggest],
            PlannedHotkey::Problem(HotkeyProblem::DuplicateOf(HotkeyAction::PanicHide))
        );
    }

    #[test]
    fn registration_errors_are_classified() {
        // The plugin reports global-hotkey's error as text.
        assert_eq!(
            classify_registration_error(
                "HotKey already registered: HotKey { mods: Modifiers(CONTROL | ALT), key: KeyO, id: 1 }"
            ),
            HotkeyProblem::TakenByAnotherApp
        );
        assert_eq!(
            classify_registration_error("Unable to register hotkey: Unknown VKCode for F24"),
            HotkeyProblem::Os("Unable to register hotkey: Unknown VKCode for F24".into())
        );
    }

    #[test]
    fn defaults_match_the_approved_set() {
        use HotkeyAction::*;
        let expected = [
            (ToggleOverlay, "Ctrl+Alt+O"),
            (PanicHide, "Ctrl+Alt+X"),
            (TabSuggestions, "Ctrl+Alt+1"),
            (TabScript, "Ctrl+Alt+2"),
            (TabTranscript, "Ctrl+Alt+3"),
            (NextTab, "Ctrl+Alt+Right"),
            (PreviousTab, "Ctrl+Alt+Left"),
            (ToggleTranscript, "Ctrl+Alt+R"),
            (Suggest, "Ctrl+Alt+S"),
            (OpenAsk, "Ctrl+Alt+A"),
            (ScriptAutoScroll, "Ctrl+Alt+P"),
            (ScriptSpeedUp, "Ctrl+Alt+="),
            (ScriptSpeedDown, "Ctrl+Alt+-"),
            (ScriptScrollUp, "Ctrl+Alt+Up"),
            (ScriptScrollDown, "Ctrl+Alt+Down"),
            (ScriptNextHeading, "Ctrl+Alt+PageDown"),
            (ScriptPreviousHeading, "Ctrl+Alt+PageUp"),
        ];
        assert_eq!(expected.len(), HotkeyAction::ALL.len());
        for (action, accelerator) in expected {
            assert_eq!(action.default_accelerator(), accelerator, "{action:?}");
            // Every default is already canonical.
            assert_eq!(
                parse_accelerator(accelerator).unwrap().canonical(),
                accelerator
            );
        }
        let defaults = effective_bindings(&BTreeMap::new());
        assert!(duplicate_bindings(&defaults).is_empty());
    }

    #[test]
    fn only_show_hide_and_panic_hide_are_always_registered() {
        for action in HotkeyAction::ALL {
            let expected = match action {
                HotkeyAction::ToggleOverlay | HotkeyAction::PanicHide => HotkeyScope::Always,
                _ => HotkeyScope::OverlayVisible,
            };
            assert_eq!(action.scope(), expected, "{action:?}");
        }
    }

    #[test]
    fn parsing_accepts_loose_text_and_produces_canonical_form() {
        let cases = [
            ("ctrl + alt + o", "Ctrl+Alt+O"),
            ("Alt+Control+PgDn", "Ctrl+Alt+PageDown"),
            ("shift+ctrl+ArrowRight", "Ctrl+Shift+Right"),
            ("Win+Shift+f5", "Shift+Super+F5"),
            ("Ctrl+Alt+Plus", "Ctrl+Alt+="),
            ("Ctrl+Alt+Minus", "Ctrl+Alt+-"),
            ("CTRL+ALT+Space", "Ctrl+Alt+Space"),
        ];
        for (text, canonical) in cases {
            assert_eq!(
                parse_accelerator(text).map(|a| a.canonical()),
                Ok(canonical.to_string()),
                "{text}"
            );
        }
    }

    #[test]
    fn parsing_rejects_bindings_that_would_break_typing() {
        for text in [
            "",
            "O",
            "Shift+O",
            "Ctrl+Alt",
            "Ctrl+Alt+O+P",
            "Ctrl+Alt+Ö",
            "Ctrl++O",
        ] {
            assert!(
                parse_accelerator(text).is_err(),
                "{text:?} should be rejected"
            );
        }
    }

    #[test]
    fn saved_bindings_override_defaults_and_bad_ones_fall_back() {
        let mut saved = BTreeMap::new();
        saved.insert(HotkeyAction::Suggest, "ctrl+shift+s".to_string());
        saved.insert(HotkeyAction::OpenAsk, "nonsense".to_string());
        let bindings = effective_bindings(&saved);
        assert_eq!(bindings.len(), HotkeyAction::ALL.len());
        assert_eq!(bindings[&HotkeyAction::Suggest], "Ctrl+Shift+S");
        assert_eq!(bindings[&HotkeyAction::OpenAsk], "Ctrl+Alt+A");
        assert_eq!(bindings[&HotkeyAction::PanicHide], "Ctrl+Alt+X");
    }

    #[test]
    fn duplicates_are_reported_against_the_earlier_action() {
        let mut saved = BTreeMap::new();
        saved.insert(HotkeyAction::Suggest, "Ctrl+Alt+X".to_string());
        let bindings = effective_bindings(&saved);
        assert_eq!(
            duplicate_bindings(&bindings),
            vec![(HotkeyAction::Suggest, HotkeyAction::PanicHide)]
        );
    }

    #[test]
    fn canonical_forms_are_understood_by_the_global_shortcut_plugin() {
        use std::str::FromStr;
        use tauri_plugin_global_shortcut::Shortcut;
        let extra = [
            "Shift+Super+F5",
            "Ctrl+Alt+Space",
            "Ctrl+Alt+Home",
            "Ctrl+Alt+Delete",
            "Ctrl+Alt+F24",
        ];
        let defaults = HotkeyAction::ALL.map(HotkeyAction::default_accelerator);
        for text in defaults.iter().copied().chain(extra) {
            let ours = parse_accelerator(text).unwrap().canonical();
            assert!(Shortcut::from_str(&ours).is_ok(), "plugin rejects {ours}");
        }
    }

    #[test]
    fn problems_explain_themselves() {
        assert_eq!(
            HotkeyProblem::TakenByAnotherApp.message(),
            "Another app is already using this shortcut. Pick a different one."
        );
        assert_eq!(
            HotkeyProblem::DuplicateOf(HotkeyAction::PanicHide).message(),
            "Already used by \"Panic-hide\"."
        );
        assert_eq!(
            HotkeyProblem::Invalid("needs a modifier".into()).message(),
            "Not a valid shortcut: needs a modifier."
        );
        assert_eq!(
            HotkeyProblem::Os("access denied".into()).message(),
            "Windows refused the shortcut: access denied."
        );
    }
}
