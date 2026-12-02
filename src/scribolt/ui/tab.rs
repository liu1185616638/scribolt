//! Editor tab model: owns the `Entity<EditorState>`, file metadata, dirty tracking,
//! CSV table state, Log tail bookkeeping, and undo-safe programmatic edits.

use crate::scribolt::ai::EditorContext;
use crate::scribolt::files::csv_support::{DEFAULT_DELIMITER, detect_delimiter, parse_csv};
use crate::scribolt::files::encoding::UTF_8;
use crate::scribolt::files::io::is_large_file;
use crate::scribolt::files::rich_doc::{LoadedRichDoc, RichDocKind, SpreadsheetSheet};
use crate::scribolt::languages::{SupportedLanguage, detect_language};
use crate::scribolt::settings::EditorSettings;
use crate::scribolt::ui::csv_table::CsvTableDelegate;
use gpui_kit::component::input::{EditorState, InputEvent, Position, TabSize};
use gpui_kit::component::table::TableState;
use gpui_kit::component::text::TextViewState;
use gpui_kit::{App, AppContext, Context, Entity, SharedString, Window};
use std::ops::Range;
use std::path::PathBuf;
use std::time::SystemTime;

/// Stable unique identifier for an editor tab within a window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TabId(pub usize);

/// Which view mode a CSV file is currently displayed in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CsvViewMode {
    Table,
    Text,
}

/// Dedicated viewer state for rich/binary files (Images, Excel, Word, PDF, PPTX).
pub enum RichTabState {
    Image {
        path: PathBuf,
        format_label: String,
        width: Option<u32>,
        height: Option<u32>,
        byte_len: u64,
        /// `None` = Fit to viewport; `Some(pct)` = explicit zoom percentage (e.g. 100).
        zoom_percent: Option<u32>,
    },
    Spreadsheet {
        path: PathBuf,
        format_label: String,
        sheets: Vec<SpreadsheetSheet>,
        active_sheet: usize,
        table: Option<Entity<TableState<CsvTableDelegate>>>,
        byte_len: u64,
    },
    Document {
        path: PathBuf,
        kind: RichDocKind,
        format_label: String,
        meta_badge: String,
        view_state: Entity<TextViewState>,
        plain_text: String,
        byte_len: u64,
    },
}

impl RichTabState {
    #[must_use]
    pub fn kind(&self) -> RichDocKind {
        match self {
            Self::Image { .. } => RichDocKind::Image,
            Self::Spreadsheet { .. } => RichDocKind::Spreadsheet,
            Self::Document { kind, .. } => *kind,
        }
    }

    #[must_use]
    pub fn format_label(&self) -> &str {
        match self {
            Self::Image { format_label, .. }
            | Self::Spreadsheet { format_label, .. }
            | Self::Document { format_label, .. } => format_label,
        }
    }
}

/// A single open editor tab in Scribolt.
pub struct EditorTab {
    pub id: TabId,
    pub title: SharedString,
    pub path: Option<PathBuf>,
    pub content: Entity<EditorState>,
    pub language: SupportedLanguage,
    pub encoding: String,
    pub lossy_decode: bool,
    pub modified: bool,
    pub saved_hash: u64,
    pub saved_len: usize,
    pub file_last_modified: Option<SystemTime>,
    pub large_file: bool,
    pub read_only: bool,
    pub show_markdown_preview: bool,
    pub csv_view_mode: CsvViewMode,
    pub csv_delimiter: u8,
    pub csv_table: Option<Entity<TableState<CsvTableDelegate>>>,
    pub log_tail: bool,
    pub log_tail_offset: u64,
    /// Present when this tab displays a rich/binary format (Image, Excel, Word, PDF, PPTX).
    pub rich: Option<RichTabState>,
}

