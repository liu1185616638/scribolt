//! Main `Scribolt` window coordinator combining the file engine, AI engine,
//! multi-tab editor, Markdown/CSV/Log views, search bar, and command palette.

pub mod ai;
pub mod files;
pub mod i18n;
pub mod languages;
pub mod session;
pub mod settings;
pub mod single_instance;
pub mod ui;
pub mod updater;

use crate::scribolt::files::formatter::{
    can_format_language, format_document, format_json_minify, format_json_pretty,
    trim_trailing_whitespace,
};
use crate::scribolt::files::io::{read_appended_tail, read_file_from_disk, save_text_to_disk};
use crate::scribolt::files::rich_doc::{
    detect_rich_doc_kind, format_file_size, load_rich_document,
};
use crate::scribolt::files::watcher::FileWatcher;
use crate::scribolt::i18n::{Locale, tr};
use crate::scribolt::languages::SupportedLanguage;
use crate::scribolt::session::{SavedTab, SessionSnapshot};
use crate::scribolt::settings::{AppearanceMode, Settings};
use crate::scribolt::ui::actions::{
    CheckForUpdates, CloseTab, FindAndReplace, FindInFile, FormatDocument, FormatJson, JumpToLine,
    KEY_CONTEXT_SCRIBOLT, MinifyJson, NewTab, NextTab, OpenFile, OpenSettings, OpenThemePicker,
    PreviousTab, QuitApp, RevealInFileManager, SaveFile, SaveFileAs, ShowAbout, SwitchUiLanguage,
    ToggleAiPanel, ToggleCommandPalette, ToggleCsvView, ToggleLogTail, ToggleMarkdownPreview,
    ToggleSoftWrap, ToggleThemeMode, TrimWhitespace, init_menus,
};
use crate::scribolt::ui::ai_panel::{AiPanel, AiPanelEvent};
use crate::scribolt::ui::command_palette::{CommandPalette, CommandPaletteEvent, PaletteAction};
use crate::scribolt::ui::markdown_preview::MarkdownPreview;
use crate::scribolt::ui::search_bar::{SearchBar, SearchBarEvent, SearchMode};
use crate::scribolt::ui::settings_dialog::open_settings_dialog;
use crate::scribolt::ui::status_bar::{StatusBar, StatusBarEvent, StatusSnapshot};
use crate::scribolt::ui::tab::{
    CsvViewMode, EditorTab, RichTabState, TabId, replace_editor_range, replace_editor_text_no_undo,
    replace_editor_text_undoable,
};
use crate::scribolt::ui::tab_bar::{TabBar, TabBarEvent, TabSummary};
use crate::scribolt::ui::themes::{
    apply_appearance_mode, apply_theme_by_name, available_theme_previews,
};
use crate::scribolt::updater::{
    CURRENT_VERSION, GITHUB_REPO_URL, ReleaseAsset, ReleaseInfo, UpdateCheckResult,
};

use gpui_kit::assets::IconName;
use gpui_kit::base::text::TextView;
use gpui_kit::component::{
    ActiveTheme, Icon, Sizable, StyledExt, WindowExt,
    button::{Button, ButtonVariants},
    h_flex,
    input::{Editor, Enter, Input, InputEvent, InputState},
    menu::PopupMenu,
    notification::NotificationType,
    resizable::{h_resizable, resizable_panel},
    v_flex,
};
use gpui_kit::{
    Anchor, AnyElement, App, AppContext, ClipboardItem, Context, DismissEvent, Entity,
    ExternalPaths, FocusHandle, Focusable, InteractiveElement, IntoElement, MouseButton,
    MouseDownEvent, ObjectFit, ParentElement, PathPromptOptions, Pixels, Point, Render,
    SharedString, StatefulInteractiveElement, Styled, StyledImage, Subscription, Task, Window, div,
    img, px,
};
use std::collections::HashMap;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// CLI options passed into window initialization.
#[derive(Debug, Clone, Default)]
pub struct LaunchOptions {
    pub files: Vec<PathBuf>,
    pub read_only: bool,
    pub new_window: bool,
}

/// Root GPUI view for a Scribolt window.
pub struct Scribolt {
    focus_handle: FocusHandle,
    settings: Settings,
    tab_bar: Entity<TabBar>,
    status_bar: Entity<StatusBar>,
    search_bar: Entity<SearchBar>,
    ai_panel: Entity<AiPanel>,
    ai_panel_visible: bool,
    command_palette: Entity<CommandPalette>,
    tabs: Vec<EditorTab>,
    active_tab_index: Option<usize>,
    next_tab_id: usize,
    tab_subscriptions: HashMap<TabId, Subscription>,
    markdown_preview: Option<Entity<MarkdownPreview>>,
    editor_context_menu: Option<(Point<Pixels>, Entity<PopupMenu>)>,
    editor_context_menu_sub: Option<Subscription>,
    last_window_title: String,
    file_watcher: FileWatcher,
    _background_poll: Task<()>,
    _subscriptions: Vec<Subscription>,
}

impl Focusable for Scribolt {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Scribolt {
    /// Construct and initialize a Scribolt window view.
    pub fn new(
        settings: Settings,
        launch: LaunchOptions,
        window: &mut Window,
        cx: &mut App,
    ) -> Entity<Self> {
        let tab_bar = cx.new(|_| TabBar::new());
        let status_bar = cx.new(|_| StatusBar::new());
        let search_bar = cx.new(|cx| SearchBar::new(window, cx));
        let ai_panel = cx.new(|cx| AiPanel::new(settings.ai.clone(), window, cx));
        let command_palette = cx.new(|cx| CommandPalette::new(window, cx));
        let ai_panel_visible = settings.app.show_ai_panel_on_startup;

        cx.new(|cx| {
            let mut subscriptions = Vec::new();

            subscriptions.push(cx.subscribe_in(
                &tab_bar,
                window,
                |this: &mut Self, _, event: &TabBarEvent, window, cx| {
                    this.handle_tab_bar_event(*event, window, cx);
                },
            ));
            subscriptions.push(cx.subscribe_in(
                &status_bar,
                window,
                |this: &mut Self, _, event: &StatusBarEvent, window, cx| {
                    this.handle_status_bar_event(*event, window, cx);
                },
            ));
            subscriptions.push(cx.subscribe_in(
                &search_bar,
                window,
                |this: &mut Self, _, event: &SearchBarEvent, window, cx| match event {
                    SearchBarEvent::Closed => this.focus_active_editor(window, cx),
                },
            ));
            subscriptions.push(cx.subscribe_in(
                &ai_panel,
                window,
                |this: &mut Self, _, event: &AiPanelEvent, window, cx| {
                    this.handle_ai_panel_event(event.clone(), window, cx);
                },
            ));
            subscriptions.push(cx.subscribe_in(
                &command_palette,
                window,
                |this: &mut Self, _, event: &CommandPaletteEvent, window, cx| {
                    this.handle_palette_event(event.clone(), window, cx);
                },
            ));

            // Lightweight background poller for external disk edits & live Log Tail.
            let poll_task = cx.spawn_in(window, async move |view, window| loop {
                window
                    .background_executor()
                    .timer(Duration::from_millis(800))
                    .await;
                let keep_going = window
                    .update(|window, cx| {
                        view.update(cx, |this, cx| {
                            this.poll_file_watcher_and_log_tail(window, cx);
                        })
                        .is_ok()
                    })
                    .unwrap_or(false);
                if !keep_going {
                    break;
                }
            });

            let mut this = Self {
                focus_handle: cx.focus_handle(),
                settings,
                tab_bar,
                status_bar,
                search_bar,
                ai_panel,
                ai_panel_visible,
                command_palette,
                tabs: Vec::new(),
                active_tab_index: None,
                next_tab_id: 1,
                tab_subscriptions: HashMap::new(),
                markdown_preview: None,
                editor_context_menu: None,
                editor_context_menu_sub: None,
                last_window_title: String::new(),
                file_watcher: FileWatcher::new(),
                _background_poll: poll_task,
                _subscriptions: subscriptions,
            };

            // 1. Restore previous session first if enabled so double-clicking a file
            //    from Explorer opens alongside the user's existing tabs instead of wiping them.
            if this.settings.app.restore_session {
                if let Some(snapshot) = SessionSnapshot::load() {
                    this.restore_session(snapshot, false, window, cx);
                }
            }

            // 2. Open CLI-provided files on top (activating existing tab if already open).
            for path in launch.files {
                if path.is_file() {
                    this.open_path_sync(path, launch.read_only, window, cx);
                }
            }

            // 3. Always ensure at least one scratch tab is ready for instant typing.
            if this.tabs.is_empty() {
                this.new_tab(window, cx);
            }

            // 4. Silent background update check shortly after launch (never interrupts startup).
            if this.settings.app.check_updates_on_startup {
                cx.spawn_in(window, async move |view, window| {
                    window
                        .background_executor()
                        .timer(Duration::from_secs(3))
                        .await;
                    let result = window
                        .background_executor()
                        .spawn(async { updater::check_latest_release() })
                        .await;
                    if let Ok(UpdateCheckResult::UpdateAvailable(info)) = result {
                        let _ = window.update(|window, cx| {
                            let _ = view.update(cx, |this, cx| {
                                this.open_update_available_dialog(info, window, cx);
                            });
                        });
                    }
                })
                .detach();
            }

            this.focus_active_editor(window, cx);
            this
        })
    }

    /// Open files forwarded from a secondary `scribolt` launch (e.g. double-clicking
    /// a file in Windows Explorer) in the existing window.
    pub fn handle_external_open_request(
        &mut self,
        files: Vec<PathBuf>,
        read_only: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        for path in files {
            if path.is_file() {
                self.open_path_async(path, read_only, window, cx);
            }
        }
        cx.notify();
    }

    /// Persist session snapshot right before window close.
    pub fn on_window_close(&self, cx: &App) -> bool {
        if self.settings.app.restore_session {
            let tabs: Vec<SavedTab> = self
                .tabs
                .iter()
                .map(|tab| {
                    let unsaved_content = if tab.path.is_none() || tab.modified {
                        Some(tab.content.read(cx).text().to_string())
                    } else {
                        None
                    };
                    SavedTab {
                        title: tab.title.to_string(),
                        path: tab.path.clone(),
                        unsaved_content,
                        encoding: tab.encoding.clone(),
                    }
                })
                .collect();
            let snapshot = SessionSnapshot {
                active_index: self.active_tab_index.unwrap_or(0),
                tabs,
            };
            let _ = snapshot.save();
        }
        true
    }

