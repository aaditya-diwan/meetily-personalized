//! Profiles and meeting context (Meeting Copilot Phase 5). Pure logic plus small file helpers.
//!
//! Profiles are `.md` files in `library/profiles/`, written in the app. Context files are
//! picked from the script library (`library/`). The selection (one profile plus files) is sent
//! to Claude once per session.

use crate::script::library::{self, ScriptEntry};
use serde::{Deserialize, Serialize};
use std::path::Path;

/// Profile plus context files, in bytes, that one meeting may send to Claude.
pub const MAX_CONTEXT_BYTES: u64 = 200 * 1024;
/// Sub-folder of the library that holds profiles.
pub const PROFILES_DIR: &str = "profiles";

/// What the next or current meeting sends to Claude.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Selection {
    /// Profile file name (`Sales.md`), if any.
    pub profile: Option<String>,
    /// Library file names, in the order picked.
    pub files: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ProfileSettings {
    pub default_profile: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ContextError {
    EmptyName,
    Exists,
    NotFound,
    TooLarge { bytes: u64, limit: u64 },
    Io,
}

impl ContextError {
    pub fn message(&self) -> String {
        match self {
            ContextError::EmptyName => "Give the profile a name.".to_string(),
            ContextError::Exists => "A profile with this name already exists.".to_string(),
            ContextError::NotFound => "That profile or file no longer exists.".to_string(),
            ContextError::TooLarge { bytes, limit } => format!(
                "Too much context: {} KB selected, the limit is {} KB.",
                bytes.div_ceil(1024),
                limit / 1024
            ),
            ContextError::Io => "The profile couldn't be saved.".to_string(),
        }
    }
}

/// The profile's name as shown in the app: the file name without `.md`.
pub fn display_name(file_name: &str) -> &str {
    match file_name.rfind('.') {
        Some(dot) if dot > 0 && library::is_markdown_file(Path::new(file_name)) => {
            &file_name[..dot]
        }
        _ => file_name,
    }
}

/// The file name for a new profile called `name`, or why it can't be created.
pub fn profile_file_name(name: &str, existing: &[String]) -> Result<String, ContextError> {
    let name = name.trim();
    if name.is_empty() {
        return Err(ContextError::EmptyName);
    }
    // Same cleaning as imported scripts; checked against `existing` here rather than numbered.
    // `library_name_for` keeps only the last path component, so slashes are replaced first.
    let name = name.replace(['/', '\\'], "-");
    let file_name = library::library_name_for(&format!("{name}.md"), &[]);
    if existing.iter().any(|e| e.eq_ignore_ascii_case(&file_name)) {
        return Err(ContextError::Exists);
    }
    Ok(file_name)
}

/// Keep only the profile and files that still exist; drop repeats, keep the order.
pub fn normalize(selection: Selection, profiles: &[String], files: &[String]) -> Selection {
    let profile = selection.profile.filter(|p| profiles.contains(p));
    let mut kept: Vec<String> = Vec::new();
    for file in selection.files {
        if files.contains(&file) && !kept.contains(&file) {
            kept.push(file);
        }
    }
    Selection {
        profile,
        files: kept,
    }
}

/// Total size of the selection, or `TooLarge` if it is over `MAX_CONTEXT_BYTES`.
pub fn check_size(
    selection: &Selection,
    profiles: &[ScriptEntry],
    files: &[ScriptEntry],
) -> Result<u64, ContextError> {
    let size_of = |entries: &[ScriptEntry], name: &str| {
        entries
            .iter()
            .find(|entry| entry.name == name)
            .map_or(0, |entry| entry.size_bytes)
    };
    let profile = selection
        .profile
        .as_deref()
        .map_or(0, |name| size_of(profiles, name));
    let bytes = profile
        + selection
            .files
            .iter()
            .map(|name| size_of(files, name))
            .sum::<u64>();
    if bytes > MAX_CONTEXT_BYTES {
        Err(ContextError::TooLarge {
            bytes,
            limit: MAX_CONTEXT_BYTES,
        })
    } else {
        Ok(bytes)
    }
}

/// The selection a new meeting starts with: the default profile (if it still exists), no files.
pub fn selection_for_new_meeting(settings: &ProfileSettings, profiles: &[String]) -> Selection {
    Selection {
        profile: settings
            .default_profile
            .clone()
            .filter(|p| profiles.contains(p)),
        files: Vec::new(),
    }
}

/// Settings and selection after the profile `name` was deleted.
pub fn after_profile_deleted(
    settings: ProfileSettings,
    selection: Selection,
    name: &str,
) -> (ProfileSettings, Selection) {
    let clear = |value: Option<String>| value.filter(|v| v != name);
    (
        ProfileSettings {
            default_profile: clear(settings.default_profile),
        },
        Selection {
            profile: clear(selection.profile),
            files: selection.files,
        },
    )
}

fn check_content(content: &str) -> Result<(), ContextError> {
    let bytes = content.len() as u64;
    if bytes > MAX_CONTEXT_BYTES {
        Err(ContextError::TooLarge {
            bytes,
            limit: MAX_CONTEXT_BYTES,
        })
    } else {
        Ok(())
    }
}

/// Create a new profile file in `dir` (created if missing). Returns its file name.
pub fn create_profile(dir: &Path, name: &str, content: &str) -> Result<String, ContextError> {
    check_content(content)?;
    let existing: Vec<String> = list_profiles(dir).into_iter().map(|e| e.name).collect();
    let file_name = profile_file_name(name, &existing)?;
    std::fs::create_dir_all(dir).map_err(|_| ContextError::Io)?;
    std::fs::write(dir.join(&file_name), content).map_err(|_| ContextError::Io)?;
    Ok(file_name)
}

/// Replace an existing profile's text.
pub fn save_profile(dir: &Path, file_name: &str, content: &str) -> Result<(), ContextError> {
    check_content(content)?;
    if !library::is_safe_library_name(file_name) || !dir.join(file_name).is_file() {
        return Err(ContextError::NotFound);
    }
    std::fs::write(dir.join(file_name), content).map_err(|_| ContextError::Io)
}

pub fn list_profiles(dir: &Path) -> Vec<ScriptEntry> {
    library::list(dir)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(name: &str, size_bytes: u64) -> ScriptEntry {
        ScriptEntry {
            name: name.to_string(),
            size_bytes,
        }
    }

    fn strings(values: &[&str]) -> Vec<String> {
        values.iter().map(|v| v.to_string()).collect()
    }

    #[test]
    fn profile_names_become_safe_unique_file_names() {
        let existing = strings(&["Sales.md"]);
        assert_eq!(
            profile_file_name("  Hiring  ", &existing),
            Ok("Hiring.md".to_string())
        );
        assert_eq!(
            profile_file_name("1:1 / weekly", &existing),
            Ok("1-1 - weekly.md".to_string())
        );
        assert_eq!(
            profile_file_name("sales", &existing),
            Err(ContextError::Exists)
        );
        assert_eq!(
            profile_file_name("   ", &existing),
            Err(ContextError::EmptyName)
        );
        assert_eq!(display_name("Hiring.md"), "Hiring");
        assert_eq!(display_name("Notes.markdown"), "Notes");
    }

    #[test]
    fn normalize_drops_missing_and_repeated_entries() {
        let selection = Selection {
            profile: Some("Gone.md".to_string()),
            files: strings(&["b.md", "missing.md", "a.md", "b.md"]),
        };
        let normalized = normalize(
            selection,
            &strings(&["Sales.md"]),
            &strings(&["a.md", "b.md"]),
        );
        assert_eq!(
            normalized,
            Selection {
                profile: None,
                files: strings(&["b.md", "a.md"]),
            }
        );
        let kept = normalize(
            Selection {
                profile: Some("Sales.md".to_string()),
                files: vec![],
            },
            &strings(&["Sales.md"]),
            &[],
        );
        assert_eq!(kept.profile.as_deref(), Some("Sales.md"));
    }

    #[test]
    fn size_check_counts_profile_and_files_against_the_limit() {
        let profiles = [entry("Sales.md", 10 * 1024)];
        let files = [
            entry("a.md", 100 * 1024),
            entry("b.md", 90 * 1024),
            entry("c.md", 1),
        ];
        let mut selection = Selection {
            profile: Some("Sales.md".to_string()),
            files: strings(&["a.md", "b.md"]),
        };
        assert_eq!(check_size(&selection, &profiles, &files), Ok(200 * 1024));
        selection.files.push("c.md".to_string());
        assert_eq!(
            check_size(&selection, &profiles, &files),
            Err(ContextError::TooLarge {
                bytes: 200 * 1024 + 1,
                limit: MAX_CONTEXT_BYTES
            })
        );
        assert_eq!(
            ContextError::TooLarge {
                bytes: 200 * 1024 + 1,
                limit: MAX_CONTEXT_BYTES
            }
            .message(),
            "Too much context: 201 KB selected, the limit is 200 KB."
        );
    }

    #[test]
    fn a_new_meeting_starts_with_the_default_profile_and_no_files() {
        let settings = ProfileSettings {
            default_profile: Some("Sales.md".to_string()),
        };
        assert_eq!(
            selection_for_new_meeting(&settings, &strings(&["Sales.md"])),
            Selection {
                profile: Some("Sales.md".to_string()),
                files: vec![],
            }
        );
        // A default that was deleted outside the app is ignored.
        assert_eq!(
            selection_for_new_meeting(&settings, &[]),
            Selection::default()
        );
        assert_eq!(
            selection_for_new_meeting(&ProfileSettings::default(), &strings(&["Sales.md"])),
            Selection::default()
        );
    }

    #[test]
    fn deleting_a_profile_clears_it_as_default_and_selection() {
        let settings = ProfileSettings {
            default_profile: Some("Sales.md".to_string()),
        };
        let selection = Selection {
            profile: Some("Sales.md".to_string()),
            files: strings(&["a.md"]),
        };
        let (settings_after, selection_after) =
            after_profile_deleted(settings.clone(), selection.clone(), "Sales.md");
        assert_eq!(settings_after.default_profile, None);
        assert_eq!(selection_after.profile, None);
        assert_eq!(selection_after.files, strings(&["a.md"]));
        // Deleting another profile changes nothing.
        assert_eq!(
            after_profile_deleted(settings.clone(), selection.clone(), "Hiring.md"),
            (settings, selection)
        );
    }

    #[test]
    fn profiles_are_created_saved_and_listed_in_their_folder() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join(PROFILES_DIR);
        let name = create_profile(&dir, "Sales", "Sell the plan.").unwrap();
        assert_eq!(name, "Sales.md");
        assert_eq!(
            std::fs::read_to_string(dir.join("Sales.md")).unwrap(),
            "Sell the plan."
        );
        assert_eq!(
            create_profile(&dir, "SALES", "x"),
            Err(ContextError::Exists)
        );

        save_profile(&dir, "Sales.md", "Updated.").unwrap();
        assert_eq!(
            std::fs::read_to_string(dir.join("Sales.md")).unwrap(),
            "Updated."
        );
        assert_eq!(
            save_profile(&dir, "Missing.md", "x"),
            Err(ContextError::NotFound)
        );
        assert_eq!(
            save_profile(&dir, "../escape.md", "x"),
            Err(ContextError::NotFound)
        );

        let too_big = "x".repeat(MAX_CONTEXT_BYTES as usize + 1);
        assert!(matches!(
            create_profile(&dir, "Big", &too_big),
            Err(ContextError::TooLarge { .. })
        ));
        assert!(matches!(
            save_profile(&dir, "Sales.md", &too_big),
            Err(ContextError::TooLarge { .. })
        ));
        assert_eq!(list_profiles(&dir), vec![entry("Sales.md", 8)]);
        // Profiles don't show up as scripts in the parent library folder.
        assert!(library::list(root.path()).is_empty());
    }
}