impl EditorTab {
    /// Create a fresh untitled tab.
    pub fn new_untitled(
        id: TabId,
        title: impl Into<SharedString>,
        window: &mut Window,
        cx: &mut App,
        settings: &EditorSettings,
    ) -> Self {
        let language = SupportedLanguage::Plain;
        let (saved_hash, saved_len) = fingerprint_str("");
        let content = cx.new(|cx| make_editor_state(window, cx, language, "", settings, false));
        Self {
            id,
            title: title.into(),
            path: None,
            content,
            language,
            encoding: UTF_8.to_string(),
            lossy_decode: false,
            modified: false,
            saved_hash,
            saved_len,
            file_last_modified: None,
            large_file: false,
            read_only: false,
            show_markdown_preview: settings.show_markdown_preview,
            csv_view_mode: CsvViewMode::Text,
            csv_delimiter: DEFAULT_DELIMITER,
            csv_table: None,
            log_tail: false,
            log_tail_offset: 0,
            rich: None,
        }
    }

    /// Create a tab displaying a rich/binary document (Image, Excel, Word, PDF, PPTX).
    pub fn from_rich_doc(
        id: TabId,
        loaded: LoadedRichDoc,
        window: &mut Window,
        cx: &mut App,
        settings: &EditorSettings,
    ) -> Self {
        let (path, rich_state, encoding_label) = match loaded {
            LoadedRichDoc::Image {
                path,
                format_label,
                width,
                height,
                byte_len,
            } => {
                let enc = format_label.clone();
                (
                    path.clone(),
                    RichTabState::Image {
                        path,
                        format_label,
                        width,
                        height,
                        byte_len,
                        zoom_percent: None,
                    },
                    enc,
                )
            }
            LoadedRichDoc::Spreadsheet {
                path,
                format_label,
                sheets,
                byte_len,
            } => {
                let enc = format_label.clone();
                (
                    path.clone(),
                    RichTabState::Spreadsheet {
                        path,
                        format_label,
                        sheets,
                        active_sheet: 0,
                        table: None,
                        byte_len,
                    },
                    enc,
                )
            }
            LoadedRichDoc::Document {
                path,
                kind,
                format_label,
                meta_badge,
                markdown,
                plain_text,
                byte_len,
            } => {
                let enc = format_label.clone();
                let view_state = cx.new(|cx| TextViewState::markdown(&markdown, cx));
                (
                    path.clone(),
                    RichTabState::Document {
                        path,
                        kind,
                        format_label,
                        meta_badge,
                        view_state,
                        plain_text,
                        byte_len,
                    },
                    enc,
                )
            }
        };

        let title = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or_else(|| crate::scribolt::i18n::tr().untitled)
            .to_string();
        let (saved_hash, saved_len) = fingerprint_str("");
        let content = cx.new(|cx| {
            let mut state =
                make_editor_state(window, cx, SupportedLanguage::Plain, "", settings, true);
            state.set_readonly(true, cx);
            state
        });

        Self {
            id,
            title: title.into(),
            path: Some(path),
            content,
            language: SupportedLanguage::Plain,
            encoding: encoding_label,
            lossy_decode: false,
            modified: false,
            saved_hash,
            saved_len,
            file_last_modified: None,
            large_file: false,
            read_only: true,
            show_markdown_preview: false,
            csv_view_mode: CsvViewMode::Text,
            csv_delimiter: DEFAULT_DELIMITER,
            csv_table: None,
            log_tail: false,
            log_tail_offset: 0,
            rich: Some(rich_state),
        }
    }

    /// Create a tab populated from an opened file on disk.
    #[allow(clippy::too_many_arguments)]
    pub fn from_file(
        id: TabId,
        path: PathBuf,
        text: String,
        encoding: String,
        lossy_decode: bool,
        modified_time: Option<SystemTime>,
        read_only: bool,
        window: &mut Window,
        cx: &mut App,
        settings: &EditorSettings,
    ) -> Self {
        let title = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or_else(|| crate::scribolt::i18n::tr().untitled)
            .to_string();
        let language = detect_language(&title, &text);
        let large_file = is_large_file(text.len());
        let (saved_hash, saved_len) = fingerprint_str(&text);
        let csv_delimiter = if language == SupportedLanguage::Csv {
            detect_delimiter(&text)
        } else {
            DEFAULT_DELIMITER
        };
        let csv_view_mode = if language == SupportedLanguage::Csv && !large_file {
            CsvViewMode::Table
        } else {
            CsvViewMode::Text
        };
        let log_tail_offset = text.len() as u64;
        let content = cx.new(|cx| {
            let mut state = make_editor_state(window, cx, language, &text, settings, large_file);
            if read_only {
                state.set_readonly(true, cx);
            }
            state
        });
        Self {
            id,
            title: title.into(),
            path: Some(path),
            content,
            language,
            encoding,
            lossy_decode,
            modified: false,
            saved_hash,
            saved_len,
            file_last_modified: modified_time,
            large_file,
            read_only,
            show_markdown_preview: settings.show_markdown_preview,
            csv_view_mode,
            csv_delimiter,
            csv_table: None,
            log_tail: false,
            log_tail_offset,
            rich: None,
        }
    }

