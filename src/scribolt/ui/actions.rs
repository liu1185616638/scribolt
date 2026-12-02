//! GPUI actions, platform keybindings, and application menu bar definitions.

use crate::scribolt::i18n::tr;
use gpui_kit::{App, KeyBinding, Menu, MenuItem, actions};

/// Key context attached to the root Scribolt editor container.
pub const KEY_CONTEXT_SCRIBOLT: &str = "Scribolt";

const SCOPED_CONTEXT: &str = "Scribolt || (Scribolt > Input)";

actions!(
    scribolt,
    [
        NewTab,
        OpenFile,
        SaveFile,
        SaveFileAs,
        CloseTab,
        NextTab,
        PreviousTab,
        FindInFile,
        FindAndReplace,
        JumpToLine,
        ToggleMarkdownPreview,
        ToggleCsvView,
        ToggleLogTail,
        ToggleSoftWrap,
        FormatDocument,
        FormatJson,
        MinifyJson,
        TrimWhitespace,
        ToggleAiPanel,
        ToggleCommandPalette,
        ToggleThemeMode,
        OpenThemePicker,
        SwitchUiLanguage,
        RevealInFileManager,
        OpenSettings,
        CheckForUpdates,
        ShowAbout,
        QuitApp,
    ]
);

/// Register default cross-platform keyboard shortcuts.
pub fn register_keybindings(cx: &mut App) {
    #[cfg(target_os = "macos")]
    let bindings = vec![
        KeyBinding::new("cmd-n", NewTab, Some(SCOPED_CONTEXT)),
        KeyBinding::new("cmd-o", OpenFile, Some(SCOPED_CONTEXT)),
        KeyBinding::new("cmd-s", SaveFile, Some(SCOPED_CONTEXT)),
        KeyBinding::new("cmd-shift-s", SaveFileAs, Some(SCOPED_CONTEXT)),
        KeyBinding::new("cmd-w", CloseTab, Some(SCOPED_CONTEXT)),
        KeyBinding::new("ctrl-tab", NextTab, Some(SCOPED_CONTEXT)),
        KeyBinding::new("ctrl-shift-tab", PreviousTab, Some(SCOPED_CONTEXT)),
        KeyBinding::new("cmd-f", FindInFile, Some(SCOPED_CONTEXT)),
        KeyBinding::new("cmd-h", FindAndReplace, Some(SCOPED_CONTEXT)),
        KeyBinding::new("cmd-g", JumpToLine, Some(SCOPED_CONTEXT)),
        KeyBinding::new("cmd-k", ToggleAiPanel, Some(SCOPED_CONTEXT)),
        KeyBinding::new("cmd-l", ToggleAiPanel, Some(SCOPED_CONTEXT)),
        KeyBinding::new("cmd-shift-p", ToggleCommandPalette, Some(SCOPED_CONTEXT)),
        KeyBinding::new("cmd-shift-t", ToggleThemeMode, Some(SCOPED_CONTEXT)),
        KeyBinding::new("cmd-shift-m", ToggleMarkdownPreview, Some(SCOPED_CONTEXT)),
        KeyBinding::new("shift-alt-f", FormatDocument, Some(SCOPED_CONTEXT)),
        KeyBinding::new("cmd-,", OpenSettings, Some(SCOPED_CONTEXT)),
        KeyBinding::new("cmd-q", QuitApp, None),
    ];

    #[cfg(not(target_os = "macos"))]
    let bindings = vec![
        KeyBinding::new("ctrl-n", NewTab, Some(SCOPED_CONTEXT)),
        KeyBinding::new("ctrl-o", OpenFile, Some(SCOPED_CONTEXT)),
        KeyBinding::new("ctrl-s", SaveFile, Some(SCOPED_CONTEXT)),
        KeyBinding::new("ctrl-shift-s", SaveFileAs, Some(SCOPED_CONTEXT)),
        KeyBinding::new("ctrl-w", CloseTab, Some(SCOPED_CONTEXT)),
        KeyBinding::new("ctrl-tab", NextTab, Some(SCOPED_CONTEXT)),
        KeyBinding::new("ctrl-shift-tab", PreviousTab, Some(SCOPED_CONTEXT)),
        KeyBinding::new("ctrl-f", FindInFile, Some(SCOPED_CONTEXT)),
        KeyBinding::new("ctrl-h", FindAndReplace, Some(SCOPED_CONTEXT)),
        KeyBinding::new("ctrl-g", JumpToLine, Some(SCOPED_CONTEXT)),
        KeyBinding::new("ctrl-k", ToggleAiPanel, Some(SCOPED_CONTEXT)),
        KeyBinding::new("ctrl-l", ToggleAiPanel, Some(SCOPED_CONTEXT)),
        KeyBinding::new("ctrl-shift-p", ToggleCommandPalette, Some(SCOPED_CONTEXT)),
        KeyBinding::new("ctrl-shift-t", ToggleThemeMode, Some(SCOPED_CONTEXT)),
        KeyBinding::new("ctrl-shift-m", ToggleMarkdownPreview, Some(SCOPED_CONTEXT)),
        KeyBinding::new("shift-alt-f", FormatDocument, Some(SCOPED_CONTEXT)),
        KeyBinding::new("ctrl-,", OpenSettings, Some(SCOPED_CONTEXT)),
        KeyBinding::new("ctrl-q", QuitApp, None),
    ];

    cx.bind_keys(bindings);
}

