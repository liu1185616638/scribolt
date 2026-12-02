//! Bundled JSON themes (Scribolt Signature, Tokyo Night, Catppuccin, One Dark/Light,
//! Dracula, Nord, Gruvbox, GitHub, Rosé Pine, Monokai Pro, Ayu, Kanagawa, Everforest,
//! Solarized, macOS Classic, Hybrid, Mellifluous, Spaceduck) with instant Dark / Light
//! mode hot-switching, color swatch previews, and live directory watching.

use crate::scribolt::settings::{AppearanceMode, themes_dir};
use gpui_kit::component::{Colorize, Theme, ThemeConfig, ThemeMode, ThemeRegistry};
use gpui_kit::{App, Hsla, SharedString};
use rust_embed::RustEmbed;
use std::fs;
use std::rc::Rc;

#[derive(RustEmbed)]
#[folder = "./assets/themes"]
#[include = "*.json"]
pub struct BundledThemes;

/// Representative swatch colors and metadata for a registered theme.
#[derive(Debug, Clone)]
pub struct ThemePreview {
    pub name: String,
    pub mode: AppearanceMode,
    pub background: Hsla,
    pub primary: Hsla,
    pub foreground: Hsla,
}

/// Curated display order so signature and iconic presets appear first.
const FEATURED_THEME_ORDER: &[&str] = &[
    // Dark presets
    "Scribolt Ink",
    "Tokyo Night",
    "One Dark Pro",
    "Catppuccin Mocha",
    "Dracula",
    "Nord",
    "GitHub Dark",
    "Gruvbox Dark",
    "Rosé Pine",
    "Monokai Pro",
    "Ayu Mirage",
    "Kanagawa Wave",
    "Everforest Dark",
    "Solarized Dark",
    "macOS Classic Dark",
    "Tokyo Storm",
    "Tokyo Moon",
    "Catppuccin Macchiato",
    "Catppuccin Frappe",
    "Hybrid Dark",
    "Mellifluous Dark",
    "Spaceduck",
    // Light presets
    "Scribolt Paper",
    "Catppuccin Latte",
    "One Light",
    "GitHub Light",
    "Rosé Pine Dawn",
    "Everforest Light",
    "Nord Light",
    "Gruvbox Light",
    "Ayu Light",
    "Kanagawa Lotus",
    "Solarized Light",
    "macOS Classic Light",
    "Hybrid Light",
    "Mellifluous Light",
];

fn to_gpui_mode(mode: AppearanceMode) -> ThemeMode {
    match mode {
        AppearanceMode::Dark => ThemeMode::Dark,
        AppearanceMode::Light => ThemeMode::Light,
    }
}

fn from_gpui_mode(mode: ThemeMode) -> AppearanceMode {
    if mode.is_dark() {
        AppearanceMode::Dark
    } else {
        AppearanceMode::Light
    }
}

fn parse_swatch_color(hex: Option<&SharedString>, fallback_hex: &str) -> Hsla {
    hex.and_then(|s| Hsla::parse_hex(s.as_ref()).ok())
        .or_else(|| Hsla::parse_hex(fallback_hex).ok())
        .unwrap_or_else(gpui_kit::black)
}

fn preview_from_config(name: &str, cfg: &ThemeConfig) -> ThemePreview {
    let mode = from_gpui_mode(cfg.mode);
    let (default_bg, default_primary, default_fg) = if mode.is_dark() {
        ("#1a1b26", "#7aa2f7", "#c0caf5")
    } else {
        ("#ffffff", "#4f46e5", "#27272a")
    };
    ThemePreview {
        name: name.to_string(),
        mode,
        background: parse_swatch_color(cfg.colors.background.as_ref(), default_bg),
        primary: parse_swatch_color(cfg.colors.primary.as_ref(), default_primary),
        foreground: parse_swatch_color(
            cfg.colors.link.as_ref().or(cfg.colors.foreground.as_ref()),
            default_fg,
        ),
    }
}

fn theme_sort_key(name: &str) -> (u8, usize, String) {
    if name == "Default Dark" || name == "Default Light" {
        return (2, usize::MAX, name.to_lowercase());
    }
    if let Some(pos) = FEATURED_THEME_ORDER.iter().position(|&n| n == name) {
        (0, pos, name.to_lowercase())
    } else {
        (1, usize::MAX, name.to_lowercase())
    }
}

