//! The script library: Markdown files copied into the app-data `library` folder.
//!
//! Every function takes the library folder as a parameter so it can be tested on a temporary
//! directory. Script contents are never logged.

use serde::{Deserialize, Serialize};
use std::path::Path;

/// Largest script accepted, in bytes. A 10-page script is ~30 KB; this leaves lots of room.
pub const MAX_SCRIPT_BYTES: u64 = 2 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ScriptEntry {
    pub name: String,
    pub size_bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ImportError {
    NotMarkdown,
    TooLarge(u64),
    NotText,
    Io(String),
}

impl ImportError {
    pub fn message(&self) -> String {
        match self {
            ImportError::NotMarkdown => {
                "Only Markdown files (.md, .markdown) can be imported.".to_string()
            }
            ImportError::TooLarge(bytes) => format!(
                "The file is too large ({:.1} MB). Scripts can be up to {} MB.",
                *bytes as f64 / (1024.0 * 1024.0),
                MAX_SCRIPT_BYTES / (1024 * 1024)
            ),
            ImportError::NotText => "The file isn't UTF-8 text.".to_string(),
            ImportError::Io(reason) => format!("The file couldn't be copied: {reason}"),
        }
    }
}

/// `.md` or `.markdown`, any case.
pub fn is_markdown_file(path: &Path) -> bool {
    path.file_stem().is_some_and(|stem| !stem.is_empty())
        && path.extension().is_some_and(|ext| {
            let ext = ext.to_string_lossy();
            ext.eq_ignore_ascii_case("md") || ext.eq_ignore_ascii_case("markdown")
        })
}

/// A name that refers to a file directly inside the library: no folders, no `..`, no hidden
/// files, a Markdown extension.
pub fn is_safe_library_name(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with('.')
        && !name
            .chars()
            .any(|c| c.is_control() || matches!(c, '/' | '\\' | ':'))
        && is_markdown_file(Path::new(name))
}

/// Split `Talk.md` into (`Talk`, `.md`).
fn split_extension(name: &str) -> (&str, &str) {
    match name.rfind('.') {
        Some(dot) if dot > 0 => name.split_at(dot),
        _ => (name, ""),
    }
}

/// The library file name for an imported file: Windows-safe, Markdown extension kept, and
/// numbered (`Talk (2).md`) when the name is already taken.
pub fn library_name_for(source_file_name: &str, existing: &[String]) -> String {
    // Only the final path component, in case a full path was passed.
    let file_name = source_file_name
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(source_file_name);
    let (stem, extension) = split_extension(file_name);
    let extension = if is_markdown_file(Path::new(&format!("x{extension}"))) {
        extension
    } else {
        ".md"
    };
    let cleaned: String = stem
        .chars()
        .map(|c| {
            if c.is_control() || matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') {
                '-'
            } else {
                c
            }
        })
        .collect();
    let cleaned = cleaned.trim_matches(|c: char| c.is_whitespace() || c == '.');
    let stem = if cleaned.is_empty() {
        "Script"
    } else {
        cleaned
    };

    let taken = |candidate: &str| existing.iter().any(|e| e.eq_ignore_ascii_case(candidate));
    let mut candidate = format!("{stem}{extension}");
    let mut number = 2;
    while taken(&candidate) {
        candidate = format!("{stem} ({number}){extension}");
        number += 1;
    }
    candidate
}

/// Copy `source` into the library folder `dir` (created if missing). Returns the new name.
pub fn import_into(dir: &Path, source: &Path) -> Result<String, ImportError> {
    if !is_markdown_file(source) {
        return Err(ImportError::NotMarkdown);
    }
    let io = |e: std::io::Error| ImportError::Io(e.to_string());
    let size = std::fs::metadata(source).map_err(io)?.len();
    if size > MAX_SCRIPT_BYTES {
        return Err(ImportError::TooLarge(size));
    }
    let bytes = std::fs::read(source).map_err(io)?;
    let text = String::from_utf8(bytes).map_err(|_| ImportError::NotText)?;

    std::fs::create_dir_all(dir).map_err(io)?;
    let existing: Vec<String> = list(dir).into_iter().map(|e| e.name).collect();
    let source_name = source
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let name = library_name_for(&source_name, &existing);
    std::fs::write(dir.join(&name), text).map_err(io)?;
    Ok(name)
}

