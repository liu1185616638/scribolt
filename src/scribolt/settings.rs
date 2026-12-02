//! Persistent user settings for Scribolt (App, Editor, and AI provider config).

use crate::scribolt::ai::config::AiConfig;
use crate::scribolt::i18n::Locale;
use directories::ProjectDirs;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

const MAX_RECENT_FILES: usize = 20;

/// Root settings persisted to `settings.json` in the OS configuration directory.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Settings {
    pub app: AppSettings,
    pub editor: EditorSettings,
    pub ai: AiConfig,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            app: AppSettings::default(),
            editor: EditorSettings::default(),
            ai: AiConfig::default(),
        }
    }
}

/// Preferred light or dark appearance mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AppearanceMode {
    #[default]
    Dark,
    Light,
}

impl AppearanceMode {
    #[must_use]
    pub const fn toggled(self) -> Self {
        match self {
            Self::Dark => Self::Light,
            Self::Light => Self::Dark,
        }
    }

    #[must_use]
    pub const fn is_dark(self) -> bool {
        matches!(self, Self::Dark)
    }
}

/// Application-wide appearance and workflow settings.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct AppSettings {
    pub locale: Locale,
    pub appearance: AppearanceMode,
    pub theme: String,
    pub dark_theme: String,
    pub light_theme: String,
    pub restore_session: bool,
    pub watch_files: bool,
    pub recent_files: Vec<PathBuf>,
    pub show_ai_panel_on_startup: bool,
    pub check_updates_on_startup: bool,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            locale: Locale::default(),
            appearance: AppearanceMode::Dark,
            theme: "Tokyo Night".to_string(),
            dark_theme: "Tokyo Night".to_string(),
            light_theme: "Catppuccin Latte".to_string(),
            restore_session: true,
            watch_files: true,
            recent_files: Vec::new(),
            show_ai_panel_on_startup: false,
            check_updates_on_startup: true,
        }
    }
}

/// Text editor appearance and editing behavior settings.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct EditorSettings {
    pub font_family: String,
    pub font_size: f32,
    pub show_line_numbers: bool,
    pub show_indent_guides: bool,
    pub soft_wrap: bool,
    pub show_whitespaces: bool,
    pub tab_size: usize,
    pub use_spaces: bool,
    pub auto_close_pairs: bool,
    pub smart_indent: bool,
    pub show_markdown_preview: bool,
}

impl Default for EditorSettings {
    fn default() -> Self {
        Self {
            font_family: default_mono_font().to_string(),
            font_size: 14.0,
            show_line_numbers: true,
            show_indent_guides: true,
            soft_wrap: true,
            show_whitespaces: false,
            tab_size: 4,
            use_spaces: true,
            auto_close_pairs: true,
            smart_indent: true,
            show_markdown_preview: true,
        }
    }
}

fn default_mono_font() -> &'static str {
    #[cfg(target_os = "windows")]
    {
        "Cascadia Mono"
    }
    #[cfg(target_os = "macos")]
    {
        "Menlo"
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        "DejaVu Sans Mono"
    }
}

/// Return Scribolt's platform configuration directory (creating it if needed).
pub fn config_dir() -> anyhow::Result<PathBuf> {
    if let Some(proj) = ProjectDirs::from("app", "scribolt", "Scribolt") {
        let dir = proj.config_dir().to_path_buf();
        fs::create_dir_all(&dir)?;
        return Ok(dir);
    }
    let fallback = std::env::current_dir()?.join(".scribolt");
    fs::create_dir_all(&fallback)?;
    Ok(fallback)
}

/// Return path to `settings.json`.
pub fn settings_path() -> anyhow::Result<PathBuf> {
    Ok(config_dir()?.join("settings.json"))
}

/// Return path to `themes/`.
pub fn themes_dir() -> anyhow::Result<PathBuf> {
    let dir = config_dir()?.join("themes");
    fs::create_dir_all(&dir)?;
    Ok(dir)
}

impl Settings {
    /// Load settings from disk, falling back to defaults if the file does not exist.
    pub fn load() -> Self {
        let Ok(path) = settings_path() else {
            return Self::default();
        };
        let Ok(raw) = fs::read_to_string(&path) else {
            return Self::default();
        };
        match serde_json::from_str::<Self>(&raw) {
            Ok(settings) => settings,
            Err(err) => {
                log::warn!("Failed to parse settings at {}: {err}", path.display());
                Self::default()
            }
        }
    }

    /// Save settings atomically to `settings.json`.
    pub fn save(&self) -> anyhow::Result<()> {
        let path = settings_path()?;
        let json = serde_json::to_string_pretty(self)?;
        crate::scribolt::files::io::atomic_write(&path, json.as_bytes())
    }

    /// Record a recently opened file at the top of `recent_files`.
    pub fn add_recent_file(&mut self, path: PathBuf) {
        self.app.recent_files.retain(|existing| existing != &path);
        self.app.recent_files.insert(0, path);
        self.app.recent_files.truncate(MAX_RECENT_FILES);
    }
}