    /// Create a tab populated with unsaved text (e.g., from session restore).
    pub fn from_unsaved(
        id: TabId,
        title: String,
        path: Option<PathBuf>,
        text: String,
        encoding: String,
        window: &mut Window,
        cx: &mut App,
        settings: &EditorSettings,
    ) -> Self {
        let language = detect_language(&title, &text);
        let large_file = is_large_file(text.len());
        let (saved_hash, saved_len) = fingerprint_str("");
        let content = cx.new(|cx| make_editor_state(window, cx, language, &text, settings, large_file));
        Self {
            id,
            title: title.into(),
            path,
            content,
            language,
            encoding,
            lossy_decode: false,
            modified: !text.is_empty(),
            saved_hash,
            saved_len,
            file_last_modified: None,
            large_file,
            read_only: false,
            show_markdown_preview: settings.show_markdown_preview,
            csv_view_mode: CsvViewMode::Text,
            csv_delimiter: DEFAULT_DELIMITER,
            csv_table: None,
            log_tail: false,
            log_tail_offset: 0,
            rich: None,
        }
    }

    /// Whether editing the buffer is currently locked.
    #[must_use]
    pub fn is_locked(&self) -> bool {
        self.read_only || self.log_tail || self.rich.is_some()
    }

    /// Recompute dirty status from the current buffer text.
    pub fn refresh_modified(&mut self, cx: &App) {
        let text = self.content.read(cx).text().to_string();
        let (hash, len) = fingerprint_str(&text);
        self.modified = hash != self.saved_hash || len != self.saved_len;
    }