/// Apply a `ThemeConfig` cleanly and trigger full-window redraw.
fn apply_theme_config(config: &Rc<ThemeConfig>, cx: &mut App) -> AppearanceMode {
    let mode = config.mode;
    Theme::change(mode, None, cx);
    let theme = Theme::global_mut(cx);
    theme.apply_config(config);
    theme.focus_ring = false;
    cx.refresh_windows();
    from_gpui_mode(mode)
}

/// Extract bundled themes into the config directory, register them immediately
/// so the first frame uses the selected preset, and start watching `themes/`
/// for live user theme hot-reloads.
pub fn init_themes(appearance: AppearanceMode, selected_theme: &str, cx: &mut App) {
    // Apply initial mode immediately before async directory watch finishes so first frame matches.
    Theme::change(to_gpui_mode(appearance), None, cx);
    Theme::global_mut(cx).focus_ring = false;

    // Register bundled themes synchronously so all presets are available immediately.
    for file in BundledThemes::iter() {
        if let Some(asset) = BundledThemes::get(&file) {
            if let Ok(raw) = std::str::from_utf8(asset.data.as_ref()) {
                if let Err(err) = ThemeRegistry::global_mut(cx).load_themes_from_str(raw) {
                    log::warn!("Failed to preload bundled theme {file}: {err}");
                }
            }
        }
    }

    if apply_theme_by_name(selected_theme, cx).is_none() {
        let fallback = match appearance {
            AppearanceMode::Dark => "Tokyo Night",
            AppearanceMode::Light => "Catppuccin Latte",
        };
        let _ = apply_theme_by_name(fallback, cx);
    }

    let selected = SharedString::from(selected_theme.to_string());
    let Ok(dir) = themes_dir() else {
        return;
    };

    for file in BundledThemes::iter() {
        let dest = dir.join(file.as_ref());
        if !dest.exists() {
            if let Some(asset) = BundledThemes::get(&file) {
                let _ = fs::write(&dest, asset.data.as_ref());
            }
        }
    }

    if let Err(err) = ThemeRegistry::watch_dir(dir, cx, move |cx| {
        if apply_theme_by_name(&selected, cx).is_none() {
            let fallback = match appearance {
                AppearanceMode::Dark => "Tokyo Night",
                AppearanceMode::Light => "Catppuccin Latte",
            };
            let _ = apply_theme_by_name(fallback, cx);
        }
    }) {
        log::error!("Failed to watch themes directory: {err}");
    }
}

/// Apply a registered theme by display name. Returns its [`AppearanceMode`] if found.
pub fn apply_theme_by_name(name: &str, cx: &mut App) -> Option<AppearanceMode> {
    let key = SharedString::from(name.to_string());
    let config: Option<Rc<ThemeConfig>> = ThemeRegistry::global(cx).themes().get(&key).cloned();
    config.map(|cfg| apply_theme_config(&cfg, cx))
}

/// Hot-switch to the given [`AppearanceMode`], preferring `preferred_theme` if registered
/// and matching the requested mode, otherwise falling back to a bundled or default theme.
///
/// Returns the actual applied theme name.
pub fn apply_appearance_mode(
    mode: AppearanceMode,
    preferred_theme: &str,
    cx: &mut App,
) -> String {
    let want_dark = mode.is_dark();

    // 1. Try user's preferred theme for this mode
    if let Some(cfg) = ThemeRegistry::global(cx)
        .themes()
        .get(&SharedString::from(preferred_theme.to_string()))
        .cloned()
    {
        if cfg.mode.is_dark() == want_dark {
            apply_theme_config(&cfg, cx);
            return preferred_theme.to_string();
        }
    }

    // 2. Try curated defaults for each mode
    let fallbacks: &[&str] = if want_dark {
        &[
            "Tokyo Night",
            "Scribolt Ink",
            "One Dark Pro",
            "Catppuccin Mocha",
            "Default Dark",
        ]
    } else {
        &[
            "Catppuccin Latte",
            "Scribolt Paper",
            "One Light",
            "Everforest Light",
            "Solarized Light",
            "Default Light",
        ]
    };
    for &candidate in fallbacks {
        if let Some(cfg) = ThemeRegistry::global(cx)
            .themes()
            .get(&SharedString::from(candidate))
            .cloned()
        {
            apply_theme_config(&cfg, cx);
            return candidate.to_string();
        }
    }

    // 3. Guaranteed fallback using gpui-kit built-in Light/Dark mode
    Theme::change(to_gpui_mode(mode), None, cx);
    Theme::global_mut(cx).focus_ring = false;
    cx.refresh_windows();
    if want_dark {
        "Default Dark".to_string()
    } else {
        "Default Light".to_string()
    }
}

