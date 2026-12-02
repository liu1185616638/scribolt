//! Refined bottom status bar with Lucide icons, soft rounded interactive pills,
//! quick UI language switcher, and live AI readiness dot.

use crate::scribolt::i18n::{current_locale, tr};
use crate::scribolt::languages::SupportedLanguage;
use crate::scribolt::ui::tab::CsvViewMode;
use gpui_kit::assets::IconName;
use gpui_kit::component::{ActiveTheme, Icon, h_flex};
use gpui_kit::{
    Context, EventEmitter, InteractiveElement, IntoElement, MouseButton, MouseDownEvent,
    ParentElement, Render, SharedString, Styled, Window, div, px,
};

/// Snapshot rendered by the status bar.
#[derive(Debug, Clone)]
pub struct StatusSnapshot {
    pub path_display: String,
    pub line: usize,
    pub col: usize,
    pub selection_chars: usize,
    pub encoding: String,
    pub language: SupportedLanguage,
    pub large_file: bool,
    pub read_only: bool,
    pub show_markdown_preview: bool,
    pub csv_view_mode: CsvViewMode,
    pub log_tail: bool,
    pub can_log_tail: bool,
    pub ai_status: String,
    pub ai_ready: bool,
}

impl Default for StatusSnapshot {
    fn default() -> Self {
        let t = tr();
        Self {
            path_display: t.untitled.to_string(),
            line: 1,
            col: 1,
            selection_chars: 0,
            encoding: "UTF-8".to_string(),
            language: SupportedLanguage::Plain,
            large_file: false,
            read_only: false,
            show_markdown_preview: true,
            csv_view_mode: CsvViewMode::Text,
            log_tail: false,
            can_log_tail: false,
            ai_status: t.ai_unconfigured.to_string(),
            ai_ready: false,
        }
    }
}

/// Interactive clicks emitted by the status bar.
#[derive(Debug, Clone, Copy)]
pub enum StatusBarEvent {
    JumpToLine,
    SelectLanguage,
    ToggleMarkdownPreview,
    ToggleCsvView,
    ToggleLogTail,
    SwitchUiLanguage,
    OpenAiSettings,
}

pub struct StatusBar {
    snapshot: StatusSnapshot,
}

impl EventEmitter<StatusBarEvent> for StatusBar {}

impl StatusBar {
    #[must_use]
    pub fn new() -> Self {
        Self {
            snapshot: StatusSnapshot::default(),
        }
    }

    pub fn update_snapshot(&mut self, snapshot: StatusSnapshot) {
        self.snapshot = snapshot;
    }
}

impl Default for StatusBar {
    fn default() -> Self {
        Self::new()
    }
}

impl Render for StatusBar {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let border = cx.theme().border;
        let bg = cx.theme().title_bar;
        let fg = cx.theme().foreground;
        let muted = cx.theme().muted_foreground;
        let hover_bg = cx.theme().secondary_hover;
        let primary = cx.theme().primary;
        let success = cx.theme().success;
        let warning = cx.theme().warning;

        let t = tr();
        let s = &self.snapshot;
        let pos_label = if s.selection_chars > 0 {
            format!(
                "{} {}, {} {} ({} {})",
                t.sb_ln, s.line, t.sb_col, s.col, t.sb_sel, s.selection_chars
            )
        } else {
            format!("{} {}, {} {}", t.sb_ln, s.line, t.sb_col, s.col)
        };

        let is_md = s.language == SupportedLanguage::Markdown && !s.large_file;
        let is_csv = s.language == SupportedLanguage::Csv && !s.large_file;

        let mut right = h_flex().h_full().items_center().gap_1().pr_2();