    fn alloc_tab_id(&mut self) -> TabId {
        let id = TabId(self.next_tab_id);
        self.next_tab_id += 1;
        id
    }

    fn active_tab(&self) -> Option<&EditorTab> {
        self.active_tab_index.and_then(|i| self.tabs.get(i))
    }

    fn active_tab_mut(&mut self) -> Option<&mut EditorTab> {
        self.active_tab_index.and_then(|i| self.tabs.get_mut(i))
    }

    fn register_tab(&mut self, tab: EditorTab, window: &mut Window, cx: &mut Context<Self>) {
        let tab_id = tab.id;
        let content = tab.content.clone();
        if self.settings.app.watch_files {
            if let Some(path) = &tab.path {
                self.file_watcher.watch(path);
            }
        }
        let sub = cx.subscribe(&content, move |this: &mut Self, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                if let Some(t) = this.tabs.iter_mut().find(|t| t.id == tab_id) {
                    t.refresh_modified(cx);
                    t.csv_table = None;
                }
                cx.notify();
            }
        });
        self.tab_subscriptions.insert(tab_id, sub);
        self.tabs.push(tab);
        self.active_tab_index = Some(self.tabs.len() - 1);
        self.sync_search_bar_editor(cx);
        self.focus_active_editor(window, cx);
        cx.notify();
    }

    fn restore_session(
        &mut self,
        snapshot: SessionSnapshot,
        read_only: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        for saved in snapshot.tabs {
            match (saved.path, saved.unsaved_content) {
                (Some(path), None) if path.is_file() => {
                    self.open_path_sync(path, read_only, window, cx);
                }
                (path, Some(text)) => {
                    let id = self.alloc_tab_id();
                    let tab = EditorTab::from_unsaved(
                        id,
                        saved.title,
                        path,
                        text,
                        saved.encoding,
                        window,
                        cx,
                        &self.settings.editor,
                    );
                    self.register_tab(tab, window, cx);
                }
                _ => {}
            }
        }
        if !self.tabs.is_empty() {
            self.active_tab_index = Some(snapshot.active_index.min(self.tabs.len() - 1));
            self.sync_search_bar_editor(cx);
        }
    }

    pub fn new_tab(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let id = self.alloc_tab_id();
        let untitled_num = self
            .tabs
            .iter()
            .filter(|t| t.path.is_none())
            .count()
            + 1;
        let title = if untitled_num == 1 {
            tr().untitled.to_string()
        } else {
            format!("{}-{untitled_num}", tr().untitled)
        };
        let tab = EditorTab::new_untitled(id, title, window, cx, &self.settings.editor);
        self.register_tab(tab, window, cx);
    }

    pub fn open_file_picker(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let prompt = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: None,
        });
        cx.spawn_in(window, async move |view, window| {
            let paths = prompt.await.ok()?.ok()??;
            for path in paths {
                let _ = window.update(|window, cx| {
                    let _ = view.update(cx, |this, cx| {
                        this.open_path_async(path, false, window, cx);
                    });
                });
            }
            Some(())
        })
        .detach();
    }

    fn open_path_sync(
        &mut self,
        path: PathBuf,
        read_only: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let canonical = std::fs::canonicalize(&path).unwrap_or(path);
        if let Some(idx) = self
            .tabs
            .iter()
            .position(|t| t.path.as_deref() == Some(canonical.as_path()))
        {
            self.activate_tab_index(idx, window, cx);
            return;
        }
        if detect_rich_doc_kind(&canonical).is_some() {
            match load_rich_document(&canonical) {
                Ok(loaded) => {
                    self.settings.add_recent_file(canonical);
                    let _ = self.settings.save();
                    let id = self.alloc_tab_id();
                    let tab =
                        EditorTab::from_rich_doc(id, loaded, window, cx, &self.settings.editor);
                    self.replace_blank_untitled_if_only_tab(cx);
                    self.register_tab(tab, window, cx);
                }
                Err(err) => {
                    window.push_notification(
                        (
                            NotificationType::Error,
                            SharedString::from(format!(
                                "{} {}: {err}",
                                tr().notif_open_failed,
                                canonical.display()
                            )),
                        ),
                        cx,
                    );
                }
            }
            return;
        }
        match read_file_from_disk(&canonical) {
            Ok(loaded) => {
                self.settings.add_recent_file(loaded.path.clone());
                let _ = self.settings.save();
                let id = self.alloc_tab_id();
                let tab = EditorTab::from_file(
                    id,
                    loaded.path,
                    loaded.decoded.content,
                    loaded.decoded.encoding,
                    loaded.decoded.lossy,
                    loaded.modified_time,
                    read_only,
                    window,
                    cx,
                    &self.settings.editor,
                );
                self.replace_blank_untitled_if_only_tab(cx);
                self.register_tab(tab, window, cx);
            }
            Err(err) => {
                window.push_notification(
                    (
                        NotificationType::Error,
                        SharedString::from(format!(
                            "{} {}: {err}",
                            tr().notif_open_failed,
                            canonical.display()
                        )),
                    ),
                    cx,
                );
            }
        }
    }

    pub fn open_path_async(
        &mut self,
        path: PathBuf,
        read_only: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let canonical = std::fs::canonicalize(&path).unwrap_or(path);
        if let Some(idx) = self
            .tabs
            .iter()
            .position(|t| t.path.as_deref() == Some(canonical.as_path()))
        {
            self.activate_tab_index(idx, window, cx);
            return;
        }

        if detect_rich_doc_kind(&canonical).is_some() {
            cx.spawn_in(window, async move |view, window| {
                let path_for_io = canonical.clone();
                let result = window
                    .background_executor()
                    .spawn(async move { load_rich_document(&path_for_io) })
                    .await;

                let _ = window.update(|window, cx| {
                    let _ = view.update(cx, |this, cx| match result {
                        Ok(loaded) => {
                            this.settings.add_recent_file(canonical.clone());
                            let _ = this.settings.save();
                            let id = this.alloc_tab_id();
                            let tab = EditorTab::from_rich_doc(
                                id,
                                loaded,
                                window,
                                cx,
                                &this.settings.editor,
                            );
                            this.replace_blank_untitled_if_only_tab(cx);
                            this.register_tab(tab, window, cx);
                        }
                        Err(err) => {
                            window.push_notification(
                                (
                                    NotificationType::Error,
                                    SharedString::from(format!(
                                        "{} {}: {err}",
                                        tr().notif_open_failed,
                                        canonical.display()
                                    )),
                                ),
                                cx,
                            );
                        }
                    });
                });
            })
            .detach();
            return;
        }

        cx.spawn_in(window, async move |view, window| {
            let path_for_io = canonical.clone();
            let result = window
                .background_executor()
                .spawn(async move { read_file_from_disk(&path_for_io) })
                .await;

            let _ = window.update(|window, cx| {
                let _ = view.update(cx, |this, cx| match result {
                    Ok(loaded) => {
                        this.settings.add_recent_file(loaded.path.clone());
                        let _ = this.settings.save();
                        let id = this.alloc_tab_id();
                        let lossy = loaded.decoded.lossy;
                        let large = loaded.large_file;
                        let tab = EditorTab::from_file(
                            id,
                            loaded.path,
                            loaded.decoded.content,
                            loaded.decoded.encoding,
                            lossy,
                            loaded.modified_time,
                            read_only,
                            window,
                            cx,
                            &this.settings.editor,
                        );
                        this.replace_blank_untitled_if_only_tab(cx);
                        this.register_tab(tab, window, cx);
                        if large {
                            window.push_notification(
                                (
                                    NotificationType::Info,
                                    SharedString::from(tr().notif_large_file_mode),
                                ),
                                cx,
                            );
                        } else if lossy {
                            window.push_notification(
                                (
                                    NotificationType::Warning,
                                    SharedString::from(tr().notif_lossy_decode),
                                ),
                                cx,
                            );
                        }
                    }
                    Err(err) => {
                        window.push_notification(
                            (
                                NotificationType::Error,
                                SharedString::from(format!(
                                    "{} {}: {err}",
                                    tr().notif_open_failed,
                                    canonical.display()
                                )),
                            ),
                            cx,
                        );
                    }
                });
            });
        })
        .detach();
    }

    fn replace_blank_untitled_if_only_tab(&mut self, cx: &App) {
        if self.tabs.len() == 1 {
            let only = &self.tabs[0];
            if only.path.is_none() && !only.modified && only.content.read(cx).text().len() == 0 {
                let removed = self.tabs.remove(0);
                self.tab_subscriptions.remove(&removed.id);
                self.active_tab_index = None;
            }
        }
    }

    pub fn save_active_file(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(tab) = self.active_tab() else {
            return;
        };
        if tab.read_only {
            window.push_notification(
                (
                    NotificationType::Warning,
                    SharedString::from(tr().notif_readonly_save),
                ),
                cx,
            );
            return;
        }
        let Some(path) = tab.path.clone() else {
            self.save_active_file_as(window, cx);
            return;
        };
        self.write_tab_to_path(tab.id, path, window, cx);
    }

    pub fn save_active_file_as(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(tab) = self.active_tab() else {
            return;
        };
        let tab_id = tab.id;
        let dir = tab
            .path
            .as_ref()
            .and_then(|p| p.parent().map(Path::to_path_buf))
            .unwrap_or_else(|| std::env::current_dir().unwrap_or_default());
        let suggested = if tab.path.is_some() {
            tab.title.to_string()
        } else {
            format!("untitled.{}", tab.language.default_extension())
        };
        let receiver = cx.prompt_for_new_path(&dir, Some(&suggested));

        cx.spawn_in(window, async move |view, window| {
            let path = receiver.await.ok()?.ok()??;
            let _ = window.update(|window, cx| {
                let _ = view.update(cx, |this, cx| {
                    this.write_tab_to_path(tab_id, path, window, cx);
                });
            });
            Some(())
        })
        .detach();
    }

    fn write_tab_to_path(
        &mut self,
        tab_id: TabId,
        path: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(tab) = self.tabs.iter().find(|t| t.id == tab_id) else {
            return;
        };
        let text = tab.content.read(cx).text().to_string();
        let encoding = tab.encoding.clone();

        cx.spawn_in(window, async move |view, window| {
            let path_for_io = path.clone();
            let enc_for_io = encoding.clone();
            let outcome = window
                .background_executor()
                .spawn(async move { save_text_to_disk(&path_for_io, &text, &enc_for_io) })
                .await;

            let _ = window.update(|window, cx| {
                let _ = view.update(cx, |this, cx| match outcome {
                    Ok((mtime, fell_back)) => {
                        let canonical = std::fs::canonicalize(&path).unwrap_or(path);
                        if this.settings.app.watch_files {
                            this.file_watcher.watch(&canonical);
                        }
                        if let Some(tab) = this.tabs.iter_mut().find(|t| t.id == tab_id) {
                            tab.mark_saved(canonical.clone(), mtime, cx);
                            if fell_back {
                                tab.encoding = "UTF-8".to_string();
                            }
                            let detected = crate::scribolt::languages::detect_from_filename(
                                &canonical.to_string_lossy(),
                            );
                            if tab.language == SupportedLanguage::Plain
                                && detected != SupportedLanguage::Plain
                            {
                                tab.set_language(detected, cx);
                            }
                        }
                        this.settings.add_recent_file(canonical);
                        let _ = this.settings.save();
                        window.push_notification(
                            (
                                NotificationType::Success,
                                SharedString::from(if fell_back {
                                    tr().notif_saved_utf8_fallback
                                } else {
                                    tr().notif_saved
                                }),
                            ),
                            cx,
                        );
                        cx.notify();
                    }
                    Err(err) => {
                        window.push_notification(
                            (
                                NotificationType::Error,
                                SharedString::from(format!("{}: {err}", tr().notif_save_failed)),
                            ),
                            cx,
                        );
                    }
                });
            });
        })
        .detach();
    }

    fn activate_tab_index(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        if index < self.tabs.len() {
            self.active_tab_index = Some(index);
            self.sync_search_bar_editor(cx);
            self.focus_active_editor(window, cx);
            cx.notify();
        }
    }

    fn activate_tab_by_id(&mut self, id: TabId, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(idx) = self.tabs.iter().position(|t| t.id == id) {
            self.activate_tab_index(idx, window, cx);
        }
    }

    fn close_tab_by_id(&mut self, id: TabId, window: &mut Window, cx: &mut Context<Self>) {
        let Some(idx) = self.tabs.iter().position(|t| t.id == id) else {
            return;
        };
        let removed = self.tabs.remove(idx);
        self.tab_subscriptions.remove(&removed.id);
        if let Some(path) = &removed.path {
            self.file_watcher.unwatch(path);
        }
        if let Some(preview) = &self.markdown_preview {
            if preview.read(cx).tab_id == removed.id {
                self.markdown_preview = None;
            }
        }
        if self.tabs.is_empty() {
            self.active_tab_index = None;
            self.new_tab(window, cx);
        } else {
            let next_idx = idx.min(self.tabs.len() - 1);
            self.active_tab_index = Some(next_idx);
            self.sync_search_bar_editor(cx);
            self.focus_active_editor(window, cx);
        }
        cx.notify();
    }

    fn close_active_tab(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(id) = self.active_tab().map(|t| t.id) {
            self.close_tab_by_id(id, window, cx);
        }
    }

    fn cycle_tab(&mut self, forward: bool, window: &mut Window, cx: &mut Context<Self>) {
        let len = self.tabs.len();
        if len <= 1 {
            return;
        }
        let current = self.active_tab_index.unwrap_or(0);
        let next = if forward {
            (current + 1) % len
        } else {
            (current + len - 1) % len
        };
        self.activate_tab_index(next, window, cx);
    }

    fn sync_search_bar_editor(&self, cx: &mut App) {
        let editor = self.active_tab().map(|t| t.content.clone());
        self.search_bar
            .update(cx, |bar, cx| bar.set_editor(editor, cx));
    }

    fn focus_active_editor(&self, window: &mut Window, cx: &mut App) {
        if let Some(tab) = self.active_tab() {
            tab.content.update(cx, |state, cx| state.focus(window, cx));
        }
    }

    fn open_search_modal(&mut self, mode: SearchMode, window: &mut Window, cx: &mut Context<Self>) {
        let editor = self.active_tab().map(|t| t.content.clone());
        self.search_bar.update(cx, |bar, cx| {
            bar.open(mode, editor, window, cx);
        });
        cx.notify();
    }

    fn open_jump_to_line_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let s = tr();
        let input = cx.new(|cx| InputState::new(window, cx).placeholder(s.jump_placeholder));
        let view = cx.entity();

        window.open_dialog(cx, move |dialog, _, _| {
            let input_ref = input.clone();
            let view_ref = view.clone();
            dialog
                .title(s.jump_title)
                .w(px(340.0))
                .content(move |content, window, cx| {
                    let inp_focus = input_ref.clone();
                    window.defer(cx, move |window, cx| {
                        inp_focus.update(cx, |st, cx| st.focus(window, cx));
                    });
                    let inp_enter = input_ref.clone();
                    let view_enter = view_ref.clone();
                    let inp_btn = input_ref.clone();
                    let view_btn = view_ref.clone();
                    content.child(
                        v_flex()
                            .w_full()
                            .gap_3()
                            .child(
                                div()
                                    .on_action(move |_: &Enter, window, cx| {
                                        if let Ok(line) =
                                            inp_enter.read(cx).value().trim().parse::<usize>()
                                        {
                                            window.close_dialog(cx);
                                            view_enter.update(cx, |this, cx| {
                                                if let Some(tab) = this.active_tab() {
                                                    tab.jump_to_line(line, window, cx);
                                                }
                                            });
                                        }
                                    })
                                    .child(Input::new(&input_ref).small()),
                            )
                            .child(
                                h_flex()
                                    .justify_end()
                                    .gap_2()
                                    .child(
                                        Button::new("jump-cancel")
                                            .label(s.cancel)
                                            .small()
                                            .ghost()
                                            .on_click(|_, window, cx| window.close_dialog(cx)),
                                    )
                                    .child(
                                        Button::new("jump-go")
                                            .label(s.go)
                                            .small()
                                            .primary()
                                            .on_click(move |_, window, cx| {
                                                if let Ok(line) =
                                                    inp_btn.read(cx).value().trim().parse::<usize>()
                                                {
                                                    window.close_dialog(cx);
                                                    view_btn.update(cx, |this, cx| {
                                                        if let Some(tab) = this.active_tab() {
                                                            tab.jump_to_line(line, window, cx);
                                                        }
                                                    });
                                                }
                                            }),
                                    ),
                            ),
                    )
                })
        });
    }

    fn toggle_markdown_preview(&mut self, cx: &mut Context<Self>) {
        if let Some(tab) = self.active_tab_mut() {
            tab.show_markdown_preview = !tab.show_markdown_preview;
            cx.notify();
        }
    }

    fn toggle_csv_view(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(tab) = self.active_tab_mut() {
            if tab.language == SupportedLanguage::Csv {
                tab.csv_view_mode = match tab.csv_view_mode {
                    CsvViewMode::Table => CsvViewMode::Text,
                    CsvViewMode::Text => {
                        tab.csv_table = None;
                        CsvViewMode::Table
                    }
                };
                if tab.csv_view_mode == CsvViewMode::Table {
                    tab.ensure_csv_table(window, cx);
                }
                cx.notify();
            }
        }
    }

    fn toggle_log_tail(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(tab) = self.active_tab_mut() else {
            return;
        };
        if tab.path.is_none() {
            window.push_notification(
                (
                    NotificationType::Info,
                    SharedString::from(tr().notif_log_tail_needs_file),
                ),
                cx,
            );
            return;
        }
        tab.log_tail = !tab.log_tail;
        let locked = tab.is_locked();
        if let Some(path) = &tab.path {
            if let Ok(meta) = std::fs::metadata(path) {
                tab.log_tail_offset = meta.len();
            }
        }
        tab.content.update(cx, |state, cx| {
            state.set_readonly(locked, cx);
        });
        cx.notify();
    }

    fn toggle_soft_wrap(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.settings.editor.soft_wrap = !self.settings.editor.soft_wrap;
        let settings = self.settings.editor.clone();
        for tab in &mut self.tabs {
            tab.apply_settings(&settings, window, cx);
        }
        let _ = self.settings.save();
        cx.notify();
    }

    fn apply_document_transform(
        &mut self,
        label: &str,
        transform: impl FnOnce(&str) -> anyhow::Result<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(tab) = self.active_tab() else {
            return;
        };
        if tab.is_locked() {
            return;
        }
        let current = tab.content.read(cx).text().to_string();
        match transform(&current) {
            Ok(updated) => {
                let content = tab.content.clone();
                content.update(cx, |state, cx| {
                    replace_editor_text_undoable(state, &updated, window, cx);
                });
                window.push_notification(
                    (
                        NotificationType::Success,
                        SharedString::from(format!("{label} {}", tr().notif_transform_applied)),
                    ),
                    cx,
                );
            }
            Err(err) => {
                window.push_notification(
                    (
                        NotificationType::Error,
                        SharedString::from(format!(
                            "{label} {}: {err}",
                            tr().notif_transform_failed
                        )),
                    ),
                    cx,
                );
            }
        }
    }

    fn format_active_document(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(tab) = self.active_tab() else {
            return;
        };
        // Never format binary / rich documents (PPTX, XLSX, DOCX, DOC, PDF, Images) or read-only buffers
        if tab.rich.is_some() || tab.is_locked() {
            return;
        }
        let lang = tab.language;
        let current = tab.content.read(cx).text().to_string();
        if !can_format_language(lang, &current) {
            return;
        }
        let tab_size = self.settings.editor.tab_size;
        self.apply_document_transform(
            tr().menu_format_doc,
            move |text| format_document(lang, text, tab_size),
            window,
            cx,
        );
    }

    fn toggle_ai_panel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.ai_panel_visible = !self.ai_panel_visible;
        if self.ai_panel_visible {
            self.ai_panel.update(cx, |panel, cx| panel.focus_input(window, cx));
        } else {
            self.focus_active_editor(window, cx);
        }
        cx.notify();
    }

    /// Switch the UI locale live across menus, inputs, context menus, and all views.
    fn apply_locale(&mut self, locale: Locale, window: &mut Window, cx: &mut Context<Self>) {
        self.settings.app.locale = locale;
        i18n::set_locale(locale);
        let _ = self.settings.save();
        init_menus(cx);
        self.last_window_title.clear();
        self.search_bar
            .update(cx, |bar, cx| bar.refresh_locale(window, cx));
        self.ai_panel
            .update(cx, |panel, cx| panel.refresh_locale(window, cx));
        cx.refresh_windows();
        cx.notify();
    }

    fn reveal_active_file_in_manager(&self) {
        if let Some(path) = self.active_tab().and_then(|t| t.path.as_ref()) {
            let target = path.parent().unwrap_or(path);
            let _ = open::that(target);
        }
    }

    /// Capture right-clicks on the editor and show Scribolt's fully localized context menu
    /// (including AI Edit / AI Assistant shortcuts).
    fn on_editor_right_click(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if event.button != MouseButton::Right {
            return;
        }
        cx.stop_propagation();

        let Some(tab) = self.active_tab() else {
            return;
        };
        let editor_focus = tab.content.focus_handle(cx);
        let has_file = tab.path.is_some();
        let editable = !tab.is_locked();
        let is_rich = tab.rich.is_some();
        let lang = tab.language;
        let can_format = !is_rich && editable && {
            let sample = tab.content.read(cx).text().to_string();
            can_format_language(lang, &sample)
        };
        let is_json_format = can_format
            && (lang == SupportedLanguage::Json
                || (lang == SupportedLanguage::Plain && {
                    let text = tab.content.read(cx).text().to_string();
                    let t = text.trim();
                    (t.starts_with('{') && t.ends_with('}'))
                        || (t.starts_with('[') && t.ends_with(']'))
                }));
        let position = event.position;
        let s = tr();

        let menu = PopupMenu::build(window, cx, move |mut menu, _window, _cx| {
            menu = menu
                .action_context(editor_focus)
                .menu(s.ctx_ai_panel, Box::new(ToggleAiPanel))
                .separator()
                .menu_with_enable(s.menu_undo, Box::new(gpui_kit::component::input::Undo), editable)
                .menu_with_enable(s.menu_redo, Box::new(gpui_kit::component::input::Redo), editable)
                .separator()
                .menu_with_enable(s.menu_cut, Box::new(gpui_kit::component::input::Cut), editable)
                .menu(s.menu_copy, Box::new(gpui_kit::component::input::Copy))
                .menu_with_enable(s.menu_paste, Box::new(gpui_kit::component::input::Paste), editable)
                .menu(s.ctx_select_all, Box::new(gpui_kit::component::input::SelectAll));

            if can_format {
                menu = menu
                    .separator()
                    .menu(s.ctx_format_doc, Box::new(FormatDocument));
                if is_json_format {
                    menu = menu.menu(s.menu_minify_json, Box::new(MinifyJson));
                }
            }

            menu = menu
                .separator()
                .menu(s.menu_find, Box::new(FindInFile))
                .menu(s.menu_find_replace, Box::new(FindAndReplace));

            if has_file {
                menu = menu
                    .separator()
                    .menu(s.ctx_reveal_in_fm, Box::new(RevealInFileManager));
            }
            menu
        });

        let sub = cx.subscribe_in(
            &menu,
            window,
            |this: &mut Self, _, _: &DismissEvent, _, cx| {
                this.editor_context_menu = None;
                this.editor_context_menu_sub = None;
                cx.notify();
            },
        );
        self.editor_context_menu = Some((position, menu));
        self.editor_context_menu_sub = Some(sub);
        cx.notify();
    }

    fn switch_ui_language(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let next = self.settings.app.locale.next();
        self.apply_locale(next, window, cx);
        window.push_notification(
            (
                NotificationType::Info,
                SharedString::from(format!(
                    "{}: {}",
                    tr().notif_ui_lang_switched,
                    next.display_name()
                )),
            ),
            cx,
        );
    }

    fn refresh_all_editor_highlighters(&self, cx: &mut App) {
        for tab in &self.tabs {
            tab.content.update(cx, |state, cx| state.refresh(cx));
        }
        self.search_bar
            .update(cx, |bar, cx| bar.refresh_decorations(cx));
    }

    /// Hot-switch between Dark and Light appearance modes, remembering the user's
    /// preferred theme for each mode.
    fn toggle_theme_mode(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let next_mode = self.settings.app.appearance.toggled();
        let preferred = match next_mode {
            AppearanceMode::Dark => self.settings.app.dark_theme.clone(),
            AppearanceMode::Light => self.settings.app.light_theme.clone(),
        };
        let applied_name = apply_appearance_mode(next_mode, &preferred, cx);
        self.settings.app.appearance = next_mode;
        self.settings.app.theme = applied_name.clone();
        match next_mode {
            AppearanceMode::Dark => self.settings.app.dark_theme = applied_name.clone(),
            AppearanceMode::Light => self.settings.app.light_theme = applied_name.clone(),
        }
        let _ = self.settings.save();
        self.refresh_all_editor_highlighters(cx);
        window.push_notification(
            (
                NotificationType::Info,
                SharedString::from(format!("{}: {applied_name}", tr().notif_theme_switched)),
            ),
            cx,
        );
        cx.notify();
    }

    fn select_theme_by_name(&mut self, name: String, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(mode) = apply_theme_by_name(&name, cx) {
            self.settings.app.appearance = mode;
            self.settings.app.theme = name.clone();
            match mode {
                AppearanceMode::Dark => self.settings.app.dark_theme = name.clone(),
                AppearanceMode::Light => self.settings.app.light_theme = name.clone(),
            }
            let _ = self.settings.save();
            self.refresh_all_editor_highlighters(cx);
            window.push_notification(
                (
                    NotificationType::Info,
                    SharedString::from(format!("{}: {name}", tr().notif_theme_switched)),
                ),
                cx,
            );
            cx.notify();
        }
    }

    fn open_theme_picker(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let themes = available_theme_previews(cx);
        self.command_palette
            .update(cx, |p, cx| p.open_themes(themes, window, cx));
    }

    fn check_for_updates(&mut self, silent: bool, window: &mut Window, cx: &mut Context<Self>) {
        if !silent {
            window.push_notification(
                (
                    NotificationType::Info,
                    SharedString::from(tr().update_checking),
                ),
                cx,
            );
        }
        cx.spawn_in(window, async move |view, window| {
            let result = window
                .background_executor()
                .spawn(async { updater::check_latest_release() })
                .await;
            let _ = window.update(|window, cx| {
                let _ = view.update(cx, |this, cx| match result {
                    Ok(UpdateCheckResult::UpdateAvailable(info)) => {
                        this.open_update_available_dialog(info, window, cx);
                    }
                    Ok(UpdateCheckResult::UpToDate { current_version, .. }) => {
                        if !silent {
                            window.push_notification(
                                (
                                    NotificationType::Success,
                                    SharedString::from(format!(
                                        "{} (v{current_version})",
                                        tr().update_up_to_date
                                    )),
                                ),
                                cx,
                            );
                        }
                    }
                    Ok(UpdateCheckResult::NoReleasesYet) => {
                        if !silent {
                            window.push_notification(
                                (
                                    NotificationType::Info,
                                    SharedString::from(tr().update_no_releases),
                                ),
                                cx,
                            );
                        }
                    }
                    Err(err) => {
                        if !silent {
                            window.push_notification(
                                (
                                    NotificationType::Error,
                                    SharedString::from(format!(
                                        "{}: {err}",
                                        tr().update_check_failed
                                    )),
                                ),
                                cx,
                            );
                        }
                    }
                });
            });
        })
        .detach();
    }

    fn download_and_install_update(
        &mut self,
        target_version: String,
        asset: ReleaseAsset,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        window.push_notification(
            (
                NotificationType::Info,
                SharedString::from(tr().update_downloading),
            ),
            cx,
        );
        cx.spawn_in(window, async move |view, window| {
            let result = window
                .background_executor()
                .spawn(async move { updater::download_installer(&asset) })
                .await;
            let _ = window.update(|window, cx| match result {
                Ok(installer_path) => {
                    let _ = view.update(cx, |this, cx| {
                        this.open_confirm_close_update_dialog(
                            target_version,
                            installer_path,
                            window,
                            cx,
                        );
                    });
                }
                Err(err) => {
                    window.push_notification(
                        (
                            NotificationType::Error,
                            SharedString::from(format!(
                                "{}: {err}",
                                tr().update_download_failed
                            )),
                        ),
                        cx,
                    );
                }
            });
        })
        .detach();
    }

    fn open_confirm_close_update_dialog(
        &self,
        target_version: String,
        installer_path: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let s = tr();
        let view = cx.entity();
        window.open_dialog(cx, move |dialog, _, _| {
            let version = target_version.clone();
            let path = installer_path.clone();
            let view = view.clone();
            dialog
                .title(s.update_ready_title)
                .w(px(420.0))
                .content(move |content, _, cx| {
                    let fg = cx.theme().foreground;
                    let muted = cx.theme().muted_foreground;
                    let primary = cx.theme().primary;
                    let path_for_launch = path.clone();
                    let view_for_close = view.clone();

                    content.child(
                        v_flex()
                            .w_full()
                            .gap_3()
                            .child(
                                h_flex()
                                    .w_full()
                                    .items_center()
                                    .gap_3()
                                    .child(
                                        div()
                                            .w(px(40.0))
                                            .h(px(40.0))
                                            .rounded_xl()
                                            .overflow_hidden()
                                            .flex_shrink_0()
                                            .child(img("icon.png").w(px(40.0)).h(px(40.0))),
                                    )
                                    .child(
                                        v_flex()
                                            .gap_1()
                                            .child(
                                                div()
                                                    .text_sm()
                                                    .font_semibold()
                                                    .text_color(fg)
                                                    .child(s.update_ready_title),
                                            )
                                            .child(
                                                h_flex()
                                                    .items_center()
                                                    .gap_1p5()
                                                    .text_xs()
                                                    .text_color(muted)
                                                    .child(format!("v{CURRENT_VERSION}"))
                                                    .child("→")
                                                    .child(
                                                        div()
                                                            .px_1p5()
                                                            .py(px(1.0))
                                                            .rounded_full()
                                                            .bg(primary.opacity(0.15))
                                                            .text_color(primary)
                                                            .font_semibold()
                                                            .child(format!("v{version}")),
                                                    ),
                                            ),
                                    ),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(muted)
                                    .child(s.update_ready_desc),
                            )
                            .child(
                                h_flex()
                                    .w_full()
                                    .pt_2()
                                    .justify_end()
                                    .gap_2()
                                    .child(
                                        Button::new("update-confirm-later")
                                            .label(s.update_later)
                                            .small()
                                            .ghost()
                                            .on_click(|_, window, cx| window.close_dialog(cx)),
                                    )
                                    .child(
                                        Button::new("update-confirm-close-now")
                                            .icon(Icon::new(IconName::RefreshCw).size(px(12.0)))
                                            .label(s.update_close_and_install)
                                            .small()
                                            .primary()
                                            .on_click(move |_, window, cx| {
                                                window.close_dialog(cx);
                                                let _ = view_for_close
                                                    .read(cx)
                                                    .on_window_close(cx);
                                                match updater::launch_silent_upgrade(
                                                    &path_for_launch,
                                                ) {
                                                    Ok(()) => {
                                                        cx.quit();
                                                    }
                                                    Err(err) => {
                                                        window.push_notification(
                                                            (
                                                                NotificationType::Error,
                                                                SharedString::from(format!(
                                                                    "{}: {err}",
                                                                    tr().update_launch_failed
                                                                )),
                                                            ),
                                                            cx,
                                                        );
                                                    }
                                                }
                                            }),
                                    ),
                            ),
                    )
                })
        });
    }

    fn open_update_available_dialog(
        &self,
        info: ReleaseInfo,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let s = tr();
        let view = cx.entity();
        window.open_dialog(cx, move |dialog, _, _| {
            let info = info.clone();
            let view = view.clone();
            dialog
                .title(s.update_dialog_title)
                .w(px(460.0))
                .content(move |content, _, cx| {
                    let fg = cx.theme().foreground;
                    let muted = cx.theme().muted_foreground;
                    let border = cx.theme().border;
                    let card_bg = cx.theme().secondary;
                    let primary = cx.theme().primary;

                    let notes = if info.body.trim().is_empty() {
                        info.name.clone()
                    } else {
                        info.body.trim().to_string()
                    };
                    let release_url = info.html_url.clone();
                    let installer_asset = info.installer_asset.clone();
                    let view_for_dl = view.clone();

                    let mut footer = h_flex().w_full().pt_2().justify_end().gap_2().child(
                        Button::new("update-later")
                            .label(s.update_later)
                            .small()
                            .ghost()
                            .on_click(|_, window, cx| window.close_dialog(cx)),
                    );

                    footer = footer.child(
                        Button::new("update-open-github")
                            .icon(Icon::new(IconName::ExternalLink).size(px(12.0)))
                            .label(s.update_open_release_page)
                            .small()
                            .ghost()
                            .on_click(move |_, window, cx| {
                                let _ = open::that(&release_url);
                                window.close_dialog(cx);
                            }),
                    );

                    if let Some(asset) = installer_asset {
                        let target_ver = info.version.clone();
                        footer = footer.child(
                            Button::new("update-download-install")
                                .icon(Icon::new(IconName::Download).size(px(12.0)))
                                .label(s.update_download_install)
                                .small()
                                .primary()
                                .on_click(move |_, window, cx| {
                                    window.close_dialog(cx);
                                    let asset_clone = asset.clone();
                                    let ver_clone = target_ver.clone();
                                    view_for_dl.update(cx, |this, cx| {
                                        this.download_and_install_update(
                                            ver_clone,
                                            asset_clone,
                                            window,
                                            cx,
                                        );
                                    });
                                }),
                        );
                    }

                    content.child(
                        v_flex()
                            .w_full()
                            .gap_3()
                            .child(
                                h_flex()
                                    .w_full()
                                    .items_center()
                                    .gap_3()
                                    .child(
                                        div()
                                            .w(px(44.0))
                                            .h(px(44.0))
                                            .rounded_xl()
                                            .overflow_hidden()
                                            .flex_shrink_0()
                                            .child(img("icon.png").w(px(44.0)).h(px(44.0))),
                                    )
                                    .child(
                                        v_flex()
                                            .flex_1()
                                            .min_w_0()
                                            .gap_1()
                                            .child(
                                                div()
                                                    .text_sm()
                                                    .font_semibold()
                                                    .text_color(fg)
                                                    .child(info.name.clone()),
                                            )
                                            .child(
                                                h_flex()
                                                    .items_center()
                                                    .gap_1p5()
                                                    .text_xs()
                                                    .text_color(muted)
                                                    .child(format!("v{CURRENT_VERSION}"))
                                                    .child("→")
                                                    .child(
                                                        div()
                                                            .px_1p5()
                                                            .py(px(1.0))
                                                            .rounded_full()
                                                            .bg(primary.opacity(0.15))
                                                            .text_color(primary)
                                                            .font_semibold()
                                                            .child(format!("v{}", info.version)),
                                                    ),
                                            ),
                                    ),
                            )
                            .child(
                                v_flex()
                                    .w_full()
                                    .gap_1()
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_semibold()
                                            .text_color(muted)
                                            .child(s.update_release_notes),
                                    )
                                    .child(
                                        div()
                                            .id("update-release-notes")
                                            .w_full()
                                            .max_h(px(200.0))
                                            .overflow_y_scroll()
                                            .p_2p5()
                                            .rounded_lg()
                                            .bg(card_bg.opacity(0.6))
                                            .border_1()
                                            .border_color(border)
                                            .text_xs()
                                            .text_color(fg)
                                            .child(notes),
                                    ),
                            )
                            .child(footer),
                    )
                })
        });
    }

    fn open_about_dialog(&self, window: &mut Window, cx: &mut Context<Self>) {
        let s = tr();
        let view = cx.entity();
        window.open_dialog(cx, move |dialog, _, _| {
            let view = view.clone();
            dialog
                .title(s.about_title)
                .w(px(380.0))
                .content(move |content, _, cx| {
                    let fg = cx.theme().foreground;
                    let muted = cx.theme().muted_foreground;
                    let border = cx.theme().border;
                    let card_bg = cx.theme().secondary;
                    let view_for_update = view.clone();
                    content.child(
                        v_flex()
                            .w_full()
                            .py_3()
                            .gap_3()
                            .items_center()
                            .child(
                                div()
                                    .w(px(68.0))
                                    .h(px(68.0))
                                    .rounded_2xl()
                                    .overflow_hidden()
                                    .child(img("icon.png").w(px(68.0)).h(px(68.0))),
                            )
                            .child(
                                v_flex()
                                    .items_center()
                                    .gap_1()
                                    .child(
                                        div()
                                            .text_base()
                                            .font_semibold()
                                            .text_color(fg)
                                            .child(s.app_full_title),
                                    )
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(muted)
                                            .text_center()
                                            .child(s.app_tagline),
                                    ),
                            )
                            .child(
                                h_flex()
                                    .px_2p5()
                                    .py_1()
                                    .rounded_full()
                                    .bg(card_bg)
                                    .border_1()
                                    .border_color(border)
                                    .text_xs()
                                    .text_color(muted)
                                    .child(format!(
                                        "Scribolt (scribolt) v{CURRENT_VERSION}"
                                    )),
                            )
                            .child(
                                h_flex()
                                    .pt_1()
                                    .gap_2()
                                    .child(
                                        Button::new("about-check-updates")
                                            .icon(Icon::new(IconName::RefreshCw).size(px(12.0)))
                                            .label(s.about_check_updates)
                                            .small()
                                            .primary()
                                            .on_click(move |_, window, cx| {
                                                window.close_dialog(cx);
                                                view_for_update.update(cx, |this, cx| {
                                                    this.check_for_updates(false, window, cx);
                                                });
                                            }),
                                    )
                                    .child(
                                        Button::new("about-github-repo")
                                            .icon(Icon::new(IconName::ExternalLink).size(px(12.0)))
                                            .label(s.about_github_repo)
                                            .small()
                                            .ghost()
                                            .on_click(|_, _, _| {
                                                let _ = open::that(GITHUB_REPO_URL);
                                            }),
                                    ),
                            ),
                    )
                })
        });
    }

    fn open_settings_modal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let view = cx.entity();
        open_settings_dialog(&self.settings, window, cx, move |updated, window, cx| {
            view.update(cx, |this, cx| {
                let locale_changed = this.settings.app.locale != updated.app.locale;
                let theme_changed = this.settings.app.theme != updated.app.theme
                    || this.settings.app.appearance != updated.app.appearance;
                this.settings = updated;
                if theme_changed {
                    let applied = apply_appearance_mode(
                        this.settings.app.appearance,
                        &this.settings.app.theme,
                        cx,
                    );
                    this.settings.app.theme = applied;
                    this.refresh_all_editor_highlighters(cx);
                }
                if locale_changed {
                    let new_locale = this.settings.app.locale;
                    this.apply_locale(new_locale, window, cx);
                } else {
                    let _ = this.settings.save();
                }
                let ed_settings = this.settings.editor.clone();
                let ai_cfg = this.settings.ai.clone();
                for tab in &mut this.tabs {
                    tab.apply_settings(&ed_settings, window, cx);
                }
                this.ai_panel.update(cx, |panel, _| panel.update_config(ai_cfg));
                window.push_notification(
                    (
                        NotificationType::Success,
                        SharedString::from(tr().notif_settings_saved),
                    ),
                    cx,
                );
                cx.notify();
            });
        });
    }

    fn apply_ai_replacement(
        &mut self,
        target_range: Option<Range<usize>>,
        replacement: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(tab) = self.active_tab() else {
            return;
        };
        if tab.is_locked() {
            window.push_notification(
                (
                    NotificationType::Warning,
                    SharedString::from(tr().notif_ai_readonly),
                ),
                cx,
            );
            return;
        }
        let content = tab.content.clone();
        content.update(cx, |state, cx| {
            if let Some(range) = target_range {
                let len = state.text().len();
                if range.end <= len {
                    replace_editor_range(state, range, &replacement, window, cx);
                } else {
                    replace_editor_text_undoable(state, &replacement, window, cx);
                }
            } else {
                replace_editor_text_undoable(state, &replacement, window, cx);
            }
            state.focus(window, cx);
        });
        window.push_notification(
            (
                NotificationType::Success,
                SharedString::from(tr().notif_ai_applied),
            ),
            cx,
        );
        cx.notify();
    }

    fn insert_ai_text(&mut self, text: String, window: &mut Window, cx: &mut Context<Self>) {
        let Some(tab) = self.active_tab() else {
            return;
        };
        if tab.is_locked() {
            return;
        }
        let content = tab.content.clone();
        content.update(cx, |state, cx| {
            let sel = state.selected_range();
            let pos = sel.end.min(state.text().len());
            let prefix = if pos > 0 { "\n" } else { "" };
            replace_editor_range(state, pos..pos, &format!("{prefix}{text}"), window, cx);
            state.focus(window, cx);
        });
        cx.notify();
    }

    fn handle_tab_bar_event(
        &mut self,
        event: TabBarEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            TabBarEvent::NewTab => self.new_tab(window, cx),
            TabBarEvent::OpenFile => self.open_file_picker(window, cx),
            TabBarEvent::SaveFile => self.save_active_file(window, cx),
            TabBarEvent::Activate(id) => self.activate_tab_by_id(id, window, cx),
            TabBarEvent::Close(id) => self.close_tab_by_id(id, window, cx),
            TabBarEvent::ToggleAiPanel => self.toggle_ai_panel(window, cx),
            TabBarEvent::ToggleThemeMode => self.toggle_theme_mode(window, cx),
            TabBarEvent::OpenCommandPalette => {
                self.command_palette
                    .update(cx, |p, cx| p.open_commands(window, cx));
            }
            TabBarEvent::OpenSettings => self.open_settings_modal(window, cx),
            TabBarEvent::ShowAbout => self.open_about_dialog(window, cx),
            TabBarEvent::CloseWindow => {
                let _ = self.on_window_close(cx);
                window.remove_window();
            }
        }
    }

    fn handle_status_bar_event(
        &mut self,
        event: StatusBarEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            StatusBarEvent::JumpToLine => self.open_jump_to_line_dialog(window, cx),
            StatusBarEvent::SelectLanguage => {
                self.command_palette
                    .update(cx, |p, cx| p.open_languages(window, cx));
            }
            StatusBarEvent::ToggleMarkdownPreview => self.toggle_markdown_preview(cx),
            StatusBarEvent::ToggleCsvView => self.toggle_csv_view(window, cx),
            StatusBarEvent::ToggleLogTail => self.toggle_log_tail(window, cx),
            StatusBarEvent::SwitchUiLanguage => self.switch_ui_language(window, cx),
            StatusBarEvent::OpenAiSettings => self.open_settings_modal(window, cx),
        }
    }

    fn handle_ai_panel_event(
        &mut self,
        event: AiPanelEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            AiPanelEvent::RunPrompt { prompt, mode } => {
                let captured = self.active_tab().map(|t| t.capture_ai_context(cx));
                let (editor_ctx, target_range) = match captured {
                    Some((ctx, range)) => (Some(ctx), range),
                    None => (None, None),
                };
                self.ai_panel.update(cx, |panel, cx| {
                    panel.start_turn(prompt, mode, editor_ctx, target_range, window, cx);
                });
            }
            AiPanelEvent::ApplyToEditor { target_range, text } => {
                let effective_range =
                    target_range.or_else(|| self.active_tab().and_then(|t| t.capture_ai_context(cx).1));
                self.apply_ai_replacement(effective_range, text, window, cx);
            }
            AiPanelEvent::InsertAtCursor(code) => {
                self.insert_ai_text(code, window, cx);
            }
            AiPanelEvent::OpenSettings => self.open_settings_modal(window, cx),
            AiPanelEvent::ClosePanel => {
                self.ai_panel_visible = false;
                self.focus_active_editor(window, cx);
                cx.notify();
            }
        }
    }

    fn handle_palette_event(
        &mut self,
        event: CommandPaletteEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let CommandPaletteEvent::Execute(action) = event;
        match action {
            PaletteAction::NewTab => self.new_tab(window, cx),
            PaletteAction::OpenFile => self.open_file_picker(window, cx),
            PaletteAction::SaveFile => self.save_active_file(window, cx),
            PaletteAction::SaveFileAs => self.save_active_file_as(window, cx),
            PaletteAction::CloseTab => self.close_active_tab(window, cx),
            PaletteAction::FindInFile => self.open_search_modal(SearchMode::Find, window, cx),
            PaletteAction::JumpToLine => self.open_jump_to_line_dialog(window, cx),
            PaletteAction::ToggleMarkdownPreview => self.toggle_markdown_preview(cx),
            PaletteAction::ToggleCsvView => self.toggle_csv_view(window, cx),
            PaletteAction::ToggleLogTail => self.toggle_log_tail(window, cx),
            PaletteAction::ToggleSoftWrap => self.toggle_soft_wrap(window, cx),
            PaletteAction::FormatDocument => self.format_active_document(window, cx),
            PaletteAction::FormatJson => {
                self.apply_document_transform(tr().menu_format_json, format_json_pretty, window, cx);
            }
            PaletteAction::MinifyJson => {
                self.apply_document_transform(tr().menu_minify_json, format_json_minify, window, cx);
            }
            PaletteAction::TrimWhitespace => {
                self.apply_document_transform(
                    tr().menu_trim_whitespace,
                    |s| Ok(trim_trailing_whitespace(s)),
                    window,
                    cx,
                );
            }
            PaletteAction::ToggleAiPanel => self.toggle_ai_panel(window, cx),
            PaletteAction::OpenSettings => self.open_settings_modal(window, cx),
            PaletteAction::CheckForUpdates => self.check_for_updates(false, window, cx),
            PaletteAction::ShowAbout => self.open_about_dialog(window, cx),
            PaletteAction::OpenLanguagePicker => {
                self.command_palette
                    .update(cx, |p, cx| p.open_languages(window, cx));
            }
            PaletteAction::OpenThemePicker => self.open_theme_picker(window, cx),
            PaletteAction::ToggleThemeMode => self.toggle_theme_mode(window, cx),
            PaletteAction::SwitchUiLanguage => self.switch_ui_language(window, cx),
            PaletteAction::SelectLanguage(lang) => {
                if let Some(tab) = self.active_tab_mut() {
                    tab.set_language(lang, cx);
                    cx.notify();
                }
            }
            PaletteAction::SelectTheme(name) => self.select_theme_by_name(name, window, cx),
        }
    }

    fn poll_file_watcher_and_log_tail(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // 1. Live log tailing for any tab in log_tail mode.
        for tab in &mut self.tabs {
            if tab.log_tail {
                if let Some(path) = &tab.path {
                    if let Ok((appended, new_offset)) = read_appended_tail(path, tab.log_tail_offset) {
                        if !appended.is_empty() {
                            tab.log_tail_offset = new_offset;
                            let content = tab.content.clone();
                            content.update(cx, |state, cx| {
                                let mut full = state.text().to_string();
                                full.push_str(&appended);
                                replace_editor_text_no_undo(state, &full, window, cx);
                            });
                            cx.notify();
                        }
                    }
                }
            }
        }

        // 2. Auto-reload unmodified local files changed externally on disk.
        if !self.settings.app.watch_files {
            return;
        }
        let changed_paths = self.file_watcher.take_changed_paths();
        for changed in changed_paths {
            let canonical = std::fs::canonicalize(&changed).unwrap_or(changed);
            for tab in &mut self.tabs {
                if tab.log_tail || tab.modified || tab.rich.is_some() {
                    continue;
                }
                if tab.path.as_deref() == Some(canonical.as_path()) {
                    if let Ok(loaded) = read_file_from_disk(&canonical) {
                        if loaded.modified_time != tab.file_last_modified {
                            tab.file_last_modified = loaded.modified_time;
                            let content = tab.content.clone();
                            let new_text = loaded.decoded.content;
                            let (hash, len) = crate::scribolt::ui::tab::fingerprint_str(&new_text);
                            tab.saved_hash = hash;
                            tab.saved_len = len;
                            tab.csv_table = None;
                            content.update(cx, |state, cx| {
                                replace_editor_text_no_undo(state, &new_text, window, cx);
                            });
                            cx.notify();
                        }
                    }
                }
            }
        }
    }

    fn sync_chrome_views(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let active_idx = self.active_tab_index;
        let summaries: Vec<TabSummary> = self
            .tabs
            .iter()
            .enumerate()
            .map(|(i, tab)| TabSummary {
                id: tab.id,
                title: tab.title.clone(),
                language: tab.language,
                rich_kind: tab.rich.as_ref().map(RichTabState::kind),
                modified: tab.modified,
                read_only: tab.read_only,
                active: Some(i) == active_idx,
            })
            .collect();

        let action_focus = self
            .active_tab()
            .map(|t| t.content.focus_handle(cx))
            .or_else(|| Some(self.focus_handle.clone()));
        let is_dark_theme = cx.theme().is_dark();
        let ai_panel_open = self.ai_panel_visible;
        self.tab_bar.update(cx, |bar, _| {
            bar.sync(summaries, ai_panel_open, is_dark_theme, action_focus);
        });

        let (title_text, modified, status, ai_ctx_summary) = if let Some(tab) = self.active_tab() {
            let state = tab.content.read(cx);
            let pos = state.cursor_position();
            let sel = state.selected_range();
            let text_len = state.text().len();
            let sel_chars = if !sel.is_empty() && sel.end <= text_len {
                sel.end - sel.start
            } else {
                0
            };
            let path_display = tab
                .path
                .as_ref()
                .map(|p| p.display().to_string())
                .unwrap_or_else(|| tab.title.to_string());
            let t = tr();
            let ai_ctx = if sel_chars > 0 {
                format!(
                    "{} ({}: {} {})",
                    tab.title, t.ai_ctx_selection, sel_chars, t.ai_ctx_bytes
                )
            } else {
                format!("{} ({})", tab.title, tab.language.display_name())
            };
            let snapshot = StatusSnapshot {
                path_display,
                line: pos.line as usize + 1,
                col: pos.character as usize + 1,
                selection_chars: sel_chars,
                encoding: tab.encoding.clone(),
                language: tab.language,
                large_file: tab.large_file,
                read_only: tab.read_only,
                show_markdown_preview: tab.show_markdown_preview,
                csv_view_mode: tab.csv_view_mode,
                log_tail: tab.log_tail,
                can_log_tail: tab.path.is_some(),
                ai_status: self.settings.ai.status_label(),
                ai_ready: self.settings.ai.is_ready(),
            };
            (Some(tab.title.to_string()), tab.modified, snapshot, ai_ctx)
        } else {
            (
                None,
                false,
                StatusSnapshot {
                    ai_status: self.settings.ai.status_label(),
                    ai_ready: self.settings.ai.is_ready(),
                    ..StatusSnapshot::default()
                },
                tr().none.to_string(),
            )
        };

        let app_name = tr().app_name;
        let desired_title = match title_text.as_deref() {
            Some(name) if modified => format!("● {name} — {app_name}"),
            Some(name) => format!("{name} — {app_name}"),
            None => app_name.to_string(),
        };
        if self.last_window_title != desired_title {
            window.set_window_title(&desired_title);
            self.last_window_title = desired_title;
        }
        self.status_bar.update(cx, |bar, _| {
            bar.update_snapshot(status);
        });
        self.ai_panel.update(cx, |panel, _| {
            panel.set_context_summary(ai_ctx_summary);
        });
    }

    fn render_rich_document(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        // Ensure Excel/ODS sheet table is lazily built before borrowing read-only
        if let Some(tab) = self.active_tab_mut() {
            if matches!(tab.rich, Some(RichTabState::Spreadsheet { .. })) {
                tab.ensure_spreadsheet_table(window, cx);
            }
        }

        let tab = self.active_tab()?;
        let rich = tab.rich.as_ref()?;
        let s = tr();
        let border = cx.theme().border;
        let chrome_bg = cx.theme().title_bar;
        let bg = cx.theme().background;
        let muted_bg = cx.theme().muted;
        let fg = cx.theme().foreground;
        let muted = cx.theme().muted_foreground;
        let primary = cx.theme().primary;
        let primary_fg = cx.theme().primary_foreground;
        let hover_bg = cx.theme().secondary_hover;

        match rich {
            RichTabState::Image {
                path,
                format_label,
                width,
                height,
                byte_len,
                zoom_percent,
            } => {
                let path_clone = path.clone();
                let open_path = path.clone();
                let dims_str = match (width, height) {
                    (Some(w), Some(h)) => format!("{w} × {h} px"),
                    _ => String::new(),
                };
                let size_str = format_file_size(*byte_len);
                let meta_line = if dims_str.is_empty() {
                    format!("{format_label} · {size_str}")
                } else {
                    format!("{format_label} · {dims_str} · {size_str}")
                };
                let current_zoom = *zoom_percent;
                let zoom_label = match current_zoom {
                    None => s.rich_zoom_fit.to_string(),
                    Some(p) => format!("{p}%"),
                };

                let image_canvas: AnyElement = match (current_zoom, width, height) {
                    (Some(pct), Some(w), Some(h)) => {
                        let scale = pct as f32 / 100.0;
                        let target_w = (*w as f32 * scale).max(24.0);
                        let target_h = (*h as f32 * scale).max(24.0);
                        div()
                            .id("rich-image-scroll")
                            .flex_1()
                            .min_h_0()
                            .w_full()
                            .overflow_scroll()
                            .bg(muted_bg)
                            .p_6()
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(
                                img(path_clone)
                                    .w(px(target_w))
                                    .h(px(target_h))
                                    .object_fit(ObjectFit::Contain),
                            )
                            .into_any_element()
                    }
                    _ => div()
                        .id("rich-image-fit")
                        .flex_1()
                        .min_h_0()
                        .w_full()
                        .bg(muted_bg)
                        .p_6()
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(img(path_clone).size_full().object_fit(ObjectFit::Contain))
                        .into_any_element(),
                };

                let toolbar = h_flex()
                    .w_full()
                    .h(px(36.0))
                    .px_3()
                    .bg(chrome_bg)
                    .border_b_1()
                    .border_color(border)
                    .items_center()
                    .justify_between()
                    .child(
                        h_flex()
                            .items_center()
                            .gap_2()
                            .child(
                                Icon::new(IconName::Image)
                                    .size(px(14.0))
                                    .text_color(primary),
                            )
                            .child(div().text_xs().text_color(muted).child(meta_line)),
                    )
                    .child(
                        h_flex()
                            .items_center()
                            .gap_1()
                            .child(
                                Button::new("img-zoom-out")
                                    .icon(Icon::new(IconName::ZoomOut).size(px(13.0)))
                                    .xsmall()
                                    .ghost()
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        let next = match current_zoom {
                                            None => 75,
                                            Some(p) => p.saturating_sub(25).max(25),
                                        };
                                        if let Some(t) = this.active_tab_mut() {
                                            t.set_image_zoom(Some(next));
                                        }
                                        cx.notify();
                                    })),
                            )
                            .child(
                                Button::new("img-zoom-fit")
                                    .label(zoom_label)
                                    .xsmall()
                                    .ghost()
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        let next = if current_zoom.is_some() {
                                            None
                                        } else {
                                            Some(100)
                                        };
                                        if let Some(t) = this.active_tab_mut() {
                                            t.set_image_zoom(next);
                                        }
                                        cx.notify();
                                    })),
                            )
                            .child(
                                Button::new("img-zoom-in")
                                    .icon(Icon::new(IconName::ZoomIn).size(px(13.0)))
                                    .xsmall()
                                    .ghost()
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        let next = match current_zoom {
                                            None => 125,
                                            Some(p) => (p + 25).min(400),
                                        };
                                        if let Some(t) = this.active_tab_mut() {
                                            t.set_image_zoom(Some(next));
                                        }
                                        cx.notify();
                                    })),
                            )
                            .child(div().w(px(1.0)).h(px(14.0)).mx_1().bg(border))
                            .child(
                                Button::new("img-open-ext")
                                    .icon(Icon::new(IconName::ExternalLink).size(px(12.0)))
                                    .label(s.rich_open_external)
                                    .xsmall()
                                    .ghost()
                                    .on_click(move |_, _, _| {
                                        let _ = open::that(&open_path);
                                    }),
                            ),
                    );

                Some(
                    v_flex()
                        .size_full()
                        .child(toolbar)
                        .child(image_canvas)
                        .into_any_element(),
                )
            }
            RichTabState::Spreadsheet {
                path,
                format_label,
                sheets,
                active_sheet,
                table,
                byte_len,
            } => {
                let open_path = path.clone();
                let active_idx = *active_sheet;
                let sheet_count = sheets.len();
                let (row_count, col_count) = sheets
                    .get(active_idx)
                    .map(|sh| (sh.data.rows.len(), sh.data.headers.len()))
                    .unwrap_or((0, 0));
                let meta_line = format!(
                    "{format_label} · {sheet_count} {} · {row_count} {} × {col_count} {} · {}",
                    s.rich_sheets,
                    s.rich_rows,
                    s.rich_cols,
                    format_file_size(*byte_len)
                );
                let copy_text = tab.rich_copyable_text().unwrap_or_default();

                let sheet_tabs: Vec<_> = sheets
                    .iter()
                    .enumerate()
                    .map(|(idx, sh)| {
                        let selected = idx == active_idx;
                        let name = sh.name.clone();
                        div()
                            .id(SharedString::from(format!("xlsx-sheet-{idx}")))
                            .px_3()
                            .py(px(4.0))
                            .rounded_sm()
                            .text_xs()
                            .cursor_pointer()
                            .bg(if selected { primary } else { bg })
                            .text_color(if selected { primary_fg } else { muted })
                            .border_1()
                            .border_color(if selected { primary } else { border })
                            .hover(|h| {
                                if selected {
                                    h
                                } else {
                                    h.bg(hover_bg).text_color(fg)
                                }
                            })
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _: &MouseDownEvent, window, cx| {
                                    if let Some(t) = this.active_tab_mut() {
                                        t.select_spreadsheet_sheet(idx, window, cx);
                                    }
                                    cx.notify();
                                }),
                            )
                            .child(name)
                    })
                    .collect();

                let toolbar = h_flex()
                    .w_full()
                    .h(px(36.0))
                    .px_3()
                    .bg(chrome_bg)
                    .border_b_1()
                    .border_color(border)
                    .items_center()
                    .justify_between()
                    .child(
                        h_flex()
                            .items_center()
                            .gap_2()
                            .child(
                                Icon::new(IconName::FileSpreadsheet)
                                    .size(px(14.0))
                                    .text_color(primary),
                            )
                            .child(div().text_xs().text_color(muted).child(meta_line)),
                    )
                    .child(
                        h_flex()
                            .items_center()
                            .gap_1()
                            .child(
                                Button::new("xlsx-copy")
                                    .icon(Icon::new(IconName::Copy).size(px(12.0)))
                                    .label(s.rich_copy_text)
                                    .xsmall()
                                    .ghost()
                                    .on_click(move |_, window, cx| {
                                        cx.write_to_clipboard(ClipboardItem::new_string(
                                            copy_text.clone(),
                                        ));
                                        window.push_notification(
                                            (
                                                NotificationType::Success,
                                                SharedString::from(tr().rich_copied_notif),
                                            ),
                                            cx,
                                        );
                                    }),
                            )
                            .child(
                                Button::new("xlsx-open-ext")
                                    .icon(Icon::new(IconName::ExternalLink).size(px(12.0)))
                                    .label(s.rich_open_external)
                                    .xsmall()
                                    .ghost()
                                    .on_click(move |_, _, _| {
                                        let _ = open::that(&open_path);
                                    }),
                            ),
                    );

                let table_body: AnyElement = if let Some(tbl) = table {
                    gpui_kit::component::table::DataTable::new(tbl)
                        .bordered(true)
                        .stripe(true)
                        .into_any_element()
                } else {
                    div().flex_1().into_any_element()
                };

                let sheet_bar = h_flex()
                    .id("xlsx-sheet-bar")
                    .w_full()
                    .h(px(34.0))
                    .px_2()
                    .gap_1p5()
                    .bg(chrome_bg)
                    .border_t_1()
                    .border_color(border)
                    .items_center()
                    .overflow_x_scroll()
                    .children(sheet_tabs);

                Some(
                    v_flex()
                        .size_full()
                        .child(toolbar)
                        .child(div().flex_1().min_h_0().w_full().child(table_body))
                        .child(sheet_bar)
                        .into_any_element(),
                )
            }
            RichTabState::Document {
                path,
                format_label,
                meta_badge,
                view_state,
                plain_text,
                byte_len,
                ..
            } => {
                let open_path = path.clone();
                let tv_state = view_state.clone();
                let copy_text = plain_text.clone();
                let meta_line = format!(
                    "{format_label} · {meta_badge} · {}",
                    format_file_size(*byte_len)
                );

                let toolbar = h_flex()
                    .w_full()
                    .h(px(36.0))
                    .px_3()
                    .bg(chrome_bg)
                    .border_b_1()
                    .border_color(border)
                    .items_center()
                    .justify_between()
                    .child(
                        h_flex()
                            .items_center()
                            .gap_2()
                            .child(
                                Icon::new(IconName::FileText)
                                    .size(px(14.0))
                                    .text_color(primary),
                            )
                            .child(div().text_xs().text_color(muted).child(meta_line)),
                    )
                    .child(
                        h_flex()
                            .items_center()
                            .gap_1()
                            .child(
                                Button::new("doc-copy")
                                    .icon(Icon::new(IconName::Copy).size(px(12.0)))
                                    .label(s.rich_copy_text)
                                    .xsmall()
                                    .ghost()
                                    .on_click(move |_, window, cx| {
                                        cx.write_to_clipboard(ClipboardItem::new_string(
                                            copy_text.clone(),
                                        ));
                                        window.push_notification(
                                            (
                                                NotificationType::Success,
                                                SharedString::from(tr().rich_copied_notif),
                                            ),
                                            cx,
                                        );
                                    }),
                            )
                            .child(
                                Button::new("doc-open-ext")
                                    .icon(Icon::new(IconName::ExternalLink).size(px(12.0)))
                                    .label(s.rich_open_external)
                                    .xsmall()
                                    .ghost()
                                    .on_click(move |_, _, _| {
                                        let _ = open::that(&open_path);
                                    }),
                            ),
                    );

                let reader_body = div()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .bg(bg)
                    .px_8()
                    .py_4()
                    .child(
                        TextView::new(&tv_state)
                            .scrollable(true)
                            .selectable(true),
                    );

                Some(
                    v_flex()
                        .size_full()
                        .child(toolbar)
                        .child(reader_body)
                        .into_any_element(),
                )
            }
        }
    }

    fn render_editor_surface(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        if let Some(rich_view) = self.render_rich_document(window, cx) {
            return rich_view;
        }

        // Ensure CSV table is lazily initialized when active tab is CSV in Table mode.
        if let Some(tab) = self.active_tab_mut() {
            if tab.language == SupportedLanguage::Csv && tab.csv_view_mode == CsvViewMode::Table {
                tab.ensure_csv_table(window, cx);
            }
        }

        let Some(tab) = self.active_tab() else {
            return div().flex_1().into_any_element();
        };

        // CSV Table Mode
        if tab.language == SupportedLanguage::Csv && tab.csv_view_mode == CsvViewMode::Table {
            if let Some(table) = tab.csv_table.clone() {
                return v_flex()
                    .size_full()
                    .child(gpui_kit::component::table::DataTable::new(&table).bordered(true).stripe(true))
                    .into_any_element();
            }
        }

        let tab_id = tab.id;
        let language = tab.language;
        let show_md_preview = tab.show_markdown_preview && !tab.large_file;
        let locked = tab.is_locked();
        let content = tab.content.clone();

        let editor = Editor::new(&content)
            .readonly(locked)
            .bordered(false)
            .p_0()
            .h_full()
            .font_family(self.settings.editor.font_family.clone())
            .text_size(px(self.settings.editor.font_size));

        let capture_right_click = cx.listener(|this, event: &MouseDownEvent, window, cx| {
            this.on_editor_right_click(event, window, cx);
        });

        let editor_wrap = div()
            .id("scribolt-editor-surface")
            .size_full()
            .capture_any_mouse_down(capture_right_click)
            .child(editor);

        // Markdown Live Side-by-Side Preview
        if language == SupportedLanguage::Markdown && show_md_preview {
            let needs_rebind = self
                .markdown_preview
                .as_ref()
                .is_none_or(|p| p.read(cx).tab_id != tab_id);
            if needs_rebind {
                self.markdown_preview = Some(MarkdownPreview::bind(tab_id, &content, cx));
            }
            if let Some(preview) = &self.markdown_preview {
                let tv_state = preview.read(cx).view_state.clone();
                let preview_pane = div()
                    .size_full()
                    .bg(cx.theme().muted)
                    .px_4()
                    .py_2()
                    .child(
                        TextView::new(&tv_state)
                            .scrollable(true)
                            .selectable(true),
                    );
                return h_resizable("md-split")
                    .child(resizable_panel().child(editor_wrap))
                    .child(resizable_panel().child(preview_pane))
                    .into_any_element();
            }
        }

        editor_wrap.into_any_element()
    }
}