/// The scripts in the library, sorted by name (case-insensitive).
pub fn list(dir: &Path) -> Vec<ScriptEntry> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut scripts: Vec<ScriptEntry> = entries
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let metadata = entry.metadata().ok()?;
            let name = entry.file_name().into_string().ok()?;
            (metadata.is_file() && is_safe_library_name(&name)).then_some(ScriptEntry {
                name,
                size_bytes: metadata.len(),
            })
        })
        .collect();
    scripts.sort_by_key(|entry| entry.name.to_lowercase());
    scripts
}

fn checked_path(dir: &Path, name: &str) -> Result<std::path::PathBuf, String> {
    if is_safe_library_name(name) {
        Ok(dir.join(name))
    } else {
        Err("Not a script in the library.".to_string())
    }
}

pub fn read(dir: &Path, name: &str) -> Result<String, String> {
    std::fs::read_to_string(checked_path(dir, name)?)
        .map_err(|_| "The script couldn't be read.".to_string())
}

pub fn delete(dir: &Path, name: &str) -> Result<(), String> {
    std::fs::remove_file(checked_path(dir, name)?)
        .map_err(|_| "The script couldn't be deleted.".to_string())
}

pub const DEFAULT_FONT_PX: u32 = 28;
pub const MIN_FONT_PX: u32 = 16;
pub const MAX_FONT_PX: u32 = 48;
pub const DEFAULT_SPEED: u32 = 40;
pub const MIN_SPEED: u32 = 10;
pub const MAX_SPEED: u32 = 200;
pub const SPEED_STEP: u32 = 10;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ScriptSettings {
    /// Library name of the script shown in the overlay.
    pub active: Option<String>,
    pub font_px: u32,
    /// Auto-scroll speed in CSS pixels per second.
    pub speed_px_per_sec: u32,
}

impl Default for ScriptSettings {
    fn default() -> Self {
        Self {
            active: None,
            font_px: DEFAULT_FONT_PX,
            speed_px_per_sec: DEFAULT_SPEED,
        }
    }
}