    /// Mark the current buffer text as cleanly saved.
    pub fn mark_saved(&mut self, path: PathBuf, modified_time: Option<SystemTime>, cx: &App) {
        let text = self.content.read(cx).text().to_string();
        let (hash, len) = fingerprint_str(&text);
        self.saved_hash = hash;
        self.saved_len = len;
        self.modified = false;
        self.file_last_modified = modified_time;
        if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
            self.title = name.to_string().into();
        }
        self.path = Some(path);
    }

    /// Switch syntax highlighting language on this tab.
    pub fn set_language(&mut self, language: SupportedLanguage, cx: &mut App) {
        self.language = language;
        let reg = if self.large_file {
            SupportedLanguage::Plain.registry_name()
        } else {
            language.registry_name()
        };
        self.content.update(cx, |state, cx| {
            state.set_highlighter(reg.to_string(), cx);
            state.refresh(cx);
        });
        if language == SupportedLanguage::Csv && !self.large_file {
            let text = self.content.read(cx).text().to_string();
            self.csv_delimiter = detect_delimiter(&text);
            self.csv_table = None;
        }
    }

    /// Apply updated editor settings to this tab's `EditorState`.
    pub fn apply_settings(&mut self, settings: &EditorSettings, window: &mut Window, cx: &mut App) {
        let large = self.large_file;
        self.content.update(cx, |state, cx| {
            state.set_line_number(settings.show_line_numbers, window, cx);
            state.set_indent_guides(settings.show_indent_guides && !large, window, cx);
            state.set_soft_wrap(settings.soft_wrap && !large, window, cx);
            state.set_show_whitespaces(settings.show_whitespaces && !large, window, cx);
            state.set_auto_close(settings.auto_close_pairs, window, cx);
            state.set_smart_indent(settings.smart_indent, window, cx);
        });
    }

    /// Ensure the CSV `TableState` is built when rendering in table mode.
    pub fn ensure_csv_table(&mut self, window: &mut Window, cx: &mut App) {
        if self.large_file {
            self.csv_view_mode = CsvViewMode::Text;
            self.csv_table = None;
            return;
        }
        if self.csv_table.is_some() {
            return;
        }
        let text = self.content.read(cx).text().to_string();
        let data = parse_csv(&text, self.csv_delimiter);
        let delegate = CsvTableDelegate::new(data);
        let table = cx.new(|cx| {
            TableState::new(delegate, window, cx)
                .cell_selectable(true)
                .row_selectable(true)
                .row_header(false)
        });
        self.csv_table = Some(table);
    }

    /// Ensure the active Excel/ODS sheet's `TableState` is built.
    pub fn ensure_spreadsheet_table(&mut self, window: &mut Window, cx: &mut App) {
        let Some(RichTabState::Spreadsheet {
            sheets,
            active_sheet,
            table,
            ..
        }) = &mut self.rich
        else {
            return;
        };
        if table.is_some() {
            return;
        }
        let Some(sheet) = sheets.get(*active_sheet) else {
            return;
        };
        let delegate = CsvTableDelegate::new(sheet.data.clone());
        let built = cx.new(|cx| {
            TableState::new(delegate, window, cx)
                .cell_selectable(true)
                .row_selectable(true)
                .row_header(false)
        });
        *table = Some(built);
    }

    /// Switch the active worksheet in a Spreadsheet tab.
    pub fn select_spreadsheet_sheet(&mut self, index: usize, window: &mut Window, cx: &mut App) {
        if let Some(RichTabState::Spreadsheet {
            sheets,
            active_sheet,
            table,
            ..
        }) = &mut self.rich
        {
            if index < sheets.len() && *active_sheet != index {
                *active_sheet = index;
                *table = None;
                self.ensure_spreadsheet_table(window, cx);
            }
        }
    }

    /// Update image zoom level (`None` = Fit to window).
    pub fn set_image_zoom(&mut self, zoom_percent: Option<u32>) {
        if let Some(RichTabState::Image { zoom_percent: z, .. }) = &mut self.rich {
            *z = zoom_percent;
        }
    }

    /// Return copyable plain/markdown text for a rich document or active spreadsheet sheet.
    #[must_use]
    pub fn rich_copyable_text(&self) -> Option<String> {
        match self.rich.as_ref()? {
            RichTabState::Document { plain_text, .. } => Some(plain_text.clone()),
            RichTabState::Spreadsheet {
                sheets,
                active_sheet,
                ..
            } => sheets.get(*active_sheet).map(|s| s.to_markdown(500)),
            RichTabState::Image { path, .. } => Some(path.display().to_string()),
        }
    }

    /// Capture an `EditorContext` snapshot (active selection if non-empty, else full buffer,
    /// or extracted rich document / spreadsheet text for AI analysis).
    pub fn capture_ai_context(&self, cx: &App) -> (EditorContext, Option<Range<usize>>) {
        if let Some(rich) = &self.rich {
            let text = match rich {
                RichTabState::Document { plain_text, .. } => plain_text.clone(),
                RichTabState::Spreadsheet {
                    sheets,
                    active_sheet,
                    ..
                } => sheets
                    .get(*active_sheet)
                    .map(|s| s.to_markdown(200))
                    .unwrap_or_default(),
                RichTabState::Image {
                    format_label,
                    width,
                    height,
                    ..
                } => format!(
                    "[Image file: {}, format: {}, dimensions: {}x{}]",
                    self.title,
                    format_label,
                    width.map_or("?".to_string(), |v| v.to_string()),
                    height.map_or("?".to_string(), |v| v.to_string())
                ),
            };
            let total_lines = text.lines().count().max(1);
            return (
                EditorContext {
                    file_name: self.title.to_string(),
                    language: SupportedLanguage::Markdown,
                    target_text: text,
                    is_selection: false,
                    total_lines,
                },
                None,
            );
        }

        let state = self.content.read(cx);
        let full_text = state.text().to_string();
        let total_lines = full_text.lines().count().max(1);
        let sel = state.selected_range();

        let (target_text, is_selection, target_range) =
            if !sel.is_empty() && sel.end <= full_text.len() && full_text.is_char_boundary(sel.start) && full_text.is_char_boundary(sel.end) {
                (full_text[sel.clone()].to_string(), true, Some(sel))
            } else {
                (full_text, false, None)
            };

        (
            EditorContext {
                file_name: self.title.to_string(),
                language: self.language,
                target_text,
                is_selection,
                total_lines,
            },
            target_range,
        )
    }

    /// Move cursor to 1-based line number.
    pub fn jump_to_line(&self, line_1_based: usize, window: &mut Window, cx: &mut App) {
        let line_idx = line_1_based.saturating_sub(1) as u32;
        self.content.update(cx, |state, cx| {
            state.set_cursor_position(
                Position {
                    line: line_idx,
                    character: 0,
                },
                window,
                cx,
            );
            state.focus(window, cx);
        });
    }
}

