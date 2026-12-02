//! Modern AI Assistant & Direct Edit Sidebar (`Ctrl+K` / `Ctrl+L`).
//!
//! Combines both Direct Edit (with live Unified Line Diff preview and one-click
//! undoable apply) and Multi-Turn Context Chat inside a clean, dark/light-aware
//! sidebar with a floating rounded composer card and starter prompt hero.

use crate::scribolt::ai::client::AiCancelToken;
use crate::scribolt::ai::{
    AiConfig, AiStreamEvent, ChatMessage, ChatRole, DiffKind, DiffLine, DiffSummary, EditorContext,
    build_chat_messages, build_inline_edit_messages, compute_line_diff, extract_code_blocks,
    spawn_stream_chat, strip_outer_code_fence,
};
use crate::scribolt::i18n::tr;
use futures::StreamExt;
use gpui_kit::assets::IconName;
use gpui_kit::component::{
    ActiveTheme, Icon, Sizable, StyledExt,
    button::{Button, ButtonVariants},
    h_flex,
    input::{InputEvent, Textarea, TextareaState},
    v_flex,
};
use gpui_kit::{
    AppContext, ClipboardItem, Context, Entity, EventEmitter, InteractiveElement, IntoElement,
    MouseButton, MouseDownEvent, ParentElement, Render, SharedString, StatefulInteractiveElement,
    Styled, Subscription, Task, Window, div, img, px, transparent_black,
};
use std::ops::Range;

/// Operating mode of the AI sidebar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AiPanelMode {
    /// Direct edit mode: generates clean replacement + live Unified Diff preview.
    Edit,
    /// Multi-turn conversation mode with code block extraction.
    Chat,
}

/// A single entry displayed in the sidebar timeline.
#[derive(Debug, Clone)]
struct TimelineItem {
    role: ChatRole,
    mode: AiPanelMode,
    content: String,
    proposed_edit: Option<String>,
    target_range: Option<Range<usize>>,
    diff_lines: Vec<DiffLine>,
    diff_summary: DiffSummary,
}

/// Events emitted by the AI sidebar back to the main `Scribolt` window.
#[derive(Debug, Clone)]
pub enum AiPanelEvent {
    /// Request the owning window to capture fresh `EditorContext` + selection range and start generation.
    RunPrompt {
        prompt: String,
        mode: AiPanelMode,
    },
    /// Replace the target range (or entire document if `None`) as a single undoable edit.
    ApplyToEditor {
        target_range: Option<Range<usize>>,
        text: String,
    },
    /// Insert AI-generated text at the cursor.
    InsertAtCursor(String),
    /// Open AI Provider Settings dialog.
    OpenSettings,
    /// Close the AI sidebar.
    ClosePanel,
}

pub struct AiPanel {
    ai_config: AiConfig,
    mode: AiPanelMode,
    attach_context: bool,
    context_summary: String,
    items: Vec<TimelineItem>,
    input: Entity<TextareaState>,
    _input_sub: Subscription,
    streaming: bool,
    error_message: Option<String>,
    cancel_token: Option<AiCancelToken>,
    _stream_task: Option<Task<()>>,
}

impl EventEmitter<AiPanelEvent> for AiPanel {}

impl AiPanel {
    pub fn new(ai_config: AiConfig, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let s = tr();
        let input = cx.new(|cx| {
            TextareaState::new(window, cx)
                .auto_grow(2, 8)
                .soft_wrap(true)
                .submit_on_enter(true)
                .placeholder(s.ai_composer_edit_placeholder)
        });
        let _input_sub = cx.subscribe_in(
            &input,
            window,
            |this: &mut Self, _, event: &InputEvent, window, cx| {
                if let InputEvent::PressEnter { shift, .. } = event {
                    if !shift {
                        this.submit_input(window, cx);
                    }
                }
            },
        );
        Self {
            ai_config,
            mode: AiPanelMode::Edit,
            attach_context: true,
            context_summary: s.ai_panel_active_file.to_string(),
            items: Vec::new(),
            input,
            _input_sub,
            streaming: false,
            error_message: None,
            cancel_token: None,
            _stream_task: None,
        }
    }

    pub fn update_config(&mut self, config: AiConfig) {
        self.ai_config = config;
    }

    pub fn set_context_summary(&mut self, summary: String) {
        self.context_summary = summary;
    }