impl Render for Scribolt {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.sync_chrome_views(window, cx);

        let editor_surface = self.render_editor_surface(window, cx);
        let search_open = self.search_bar.read(cx).is_visible();

        let editor_column = div()
            .relative()
            .size_full()
            .min_w_0()
            .flex()
            .flex_col()
            .child(div().flex_1().min_h_0().w_full().child(editor_surface))
            .children(search_open.then(|| self.search_bar.clone()));

        let workspace_body: AnyElement = if self.ai_panel_visible {
            h_resizable("scribolt-ai-split")
                .child(resizable_panel().child(editor_column))
                .child(
                    resizable_panel()
                        .size(px(400.0))
                        .size_range(px(300.0)..px(760.0))
                        .child(self.ai_panel.clone()),
                )
                .into_any_element()
        } else {
            editor_column.into_any_element()
        };

        let app_content = div()
            .id("scribolt-app")
            .key_context(KEY_CONTEXT_SCRIBOLT)
            .track_focus(&self.focus_handle)
            .size_full()
            .flex()
            .flex_col()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            // Drag & drop external files directly onto window
            .on_drop(cx.listener(|this, paths: &ExternalPaths, window, cx| {
                for path in paths.paths() {
                    if path.is_file() {
                        this.open_path_async(path.clone(), false, window, cx);
                    }
                }
            }))
            // Action bindings
            .on_action(cx.listener(|this, _: &NewTab, window, cx| this.new_tab(window, cx)))
            .on_action(cx.listener(|this, _: &OpenFile, window, cx| this.open_file_picker(window, cx)))
            .on_action(cx.listener(|this, _: &SaveFile, window, cx| this.save_active_file(window, cx)))
            .on_action(cx.listener(|this, _: &SaveFileAs, window, cx| this.save_active_file_as(window, cx)))
            .on_action(cx.listener(|this, _: &CloseTab, window, cx| this.close_active_tab(window, cx)))
            .on_action(cx.listener(|this, _: &NextTab, window, cx| this.cycle_tab(true, window, cx)))
            .on_action(cx.listener(|this, _: &PreviousTab, window, cx| this.cycle_tab(false, window, cx)))
            .on_action(cx.listener(|this, _: &FindInFile, window, cx| {
                this.open_search_modal(SearchMode::Find, window, cx);
            }))
            .on_action(cx.listener(|this, _: &FindAndReplace, window, cx| {
                this.open_search_modal(SearchMode::Replace, window, cx);
            }))
            .on_action(cx.listener(|this, _: &JumpToLine, window, cx| this.open_jump_to_line_dialog(window, cx)))
            .on_action(cx.listener(|this, _: &ToggleMarkdownPreview, _, cx| this.toggle_markdown_preview(cx)))
            .on_action(cx.listener(|this, _: &ToggleCsvView, window, cx| this.toggle_csv_view(window, cx)))
            .on_action(cx.listener(|this, _: &ToggleLogTail, window, cx| this.toggle_log_tail(window, cx)))
            .on_action(cx.listener(|this, _: &ToggleSoftWrap, window, cx| this.toggle_soft_wrap(window, cx)))
            .on_action(cx.listener(|this, _: &FormatDocument, window, cx| this.format_active_document(window, cx)))
            .on_action(cx.listener(|this, _: &FormatJson, window, cx| {
                this.apply_document_transform(tr().menu_format_json, format_json_pretty, window, cx);
            }))
            .on_action(cx.listener(|this, _: &MinifyJson, window, cx| {
                this.apply_document_transform(tr().menu_minify_json, format_json_minify, window, cx);
            }))
            .on_action(cx.listener(|this, _: &TrimWhitespace, window, cx| {
                this.apply_document_transform(
                    tr().menu_trim_whitespace,
                    |s| Ok(trim_trailing_whitespace(s)),
                    window,
                    cx,
                );
            }))
            .on_action(cx.listener(|this, _: &ToggleAiPanel, window, cx| this.toggle_ai_panel(window, cx)))
            .on_action(cx.listener(|this, _: &ToggleCommandPalette, window, cx| {
                this.command_palette.update(cx, |p, cx| p.open_commands(window, cx));
            }))
            .on_action(cx.listener(|this, _: &ToggleThemeMode, window, cx| this.toggle_theme_mode(window, cx)))
            .on_action(cx.listener(|this, _: &OpenThemePicker, window, cx| this.open_theme_picker(window, cx)))
            .on_action(cx.listener(|this, _: &SwitchUiLanguage, window, cx| this.switch_ui_language(window, cx)))
            .on_action(cx.listener(|this, _: &RevealInFileManager, _, _| this.reveal_active_file_in_manager()))
            .on_action(cx.listener(|this, _: &OpenSettings, window, cx| this.open_settings_modal(window, cx)))
            .on_action(cx.listener(|this, _: &CheckForUpdates, window, cx| this.check_for_updates(false, window, cx)))
            .on_action(cx.listener(|this, _: &ShowAbout, window, cx| this.open_about_dialog(window, cx)))
            .on_action(cx.listener(|this, _: &QuitApp, _, cx| {
                let _ = this.on_window_close(cx);
                cx.quit();
            }))
            .child(self.tab_bar.clone())
            .child(div().flex_1().min_h_0().w_full().child(workspace_body))
            .child(self.status_bar.clone());

        let mut root = div().size_full().child(app_content);
        if let Some((position, menu)) = self
            .editor_context_menu
            .as_ref()
            .map(|(pos, menu)| (*pos, menu.clone()))
        {
            root = root.child(
                gpui_kit::deferred(
                    gpui_kit::anchored()
                        .position(position)
                        .snap_to_window_with_margin(px(8.0))
                        .anchor(Anchor::TopLeft)
                        .child(
                            div()
                                .font_family(cx.theme().font_family.clone())
                                .cursor_default()
                                .child(menu),
                        ),
                )
                .with_priority(1),
            );
        }
        root
    }
}