impl ScriptSettings {
    /// Clamp hand-edited values; speed snaps to the nearest step.
    pub fn normalized(self) -> Self {
        let speed = self.speed_px_per_sec.clamp(MIN_SPEED, MAX_SPEED);
        let speed = (speed + SPEED_STEP / 2) / SPEED_STEP * SPEED_STEP;
        Self {
            active: self.active.filter(|name| is_safe_library_name(name)),
            font_px: self.font_px.clamp(MIN_FONT_PX, MAX_FONT_PX),
            speed_px_per_sec: speed.clamp(MIN_SPEED, MAX_SPEED),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn names(dir: &Path) -> Vec<String> {
        list(dir).into_iter().map(|e| e.name).collect()
    }

    #[test]
    fn only_markdown_files_are_accepted() {
        assert!(is_markdown_file(Path::new("talk.md")));
        assert!(is_markdown_file(Path::new("C:/notes/Talk.MARKDOWN")));
        assert!(!is_markdown_file(Path::new("talk.txt")));
        assert!(!is_markdown_file(Path::new("talk.md.exe")));
        assert!(!is_markdown_file(Path::new("md")));
    }

    #[test]
    fn library_names_cannot_escape_the_folder() {
        assert!(is_safe_library_name("Talk.md"));
        assert!(is_safe_library_name("Q4 plan (2).markdown"));
        for bad in [
            "",
            "../secrets.md",
            "sub/talk.md",
            "sub\\talk.md",
            "C:talk.md",
            ".hidden.md",
            "talk.txt",
            "..",
            "talk\u{0}.md",
        ] {
            assert!(!is_safe_library_name(bad), "{bad:?} should be unsafe");
        }
    }

    #[test]
    fn imported_names_are_windows_safe_and_unique() {
        assert_eq!(library_name_for("Talk.md", &[]), "Talk.md");
        assert_eq!(library_name_for("Q4: plan?.MD", &[]), "Q4- plan-.MD");
        assert_eq!(library_name_for("  ...  .md", &[]), "Script.md");
        let existing = vec!["Talk.md".to_string(), "talk (2).md".to_string()];
        // Case-insensitive, like the Windows file system.
        assert_eq!(library_name_for("talk.md", &existing), "talk (3).md");
        assert_eq!(library_name_for("Other.md", &existing), "Other.md");
        assert!(is_safe_library_name(&library_name_for(
            "../../evil.md",
            &[]
        )));
    }

    #[test]
    fn import_copies_into_the_library_and_numbers_duplicates() {
        let source_dir = tempfile::tempdir().unwrap();
        let library = tempfile::tempdir().unwrap();
        let dir = library.path().join("library");
        let source = source_dir.path().join("Talk.md");
        fs::write(&source, "# Intro\n\nHello.\n").unwrap();

        assert_eq!(import_into(&dir, &source), Ok("Talk.md".to_string()));
        assert_eq!(import_into(&dir, &source), Ok("Talk (2).md".to_string()));
        assert_eq!(names(&dir), vec!["Talk (2).md", "Talk.md"]);
        assert_eq!(read(&dir, "Talk.md").unwrap(), "# Intro\n\nHello.\n");

        // The copy is independent of the original.
        fs::remove_file(&source).unwrap();
        assert!(read(&dir, "Talk (2).md").is_ok());
    }

    #[test]
    fn import_rejects_other_files_huge_files_and_binary() {
        let source_dir = tempfile::tempdir().unwrap();
        let dir = source_dir.path().join("library");

        let text = source_dir.path().join("notes.txt");
        fs::write(&text, "hi").unwrap();
        assert_eq!(import_into(&dir, &text), Err(ImportError::NotMarkdown));

        let huge = source_dir.path().join("huge.md");
        fs::write(&huge, vec![b'a'; (MAX_SCRIPT_BYTES + 1) as usize]).unwrap();
        assert_eq!(
            import_into(&dir, &huge),
            Err(ImportError::TooLarge(MAX_SCRIPT_BYTES + 1))
        );

        let binary = source_dir.path().join("binary.md");
        fs::write(&binary, [0xff, 0xfe, 0x00, 0x80]).unwrap();
        assert_eq!(import_into(&dir, &binary), Err(ImportError::NotText));

        let missing = source_dir.path().join("missing.md");
        assert!(matches!(
            import_into(&dir, &missing),
            Err(ImportError::Io(_))
        ));

        assert!(names(&dir).is_empty());
    }

    #[test]
    fn list_ignores_other_files_and_read_and_delete_refuse_unsafe_names() {
        let library = tempfile::tempdir().unwrap();
        let dir = &library.path().join("library");
        fs::create_dir(dir).unwrap();
        fs::write(dir.join("b.md"), "B").unwrap();
        fs::write(dir.join("A.markdown"), "A").unwrap();
        fs::write(dir.join("notes.txt"), "x").unwrap();
        fs::create_dir(dir.join("folder.md")).unwrap();
        assert_eq!(names(dir), vec!["A.markdown", "b.md"]);
        assert_eq!(list(dir)[1].size_bytes, 1);

        fs::write(library.path().join("outside.md"), "x").unwrap();
        assert!(read(dir, "../outside.md").is_err());
        assert!(delete(dir, "../outside.md").is_err());

        delete(dir, "b.md").unwrap();
        assert_eq!(names(dir), vec!["A.markdown"]);
        assert!(delete(dir, "b.md").is_err());

        // A missing library folder is simply empty.
        assert!(list(&dir.join("nope")).is_empty());
    }

    #[test]
    fn import_errors_explain_themselves() {
        assert_eq!(
            ImportError::NotMarkdown.message(),
            "Only Markdown files (.md, .markdown) can be imported."
        );
        assert_eq!(
            ImportError::TooLarge(3 * 1024 * 1024).message(),
            "The file is too large (3.0 MB). Scripts can be up to 2 MB."
        );
        assert_eq!(ImportError::NotText.message(), "The file isn't UTF-8 text.");
        assert_eq!(
            ImportError::Io("denied".into()).message(),
            "The file couldn't be copied: denied"
        );
    }

    #[test]
    fn settings_default_and_clamp() {
        let empty: ScriptSettings = serde_json::from_str("{}").unwrap();
        assert_eq!(empty, ScriptSettings::default());
        assert_eq!((empty.font_px, empty.speed_px_per_sec), (28, 40));

        let wild = ScriptSettings {
            active: Some("Talk.md".into()),
            font_px: 400,
            speed_px_per_sec: 1,
        }
        .normalized();
        assert_eq!((wild.font_px, wild.speed_px_per_sec), (48, 10));
        assert_eq!(wild.active.as_deref(), Some("Talk.md"));

        let odd = ScriptSettings {
            active: Some("../evil.md".into()),
            font_px: 2,
            speed_px_per_sec: 47,
        }
        .normalized();
        assert_eq!((odd.font_px, odd.speed_px_per_sec), (16, 50));
        assert_eq!(odd.active, None);
    }
}