/// Build a configured `EditorState` matching Scribolt's settings and large-file policy.
pub fn make_editor_state(
    window: &mut Window,
    cx: &mut Context<EditorState>,
    language: SupportedLanguage,
    initial_text: &str,
    settings: &EditorSettings,
    large_file: bool,
) -> EditorState {
    let reg_name = if large_file {
        SupportedLanguage::Plain.registry_name()
    } else {
        language.registry_name()
    };

    EditorState::new(window, cx)
        .searchable(false)
        .language(reg_name.to_string())
        .line_number(settings.show_line_numbers)
        .indent_guides(settings.show_indent_guides && !large_file)
        .tab_size(TabSize {
            tab_size: settings.tab_size,
            hard_tabs: !settings.use_spaces,
        })
        .soft_wrap(settings.soft_wrap && !large_file)
        .auto_close(settings.auto_close_pairs)
        .smart_indent(settings.smart_indent)
        .folding(!large_file)
        .show_whitespaces(settings.show_whitespaces && !large_file)
        .default_value(initial_text.to_string())
}

/// Replace the entire buffer without pushing to undo history (used for reload/load).
pub fn replace_editor_text_no_undo(
    state: &mut EditorState,
    text: &str,
    window: &mut Window,
    cx: &mut Context<EditorState>,
) {
    state.set_value(text, window, cx);
    cx.emit(InputEvent::Change);
}

/// Replace a UTF-8 byte range as a single undoable edit (`Ctrl+Z` reverts cleanly).
pub fn replace_editor_range(
    state: &mut EditorState,
    range: Range<usize>,
    replacement: &str,
    window: &mut Window,
    cx: &mut Context<EditorState>,
) {
    state.set_selected_range(range, cx);
    state.replace(replacement.to_string(), window, cx);
}

/// Replace the entire document with `new_text` using the minimal changed span as
/// a single undoable edit.
pub fn replace_editor_text_undoable(
    state: &mut EditorState,
    new_text: &str,
    window: &mut Window,
    cx: &mut Context<EditorState>,
) -> bool {
    let current = state.text().to_string();
    if current == new_text {
        return false;
    }
    let (old_b, new_b) = (current.as_bytes(), new_text.as_bytes());
    let mut prefix = old_b
        .iter()
        .zip(new_b)
        .take_while(|(a, b)| a == b)
        .count();
    while !current.is_char_boundary(prefix) {
        prefix -= 1;
    }
    let max_suffix = current.len().min(new_text.len()) - prefix;
    let mut suffix = old_b
        .iter()
        .rev()
        .zip(new_b.iter().rev())
        .take(max_suffix)
        .take_while(|(a, b)| a == b)
        .count();
    while !current.is_char_boundary(current.len() - suffix) {
        suffix -= 1;
    }
    let range = prefix..(current.len() - suffix);
    let replacement = &new_text[prefix..(new_text.len() - suffix)];
    replace_editor_range(state, range, replacement, window, cx);
    true
}

/// Fast FNV-1a 64-bit content fingerprint for dirty-state detection.
#[must_use]
pub fn fingerprint_str(s: &str) -> (u64, usize) {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in s.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    (hash, s.len())
}
