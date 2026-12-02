//! Bundled JSON themes (Tokyo Night, Catppuccin, Everforest, Solarized) with
//! instant Dark / Light mode hot-switching and live directory watching.

use crate::scribolt::settings::{AppearanceMode, themes_dir};
use gpui_kit::component::{Theme, ThemeConfig, ThemeMode, ThemeRegistry};
use gpui_kit::{App, SharedString};
use rust_embed::RustEmbed;
use std::fs;
use std::rc::Rc;

#[derive(RustEmbed)]
#[folder = "./assets/themes"]
#[include = "*.json"]
pub struct BundledThemes;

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

/// Extract bundled themes into the config directory, set initial Dark/Light mode
/// immediately, and start watching `themes/` for hot-reloads.
pub fn init_themes(appearance: AppearanceMode, selected_theme: &str, cx: &mut App) {
    // Apply initial mode immediately before async directory watch finishes so first frame matches.
    Theme::change(to_gpui_mode(appearance), None, cx);
    Theme::global_mut(cx).focus_ring = false;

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
        &["Tokyo Night", "Catppuccin Mocha", "Default Dark"]
    } else {
        &["Catppuccin Latte", "Everforest Light", "Solarized Light", "Default Light"]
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

/// Return sorted `(theme_name, AppearanceMode)` entries for all registered themes.
#[must_use]
pub fn available_themes_with_mode(cx: &App) -> Vec<(String, AppearanceMode)> {
    let mut entries: Vec<(String, AppearanceMode)> = ThemeRegistry::global(cx)
        .themes()
        .iter()
        .map(|(name, cfg)| (name.to_string(), from_gpui_mode(cfg.mode)))
        .collect();
    entries.sort_by(|a, b| a.0.cmp(&b.0));
    entries
}