/// Build the top-level menu structure (used by macOS native menus and Windows/Linux `AppMenuBar`).
pub fn build_menus() -> Vec<Menu> {
    let s = tr();
    vec![
        Menu {
            name: s.menu_file.into(),
            disabled: false,
            items: vec![
                MenuItem::action(s.menu_new_tab, NewTab),
                MenuItem::action(s.menu_open_file, OpenFile),
                MenuItem::separator(),
                MenuItem::action(s.menu_save, SaveFile),
                MenuItem::action(s.menu_save_as, SaveFileAs),
                MenuItem::separator(),
                MenuItem::action(s.menu_close_tab, CloseTab),
                MenuItem::separator(),
                MenuItem::action(s.menu_settings, OpenSettings),
                MenuItem::action(s.menu_check_updates, CheckForUpdates),
                MenuItem::action(s.menu_about, ShowAbout),
                MenuItem::separator(),
                MenuItem::action(s.menu_quit, QuitApp),
            ],
        },
        Menu {
            name: s.menu_edit.into(),
            disabled: false,
            items: vec![
                MenuItem::action(s.menu_undo, gpui_kit::component::input::Undo),
                MenuItem::action(s.menu_redo, gpui_kit::component::input::Redo),
                MenuItem::separator(),
                MenuItem::action(s.menu_cut, gpui_kit::component::input::Cut),
                MenuItem::action(s.menu_copy, gpui_kit::component::input::Copy),
                MenuItem::action(s.menu_paste, gpui_kit::component::input::Paste),
                MenuItem::separator(),
                MenuItem::action(s.menu_find, FindInFile),
                MenuItem::action(s.menu_find_replace, FindAndReplace),
                MenuItem::action(s.menu_jump_to_line, JumpToLine),
                MenuItem::separator(),
                MenuItem::action(s.menu_format_doc, FormatDocument),
                MenuItem::action(s.menu_format_json, FormatJson),
                MenuItem::action(s.menu_minify_json, MinifyJson),
                MenuItem::action(s.menu_trim_whitespace, TrimWhitespace),
            ],
        },
        Menu {
            name: s.menu_view.into(),
            disabled: false,
            items: vec![
                MenuItem::action(s.menu_command_palette, ToggleCommandPalette),
                MenuItem::separator(),
                MenuItem::action(s.menu_toggle_md_preview, ToggleMarkdownPreview),
                MenuItem::action(s.menu_toggle_csv_view, ToggleCsvView),
                MenuItem::action(s.menu_toggle_log_tail, ToggleLogTail),
                MenuItem::action(s.menu_toggle_soft_wrap, ToggleSoftWrap),
                MenuItem::separator(),
                MenuItem::action(s.menu_toggle_theme_mode, ToggleThemeMode),
                MenuItem::action(s.menu_select_theme, OpenThemePicker),
                MenuItem::action(s.menu_switch_ui_language, SwitchUiLanguage),
            ],
        },
        Menu {
            name: s.menu_ai.into(),
            disabled: false,
            items: vec![
                MenuItem::action(s.menu_ai_panel, ToggleAiPanel),
                MenuItem::separator(),
                MenuItem::action(s.menu_ai_settings, OpenSettings),
            ],
        },
    ]
}

/// Apply menus to GPUI (and `gpui_kit::component::GlobalState` on Windows/Linux).
pub fn init_menus(cx: &mut App) {
    #[cfg(not(target_os = "macos"))]
    {
        let owned = build_menus().into_iter().map(|m| m.owned()).collect();
        gpui_kit::component::GlobalState::global_mut(cx).set_app_menus(owned);
    }
    cx.set_menus(build_menus());
}
