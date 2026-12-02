//! Unified fuzzy Command Palette (`Ctrl+Shift+P`), Language Picker, and Theme Picker
//! powered by `gpui_kit::component::command::Command`.

use crate::scribolt::i18n::tr;
use crate::scribolt::languages::SupportedLanguage;
use crate::scribolt::ui::themes::ThemePreview;
use gpui_kit::component::{
    ActiveTheme, IndexPath, WindowExt,
    command::{Command, CommandGroup, CommandItem, CommandState},
    h_flex,
};
use gpui_kit::{
    App, AppContext, Context, Entity, EventEmitter, Focusable, Hsla, ParentElement, Styled, Window,
    div, px,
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
    swatch: Option<(Hsla, Hsla, Hsla)>,
    action: PaletteAction,
}

impl PaletteEntry {
    fn new(label: impl Into<String>, shortcut: Option<&'static str>, action: PaletteAction) -> Self {
        Self {
            label: label.into(),
            shortcut,
            swatch: None,
            action,
        }
    }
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
                    PaletteEntry::new(s.pal_cmd_ai_panel, Some("Ctrl+K"), PaletteAction::ToggleAiPanel),
                    PaletteEntry::new(s.pal_cmd_ai_config, Some("Ctrl+,"), PaletteAction::OpenSettings),
                ],
            ),
            (
                s.pal_group_file.to_string(),
                vec![
                    PaletteEntry::new(s.pal_cmd_new_tab, Some("Ctrl+N"), PaletteAction::NewTab),
                    PaletteEntry::new(s.pal_cmd_open_file, Some("Ctrl+O"), PaletteAction::OpenFile),
                    PaletteEntry::new(s.pal_cmd_save, Some("Ctrl+S"), PaletteAction::SaveFile),
                    PaletteEntry::new(s.pal_cmd_save_as, Some("Ctrl+Shift+S"), PaletteAction::SaveFileAs),
                    PaletteEntry::new(s.pal_cmd_close_tab, Some("Ctrl+W"), PaletteAction::CloseTab),
                ],
            ),
            (
                s.pal_group_edit.to_string(),
                vec![
                    PaletteEntry::new(s.pal_cmd_find_replace, Some("Ctrl+F"), PaletteAction::FindInFile),
                    PaletteEntry::new(s.pal_cmd_jump_line, Some("Ctrl+G"), PaletteAction::JumpToLine),
                    PaletteEntry::new(s.pal_cmd_format_doc, Some("Shift+Alt+F"), PaletteAction::FormatDocument),
                    PaletteEntry::new(s.pal_cmd_format_json, None, PaletteAction::FormatJson),
                    PaletteEntry::new(s.pal_cmd_minify_json, None, PaletteAction::MinifyJson),
                    PaletteEntry::new(s.pal_cmd_trim_ws, None, PaletteAction::TrimWhitespace),
                ],
            ),
            (
                s.pal_group_view.to_string(),
                vec![
                    PaletteEntry::new(s.pal_cmd_change_lang, None, PaletteAction::OpenLanguagePicker),
                    PaletteEntry::new(s.pal_cmd_toggle_theme_mode, Some("Ctrl+Shift+T"), PaletteAction::ToggleThemeMode),
                    PaletteEntry::new(s.pal_cmd_select_theme, None, PaletteAction::OpenThemePicker),
                    PaletteEntry::new(s.pal_cmd_switch_ui_lang, None, PaletteAction::SwitchUiLanguage),
                    PaletteEntry::new(s.pal_cmd_toggle_md, Some("Ctrl+Shift+M"), PaletteAction::ToggleMarkdownPreview),
                    PaletteEntry::new(s.pal_cmd_toggle_csv, None, PaletteAction::ToggleCsvView),
                    PaletteEntry::new(s.pal_cmd_toggle_tail, None, PaletteAction::ToggleLogTail),
                    PaletteEntry::new(s.pal_cmd_toggle_wrap, None, PaletteAction::ToggleSoftWrap),
                    PaletteEntry::new(s.pal_cmd_check_updates, None, PaletteAction::CheckForUpdates),
                    PaletteEntry::new(s.pal_cmd_about, None, PaletteAction::ShowAbout),
                ],
            ),
        ];
        self.show_dialog(window, cx);
    }

    pub fn open_languages(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.mode = PaletteMode::Languages;
        let items = SupportedLanguage::ALL
            .iter()
            .map(|&lang| PaletteEntry::new(lang.display_name(), None, PaletteAction::SelectLanguage(lang)))
            .collect();
        self.groups = vec![(tr().pal_group_select_language.to_string(), items)];
        self.show_dialog(window, cx);
    }

    pub fn open_themes(
        &mut self,
        themes: Vec<ThemePreview>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let s = tr();
        self.mode = PaletteMode::Themes;
        let mut dark_items = Vec::new();
        let mut light_items = Vec::new();
        for theme in themes {
            let tag = if theme.mode.is_dark() {
                s.theme_tag_dark
            } else {
                s.theme_tag_light
            };
            let entry = PaletteEntry {
                label: theme.name.clone(),
                shortcut: Some(tag),
                swatch: Some((theme.background, theme.primary, theme.foreground)),
                action: PaletteAction::SelectTheme(theme.name),
            };
            if theme.mode.is_dark() {
                dark_items.push(entry);
            } else {
                light_items.push(entry);
            }
        }
        let mut groups = Vec::new();
        if !dark_items.is_empty() {
            groups.push((
                format!("{} · {} ({})", s.pal_group_select_theme, s.theme_tag_dark, dark_items.len()),
                dark_items,
            ));
        }
        if !light_items.is_empty() {
            groups.push((
                format!("{} · {} ({})", s.pal_group_select_theme, s.theme_tag_light, light_items.len()),
                light_items,
            ));
        }
        self.groups = groups;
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
                    let swatch = entry.swatch;
                    let item = CommandItem::new()
                        .label(entry.label)
                        .child(move |_window: &mut Window, cx: &mut App| {
                            let muted = cx.theme().muted_foreground;
                            let border = cx.theme().border;
                            h_flex()
                                .w_full()
                                .justify_between()
                                .items_center()
                                .child(
                                    h_flex()
                                        .items_center()
                                        .gap_2()
                                        .children(swatch.map(|(bg, primary, fg)| {
                                            h_flex()
                                                .items_center()
                                                .gap(px(2.5))
                                                .child(
                                                    div()
                                                        .size(px(11.0))
                                                        .rounded_full()
                                                        .bg(bg)
                                                        .border_1()
                                                        .border_color(border),
                                                )
                                                .child(
                                                    div()
                                                        .size(px(9.0))
                                                        .rounded_full()
                                                        .bg(primary),
                                                )
                                                .child(
                                                    div()
                                                        .size(px(8.0))
                                                        .rounded_full()
                                                        .bg(fg),
                                                )
                                        }))
                                        .child(div().text_sm().child(label.clone())),
                                )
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
