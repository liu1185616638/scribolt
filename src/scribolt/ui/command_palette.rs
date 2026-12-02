//! Unified fuzzy Command Palette (`Ctrl+Shift+P`), Language Picker, and Theme Picker
//! powered by `gpui_kit::component::command::Command`.

use crate::scribolt::i18n::tr;
use crate::scribolt::languages::SupportedLanguage;
use crate::scribolt::settings::AppearanceMode;
use gpui_kit::component::{
    ActiveTheme, IndexPath, WindowExt,
    command::{Command, CommandGroup, CommandItem, CommandState},
    h_flex,
};
use gpui_kit::{
    App, AppContext, Context, Entity, EventEmitter, Focusable, ParentElement, Styled, Window, div,
    px,
};
use std::cell::Cell;
use std::rc::Rc;

/// Which picker mode the command palette is currently displaying.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PaletteMode {
    Commands,
    Languages,
    Themes,
}

/// Built-in commands exposed in the main Command Palette.
#[derive(Debug, Clone)]
pub enum PaletteAction {
    NewTab,
    OpenFile,
    SaveFile,
    SaveFileAs,
    CloseTab,
    FindInFile,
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
    OpenSettings,
    CheckForUpdates,
    ShowAbout,
    OpenLanguagePicker,
    OpenThemePicker,
    ToggleThemeMode,
    SwitchUiLanguage,
    SelectLanguage(SupportedLanguage),
    SelectTheme(String),
}

/// Event emitted when the user confirms an entry in the palette.
#[derive(Debug, Clone)]
pub enum CommandPaletteEvent {
    Execute(PaletteAction),
}

impl EventEmitter<CommandPaletteEvent> for CommandPalette {}

#[derive(Debug, Clone)]
struct PaletteEntry {
    label: String,
    shortcut: Option<&'static str>,
    action: PaletteAction,
}

pub struct CommandPalette {
    state: Entity<CommandState>,
    mode: PaletteMode,
    groups: Vec<(String, Vec<PaletteEntry>)>,
    is_open: bool,
}