/// Return curated-sorted [`ThemePreview`] entries for all registered themes.
#[must_use]
pub fn available_theme_previews(cx: &App) -> Vec<ThemePreview> {
    let mut entries: Vec<ThemePreview> = ThemeRegistry::global(cx)
        .themes()
        .iter()
        .map(|(name, cfg)| preview_from_config(name.as_ref(), cfg))
        .collect();
    entries.sort_by(|a, b| {
        a.mode
            .is_dark()
            .cmp(&b.mode.is_dark())
            .reverse()
            .then_with(|| theme_sort_key(&a.name).cmp(&theme_sort_key(&b.name)))
    });
    entries
}

/// Return curated-sorted [`ThemePreview`] entries filtered to the given [`AppearanceMode`].
#[must_use]
pub fn available_theme_previews_for_mode(mode: AppearanceMode, cx: &App) -> Vec<ThemePreview> {
    available_theme_previews(cx)
        .into_iter()
        .filter(|entry| entry.mode == mode)
        .collect()
}

/// Return sorted `(theme_name, AppearanceMode)` entries for all registered themes.
#[must_use]
pub fn available_themes_with_mode(cx: &App) -> Vec<(String, AppearanceMode)> {
    available_theme_previews(cx)
        .into_iter()
        .map(|entry| (entry.name, entry.mode))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::component::ThemeSet;
    use std::collections::HashSet;

    #[test]
    fn all_bundled_theme_files_parse_cleanly_with_valid_colors() {
        let mut seen_names = HashSet::new();
        let mut dark_count = 0usize;
        let mut light_count = 0usize;

        for file in BundledThemes::iter() {
            let asset = BundledThemes::get(&file).expect("embedded theme asset should exist");
            let raw = std::str::from_utf8(asset.data.as_ref())
                .unwrap_or_else(|e| panic!("theme file {file} is not valid UTF-8: {e}"));
            let set: ThemeSet = serde_json::from_str(raw)
                .unwrap_or_else(|e| panic!("theme file {file} failed ThemeSet parse: {e}"));
            assert!(
                !set.themes.is_empty(),
                "theme pack {file} should define at least one theme"
            );

            for cfg in &set.themes {
                assert!(
                    !cfg.name.trim().is_empty(),
                    "theme in {file} must have a non-empty name"
                );
                assert!(
                    seen_names.insert(cfg.name.to_string()),
                    "duplicate bundled theme name '{}' in {file}",
                    cfg.name
                );

                // Validate core palette colors parse cleanly.
                let bg = cfg
                    .colors
                    .background
                    .as_ref()
                    .unwrap_or_else(|| panic!("theme '{}' missing background", cfg.name));
                assert!(
                    Hsla::parse_hex(bg.as_ref()).is_ok(),
                    "theme '{}' has invalid background hex '{}'",
                    cfg.name,
                    bg
                );
                let fg = cfg
                    .colors
                    .foreground
                    .as_ref()
                    .unwrap_or_else(|| panic!("theme '{}' missing foreground", cfg.name));
                assert!(
                    Hsla::parse_hex(fg.as_ref()).is_ok(),
                    "theme '{}' has invalid foreground hex '{}'",
                    cfg.name,
                    fg
                );
                let primary = cfg
                    .colors
                    .primary
                    .as_ref()
                    .unwrap_or_else(|| panic!("theme '{}' missing primary.background", cfg.name));
                assert!(
                    Hsla::parse_hex(primary.as_ref()).is_ok(),
                    "theme '{}' has invalid primary hex '{}'",
                    cfg.name,
                    primary
                );

                if cfg.mode.is_dark() {
                    dark_count += 1;
                } else {
                    light_count += 1;
                }
            }
        }

        assert!(
            dark_count >= 20,
            "expected at least 20 bundled dark presets, found {dark_count}"
        );
        assert!(
            light_count >= 12,
            "expected at least 12 bundled light presets, found {light_count}"
        );
    }
}