        if is_md {
            let active = s.show_markdown_preview;
            right = right.child(
                h_flex()
                    .id("sb-md-preview")
                    .px_2()
                    .py(px(2.0))
                    .gap_1()
                    .rounded_sm()
                    .items_center()
                    .cursor_pointer()
                    .text_xs()
                    .text_color(if active { primary } else { muted })
                    .hover(|h| h.bg(hover_bg))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|_, _: &MouseDownEvent, _, cx| {
                            cx.emit(StatusBarEvent::ToggleMarkdownPreview);
                        }),
                    )
                    .child(Icon::new(IconName::Eye).size(px(12.0)))
                    .child(if active {
                        t.sb_preview_on
                    } else {
                        t.sb_preview_off
                    }),
            );
        }

        if is_csv {
            let table_mode = s.csv_view_mode == CsvViewMode::Table;
            right = right.child(
                h_flex()
                    .id("sb-csv-mode")
                    .px_2()
                    .py(px(2.0))
                    .gap_1()
                    .rounded_sm()
                    .items_center()
                    .cursor_pointer()
                    .text_xs()
                    .text_color(if table_mode { primary } else { muted })
                    .hover(|h| h.bg(hover_bg))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|_, _: &MouseDownEvent, _, cx| {
                            cx.emit(StatusBarEvent::ToggleCsvView);
                        }),
                    )
                    .child(Icon::new(IconName::Table).size(px(12.0)))
                    .child(if table_mode {
                        t.sb_csv_table
                    } else {
                        t.sb_csv_text
                    }),
            );
        }

        if s.can_log_tail {
            let tailing = s.log_tail;
            right = right.child(
                h_flex()
                    .id("sb-log-tail")
                    .px_2()
                    .py(px(2.0))
                    .gap_1()
                    .rounded_sm()
                    .items_center()
                    .cursor_pointer()
                    .text_xs()
                    .text_color(if tailing { success } else { muted })
                    .hover(|h| h.bg(hover_bg))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|_, _: &MouseDownEvent, _, cx| {
                            cx.emit(StatusBarEvent::ToggleLogTail);
                        }),
                    )
                    .child(Icon::new(IconName::Terminal).size(px(12.0)))
                    .child(if tailing {
                        t.sb_tail_live
                    } else {
                        t.sb_tail_off
                    }),
            );
        }

        let ai_dot_color = if s.ai_ready { success } else { warning };

        right = right
            .child(
                div()
                    .id("sb-pos")
                    .px_2()
                    .py(px(2.0))
                    .rounded_sm()
                    .cursor_pointer()
                    .text_xs()
                    .text_color(fg)
                    .hover(|h| h.bg(hover_bg))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|_, _: &MouseDownEvent, _, cx| {
                            cx.emit(StatusBarEvent::JumpToLine);
                        }),
                    )
                    .child(pos_label),
            )
            .child(
                div()
                    .id("sb-encoding")
                    .px_1p5()
                    .py(px(2.0))
                    .text_xs()
                    .text_color(muted)
                    .child(s.encoding.clone()),
            )
            .child(
                div()
                    .id("sb-language")
                    .px_2()
                    .py(px(2.0))
                    .rounded_sm()
                    .cursor_pointer()
                    .text_xs()
                    .text_color(fg)
                    .hover(|h| h.bg(hover_bg))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|_, _: &MouseDownEvent, _, cx| {
                            cx.emit(StatusBarEvent::SelectLanguage);
                        }),
                    )
                    .child(s.language.display_name()),
            )
            .child(
                h_flex()
                    .id("sb-locale")
                    .px_2()
                    .py(px(2.0))
                    .gap_1()
                    .rounded_sm()
                    .items_center()
                    .cursor_pointer()
                    .text_xs()
                    .text_color(muted)
                    .hover(|h| h.bg(hover_bg).text_color(fg))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|_, _: &MouseDownEvent, _, cx| {
                            cx.emit(StatusBarEvent::SwitchUiLanguage);
                        }),
                    )
                    .child(Icon::new(IconName::Globe).size(px(12.0)))
                    .child(current_locale().display_name()),
            )
            .child(
                h_flex()
                    .id("sb-ai-status")
                    .px_2()
                    .py(px(2.0))
                    .gap_1p5()
                    .rounded_sm()
                    .items_center()
                    .cursor_pointer()
                    .text_xs()
                    .text_color(if s.ai_ready { fg } else { muted })
                    .hover(|h| h.bg(hover_bg))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|_, _: &MouseDownEvent, _, cx| {
                            cx.emit(StatusBarEvent::OpenAiSettings);
                        }),
                    )
                    .child(div().w(px(6.0)).h(px(6.0)).rounded_full().bg(ai_dot_color))
                    .child(SharedString::from(s.ai_status.clone())),
            );

        let mut left = h_flex()
            .flex_1()
            .min_w_0()
            .pl_3()
            .pr_2()
            .gap_2()
            .items_center()
            .overflow_hidden()
            .child(
                Icon::new(IconName::FileText)
                    .size(px(12.0))
                    .text_color(muted),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(muted)
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .child(s.path_display.clone()),
            );

        if s.large_file {
            left = left.child(
                div()
                    .px_1p5()
                    .py(px(1.0))
                    .rounded_sm()
                    .bg(primary.opacity(0.16))
                    .text_xs()
                    .text_color(primary)
                    .child(t.sb_large_file),
            );
        }
        if s.read_only {
            left = left.child(
                h_flex()
                    .px_1p5()
                    .py(px(1.0))
                    .gap_1()
                    .rounded_sm()
                    .bg(hover_bg)
                    .items_center()
                    .text_xs()
                    .text_color(muted)
                    .child(Icon::new(IconName::Lock).size(px(10.0)))
                    .child(t.sb_read_only),
            );
        }

        h_flex()
            .w_full()
            .h(px(28.0))
            .bg(bg)
            .border_t_1()
            .border_color(border)
            .items_center()
            .justify_between()
            .child(left)
            .child(right)
    }
}