    pub fn focus_input(&self, window: &mut Window, cx: &mut Context<Self>) {
        self.input.update(cx, |inp, cx| inp.focus(window, cx));
    }

    pub fn refresh_locale(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let placeholder = self.current_placeholder();
        self.input.update(cx, |inp, cx| {
            inp.set_placeholder(placeholder, window, cx);
        });
        cx.notify();
    }

    fn current_placeholder(&self) -> &'static str {
        let s = tr();
        match self.mode {
            AiPanelMode::Edit => s.ai_composer_edit_placeholder,
            AiPanelMode::Chat => s.ai_panel_placeholder,
        }
    }

    fn set_mode(&mut self, mode: AiPanelMode, window: &mut Window, cx: &mut Context<Self>) {
        self.mode = mode;
        let placeholder = self.current_placeholder();
        self.input.update(cx, |inp, cx| {
            inp.set_placeholder(placeholder, window, cx);
        });
        cx.notify();
    }

    pub fn stop_stream(&mut self) {
        if let Some(token) = self.cancel_token.take() {
            token.cancel();
        }
        self._stream_task = None;
        self.streaming = false;
    }

    fn submit_input(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let prompt = self.input.read(cx).value().trim().to_string();
        if prompt.is_empty() || self.streaming {
            return;
        }
        self.input.update(cx, |inp, cx| inp.set_value("", window, cx));
        cx.emit(AiPanelEvent::RunPrompt {
            prompt,
            mode: self.mode,
        });
    }

    /// Execute an Edit or Chat generation with the freshly captured editor context.
    pub fn start_turn(
        &mut self,
        user_prompt: String,
        mode: AiPanelMode,
        editor_ctx: Option<EditorContext>,
        target_range: Option<Range<usize>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.stop_stream();
        self.error_message = None;
        self.mode = mode;

        self.items.push(TimelineItem {
            role: ChatRole::User,
            mode,
            content: user_prompt.clone(),
            proposed_edit: None,
            target_range: None,
            diff_lines: Vec::new(),
            diff_summary: DiffSummary::default(),
        });
        self.items.push(TimelineItem {
            role: ChatRole::Assistant,
            mode,
            content: String::new(),
            proposed_edit: None,
            target_range: target_range.clone(),
            diff_lines: Vec::new(),
            diff_summary: DiffSummary::default(),
        });
        self.streaming = true;

        let (payload, edit_diff_meta) = match (mode, editor_ctx.as_ref()) {
            (AiPanelMode::Edit, Some(ctx)) => {
                let msgs = build_inline_edit_messages(
                    &self.ai_config.system_prompt,
                    &user_prompt,
                    ctx,
                );
                (msgs, Some((ctx.target_text.clone(), ctx.language)))
            }
            _ => {
                let history: Vec<ChatMessage> = self.items[..self.items.len() - 1]
                    .iter()
                    .map(|it| ChatMessage::new(it.role, it.content.clone()))
                    .collect();
                let ctx_ref = if self.attach_context {
                    editor_ctx.as_ref()
                } else {
                    None
                };
                let msgs = build_chat_messages(&self.ai_config.system_prompt, &history, ctx_ref);
                (msgs, None)
            }
        };

        let (mut rx, cancel) = spawn_stream_chat(self.ai_config.clone(), payload);
        self.cancel_token = Some(cancel);

        self._stream_task = Some(cx.spawn_in(window, async move |view, window| {
            while let Some(event) = rx.next().await {
                let stop = window
                    .update(|_, cx| {
                        view.update(cx, |this, cx| match event {
                            AiStreamEvent::Delta(chunk) => {
                                if let Some(last) = this.items.last_mut() {
                                    last.content.push_str(&chunk);
                                    if let Some((orig, lang)) = &edit_diff_meta {
                                        let cleaned = strip_outer_code_fence(&last.content, *lang);
                                        let (lines, summary) = compute_line_diff(orig, &cleaned);
                                        last.proposed_edit = Some(cleaned);
                                        last.diff_lines = lines;
                                        last.diff_summary = summary;
                                    }
                                }
                                cx.notify();
                                false
                            }
                            AiStreamEvent::Done => {
                                this.streaming = false;
                                this.cancel_token = None;
                                if let (Some(last), Some((orig, lang))) =
                                    (this.items.last_mut(), &edit_diff_meta)
                                {
                                    let cleaned = strip_outer_code_fence(&last.content, *lang);
                                    let (lines, summary) = compute_line_diff(orig, &cleaned);
                                    last.proposed_edit = Some(cleaned);
                                    last.diff_lines = lines;
                                    last.diff_summary = summary;
                                }
                                cx.notify();
                                true
                            }
                            AiStreamEvent::Error(err) => {
                                this.streaming = false;
                                this.cancel_token = None;
                                this.error_message = Some(err);
                                cx.notify();
                                true
                            }
                        })
                        .unwrap_or(true)
                    })
                    .unwrap_or(true);
                if stop {
                    break;
                }
            }
        }));

        cx.notify();
    }
}

