//! User settings, persisted as JSON.

use serde::{Deserialize, Serialize};
use std::io::{self, Write};
use std::path::Path;

const MAX_SETTINGS_BYTES: u64 = 1024 * 1024;

pub const DEFAULT_SHORTCUT: &str = "Ctrl+Shift+Space";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    #[default]
    Tr,
    En,
    Auto,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum UiLanguage {
    #[default]
    Tr,
    En,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    #[default]
    System,
    Light,
    Dark,
    Midnight,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ModelId {
    #[default]
    LargeV3Turbo,
    Small,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub shortcut: String,
    pub language: Language,
    pub ui_language: UiLanguage,
    pub theme: Theme,
    pub autostart: bool,
    pub model: ModelId,
    pub microphone: Option<String>,
    pub unload_when_idle: bool,
    pub onboarded: bool,
    /// The user's own words, one per line.
    pub dictionary: String,
    pub sounds: bool,
    /// Asks GitHub once a day whether a newer release exists.
    pub check_updates: bool,
}

/// Far more than the speech model can use; stops a runaway settings file.
pub const MAX_DICTIONARY_BYTES: usize = 8_000;

impl Default for Settings {
    fn default() -> Self {
        Self {
            shortcut: DEFAULT_SHORTCUT.into(),
            language: Language::default(),
            ui_language: UiLanguage::default(),
            theme: Theme::default(),
            autostart: true,
            model: ModelId::default(),
            microphone: None,
            unload_when_idle: false,
            onboarded: false,
            dictionary: String::new(),
            sounds: true,
            check_updates: true,
        }
    }
}

/// Needs Ctrl, Alt or Win (unless a function key) so typing is never swallowed,
/// and must not be a key the app or editors depend on.
pub fn valid_shortcut(shortcut: &str) -> bool {
    let parts: Vec<String> = shortcut
        .split('+')
        .map(|p| p.to_ascii_lowercase())
        .collect();
    let Some((key, modifiers)) = parts.split_last() else {
        return false;
    };
    let strong = |m: &String| matches!(m.as_str(), "ctrl" | "control" | "alt" | "super");
    let known = |m: &String| strong(m) || m == "shift";
    let function_key = key
        .strip_prefix('f')
        .and_then(|n| n.parse::<u8>().ok())
        .is_some_and(|n| (1..=24).contains(&n));
    let named = ["space", "insert", "home", "end", "pageup", "pagedown"];
    let character = key.len() == 1 && key.chars().all(|c| c.is_ascii_alphanumeric());
    if !modifiers.iter().all(known) || !(function_key || character || named.contains(&key.as_str()))
    {
        return false;
    }
    let ctrl_only =
        !modifiers.is_empty() && modifiers.iter().all(|m| m == "ctrl" || m == "control");
    if ctrl_only && ["a", "c", "v", "x", "z"].contains(&key.as_str()) {
        return false;
    }
    function_key || modifiers.iter().any(strong)
}

/// A portable copy on a borrowed PC must not register itself without being asked.
pub fn first_run_aware(path: &Path, portable: bool) -> Settings {
    let first_run = !path.exists();
    let settings = load_settings(path);
    Settings {
        autostart: settings.autostart && !(portable && first_run),
        ..settings
    }
}

/// Never fails: a missing file gives defaults, a corrupt one is kept as `.bak`.
pub fn load_settings(path: &Path) -> Settings {
    let bytes = match crate::paths::read_capped(path, MAX_SETTINGS_BYTES) {
        Ok(bytes) => bytes,
        // An oversized file is treated like a corrupt one below.
        Err(e) if e.kind() == io::ErrorKind::InvalidData => Vec::new(),
        Err(_) => return Settings::default(),
    };
    let settings: Settings = serde_json::from_slice(&bytes).unwrap_or_else(|_| {
        // Best effort: the defaults still work if the backup cannot be written.
        let _ = std::fs::rename(path, path.with_extension("json.bak"));
        Settings::default()
    });
    sanitised(settings)
}

/// A hand-edited file must not bind a typing key or block every later save.
fn sanitised(settings: Settings) -> Settings {
    let shortcut = if valid_shortcut(&settings.shortcut) {
        settings.shortcut
    } else {
        DEFAULT_SHORTCUT.into()
    };
    let mut dictionary = settings.dictionary;
    let mut end = dictionary.len().min(MAX_DICTIONARY_BYTES);
    while !dictionary.is_char_boundary(end) {
        end -= 1;
    }
    dictionary.truncate(end);
    Settings {
        shortcut,
        dictionary,
        ..settings
    }
}

/// Writes to a temporary file first so a crash cannot truncate the settings.
pub fn save_settings(path: &Path, settings: &Settings) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension("json.tmp");
    let mut file = std::fs::File::create(&tmp)?;
    file.write_all(&serde_json::to_vec_pretty(settings)?)?;
    // Without this a power loss can leave an empty file after the rename.
    file.sync_all()?;
    drop(file);
    std::fs::rename(&tmp, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(content: Option<&str>) -> (tempfile::TempDir, std::path::PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        if let Some(c) = content {
            std::fs::write(&path, c).unwrap();
        }
        (dir, path)
    }

    #[test]
    fn missing_file_gives_defaults() {
        let (_d, path) = file(None);
        let s = load_settings(&path);
        assert_eq!(s.shortcut, "Ctrl+Shift+Space");
        assert_eq!(s.language, Language::Tr);
        assert!(s.autostart);
        assert_eq!(s.model, ModelId::LargeV3Turbo);
    }

    #[test]
    fn corrupt_file_gives_defaults_and_keeps_bak() {
        let (_d, path) = file(Some("{not json"));
        assert_eq!(load_settings(&path), Settings::default());
        let bak = path.with_extension("json.bak");
        assert_eq!(std::fs::read_to_string(bak).unwrap(), "{not json");
    }

    #[test]
    fn oversized_file_is_set_aside() {
        let big = " ".repeat(MAX_SETTINGS_BYTES as usize + 1);
        let (_d, path) = file(Some(&big));
        assert_eq!(load_settings(&path), Settings::default());
        assert!(path.with_extension("json.bak").exists());
    }

    #[test]
    fn partial_file_fills_defaults() {
        let (_d, path) = file(Some(r#"{"language":"en"}"#));
        let s = load_settings(&path);
        assert_eq!(s.language, Language::En);
        assert_eq!(s.shortcut, DEFAULT_SHORTCUT);
    }

    #[test]
    fn save_then_load_roundtrips() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("nested").join("settings.json");
        let s = Settings {
            model: ModelId::Small,
            microphone: Some("Mikrofon (USB)".into()),
            ..Settings::default()
        };
        save_settings(&path, &s).unwrap();
        save_settings(&path, &s).unwrap(); // overwriting must work on Windows
        assert_eq!(load_settings(&path), s);
    }
    #[test]
    fn shortcuts_that_would_break_typing_or_pasting_are_rejected() {
        for bad in [
            "Space",
            "A",
            "Shift+A",
            "Escape",
            "Ctrl+Escape",
            "Ctrl+V",
            "ctrl+c",
            "Control+X",
            "Ctrl+Z",
            "Ctrl+A",
            "Ctrl+Shift",
            "",
        ] {
            assert!(!valid_shortcut(bad), "{bad}");
        }
        for good in [DEFAULT_SHORTCUT, "Alt+D", "F9", "Super+1", "Ctrl+Shift+V"] {
            assert!(valid_shortcut(good), "{good}");
        }
    }

    #[test]
    fn unusable_saved_shortcut_falls_back_to_default() {
        let (_d, path) = file(Some(r#"{"shortcut":"Space"}"#));
        assert_eq!(load_settings(&path).shortcut, DEFAULT_SHORTCUT);
    }

    #[test]
    fn portable_first_run_does_not_start_with_windows() {
        let (_d, path) = file(None);
        assert!(!first_run_aware(&path, true).autostart);
        assert!(first_run_aware(&path, false).autostart);
        save_settings(&path, &Settings::default()).unwrap();
        assert!(first_run_aware(&path, true).autostart);
    }

    #[test]
    fn repeating_a_modifier_does_not_unlock_paste() {
        assert!(!valid_shortcut("Ctrl+Control+V"));
    }

    #[test]
    fn oversized_dictionary_is_cut_on_load() {
        let big = "ş".repeat(MAX_DICTIONARY_BYTES);
        let (_d, path) = file(Some(&format!(r#"{{"dictionary":"{big}"}}"#)));
        let kept = load_settings(&path).dictionary;
        assert!(kept.len() <= MAX_DICTIONARY_BYTES && !kept.is_empty());
    }
}
