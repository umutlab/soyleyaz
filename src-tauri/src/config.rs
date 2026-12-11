//! User settings, persisted as JSON.

use serde::{Deserialize, Serialize};
use std::{io, path::Path};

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
}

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
        }
    }
}

/// Never fails: a missing file gives defaults, a corrupt one is kept as `.bak`.
pub fn load_settings(path: &Path) -> Settings {
    let Ok(bytes) = std::fs::read(path) else {
        return Settings::default();
    };
    serde_json::from_slice(&bytes).unwrap_or_else(|_| {
        // Best effort: the defaults still work if the backup cannot be written.
        let _ = std::fs::rename(path, path.with_extension("json.bak"));
        Settings::default()
    })
}

/// Writes to a temporary file first so a crash cannot truncate the settings.
pub fn save_settings(path: &Path, settings: &Settings) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_vec_pretty(settings)?)?;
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
}