impl CommandPalette {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        Self {
            state: cx.new(|cx| CommandState::new(window, cx)),
            mode: PaletteMode::Commands,
            groups: Vec::new(),
            is_open: false,
        }
    }

    pub fn open_commands(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let s = tr();
        self.mode = PaletteMode::Commands;
        self.groups = vec![
            (
                s.pal_group_ai.to_string(),
                vec![
                    PaletteEntry {
                        label: s.pal_cmd_ai_panel.into(),
                        shortcut: Some("Ctrl+K"),
                        action: PaletteAction::ToggleAiPanel,
                    },
                    PaletteEntry {
                        label: s.pal_cmd_ai_config.into(),
                        shortcut: Some("Ctrl+,"),
                        action: PaletteAction::OpenSettings,
                    },
                ],
            ),
            (
                s.pal_group_file.to_string(),
                vec![
                    PaletteEntry {
                        label: s.pal_cmd_new_tab.into(),
                        shortcut: Some("Ctrl+N"),
                        action: PaletteAction::NewTab,
                    },
                    PaletteEntry {
                        label: s.pal_cmd_open_file.into(),
                        shortcut: Some("Ctrl+O"),
                        action: PaletteAction::OpenFile,
                    },
                    PaletteEntry {
                        label: s.pal_cmd_save.into(),
                        shortcut: Some("Ctrl+S"),
                        action: PaletteAction::SaveFile,
                    },
                    PaletteEntry {
                        label: s.pal_cmd_save_as.into(),
                        shortcut: Some("Ctrl+Shift+S"),
                        action: PaletteAction::SaveFileAs,
                    },
                    PaletteEntry {
                        label: s.pal_cmd_close_tab.into(),
                        shortcut: Some("Ctrl+W"),
                        action: PaletteAction::CloseTab,
                    },
                ],
            ),
            (
                s.pal_group_edit.to_string(),
                vec![
                    PaletteEntry {
                        label: s.pal_cmd_find_replace.into(),
                        shortcut: Some("Ctrl+F"),
                        action: PaletteAction::FindInFile,
                    },
                    PaletteEntry {
                        label: s.pal_cmd_jump_line.into(),
                        shortcut: Some("Ctrl+G"),
                        action: PaletteAction::JumpToLine,
                    },
                    PaletteEntry {
                        label: s.pal_cmd_format_doc.into(),
                        shortcut: Some("Shift+Alt+F"),
                        action: PaletteAction::FormatDocument,
                    },
                    PaletteEntry {
                        label: s.pal_cmd_format_json.into(),
                        shortcut: None,
                        action: PaletteAction::FormatJson,
                    },
                    PaletteEntry {
                        label: s.pal_cmd_minify_json.into(),
                        shortcut: None,
                        action: PaletteAction::MinifyJson,
                    },
                    PaletteEntry {
                        label: s.pal_cmd_trim_ws.into(),
                        shortcut: None,
                        action: PaletteAction::TrimWhitespace,
                    },
                ],
            ),
            (
                s.pal_group_view.to_string(),
                vec![
                    PaletteEntry {
                        label: s.pal_cmd_change_lang.into(),
                        shortcut: None,
                        action: PaletteAction::OpenLanguagePicker,
                    },
                    PaletteEntry {
                        label: s.pal_cmd_toggle_theme_mode.into(),
                        shortcut: Some("Ctrl+Shift+T"),
                        action: PaletteAction::ToggleThemeMode,
                    },
                    PaletteEntry {
                        label: s.pal_cmd_select_theme.into(),
                        shortcut: None,
                        action: PaletteAction::OpenThemePicker,
                    },
                    PaletteEntry {
                        label: s.pal_cmd_switch_ui_lang.into(),
                        shortcut: None,
                        action: PaletteAction::SwitchUiLanguage,
                    },
                    PaletteEntry {
                        label: s.pal_cmd_toggle_md.into(),
                        shortcut: Some("Ctrl+Shift+M"),
                        action: PaletteAction::ToggleMarkdownPreview,
                    },
                    PaletteEntry {
                        label: s.pal_cmd_toggle_csv.into(),
                        shortcut: None,
                        action: PaletteAction::ToggleCsvView,
                    },
                    PaletteEntry {
                        label: s.pal_cmd_toggle_tail.into(),
                        shortcut: None,
                        action: PaletteAction::ToggleLogTail,
                    },
                    PaletteEntry {
                        label: s.pal_cmd_toggle_wrap.into(),
                        shortcut: None,
                        action: PaletteAction::ToggleSoftWrap,
                    },
                    PaletteEntry {
                        label: s.pal_cmd_check_updates.into(),
                        shortcut: None,
                        action: PaletteAction::CheckForUpdates,
                    },
                    PaletteEntry {
                        label: s.pal_cmd_about.into(),
                        shortcut: None,
                        action: PaletteAction::ShowAbout,
                    },
                ],
            ),
        ];
        self.show_dialog(window, cx);
    }

    pub fn open_languages(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.mode = PaletteMode::Languages;
        let items = SupportedLanguage::ALL
            .iter()
            .map(|&lang| PaletteEntry {
                label: lang.display_name().to_string(),
                shortcut: None,
                action: PaletteAction::SelectLanguage(lang),
            })
            .collect();
        self.groups = vec![(tr().pal_group_select_language.to_string(), items)];
        self.show_dialog(window, cx);
    }

    pub fn open_themes(
        &mut self,
        themes: Vec<(String, AppearanceMode)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let s = tr();
        self.mode = PaletteMode::Themes;
        let items = themes
            .into_iter()
            .map(|(name, mode)| {
                let tag = if mode.is_dark() {
                    s.theme_tag_dark
                } else {
                    s.theme_tag_light
                };
                PaletteEntry {
                    label: name.clone(),
                    shortcut: Some(tag),
                    action: PaletteAction::SelectTheme(name),
                }
            })
            .collect();
        self.groups = vec![(s.pal_group_select_theme.to_string(), items)];
        self.show_dialog(window, cx);
    }

    fn show_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.state.update(cx, |state, cx| {
            state.set_query("", window, cx);
        });
        self.is_open = true;
        let palette = cx.entity();
        let focus_once = Rc::new(Cell::new(true));

        window.open_dialog(cx, move |dialog, _, _| {
            let content_palette = palette.clone();
            let close_palette = palette.clone();
            let focus_once = focus_once.clone();
            dialog
                .close_button(false)
                .w(px(560.0))
                .p_0()
                .on_close(move |_, _, cx| {
                    close_palette.update(cx, |this, cx| {
                        this.is_open = false;
                        cx.notify();
                    });
                })
                .content(move |content, window, cx| {
                    let palette = content_palette.clone();
                    if focus_once.replace(false) {
                        let p = palette.clone();
                        window.defer(cx, move |window, cx| {
                            let handle = p.read(cx).state.read(cx).focus_handle(cx);
                            window.focus(&handle, cx);
                        });
                    }
                    content.child(build_command_element(&palette, cx))
                })
        });
        cx.notify();
    }

    fn confirm(&mut self, index: IndexPath, window: &mut Window, cx: &mut Context<Self>) {
        let action = self
            .groups
            .get(index.section)
            .and_then(|(_, items)| items.get(index.row))
            .map(|entry| entry.action.clone());
        window.close_dialog(cx);
        self.is_open = false;
        if let Some(action) = action {
            cx.emit(CommandPaletteEvent::Execute(action));
        }
        cx.notify();
    }
}

fn build_command_element(palette: &Entity<CommandPalette>, cx: &mut App) -> Command {
    let (state, mode, groups) = {
        let this = palette.read(cx);
        (this.state.clone(), this.mode, this.groups.clone())
    };
    let s = tr();
    let placeholder = match mode {
        PaletteMode::Commands => s.pal_placeholder_commands,
        PaletteMode::Languages => s.pal_placeholder_languages,
        PaletteMode::Themes => s.pal_placeholder_themes,
    };
    let confirm_palette = palette.clone();

    groups.into_iter().fold(
        Command::new(&state)
            .bordered(false)
            .placeholder(placeholder)
            .max_h(px(400.0))
            .on_confirm(move |index, window, cx| {
                confirm_palette.update(cx, |this, cx| {
                    this.confirm(index, window, cx);
                });
            }),
        |cmd, (heading, entries)| {
            let group = entries.into_iter().fold(
                CommandGroup::new().label(heading),
                |group, entry| {
                    let label = entry.label.clone();
                    let shortcut = entry.shortcut;
                    let item = CommandItem::new()
                        .label(entry.label)
                        .child(move |_window: &mut Window, cx: &mut App| {
                            let muted = cx.theme().muted_foreground;
                            h_flex()
                                .w_full()
                                .justify_between()
                                .items_center()
                                .child(div().text_sm().child(label.clone()))
                                .children(shortcut.map(|sc| {
                                    div().text_xs().text_color(muted).child(sc)
                                }))
                        });
                    group.item(item)
                },
            );
            cmd.group(group)
        },
    )
}