impl Render for AiPanel {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let s = tr();
        let border = cx.theme().border;
        let bg = cx.theme().background;
        let chrome_bg = cx.theme().title_bar;
        let card_bg = cx.theme().secondary;
        let muted_bg = cx.theme().muted;
        let hover_bg = cx.theme().secondary_hover;
        let fg = cx.theme().foreground;
        let muted = cx.theme().muted_foreground;
        let primary = cx.theme().primary;
        let green = cx.theme().success;
        let amber = cx.theme().warning;
        let red = cx.theme().danger;

        let attach_ctx = self.attach_context;
        let streaming = self.streaming;
        let is_edit_mode = self.mode == AiPanelMode::Edit;
        let model_ready = self.ai_config.is_ready();
        let model_pill_text = if self.ai_config.model.trim().is_empty() {
            s.ai_unconfigured.to_string()
        } else {
            self.ai_config.model.clone()
        };

        // Welcome hero or conversation cards
        let timeline_elements: Vec<_> = if self.items.is_empty() {
            let starters = [
                (
                    IconName::FileText,
                    s.ai_starter_1_title,
                    s.ai_starter_1_desc,
                    s.ai_starter_1_prompt,
                    AiPanelMode::Chat,
                ),
                (
                    IconName::Search,
                    s.ai_starter_2_title,
                    s.ai_starter_2_desc,
                    s.ai_starter_2_prompt,
                    AiPanelMode::Chat,
                ),
                (
                    IconName::Sparkles,
                    s.ai_starter_3_title,
                    s.ai_starter_3_desc,
                    s.ai_starter_3_prompt,
                    AiPanelMode::Edit,
                ),
            ];

            let starter_cards: Vec<_> = starters
                .into_iter()
                .enumerate()
                .map(|(i, (icon, title, desc, prompt, target_mode))| {
                    let prompt_owned = prompt.to_string();
                    h_flex()
                        .id(SharedString::from(format!("ai-starter-{i}")))
                        .w_full()
                        .p_3()
                        .gap_3()
                        .items_start()
                        .rounded_lg()
                        .bg(card_bg.opacity(0.45))
                        .border_1()
                        .border_color(border)
                        .cursor_pointer()
                        .hover(|h| h.bg(hover_bg.opacity(0.75)).border_color(primary.opacity(0.5)))
                        .on_click(cx.listener(move |_, _, _, cx| {
                            cx.emit(AiPanelEvent::RunPrompt {
                                prompt: prompt_owned.clone(),
                                mode: target_mode,
                            });
                        }))
                        .child(
                            div()
                                .w(px(28.0))
                                .h(px(28.0))
                                .flex_shrink_0()
                                .flex()
                                .items_center()
                                .justify_center()
                                .rounded_md()
                                .bg(primary.opacity(0.14))
                                .text_color(primary)
                                .child(Icon::new(icon).size(px(14.0))),
                        )
                        .child(
                            v_flex()
                                .flex_1()
                                .min_w_0()
                                .gap_0p5()
                                .child(
                                    div()
                                        .text_xs()
                                        .font_semibold()
                                        .text_color(fg)
                                        .child(title),
                                )
                                .child(div().text_xs().text_color(muted).child(desc)),
                        )
                })
                .collect();

            vec![
                v_flex()
                    .w_full()
                    .px_4()
                    .py_6()
                    .gap_4()
                    .items_center()
                    .child(
                        v_flex()
                            .items_center()
                            .gap_2()
                            .child(
                                div()
                                    .w(px(46.0))
                                    .h(px(46.0))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .rounded_xl()
                                    .overflow_hidden()
                                    .child(img("icon.png").w(px(46.0)).h(px(46.0))),
                            )
                            .child(
                                div()
                                    .text_sm()
                                    .font_semibold()
                                    .text_color(fg)
                                    .child(s.ai_panel_welcome_title),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(muted)
                                    .text_center()
                                    .px_2()
                                    .child(s.ai_panel_subtitle),
                            ),
                    )
                    .child(v_flex().w_full().gap_2().children(starter_cards))
                    .into_any_element(),
            ]
        } else {
            let total = self.items.len();
            self.items
                .iter()
                .enumerate()
                .map(|(idx, item)| {
                    let is_last = idx + 1 == total;
                    if item.role == ChatRole::User {
                        return div()
                            .id(SharedString::from(format!("ai-msg-{idx}")))
                            .w_full()
                            .pl_6()
                            .child(
                                v_flex()
                                    .w_full()
                                    .px_3()
                                    .py_2()
                                    .gap_1()
                                    .rounded_xl()
                                    .bg(primary.opacity(0.13))
                                    .border_1()
                                    .border_color(primary.opacity(0.28))
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(fg)
                                            .child(item.content.clone()),
                                    ),
                            )
                            .into_any_element();
                    }

                    // Assistant message card
                    let is_generating = streaming && is_last;
                    let has_diff = !item.diff_lines.is_empty();

                    let mut card = v_flex()
                        .id(SharedString::from(format!("ai-msg-{idx}")))
                        .w_full()
                        .p_3()
                        .gap_2()
                        .rounded_xl()
                        .bg(card_bg.opacity(0.35))
                        .border_1()
                        .border_color(border)
                        // Card header
                        .child(
                            h_flex()
                                .w_full()
                                .items_center()
                                .justify_between()
                                .child(
                                    h_flex()
                                        .items_center()
                                        .gap_1p5()
                                        .child(
                                            div()
                                                .w(px(15.0))
                                                .h(px(15.0))
                                                .rounded_sm()
                                                .overflow_hidden()
                                                .child(img("icon.png").w(px(15.0)).h(px(15.0))),
                                        )
                                        .child(
                                            div()
                                                .text_xs()
                                                .font_semibold()
                                                .text_color(fg)
                                                .child(s.ai_brand_name),
                                        ),
                                )
                                .child(
                                    div()
                                        .px_1p5()
                                        .py(px(1.0))
                                        .rounded_full()
                                        .bg(if is_generating {
                                            primary.opacity(0.15)
                                        } else {
                                            muted_bg
                                        })
                                        .text_xs()
                                        .text_color(if is_generating { primary } else { muted })
                                        .child(if is_generating {
                                            s.ai_panel_thinking
                                        } else if item.mode == AiPanelMode::Edit {
                                            s.ai_diff_badge
                                        } else {
                                            s.ai_mode_chat
                                        }),
                                ),
                        );

                    // Body: Diff preview well for Edit mode, or readable prose for Chat mode
                    if has_diff {
                        let diff_rows: Vec<_> = item
                            .diff_lines
                            .iter()
                            .take(180)
                            .enumerate()
                            .map(|(row_i, line)| {
                                let (prefix, row_bg, row_color) = match line.kind {
                                    DiffKind::Added => ("+", green.opacity(0.14), green),
                                    DiffKind::Removed => ("-", red.opacity(0.14), red),
                                    DiffKind::Context => (" ", bg, fg),
                                };
                                div()
                                    .id(SharedString::from(format!("ai-pdiff-{idx}-{row_i}")))
                                    .w_full()
                                    .px_2()
                                    .bg(row_bg)
                                    .text_xs()
                                    .text_color(row_color)
                                    .whitespace_nowrap()
                                    .child(format!("{prefix} {}", line.text))
                            })
                            .collect();

                        let summary = item.diff_summary;
                        card = card.child(
                            v_flex()
                                .w_full()
                                .rounded_lg()
                                .border_1()
                                .border_color(border)
                                .bg(bg)
                                .overflow_hidden()
                                .child(
                                    h_flex()
                                        .w_full()
                                        .px_2p5()
                                        .py_1()
                                        .justify_between()
                                        .items_center()
                                        .bg(chrome_bg)
                                        .border_b_1()
                                        .border_color(border)
                                        .child(
                                            div()
                                                .text_xs()
                                                .text_color(muted)
                                                .child(if is_generating {
                                                    s.ai_inline_streaming
                                                } else {
                                                    s.ai_inline_diff_title
                                                }),
                                        )
                                        .child(
                                            h_flex()
                                                .gap_2()
                                                .text_xs()
                                                .child(
                                                    div()
                                                        .text_color(green)
                                                        .child(format!("+{}", summary.added)),
                                                )
                                                .child(
                                                    div()
                                                        .text_color(red)
                                                        .child(format!("-{}", summary.removed)),
                                                ),
                                        ),
                                )
                                .child(
                                    div()
                                        .id(SharedString::from(format!("ai-pdiff-scroll-{idx}")))
                                        .w_full()
                                        .max_h(px(220.0))
                                        .overflow_y_scroll()
                                        .overflow_x_scroll()
                                        .py_1()
                                        .children(diff_rows),
                                ),
                        );
                    } else {
                        let body_text = if item.content.is_empty() && is_generating {
                            s.ai_panel_thinking.to_string()
                        } else {
                            item.content.clone()
                        };
                        card = card.child(
                            div()
                                .w_full()
                                .text_xs()
                                .text_color(fg)
                                .child(body_text),
                        );
                    }

                    // Action bar when response has content
                    if !item.content.trim().is_empty() {
                        let apply_payload = item.proposed_edit.clone().unwrap_or_else(|| {
                            let blocks = extract_code_blocks(&item.content);
                            blocks
                                .first()
                                .cloned()
                                .unwrap_or_else(|| item.content.clone())
                        });
                        let target_range = item.target_range.clone();
                        let insert_payload = apply_payload.clone();
                        let copy_payload = apply_payload.clone();

                        card = card.child(
                            h_flex()
                                .w_full()
                                .pt_2()
                                .border_t_1()
                                .border_color(border.opacity(0.6))
                                .gap_1p5()
                                .justify_end()
                                .items_center()
                                .child(
                                    Button::new(SharedString::from(format!("ai-copy-{idx}")))
                                        .icon(Icon::new(IconName::Copy).size(px(12.0)))
                                        .label(s.copy)
                                        .xsmall()
                                        .ghost()
                                        .on_click(cx.listener(move |_, _, _, cx| {
                                            cx.write_to_clipboard(ClipboardItem::new_string(
                                                copy_payload.clone(),
                                            ));
                                        })),
                                )
                                .child(
                                    Button::new(SharedString::from(format!("ai-insert-{idx}")))
                                        .icon(Icon::new(IconName::Plus).size(px(12.0)))
                                        .label(s.ai_panel_insert)
                                        .xsmall()
                                        .ghost()
                                        .on_click(cx.listener(move |_, _, _, cx| {
                                            cx.emit(AiPanelEvent::InsertAtCursor(
                                                insert_payload.clone(),
                                            ));
                                        })),
                                )
                                .child(
                                    Button::new(SharedString::from(format!("ai-apply-{idx}")))
                                        .icon(Icon::new(IconName::Check).size(px(12.0)))
                                        .label(s.ai_panel_apply)
                                        .xsmall()
                                        .primary()
                                        .on_click(cx.listener(move |_, _, _, cx| {
                                            cx.emit(AiPanelEvent::ApplyToEditor {
                                                target_range: target_range.clone(),
                                                text: apply_payload.clone(),
                                            });
                                        })),
                                ),
                        );
                    }

                    card.into_any_element()
                })
                .collect()
        };

        // Polished full-width segmented Edit / Chat mode control
        let mode_switcher = div()
            .w_full()
            .px_3()
            .py_2()
            .bg(chrome_bg)
            .border_b_1()
            .border_color(border)
            .child(
                h_flex()
                    .w_full()
                    .p(px(3.0))
                    .gap(px(4.0))
                    .rounded_lg()
                    .bg(muted_bg)
                    .border_1()
                    .border_color(border.opacity(0.65))
                    .child(
                        h_flex()
                            .id("ai-mode-edit")
                            .flex_1()
                            .h(px(28.0))
                            .gap_1p5()
                            .rounded_md()
                            .items_center()
                            .justify_center()
                            .border_1()
                            .cursor_pointer()
                            .text_xs()
                            .when_else(
                                is_edit_mode,
                                |el| {
                                    el.bg(bg)
                                        .border_color(border)
                                        .shadow_xs()
                                        .text_color(fg)
                                        .font_semibold()
                                },
                                |el| {
                                    el.border_color(transparent_black())
                                        .text_color(muted)
                                        .hover(|h| h.text_color(fg).bg(hover_bg.opacity(0.45)))
                                },
                            )
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _: &MouseDownEvent, window, cx| {
                                    this.set_mode(AiPanelMode::Edit, window, cx);
                                }),
                            )
                            .child(
                                Icon::new(IconName::Sparkles)
                                    .size(px(13.0))
                                    .text_color(if is_edit_mode { primary } else { muted }),
                            )
                            .child(s.ai_mode_edit),
                    )
                    .child(
                        h_flex()
                            .id("ai-mode-chat")
                            .flex_1()
                            .h(px(28.0))
                            .gap_1p5()
                            .rounded_md()
                            .items_center()
                            .justify_center()
                            .border_1()
                            .cursor_pointer()
                            .text_xs()
                            .when_else(
                                !is_edit_mode,
                                |el| {
                                    el.bg(bg)
                                        .border_color(border)
                                        .shadow_xs()
                                        .text_color(fg)
                                        .font_semibold()
                                },
                                |el| {
                                    el.border_color(transparent_black())
                                        .text_color(muted)
                                        .hover(|h| h.text_color(fg).bg(hover_bg.opacity(0.45)))
                                },
                            )
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _: &MouseDownEvent, window, cx| {
                                    this.set_mode(AiPanelMode::Chat, window, cx);
                                }),
                            )
                            .child(
                                Icon::new(IconName::MessageSquare)
                                    .size(px(13.0))
                                    .text_color(if !is_edit_mode { primary } else { muted }),
                            )
                            .child(s.ai_mode_chat),
                    ),
            );

        v_flex()
            .size_full()
            .bg(bg)
            .border_l_1()
            .border_color(border)
            // 1. Sleek Top Header
            .child(
                h_flex()
                    .w_full()
                    .h(px(42.0))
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
                            .min_w_0()
                            .child(
                                div()
                                    .w(px(22.0))
                                    .h(px(22.0))
                                    .flex_shrink_0()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .rounded_md()
                                    .overflow_hidden()
                                    .child(img("icon.png").w(px(22.0)).h(px(22.0))),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .font_semibold()
                                    .text_color(fg)
                                    .child(s.ai_brand_name),
                            )
                            // Clickable Model Status Pill
                            .child(
                                h_flex()
                                    .id("ai-model-pill")
                                    .px_2()
                                    .py(px(2.0))
                                    .gap_1p5()
                                    .rounded_full()
                                    .bg(card_bg.opacity(0.7))
                                    .border_1()
                                    .border_color(border)
                                    .items_center()
                                    .cursor_pointer()
                                    .hover(|h| h.bg(hover_bg))
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(|_, _: &MouseDownEvent, _, cx| {
                                            cx.emit(AiPanelEvent::OpenSettings);
                                        }),
                                    )
                                    .child(
                                        div()
                                            .w(px(6.0))
                                            .h(px(6.0))
                                            .rounded_full()
                                            .bg(if model_ready { green } else { amber }),
                                    )
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(muted)
                                            .max_w(px(110.0))
                                            .overflow_hidden()
                                            .whitespace_nowrap()
                                            .child(model_pill_text),
                                    ),
                            ),
                    )
                    .child(
                        h_flex()
                            .gap_0p5()
                            .items_center()
                            .child(
                                Button::new("ai-panel-clear")
                                    .icon(Icon::new(IconName::Trash).size(px(13.0)))
                                    .xsmall()
                                    .ghost()
                                    .w(px(26.0))
                                    .h(px(26.0))
                                    .rounded_md()
                                    .tooltip(s.clear)
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.stop_stream();
                                        this.items.clear();
                                        this.error_message = None;
                                        cx.notify();
                                    })),
                            )
                            .child(
                                Button::new("ai-panel-cfg")
                                    .icon(Icon::new(IconName::Settings).size(px(13.0)))
                                    .xsmall()
                                    .ghost()
                                    .w(px(26.0))
                                    .h(px(26.0))
                                    .rounded_md()
                                    .tooltip(s.config)
                                    .on_click(cx.listener(|_, _, _, cx| {
                                        cx.emit(AiPanelEvent::OpenSettings);
                                    })),
                            )
                            .child(
                                Button::new("ai-panel-close")
                                    .icon(Icon::new(IconName::Close).size(px(13.0)))
                                    .xsmall()
                                    .ghost()
                                    .w(px(26.0))
                                    .h(px(26.0))
                                    .rounded_md()
                                    .on_click(cx.listener(|_, _, _, cx| {
                                        cx.emit(AiPanelEvent::ClosePanel);
                                    })),
                            ),
                    ),
            )
            // 1.5. Sleek Segmented Edit / Chat Switcher Bar
            .child(mode_switcher)
            // 2. Scrollable Message Timeline / Welcome Hero
            .child(
                div()
                    .id("ai-chat-scroll")
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .overflow_y_scroll()
                    .px_3()
                    .py_3()
                    .child(v_flex().w_full().gap_3().children(timeline_elements)),
            )
            // 3. Optional Error Banner
            .children(self.error_message.clone().map(|err| {
                div()
                    .mx_3()
                    .mb_1()
                    .px_3()
                    .py_2()
                    .rounded_lg()
                    .bg(red.opacity(0.12))
                    .border_1()
                    .border_color(red.opacity(0.35))
                    .text_xs()
                    .text_color(red)
                    .child(format!("{}: {err}", s.ai_error_prefix))
            }))
            // 4. Floating Rounded Composer Card (Cursor / Claude style)
            .child(
                v_flex()
                    .mx_3()
                    .mb_3()
                    .mt_1()
                    .p_2p5()
                    .gap_2()
                    .rounded_xl()
                    .bg(card_bg.opacity(0.4))
                    .border_1()
                    .border_color(border)
                    // Top composer row: active file/selection context pill
                    .child(
                        h_flex()
                            .w_full()
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .child(
                                h_flex()
                                    .id("ai-ctx-pill")
                                    .min_w_0()
                                    .px_2p5()
                                    .py(px(3.0))
                                    .gap_1p5()
                                    .rounded_full()
                                    .items_center()
                                    .border_1()
                                    .cursor_pointer()
                                    .when_else(
                                        attach_ctx,
                                        |el| {
                                            el.bg(primary.opacity(0.11))
                                                .border_color(primary.opacity(0.32))
                                                .text_color(primary)
                                        },
                                        |el| {
                                            el.bg(bg.opacity(0.6))
                                                .border_color(border)
                                                .text_color(muted)
                                        },
                                    )
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(|this, _: &MouseDownEvent, _, cx| {
                                            this.attach_context = !this.attach_context;
                                            cx.notify();
                                        }),
                                    )
                                    .child(Icon::new(IconName::FileCode).size(px(12.0)))
                                    .child(
                                        div()
                                            .text_xs()
                                            .max_w(px(220.0))
                                            .overflow_hidden()
                                            .whitespace_nowrap()
                                            .child(self.context_summary.clone()),
                                    )
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(if attach_ctx { primary } else { muted })
                                            .child(if attach_ctx {
                                                format!("· {}", s.ai_panel_attached)
                                            } else {
                                                format!("· {}", s.ai_panel_detached)
                                            }),
                                    ),
                            ),
                    )
                    // Auto-growing bordered multi-line prompt textarea (min 2 rows, grows up to 8 rows)
                    .child(
                        div()
                            .w_full()
                            .child(Textarea::new(&self.input).bordered(true).small().w_full()),
                    )
                    // Bottom composer toolbar: hint + primary Send / Stop button
                    .child(
                        h_flex()
                            .w_full()
                            .pt_1()
                            .border_t_1()
                            .border_color(border.opacity(0.5))
                            .items_center()
                            .justify_between()
                            .child(div().text_xs().text_color(muted).child(s.ai_composer_hint))
                            .child(if streaming {
                                Button::new("ai-panel-stop")
                                    .icon(Icon::new(IconName::Square).size(px(11.0)))
                                    .label(s.stop)
                                    .xsmall()
                                    .danger()
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.stop_stream();
                                        cx.notify();
                                    }))
                            } else {
                                Button::new("ai-panel-send")
                                    .icon(Icon::new(IconName::Send).size(px(12.0)))
                                    .label(s.send)
                                    .xsmall()
                                    .primary()
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.submit_input(window, cx);
                                    }))
                            }),
                    ),
            )
    }
}

trait FluentWhenElse: Sized {
    fn when_else(
        self,
        condition: bool,
        then_fn: impl FnOnce(Self) -> Self,
        else_fn: impl FnOnce(Self) -> Self,
    ) -> Self {
        if condition {
            then_fn(self)
        } else {
            else_fn(self)
        }
    }
}

impl<T> FluentWhenElse for T {}
